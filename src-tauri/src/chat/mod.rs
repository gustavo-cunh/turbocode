//! Sessões de chat: a CLI roda sem terminal e conversa por JSON (uma mensagem por linha).
//! Cada protocolo é um `Adapter`; o resto do app só vê `ChatState` e `ChatPatch`.

mod acp;
mod claude;
mod codex;
pub mod model;

use anyhow::{anyhow, bail, Context, Result};
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::process::CommandExt;
use std::process::{ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};

use crate::agents::CREATE_NO_WINDOW;
use crate::pty::{Job, Status};
use crate::workspace::history::HistoryMessage;
use model::{Answer, ChatItem, ChatPatch, ChatState, Cx, ToolCall, UsageDelta};

pub const PROTOCOLS: &[&str] = &["claude", "codex", "acp"];

pub struct ChatSpec {
    pub id: String,
    /// Um de `PROTOCOLS`.
    pub protocol: String,
    pub program: String,
    pub args: Vec<String>,
    pub cwd: String,
    pub env: Vec<(String, String)>,
    pub env_remove: Vec<String>,
    /// Conversa a retomar, para protocolos que recebem isso por mensagem.
    pub resume: Option<String>,
    /// URL e token do servidor MCP do app, para protocolos que recebem isso por mensagem.
    pub mcp: Option<(String, String)>,
    /// Conversa anterior, para protocolos que não a reenviam.
    pub history: Vec<HistoryMessage>,
}

/// Dados que o adaptador usa ao abrir a conversa.
pub(crate) struct Opening {
    pub cwd: String,
    pub resume: Option<String>,
    pub mcp: Option<(String, String)>,
}

pub(crate) trait Adapter: Send {
    fn start(&mut self, cx: &mut Cx);
    fn on_message(&mut self, cx: &mut Cx, msg: &Value);
    fn prompt(&mut self, cx: &mut Cx, text: &str);
    fn interrupt(&mut self, cx: &mut Cx);
    fn answer(&mut self, cx: &mut Cx, answer: &Answer);
    fn set_option(&mut self, cx: &mut Cx, id: &str, value: &str);
}

pub trait ChatEvents: Send + Sync + 'static {
    fn status(&self, id: &str, status: Status, exit_code: Option<u32>);
    fn patch(&self, id: &str, rev: u64, patch: ChatPatch);
    fn native_id(&self, id: &str, native_id: &str);
    fn usage(&self, id: &str, delta: UsageDelta);
}

struct Inner {
    cx: Cx,
    adapter: Box<dyn Adapter>,
    stdin: ChildStdin,
    status: Status,
    stderr: VecDeque<String>,
}

struct Session {
    id: String,
    inner: Mutex<Inner>,
    job: Job,
}

#[derive(Clone)]
pub struct ChatManager {
    sessions: Arc<Mutex<HashMap<String, Arc<Session>>>>,
    /// Última tela das conversas encerradas, para ainda poderem ser lidas.
    ended: Arc<Mutex<HashMap<String, ChatState>>>,
    events: Arc<dyn ChatEvents>,
}

impl ChatManager {
    pub fn new(events: Arc<dyn ChatEvents>) -> Self {
        Self { sessions: Default::default(), ended: Default::default(), events }
    }

    fn get(&self, id: &str) -> Result<Arc<Session>> {
        self.sessions.lock().unwrap().get(id).cloned().ok_or_else(|| anyhow!("a conversa não está em execução"))
    }

