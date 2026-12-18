//! Sessões em pseudo-terminais (ConPTY). Não conhece agentes nem Tauri: recebe um `SpawnSpec`
//! pronto e avisa o resto do app por `PtyEvents`.

mod job;

pub(crate) use job::Job;

use anyhow::{anyhow, Context, Result};
use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use ts_rs::TS;

/// Quanto de saída crua fica guardado para redesenhar o terminal quando a aba volta.
const SCROLLBACK_BYTES: usize = 512 * 1024;
/// Sem saída por este tempo, o agente é considerado parado.
const QUIET: Duration = Duration::from_millis(1500);
/// Enquanto o agente abre, qualquer saída conta como trabalho.
const STARTUP: Duration = Duration::from_secs(8);
/// Pergunta de posição do cursor que o ConPTY faz ao iniciar e fica esperando resposta.
const CURSOR_QUERY: &[u8] = b"\x1b[6n";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export, export_to = "types.ts")]
pub enum Status {
    Idle,
    Working,
    Awaiting,
    Error,
    Exited,
}

/// Menus que qualquer CLI pode abrir (atualização, confirmação). Uma mensagem entregue aqui apertaria
/// Enter na opção marcada.
fn menu() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\benter\b.{0,6}\b(confirm|continue|select)\b|\(y/n\)|\[y/N\]").unwrap())
}

/// Padrões que, vistos na tela, dizem o que o agente está fazendo.
#[derive(Clone, Default)]
pub struct StatusRules {
    pub working: Vec<Regex>,
    pub awaiting: Vec<Regex>,
}

pub struct SpawnSpec {
    pub id: String,
    pub program: String,
    pub args: Vec<String>,
    pub cwd: String,
    pub env: Vec<(String, String)>,
    pub env_remove: Vec<String>,
    pub cols: u16,
    pub rows: u16,
    pub rules: StatusRules,
}

pub trait PtyEvents: Send + Sync + 'static {
    fn status(&self, id: &str, status: Status, exit_code: Option<u32>);
}

type Sink = Box<dyn Fn(&[u8]) -> bool + Send>;

struct Output {
    ring: VecDeque<u8>,
    sink: Option<Sink>,
    parser: vt100::Parser,
    last_output: Instant,
    cursor_query_pending: bool,
}

struct Session {
    master: Mutex<Option<Box<dyn MasterPty + Send>>>,
    writer: Mutex<Box<dyn Write + Send>>,
    output: Mutex<Output>,
    status: Mutex<Status>,
    rules: StatusRules,
    job: Job,
    last_input: Mutex<Instant>,
    started: Instant,
}

/// Os processos filhos herdam se o Ctrl+C vale ou é ignorado: aqui, sempre vale.
pub fn restore_ctrl_c() {
    unsafe { windows_sys::Win32::System::Console::SetConsoleCtrlHandler(None, 0) };
}

#[derive(Clone)]
pub struct PtyManager {
    sessions: Arc<Mutex<HashMap<String, Arc<Session>>>>,
    events: Arc<dyn PtyEvents>,
}

impl PtyManager {
    pub fn new(events: Arc<dyn PtyEvents>) -> Self {
        let mgr = Self { sessions: Default::default(), events };
        let ticker = mgr.clone();
        std::thread::Builder::new()
            .name("status".into())
            .spawn(move || loop {
                std::thread::sleep(Duration::from_millis(400));
                ticker.tick();
            })
            .expect("thread de status");
        mgr
    }

    fn get(&self, id: &str) -> Result<Arc<Session>> {
        self.sessions.lock().unwrap().get(id).cloned().ok_or_else(|| anyhow!("sessão não está em execução"))
    }

