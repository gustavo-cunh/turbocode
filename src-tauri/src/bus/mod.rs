//! Barramento entre agentes: mensagens, respostas, limites contra loops e confirmação do usuário.
//! O transporte (servidor MCP) fica em `mcp.rs`.

pub mod mcp;

use anyhow::{anyhow, bail, ensure, Result};
use regex::Regex;
use serde::Serialize;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};
use ts_rs::TS;

/// Quantas vezes uma tarefa pode ser repassada adiante (A -> B -> C -> D).
pub const MAX_HOPS: u32 = 4;
/// Total de mensagens e respostas que uma conversa pode gerar sem o usuário intervir.
pub const MAX_CHAIN: u32 = 20;
/// Mensagens por minuto de um mesmo agente.
pub const MAX_PER_MINUTE: usize = 10;

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct BusEntry {
    #[ts(type = "number")]
    pub id: i64,
    pub workspace_id: String,
    #[ts(type = "number")]
    pub at: i64,
    /// message, reply, confirm, denied ou blocked.
    pub kind: String,
    pub from: String,
    pub to: String,
    pub text: String,
}

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct BusConfirm {
    pub message_id: u32,
    pub workspace_id: String,
    pub from: String,
    pub to: String,
    pub text: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Peer {
    #[serde(skip)]
    pub session_id: String,
    pub name: String,
    pub agent: String,
    pub status: String,
}

/// O que o barramento precisa do resto do app.
pub trait Host: Send + Sync + 'static {
    fn peers(&self, workspace_id: &str) -> Vec<Peer>;
    fn ready(&self, session_id: &str) -> bool;
    fn running(&self, session_id: &str) -> bool;
    fn deliver(&self, session_id: &str, text: &str) -> Result<()>;
    fn log(&self, entry: BusEntry);
    fn confirm(&self, request: BusConfirm);
    fn available_agents(&self) -> Vec<(String, String)> {
        vec![]
    }
    fn spawn_agent(&self, _workspace_id: &str, _agent_id: &str, _title: Option<String>) -> Result<String> {
        bail!("disparo de agentes não disponível")
    }
    fn stop_agent(&self, _workspace_id: &str, _name: &str) -> Result<()> {
        bail!("parada de agentes não disponível")
    }
    fn ade_tool(&self, _workspace_id: &str, _sender: &str, _name: &str, _args: &serde_json::Value) -> Result<String> {
        bail!("ferramenta ADE não disponível")
    }
}

#[derive(Clone)]
struct Caller {
    session_id: String,
    workspace_id: String,
}

struct Message {
    workspace_id: String,
    from: (String, String),
    to: (String, String),
    text: String,
    chain: u32,
    hops: u32,
    reply: Option<String>,
    /// Alguém está bloqueado em `wait_for_reply`; a resposta vai direto para ele.
    waiting: bool,
    pending_confirm: bool,
    denied: bool,
}

struct Delivery {
    text: String,
    chain: u32,
    hops: u32,
}

#[derive(Default)]
struct State {
    callers: HashMap<String, Caller>,
    messages: HashMap<u32, Message>,
    next_id: u32,
    inbox: HashMap<String, VecDeque<Delivery>>,
    /// Corrente que cada sessão está atendendo; zera quando o usuário digita nela.
    context: HashMap<String, (u32, u32)>,
    chain_count: HashMap<u32, u32>,
    recent: HashMap<String, VecDeque<Instant>>,
    always_confirm: bool,
}

pub struct Bus {
    state: Mutex<State>,
    replied: Condvar,
    host: OnceLock<Arc<dyn Host>>,
}

fn destructive() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?ix)
            \brm\s+-\w*[rf] | \brmdir\b | \bdel\s+/ | remove-item | \bformat\s+[a-z]: | \bmkfs | \bdd\s+if=
            | push\s+(\S+\s+)*(--force|-f\b) | force[-\s]push | reset\s+--hard | clean\s+-\w*f | branch\s+-D
            | \bdrop\s+(table|database|schema) | \btruncate\b | delete\s+from
            | \b(apag|exclu|delet|remov|destru|elimin|sobrescrev|format)\w* | \bwipe | \berase | \boverwrit
            | \bdeploy | \bpublish | \bpublic(ar|que) | \bshutdown | \bkill\b",
        )
        .unwrap()
    })
}

impl Bus {
    pub fn new(always_confirm: bool) -> Arc<Self> {
        let state = State { next_id: 1, always_confirm, ..Default::default() };
        Arc::new(Bus { state: Mutex::new(state), replied: Condvar::new(), host: OnceLock::new() })
    }