    pub fn spawn(&self, spec: ChatSpec) -> Result<()> {
        let open = Opening { cwd: spec.cwd.clone(), resume: spec.resume, mcp: spec.mcp };
        let adapter: Box<dyn Adapter> = match spec.protocol.as_str() {
            "claude" => Box::new(claude::Claude::default()),
            "codex" => Box::new(codex::Codex::new(open)),
            "acp" => Box::new(acp::Acp::new(open)),
            other => bail!("protocolo de chat desconhecido: {other}"),
        };
        let mut cmd = Command::new(&spec.program);
        cmd.args(&spec.args)
            .current_dir(&spec.cwd)
            .env("PATH", crate::agents::current_path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW);
        for key in &spec.env_remove {
            cmd.env_remove(key);
        }
        cmd.envs(spec.env.iter().cloned());
        let job = Job::new()?;
        let mut child = cmd.spawn().with_context(|| format!("não foi possível iniciar {}", spec.program))?;
        if let Err(e) = job.assign(child.id()) {
            let _ = child.kill();
            return Err(e);
        }
        let (stdin, stdout, stderr) = match (child.stdin.take(), child.stdout.take(), child.stderr.take()) {
            (Some(i), Some(o), Some(e)) => (i, o, e),
            _ => bail!("a CLI abriu sem entrada e saída"),
        };

        let mut cx = Cx::default();
        for (i, m) in spec.history.into_iter().enumerate() {
            cx.state.items.push(ChatItem { id: format!("h{i}"), kind: m.role, text: m.text, tool: None });
        }
        let inner = Inner { cx, adapter, stdin, status: Status::Working, stderr: VecDeque::new() };
        let session = Arc::new(Session { id: spec.id.clone(), inner: Mutex::new(inner), job });
        self.ended.lock().unwrap().remove(&spec.id);
        self.sessions.lock().unwrap().insert(spec.id.clone(), session.clone());
        self.events.status(&spec.id, Status::Working, None);
        self.with(&session, |i| i.adapter.start(&mut i.cx));

        let (mgr, s) = (self.clone(), session.clone());
        let out_thread = std::thread::Builder::new().name("chat-read".into()).spawn(move || {
            read_lines(stdout, |line| {
                if let Ok(msg) = serde_json::from_str::<Value>(line) {
                    mgr.with(&s, |i| i.adapter.on_message(&mut i.cx, &msg));
                }
            });
        })?;
        let s = session.clone();
        std::thread::Builder::new().name("chat-err".into()).spawn(move || {
            read_lines(stderr, |line| {
                let mut i = s.inner.lock().unwrap();
                i.stderr.push_back(line.to_string());
                if i.stderr.len() > 12 {
                    i.stderr.pop_front();
                }
            });
        })?;

        let mgr = self.clone();
        std::thread::Builder::new().name("chat-wait".into()).spawn(move || {
            let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(1) as u32;
            session.job.kill();
            let _ = out_thread.join();
            mgr.finish(&session, code);
        })?;
        Ok(())
    }

    fn finish(&self, session: &Arc<Session>, code: u32) {
        let killed = !self.sessions.lock().unwrap().get(&session.id).is_some_and(|s| Arc::ptr_eq(s, session));
        if killed {
            return;
        }
        {
            let mut i = session.inner.lock().unwrap();
            let i = &mut *i;
            i.cx.turn_done();
            i.cx.meta().ready = false;
            if code != 0 {
                let tail: Vec<String> = i.stderr.drain(..).collect();
                i.cx.say("error", format!("A CLI encerrou com o código {code}.\n{}", tail.join("\n")).trim());
            }
            for (rev, p) in i.cx.take_patches() {
                self.events.patch(&session.id, rev, p);
            }
            self.ended.lock().unwrap().insert(session.id.clone(), i.cx.state.clone());
        }
        self.sessions.lock().unwrap().remove(&session.id);
        let status = if code == 0 { Status::Exited } else { Status::Error };
        self.events.status(&session.id, status, Some(code));
    }

    /// Única porta para mexer numa conversa: executa, envia à CLI e publica o que mudou, em ordem.
    fn with(&self, session: &Session, f: impl FnOnce(&mut Inner)) {
        let mut guard = session.inner.lock().unwrap();
        let i = &mut *guard;
        f(i);
        let meta = &i.cx.state.meta;
        if meta.ready && !meta.busy && !meta.queued.is_empty() {
            let text = i.cx.meta().queued.remove(0);
            begin_turn(i, &text);
        }
        for msg in std::mem::take(&mut i.cx.out) {
            let _ = writeln!(i.stdin, "{msg}");
        }
        let _ = i.stdin.flush();
        for (rev, p) in i.cx.take_patches() {
            self.events.patch(&session.id, rev, p);
        }
        for u in std::mem::take(&mut i.cx.usage_events) {
            self.events.usage(&session.id, u);
        }
        // As CLIs só gravam a conversa depois da primeira mensagem; antes disso não há o que retomar.
        if i.cx.native_id.is_some() && i.cx.state.items.iter().any(|x| x.kind == "user") {
            self.events.native_id(&session.id, &i.cx.native_id.take().unwrap_or_default());
        }
        let meta = &i.cx.state.meta;
        let next = if !meta.approvals.is_empty() {
            Status::Awaiting
        } else if meta.busy || !meta.ready {
            Status::Working
        } else {
            Status::Idle
        };
        if next != i.status {
            i.status = next;
            self.events.status(&session.id, next, None);
        }
    }