    pub fn spawn(&self, spec: SpawnSpec) -> Result<()> {
        let size = PtySize { rows: spec.rows.max(2), cols: spec.cols.max(10), pixel_width: 0, pixel_height: 0 };
        let pair = native_pty_system().openpty(size)?;
        let mut cmd = CommandBuilder::new(&spec.program);
        cmd.args(&spec.args);
        cmd.cwd(&spec.cwd);
        for key in &spec.env_remove {
            cmd.env_remove(key);
        }
        for (k, v) in &spec.env {
            cmd.env(k, v);
        }
        let job = Job::new()?;
        let mut child = pair
            .slave
            .spawn_command(cmd)
            .with_context(|| format!("não foi possível iniciar {}", spec.program))?;
        if let Some(pid) = child.process_id() {
            if let Err(e) = job.assign(pid) {
                let _ = child.kill();
                return Err(e);
            }
        }
        drop(pair.slave);

        let mut reader = pair.master.try_clone_reader()?;
        let writer = pair.master.take_writer()?;
        let now = Instant::now();
        let session = Arc::new(Session {
            master: Mutex::new(Some(pair.master)),
            writer: Mutex::new(writer),
            output: Mutex::new(Output {
                ring: VecDeque::new(),
                sink: None,
                parser: vt100::Parser::new(size.rows, size.cols, 0),
                last_output: now,
                cursor_query_pending: true,
            }),
            status: Mutex::new(Status::Working),
            rules: spec.rules,
            job,
            last_input: Mutex::new(now - Duration::from_secs(60)),
            started: now,
        });
        self.sessions.lock().unwrap().insert(spec.id.clone(), session.clone());
        self.events.status(&spec.id, Status::Working, None);

        let reading = session.clone();
        let reader_thread = std::thread::Builder::new().name("pty-read".into()).spawn(move || {
            let mut buf = vec![0u8; 32 * 1024];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 {
                    break;
                }
                reading.on_output(&buf[..n]);
            }
        })?;