    /// Liga ao app e começa a entregar mensagens.
    pub fn start(self: &Arc<Self>, host: Arc<dyn Host>) {
        let _ = self.host.set(host);
        let bus = self.clone();
        std::thread::Builder::new()
            .name("bus".into())
            .spawn(move || loop {
                std::thread::sleep(Duration::from_millis(500));
                bus.pump();
            })
            .expect("thread do barramento");
    }

    fn host(&self) -> &Arc<dyn Host> {
        self.host.get().expect("barramento iniciado")
    }

    pub fn set_always_confirm(&self, on: bool) {
        self.state.lock().unwrap().always_confirm = on;
    }

    /// Cria o token com que a sessão se identifica no servidor MCP.
    pub fn register(&self, session_id: &str, workspace_id: &str) -> String {
        let mut st = self.state.lock().unwrap();
        st.callers.retain(|_, c| c.session_id != session_id);
        let token = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
        st.callers.insert(
            token.clone(),
            Caller { session_id: session_id.into(), workspace_id: workspace_id.into() },
        );
        token
    }

    pub fn unregister(&self, session_id: &str) {
        let mut st = self.state.lock().unwrap();
        st.callers.retain(|_, c| c.session_id != session_id);
        st.inbox.remove(session_id);
        st.context.remove(session_id);
    }

    /// O usuário falou com a sessão: o que ela enviar daqui em diante é uma corrente nova.
    pub fn human_input(&self, session_id: &str) {
        self.state.lock().unwrap().context.remove(session_id);
    }

    fn entry(&self, ws: &str, kind: &str, from: &str, to: &str, text: &str) {
        self.host().log(BusEntry {
            id: 0,
            workspace_id: ws.into(),
            at: crate::now_ms(),
            kind: kind.into(),
            from: from.into(),
            to: to.into(),
            text: text.into(),
        });
    }

    fn caller(&self, token: &str) -> Result<Caller> {
        self.state.lock().unwrap().callers.get(token).cloned().ok_or_else(|| anyhow!("sessão não autorizada"))
    }

    pub fn authorized(&self, token: &str) -> bool {
        self.caller(token).is_ok()
    }

    pub fn list_agents(&self, token: &str) -> Result<Vec<Peer>> {
        let me = self.caller(token)?;
        Ok(self.host().peers(&me.workspace_id).into_iter().filter(|p| p.session_id != me.session_id).collect())
    }

    pub fn available_agents(&self, token: &str) -> Result<Vec<(String, String)>> {
        let _ = self.caller(token)?;
        Ok(self.host().available_agents())
    }

    pub fn spawn_agent(&self, token: &str, agent_id: &str, title: Option<String>, task: Option<&str>) -> Result<String> {
        let me = self.caller(token)?;
        let peers = self.host().peers(&me.workspace_id);
        let sender = peers.iter().find(|p| p.session_id == me.session_id).map_or("?".into(), |p| p.name.clone());
        let spawned = self.host().spawn_agent(&me.workspace_id, agent_id.trim(), title)?;
        self.entry(&me.workspace_id, "message", &sender, &spawned, &format!("Agente \"{spawned}\" ({agent_id}) disparado."));
        if let Some(msg) = task.filter(|t| !t.trim().is_empty()) {
            let sent = self.send(token, &spawned, msg)?;
            return Ok(format!("Agente \"{spawned}\" iniciado. {sent}"));
        }
        Ok(format!("Agente \"{spawned}\" iniciado e pronto para receber tarefas com send_to_agent."))
    }

    pub fn stop_agent(&self, token: &str, name: &str) -> Result<String> {
        let me = self.caller(token)?;
        let peers = self.host().peers(&me.workspace_id);
        let sender = peers.iter().find(|p| p.session_id == me.session_id).map_or("?".into(), |p| p.name.clone());
        self.host().stop_agent(&me.workspace_id, name.trim())?;
        self.entry(&me.workspace_id, "message", &sender, name.trim(), "Agente encerrado.");
        Ok(format!("Agente \"{}\" encerrado.", name.trim()))
    }

    pub fn broadcast(&self, token: &str, text: &str) -> Result<String> {
        let others = self.list_agents(token)?;
        if others.is_empty() {
            return Ok("Nenhum outro agente em execução para receber o broadcast.".into());
        }
        let mut results = Vec::new();
        for peer in others {
            match self.send(token, &peer.name, text) {
                Ok(r) => results.push(format!("{}: {r}", peer.name)),
                Err(e) => results.push(format!("{}: erro ({e:#})", peer.name)),
            }
        }
        Ok(results.join("\n"))
    }