    pub fn state(&self, id: &str) -> ChatState {
        match self.get(id) {
            Ok(s) => s.inner.lock().unwrap().cx.state.clone(),
            Err(_) => self.ended.lock().unwrap().get(id).cloned().unwrap_or_default(),
        }
    }

    /// Enfileira se o agente ainda está ocupado ou abrindo.
    pub fn prompt(&self, id: &str, text: &str) -> Result<()> {
        let s = self.get(id)?;
        self.with(&s, |i| i.cx.meta().queued.push(text.to_string()));
        Ok(())
    }

    pub fn unqueue(&self, id: &str, index: usize) -> Result<()> {
        let s = self.get(id)?;
        self.with(&s, |i| {
            if index < i.cx.state.meta.queued.len() {
                i.cx.meta().queued.remove(index);
            }
        });
        Ok(())
    }

    pub fn interrupt(&self, id: &str) -> Result<()> {
        let s = self.get(id)?;
        self.with(&s, |i| {
            if i.cx.state.meta.busy {
                i.adapter.interrupt(&mut i.cx);
                i.cx.meta().approvals.clear();
            }
        });
        Ok(())
    }

    pub fn answer(&self, id: &str, answer: &Answer) -> Result<()> {
        let s = self.get(id)?;
        self.with(&s, |i| {
            if i.cx.state.meta.approvals.iter().any(|a| a.id == answer.approval_id) {
                i.adapter.answer(&mut i.cx, answer);
                i.cx.drop_approval(&answer.approval_id);
            }
        });
        Ok(())
    }

    pub fn set_option(&self, id: &str, option: &str, value: &str) -> Result<()> {
        let s = self.get(id)?;
        self.with(&s, |i| i.adapter.set_option(&mut i.cx, option, value));
        Ok(())
    }

    pub fn status(&self, id: &str) -> Option<Status> {
        self.get(id).ok().map(|s| s.inner.lock().unwrap().status)
    }

    /// Os comandos de terminal que o agente rodou por conta própria nesta conversa, do mais antigo ao mais novo.
    pub fn commands(&self, id: &str) -> Vec<(String, ToolCall)> {
        let pick = |s: &ChatState| {
            let runs = s.items.iter().filter_map(|i| Some((i.id.clone(), i.tool.as_ref().filter(|t| t.kind == "execute")?.clone())));
            runs.collect()
        };
        match self.get(id) {
            Ok(s) => pick(&s.inner.lock().unwrap().cx.state),
            Err(_) => self.ended.lock().unwrap().get(id).map(pick).unwrap_or_default(),
        }
    }

    pub fn is_running(&self, id: &str) -> bool {
        self.sessions.lock().unwrap().contains_key(id)
    }

    pub fn kill(&self, id: &str) {
        if let Ok(s) = self.get(id) {
            s.job.kill();
        }
    }

    pub fn kill_all(&self) {
        for s in self.sessions.lock().unwrap().values() {
            s.job.kill();
        }
    }

    pub fn forget(&self, id: &str) {
        self.ended.lock().unwrap().remove(id);
    }
}

fn begin_turn(i: &mut Inner, text: &str) {
    i.cx.say("user", text);
    i.cx.meta().busy = true;
    i.adapter.prompt(&mut i.cx, text);
}

fn read_lines(stream: impl Read, mut f: impl FnMut(&str)) {
    let mut r = BufReader::new(stream);
    let mut buf = vec![];
    while r.read_until(b'\n', &mut buf).is_ok_and(|n| n > 0) {
        let line = String::from_utf8_lossy(&buf);
        let line = line.trim();
        if !line.is_empty() {
            f(line);
        }
        buf.clear();
    }
}