        let (mgr, id) = (self.clone(), spec.id);
        std::thread::Builder::new().name("pty-wait".into()).spawn(move || {
            let code = child.wait().map(|s| s.exit_code()).unwrap_or(1);
            session.job.kill();
            // Fechar o pseudo-console é o que faz a thread de leitura terminar.
            session.master.lock().unwrap().take();
            let _ = reader_thread.join();
            let mut sessions = mgr.sessions.lock().unwrap();
            // Se a sessão já foi reiniciada com o mesmo id, não mexe na nova.
            let current = sessions.get(&id).is_some_and(|s| Arc::ptr_eq(s, &session));
            if current {
                sessions.remove(&id);
            }
            drop(sessions);
            if current {
                let status = if code == 0 { Status::Exited } else { Status::Error };
                mgr.events.status(&id, status, Some(code));
            }
        })?;
        Ok(())
    }

    /// Liga a interface à sessão. O que já foi impresso é reenviado antes da saída nova.
    pub fn attach(&self, id: &str, sink: Sink) -> Result<()> {
        let s = self.get(id)?;
        let mut out = s.output.lock().unwrap();
        let history: Vec<u8> = out.ring.iter().copied().collect();
        sink(&history);
        out.sink = Some(sink);
        Ok(())
    }

    pub fn detach(&self, id: &str) {
        if let Ok(s) = self.get(id) {
            s.output.lock().unwrap().sink = None;
        }
    }

    pub fn write(&self, id: &str, data: &[u8]) -> Result<()> {
        let s = self.get(id)?;
        *s.last_input.lock().unwrap() = Instant::now();
        s.write(data)
    }

    /// Entrega um texto como se fosse colado pelo usuário e aperta Enter.
    pub fn submit_text(&self, id: &str, text: &str) -> Result<()> {
        let s = self.get(id)?;
        // Remove ESC para que o texto não consiga encerrar a colagem e virar comando de teclado.
        let clean: String = text.chars().filter(|c| *c == '\n' || *c == '\t' || !c.is_control()).collect();
        s.write(format!("\x1b[200~{clean}\x1b[201~").as_bytes())?;
        std::thread::sleep(Duration::from_millis(350));
        s.write(b"\r")?;
        // Com a máquina ocupada, a CLI pode tratar o Enter como parte da colagem. Num campo já vazio,
        // repetir não faz nada.
        std::thread::sleep(Duration::from_millis(1500));
        if s.compute_status() == Status::Idle {
            s.write(b"\r")?;
        }
        Ok(())
    }

    pub fn resize(&self, id: &str, cols: u16, rows: u16) -> Result<()> {
        let s = self.get(id)?;
        let (cols, rows) = (cols.max(10), rows.max(2));
        if let Some(m) = s.master.lock().unwrap().as_ref() {
            m.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 })?;
        }
        s.output.lock().unwrap().parser.screen_mut().set_size(rows, cols);
        Ok(())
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

    pub fn is_running(&self, id: &str) -> bool {
        self.sessions.lock().unwrap().contains_key(id)
    }

    pub fn status(&self, id: &str) -> Option<Status> {
        self.get(id).ok().map(|s| *s.status.lock().unwrap())
    }

    /// Parado, e sem ninguém digitando nele: seguro para receber uma mensagem.
    pub fn ready_for_message(&self, id: &str) -> bool {
        self.get(id).is_ok_and(|s| {
            let typing = s.last_input.lock().unwrap().elapsed() < Duration::from_secs(4);
            *s.status.lock().unwrap() == Status::Idle && !typing
        })
    }

    pub fn process_count(&self, id: &str) -> u32 {
        self.get(id).map(|s| s.job.active_processes()).unwrap_or(0)
    }

    /// O que passou pelo terminal, sem cores: as últimas linhas, até `max`.
    pub fn history_text(&self, id: &str, max: usize) -> Option<String> {
        let s = self.get(id).ok()?;
        let out = s.output.lock().unwrap();
        let bytes: Vec<u8> = out.ring.iter().copied().collect();
        let (rows, cols) = out.parser.screen().size();
        drop(out);
        let mut parser = vt100::Parser::new(rows, cols, 3000);
        parser.process(&bytes);
        let screen = parser.screen_mut();
        screen.set_scrollback(usize::MAX);
        let mut above = screen.scrollback();
        let mut lines: Vec<String> = vec![];
        loop {
            screen.set_scrollback(above);
            let take = if above == 0 { rows as usize } else { above.min(rows as usize) };
            lines.extend(screen.rows(0, cols).take(take).map(|l| l.trim_end().to_string()));
            if above == 0 {
                break;
            }
            above -= take;
        }
        let end = lines.iter().rposition(|l| !l.is_empty()).map_or(0, |i| i + 1);
        Some(lines[end.saturating_sub(max)..end].join("\n"))
    }

    pub fn screen_text(&self, id: &str) -> Option<String> {
        self.get(id).ok().map(|s| s.output.lock().unwrap().parser.screen().contents())
    }

    fn tick(&self) {
        let list: Vec<_> = self.sessions.lock().unwrap().iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        for (id, s) in list {
            let next = s.compute_status();
            let mut cur = s.status.lock().unwrap();
            if *cur != next {
                *cur = next;
                drop(cur);
                self.events.status(&id, next, None);
            }
        }
    }
}

impl Session {
    fn write(&self, data: &[u8]) -> Result<()> {
        let mut w = self.writer.lock().unwrap();
        w.write_all(data)?;
        w.flush()?;
        Ok(())
    }

    fn on_output(&self, data: &[u8]) {
        let mut out = self.output.lock().unwrap();
        let mut owned;
        let mut data = data;
        if out.cursor_query_pending {
            if let Some(pos) = data.windows(CURSOR_QUERY.len()).position(|w| w == CURSOR_QUERY) {
                out.cursor_query_pending = false;
                owned = data.to_vec();
                owned.drain(pos..pos + CURSOR_QUERY.len());
                data = &owned;
                let _ = self.write(b"\x1b[1;1R");
            } else if out.ring.len() > 4096 {
                out.cursor_query_pending = false;
            }
        }
        if data.is_empty() {
            return;
        }
        out.last_output = Instant::now();
        out.parser.process(data);
        out.ring.extend(data);
        let excess = out.ring.len().saturating_sub(SCROLLBACK_BYTES);
        if excess > 0 {
            // Corta numa quebra de linha para não deixar uma sequência de escape pela metade.
            let cut = out.ring.iter().skip(excess).position(|b| *b == b'\n').map_or(excess, |p| excess + p + 1);
            out.ring.drain(..cut);
        }
        if out.sink.as_ref().is_some_and(|sink| !sink(data)) {
            out.sink = None;
        }
    }