    pub fn call_ade(&self, token: &str, name: &str, args: &serde_json::Value) -> Result<String> {
        let me = self.caller(token)?;
        let peers = self.host().peers(&me.workspace_id);
        let sender = peers.iter().find(|p| p.session_id == me.session_id).map_or("agent".into(), |p| p.name.clone());
        self.host().ade_tool(&me.workspace_id, &sender, name, args)
    }

    pub fn send(&self, token: &str, to: &str, text: &str) -> Result<String> {
        let me = self.caller(token)?;
        ensure!(!text.trim().is_empty(), "a mensagem está vazia");
        ensure!(text.len() <= 50_000, "mensagem grande demais; grave num arquivo e envie o caminho");
        let peers = self.host().peers(&me.workspace_id);
        let sender = peers.iter().find(|p| p.session_id == me.session_id).map_or("?".into(), |p| p.name.clone());
        let others: Vec<&Peer> = peers.iter().filter(|p| p.session_id != me.session_id).collect();
        let exact = others.iter().find(|p| p.name.eq_ignore_ascii_case(to.trim()));
        let Some(target) = exact else {
            let names: Vec<&str> = others.iter().map(|p| p.name.as_str()).collect();
            bail!("não há agente em execução chamado \"{to}\". Disponíveis: {}", names.join(", "));
        };

        let mut st = self.state.lock().unwrap();
        let blocked = |st: std::sync::MutexGuard<State>, why: String| {
            drop(st);
            self.entry(&me.workspace_id, "blocked", &sender, &target.name, &why);
            Err(anyhow!("{why}"))
        };
        let recent = st.recent.entry(me.session_id.clone()).or_default();
        recent.retain(|t| t.elapsed() < Duration::from_secs(60));
        if recent.len() >= MAX_PER_MINUTE {
            return blocked(st, format!("limite de {MAX_PER_MINUTE} mensagens por minuto atingido; aguarde"));
        }
        let id = st.next_id;
        let (chain, hops) = st.context.get(&me.session_id).map_or((id, 1), |(c, h)| (*c, h + 1));
        if hops > MAX_HOPS {
            return blocked(st, format!("a tarefa já foi repassada {MAX_HOPS} vezes; resolva aqui ou peça ajuda ao usuário"));
        }
        if st.chain_count.get(&chain).copied().unwrap_or(0) >= MAX_CHAIN {
            return blocked(st, format!("esta conversa entre agentes chegou a {MAX_CHAIN} mensagens; o usuário precisa intervir"));
        }
        st.recent.entry(me.session_id.clone()).or_default().push_back(Instant::now());
        *st.chain_count.entry(chain).or_default() += 1;
        st.next_id += 1;
        let pending_confirm = st.always_confirm || destructive().is_match(text);
        st.messages.insert(
            id,
            Message {
                workspace_id: me.workspace_id.clone(),
                from: (me.session_id.clone(), sender.clone()),
                to: (target.session_id.clone(), target.name.clone()),
                text: text.into(),
                chain,
                hops,
                reply: None,
                waiting: false,
                pending_confirm,
                denied: false,
            },
        );
        if !pending_confirm {
            Self::enqueue(&mut st, id);
        }
        drop(st);
        self.entry(&me.workspace_id, if pending_confirm { "confirm" } else { "message" }, &sender, &target.name, text);
        if pending_confirm {
            self.host().confirm(BusConfirm {
                message_id: id,
                workspace_id: me.workspace_id,
                from: sender,
                to: target.name.clone(),
                text: text.into(),
            });
            return Ok(format!(
                "Mensagem {id} aguardando a confirmação do usuário, porque pode ser destrutiva. \
                 Use wait_for_reply({id}) para esperar."
            ));
        }
        Ok(format!(
            "Mensagem {id} enviada para {}. Use wait_for_reply({id}) para esperar a resposta, ou siga \
             trabalhando: ela chegará nesta conversa.",
            target.name
        ))
    }

    fn enqueue(st: &mut State, id: u32) {
        let m = &st.messages[&id];
        let text = format!(
            "[Mensagem {id} do agente \"{}\" via TurboCode]\n{}\n\n[Ao terminar, responda com a ferramenta \
             reply do servidor MCP turbocode, usando message_id={id}.]",
            m.from.1, m.text
        );
        let (to, d) = (m.to.0.clone(), Delivery { text, chain: m.chain, hops: m.hops });
        st.inbox.entry(to).or_default().push_back(d);
    }

    /// Decisão do usuário sobre uma mensagem retida.
    pub fn resolve_confirm(&self, id: u32, allow: bool) -> Result<()> {
        let mut st = self.state.lock().unwrap();
        let m = st.messages.get_mut(&id).ok_or_else(|| anyhow!("mensagem não encontrada"))?;
        ensure!(m.pending_confirm, "mensagem já resolvida");
        m.pending_confirm = false;
        m.denied = !allow;
        let info = (m.workspace_id.clone(), m.from.clone(), m.to.1.clone(), m.text.clone(), m.waiting, m.chain, m.hops);
        let (ws, from, to, text, waiting, chain, hops) = info;
        if allow {
            Self::enqueue(&mut st, id);
        } else if !waiting {
            let text = format!("[TurboCode] O usuário recusou a mensagem {id} para \"{to}\". Não tente de novo.");
            st.inbox.entry(from.0).or_default().push_back(Delivery { text, chain, hops });
        }
        drop(st);
        self.replied.notify_all();
        self.entry(&ws, if allow { "message" } else { "denied" }, &from.1, &to, &text);
        Ok(())
    }

    pub fn reply(&self, token: &str, id: u32, text: &str) -> Result<String> {
        let me = self.caller(token)?;
        let mut st = self.state.lock().unwrap();
        let m = st.messages.get_mut(&id).ok_or_else(|| anyhow!("mensagem {id} não existe"))?;
        ensure!(m.to.0 == me.session_id, "a mensagem {id} não foi enviada para você");
        ensure!(m.reply.is_none(), "a mensagem {id} já foi respondida");
        m.reply = Some(text.into());
        let (ws, from, to, waiting, chain, hops) =
            (m.workspace_id.clone(), m.from.clone(), m.to.1.clone(), m.waiting, m.chain, m.hops);
        *st.chain_count.entry(chain).or_default() += 1;
        if !waiting {
            let d = Delivery { text: format!("[Resposta de \"{to}\" à mensagem {id}]\n{text}"), chain, hops };
            st.inbox.entry(from.0).or_default().push_back(d);
        }
        drop(st);
        self.replied.notify_all();
        self.entry(&ws, "reply", &to, &from.1, text);
        Ok("Resposta enviada.".into())
    }

    pub fn wait_for_reply(&self, token: &str, id: u32, timeout: Duration) -> Result<String> {
        let me = self.caller(token)?;
        let deadline = Instant::now() + timeout.min(Duration::from_secs(50));
        let mut st = self.state.lock().unwrap();
        loop {
            let m = st.messages.get_mut(&id).ok_or_else(|| anyhow!("mensagem {id} não existe"))?;
            ensure!(m.from.0 == me.session_id, "a mensagem {id} não é sua");
            if let Some(reply) = m.reply.clone() {
                m.waiting = false;
                // Já entregue aqui; não repetir no terminal.
                let prefix = format!("[Resposta de \"{}\" à mensagem {id}]", m.to.1);
                if let Some(q) = st.inbox.get_mut(&me.session_id) {
                    q.retain(|d| !d.text.starts_with(&prefix));
                }
                return Ok(reply);
            }
            if m.denied {
                m.waiting = false;
                bail!("o usuário recusou esta mensagem; não tente de novo");
            }
            let target = m.to.0.clone();
            let gone = !self.host().running(&target);
            let left = deadline.saturating_duration_since(Instant::now());
            if gone || left.is_zero() {
                m.waiting = false;
                if gone {
                    bail!("o agente de destino foi encerrado sem responder");
                }
                return Ok("Ainda sem resposta. Chame de novo para continuar esperando, ou siga em frente: \
                           a resposta chegará nesta conversa."
                    .into());
            }
            m.waiting = true;
            st = self.replied.wait_timeout(st, left.min(Duration::from_secs(2))).unwrap().0;
        }
    }

    pub fn check_inbox(&self, token: &str) -> Result<Vec<String>> {
        let me = self.caller(token)?;
        let mut st = self.state.lock().unwrap();
        let all: Vec<Delivery> = st.inbox.remove(&me.session_id).unwrap_or_default().into();
        if let Some(d) = all.last() {
            st.context.insert(me.session_id, (d.chain, d.hops));
        }
        Ok(all.into_iter().map(|d| d.text).collect())
    }