    fn compute_status(&self) -> Status {
        let out = self.output.lock().unwrap();
        let text = out.parser.screen().contents();
        let active = out.last_output.elapsed() < QUIET;
        let after_input = out.last_output.saturating_duration_since(*self.last_input.lock().unwrap());
        drop(out);
        let is_agent = !self.rules.working.is_empty() || !self.rules.awaiting.is_empty();
        if self.rules.awaiting.iter().any(|r| r.is_match(&text)) || (is_agent && menu().is_match(&text)) {
            return Status::Awaiting;
        }
        if self.rules.working.iter().any(|r| r.is_match(&text)) {
            return Status::Working;
        }
        // Com padrões definidos eles decidem sozinhos: muitas telas se redesenham mesmo paradas.
        if !self.rules.working.is_empty() && self.started.elapsed() > STARTUP {
            return Status::Idle;
        }
        // Eco de digitação também é saída; só conta como trabalho o que continua depois dela.
        if active && after_input > Duration::from_millis(300) {
            return Status::Working;
        }
        Status::Idle
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    struct Ev(Mutex<mpsc::Sender<(Status, Option<u32>)>>);
    impl PtyEvents for Ev {
        fn status(&self, _: &str, s: Status, c: Option<u32>) {
            let _ = self.0.lock().unwrap().send((s, c));
        }
    }

    fn spec(id: &str, program: &str, args: &[&str], cwd: &str) -> SpawnSpec {
        SpawnSpec {
            id: id.into(),
            program: program.into(),
            args: args.iter().map(|s| s.to_string()).collect(),
            cwd: cwd.into(),
            env: vec![("EPM_TESTE".into(), "açaí".into())],
            env_remove: vec![],
            cols: 100,
            rows: 30,
            rules: StatusRules::default(),
        }
    }

    fn wait_for(mgr: &PtyManager, id: &str, needle: &str) -> bool {
        for _ in 0..150 {
            if mgr.screen_text(id).is_some_and(|t| t.contains(needle)) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        false
    }

    #[test]
    fn reconhece_menus() {
        assert!(menu().is_match("› 1. Update now\n  2. Skip\n enter continue · esc skip"));
        assert!(menu().is_match("Press Enter to confirm") && menu().is_match("Continuar? (y/N)"));
        assert!(!menu().is_match("? for shortcuts\n shift+enter for newline"));
    }

    #[test]
    fn powershell_utf8_em_pasta_com_espacos() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("pasta com espaço");
        std::fs::create_dir(&dir).unwrap();
        let (tx, _rx) = mpsc::channel();
        let mgr = PtyManager::new(Arc::new(Ev(Mutex::new(tx))));
        mgr.spawn(spec("a", "powershell.exe", &["-NoLogo", "-NoProfile", "-NoExit", "-Command",
            "[Console]::OutputEncoding=[Text.Encoding]::UTF8"], dir.to_str().unwrap())).unwrap();
        assert!(wait_for(&mgr, "a", "pasta com espaço"), "tela: {:?}", mgr.screen_text("a"));
        mgr.write("a", "\"valor: $env:EPM_TESTE\"\r".as_bytes()).unwrap();
        assert!(wait_for(&mgr, "a", "valor: açaí"), "tela: {:?}", mgr.screen_text("a"));
        mgr.kill("a");
    }

    #[test]
    fn kill_encerra_a_arvore_toda() {
        let (tx, rx) = mpsc::channel();
        let mgr = PtyManager::new(Arc::new(Ev(Mutex::new(tx))));
        mgr.spawn(spec("k", "cmd.exe", &["/c", "cmd /c ping -n 60 127.0.0.1"], "C:\\")).unwrap();
        assert!(wait_for(&mgr, "k", "127.0.0.1"));
        assert!(mgr.process_count("k") >= 3);
        let session = mgr.get("k").unwrap();
        mgr.kill("k");
        let deadline = Instant::now() + Duration::from_secs(10);
        while session.job.active_processes() > 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(session.job.active_processes(), 0);
        assert!(rx.iter().take(10).any(|(_, code)| code.is_some()));
        assert!(!mgr.is_running("k"));
    }
}