    /// Entrega no terminal a próxima mensagem de cada sessão que está parada.
    fn pump(&self) {
        let waiting: HashSet<String> = {
            let st = self.state.lock().unwrap();
            st.inbox.iter().filter(|(_, q)| !q.is_empty()).map(|(s, _)| s.clone()).collect()
        };
        for session in waiting {
            if !self.host().ready(&session) {
                continue;
            }
            let next = {
                let mut st = self.state.lock().unwrap();
                let d = st.inbox.get_mut(&session).and_then(|q| q.pop_front());
                if let Some(d) = &d {
                    st.context.insert(session.clone(), (d.chain, d.hops));
                }
                d
            };
            if let Some(d) = next {
                let _ = self.host().deliver(&session, &d.text);
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[derive(Default)]
    pub struct Fake {
        pub delivered: Mutex<Vec<(String, String)>>,
        pub log: Mutex<Vec<BusEntry>>,
        pub confirms: Mutex<Vec<BusConfirm>>,
    }

    impl Host for Fake {
        fn peers(&self, _: &str) -> Vec<Peer> {
            ["a", "b"]
                .iter()
                .map(|n| Peer { session_id: n.to_string(), name: n.to_uppercase(), agent: "x".into(), status: "idle".into() })
                .collect()
        }
        fn ready(&self, _: &str) -> bool {
            true
        }
        fn running(&self, _: &str) -> bool {
            true
        }
        fn deliver(&self, s: &str, t: &str) -> Result<()> {
            self.delivered.lock().unwrap().push((s.into(), t.into()));
            Ok(())
        }
        fn log(&self, e: BusEntry) {
            self.log.lock().unwrap().push(e);
        }
        fn confirm(&self, c: BusConfirm) {
            self.confirms.lock().unwrap().push(c);
        }
    }

    pub fn setup() -> (Arc<Bus>, Arc<Fake>, String, String) {
        let (bus, host) = (Bus::new(false), Arc::new(Fake::default()));
        let _ = bus.host.set(host.clone());
        let (a, b) = (bus.register("a", "w"), bus.register("b", "w"));
        (bus, host, a, b)
    }

    #[test]
    fn ida_e_volta() {
        let (bus, host, a, b) = setup();
        bus.send(&a, "b", "faça X").unwrap();
        bus.pump();
        assert!(host.delivered.lock().unwrap()[0].1.contains("faça X"));
        assert!(bus.reply(&a, 1, "não é minha").is_err());
        bus.reply(&b, 1, "feito").unwrap();
        assert_eq!(bus.wait_for_reply(&a, 1, Duration::ZERO).unwrap(), "feito");
        bus.pump();
        assert_eq!(host.delivered.lock().unwrap().len(), 1, "resposta já lida não é repetida");
        assert!(bus.send("token falso", "b", "oi").is_err());
        assert!(bus.send(&a, "C", "oi").unwrap_err().to_string().contains("Disponíveis: B"));
    }

    #[test]
    fn loop_entre_agentes_e_cortado() {
        let (bus, host, a, b) = setup();
        let mut sent = 0;
        for i in 0..40 {
            let (token, to) = if i % 2 == 0 { (&a, "B") } else { (&b, "A") };
            if bus.send(token, to, "continue").is_err() {
                break;
            }
            sent += 1;
            bus.pump();
        }
        assert_eq!(sent, MAX_HOPS);
        assert_eq!(host.log.lock().unwrap().last().unwrap().kind, "blocked");
        bus.human_input("a");
        assert!(bus.send(&a, "B", "nova tarefa").is_ok());
    }

    #[test]
    fn ping_pong_por_respostas_tambem_tem_limite() {
        let (bus, _, a, b) = setup();
        let mut n = 0;
        loop {
            bus.state.lock().unwrap().recent.clear();
            let Ok(r) = bus.send(&a, "B", "mais") else { break };
            let id: u32 = r.split(' ').nth(1).unwrap().parse().unwrap();
            bus.reply(&b, id, "ok").unwrap();
            // A recebe a resposta e segue na mesma corrente.
            bus.pump();
            bus.state.lock().unwrap().context.entry("a".into()).and_modify(|c| c.1 = 1);
            n += 1;
            assert!(n < 50);
        }
        assert!(n <= MAX_CHAIN / 2 + 1, "{n}");
    }

    #[test]
    fn destrutiva_espera_confirmacao() {
        let (bus, host, a, _) = setup();
        bus.send(&a, "B", "rode git push --force").unwrap();
        bus.send(&a, "B", "apague a pasta dist").unwrap();
        bus.pump();
        assert!(host.delivered.lock().unwrap().is_empty());
        assert_eq!(host.confirms.lock().unwrap().len(), 2);
        bus.resolve_confirm(1, true).unwrap();
        bus.resolve_confirm(2, false).unwrap();
        assert!(bus.wait_for_reply(&a, 2, Duration::ZERO).is_err());
        bus.pump();
        assert!(host.delivered.lock().unwrap().iter().any(|(s, t)| s == "b" && t.contains("--force")));
        assert!(!destructive().is_match("leia o README e resuma o projeto"));
    }
}
