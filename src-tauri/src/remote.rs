//! Acesso remoto: uma página para ver e comandar os agentes pelo celular ou por outro navegador.
//! Desligado por padrão. Tudo, menos a página vazia, exige o código de acesso.

use anyhow::{anyhow, ensure, Result};
use serde::Serialize;
use serde_json::{json, Value};
use std::io::Read;
use std::net::{IpAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;
use tiny_http::{Header, Method, Request, Response, Server};
use ts_rs::TS;

use crate::agents::launch;
use crate::{Core, UiEvent};

const PAGE: &str = include_str!("remote.html");
const MAX_BODY: u64 = 256 * 1024;

#[derive(Clone, Debug, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct RemoteStatus {
    pub running: bool,
    pub port: u16,
    pub token: String,
    pub url: String,
    pub lan_url: Option<String>,
}

struct Active {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
    status: RemoteStatus,
}

#[derive(Default)]
pub struct RemoteServer(Mutex<Option<Active>>);

fn local_lan_ip() -> Option<String> {
    // Nada é enviado: conectar um socket UDP só escolhe a placa de rede.
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    let ip = sock.local_addr().ok()?.ip();
    (!ip.is_loopback()).then(|| ip.to_string())
}

impl RemoteServer {
    pub fn status(&self) -> RemoteStatus {
        self.0.lock().unwrap().as_ref().map_or_else(RemoteStatus::default, |a| a.status.clone())
    }

    pub fn stop(&self) {
        if let Some(a) = self.0.lock().unwrap().take() {
            a.stop.store(true, Ordering::SeqCst);
            // Espera soltar a porta, para poder ligar de novo na mesma.
            let _ = a.thread.join();
        }
    }

    pub fn start(&self, core: Arc<Core>, port: u16, lan: bool) -> Result<RemoteStatus> {
        self.stop();
        let bind = if lan { "0.0.0.0" } else { "127.0.0.1" };
        let server = Server::http((bind, port))
            .map_err(|_| anyhow!("A porta {port} já está em uso por outro programa. Escolha outro número."))?;
        let port = server.server_addr().to_ip().map_or(port, |a| a.port());
        let token = uuid::Uuid::new_v4().simple().to_string();
        let link = |host: &str| format!("http://{host}:{port}/#token={token}");
        let lan_url = if lan { local_lan_ip().map(|ip| link(&ip)) } else { None };
        let status = RemoteStatus { running: true, port, token: token.clone(), url: link("127.0.0.1"), lan_url };
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        // Fraca: o servidor não pode segurar o app vivo.
        let core = Arc::downgrade(&core);
        let thread = std::thread::Builder::new().name("remote".into()).spawn(move || {
            while !stopping.load(Ordering::SeqCst) {
                let Ok(next) = server.recv_timeout(Duration::from_millis(250)) else { break };
                let (Some(req), Some(core)) = (next, core.upgrade()) else { continue };
                let token = token.clone();
                // Uma thread por pedido: parar um agente pode levar segundos.
                let _ = std::thread::Builder::new().name("remote-req".into()).spawn(move || handle(&core, &token, port, req));
            }
        })?;
        *self.0.lock().unwrap() = Some(Active { stop, thread, status: status.clone() });
        Ok(status)
    }
}

fn header<'a>(req: &'a Request, name: &'static str) -> Option<&'a str> {
    req.headers().iter().find(|h| h.field.equiv(name)).map(|h| h.value.as_str())
}

/// Só endereços numéricos e `localhost`. Um site que aponte o próprio domínio para cá é recusado.
fn known_host(host: &str, port: u16) -> bool {
    let name = host.strip_suffix(&format!(":{port}")).unwrap_or_default();
    name == "localhost" || name.parse::<IpAddr>().is_ok_and(|ip| ip.is_ipv4())
}

fn reply(req: Request, code: u16, kind: &str, body: String, extra: &[(&str, &str)]) {
    let mut r = Response::from_string(body).with_status_code(code);
    let fixed = [("Content-Type", kind), ("Cache-Control", "no-store"), ("X-Content-Type-Options", "nosniff")];
    for (k, v) in fixed.iter().chain(extra) {
        r.add_header(Header::from_bytes(*k, *v).expect("cabeçalho válido"));
    }
    let _ = req.respond(r);
}

fn reply_json(req: Request, code: u16, body: Value) {
    reply(req, code, "application/json; charset=utf-8", body.to_string(), &[]);
}

fn handle(core: &Core, token: &str, port: u16, mut req: Request) {
    let host = header(&req, "Host").unwrap_or_default().to_string();
    let foreign = header(&req, "Origin").is_some_and(|o| o != format!("http://{host}"));
    if !known_host(&host, port) || foreign {
        return reply_json(req, 403, json!({"error": "Endereço não permitido."}));
    }
    let path = req.url().split('?').next().unwrap_or("/").to_string();
    if *req.method() == Method::Get && path == "/" {
        let nonce = uuid::Uuid::new_v4().simple().to_string();
        let csp = format!(
            "default-src 'none'; script-src 'nonce-{nonce}'; style-src 'nonce-{nonce}'; connect-src 'self'; \
             base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
        );
        let extra = [("Content-Security-Policy", csp.as_str()), ("Referrer-Policy", "no-referrer")];
        return reply(req, 200, "text/html; charset=utf-8", PAGE.replace("{nonce}", &nonce), &extra);
    }
    if header(&req, "Authorization").and_then(|v| v.strip_prefix("Bearer ")) != Some(token) {
        return reply_json(req, 401, json!({"error": "Código de acesso inválido."}));
    }
    let mut body = String::new();
    if req.as_reader().take(MAX_BODY).read_to_string(&mut body).is_err() {
        return reply_json(req, 400, json!({"error": "Pedido inválido."}));
    }
    match api(core, req.method(), &path, &serde_json::from_str(&body).unwrap_or_default()) {
        Ok(v) => reply_json(req, 200, v),
        Err(e) => reply_json(req, 400, json!({"error": format!("{e:#}")})),
    }
}

fn api(core: &Core, method: &Method, path: &str, body: &Value) -> Result<Value> {
    let s = |k: &str| body[k].as_str().filter(|v| !v.trim().is_empty()).ok_or_else(|| anyhow!("falta {k}"));
    match (method, path) {
        (Method::Get, "/api/state") => state(core),
        (Method::Post, "/api/spawn") => {
            let (ws, agent) = (s("workspaceId")?, s("agentId")?);
            core.root(ws)?;
            ensure!(agent != launch::TERMINAL, "pelo acesso remoto só dá para abrir agentes");
            let info = core.launch_agent(ws, agent, None)?;
            if let Ok(prompt) = s("prompt") {
                core.user_task(&info.record.id, prompt)?;
            }
            Ok(json!({"ok": true}))
        }
        (Method::Post, "/api/prompt") => {
            core.user_task(agent_session(core, s("sessionId")?)?, s("text")?)?;
            Ok(json!({"ok": true}))
        }
        (Method::Post, "/api/stop") => {
            core.stop_and_wait(agent_session(core, s("sessionId")?)?);
            Ok(json!({"ok": true}))
        }
        (Method::Post, "/api/focus") => {
            let ws = s("workspaceId")?;
            core.root(ws)?;
            core.emit(UiEvent::UiAction { workspace_id: ws.into(), action: "focusWorkspace".into(), payload: ws.into() });
            Ok(json!({"ok": true}))
        }
        _ => Err(anyhow!("rota não encontrada")),
    }
}

/// O acesso remoto fala com agentes, não com terminais: um terminal executaria qualquer comando.
fn agent_session<'a>(core: &Core, id: &'a str) -> Result<&'a str> {
    let rec = core.db.session(id)?.ok_or_else(|| anyhow!("este agente não existe mais"))?;
    ensure!(rec.agent_id != launch::TERMINAL, "pelo acesso remoto só dá para falar com agentes");
    Ok(id)
}

fn state(core: &Core) -> Result<Value> {
    let mut projects = vec![];
    for w in core.db.workspaces()? {
        let sessions = core.sessions(&w.id)?;
        let sessions: Vec<Value> = sessions
            .into_iter()
            .filter(|s| s.record.agent_id != launch::TERMINAL)
            .map(|s| json!({"id": s.record.id, "title": s.record.title, "status": s.status}))
            .collect();
        projects.push(json!({"id": w.id, "name": w.name, "sessions": sessions}));
    }
    let agents = core.catalog.read().unwrap().agents.clone();
    let agents: Vec<Value> = agents
        .into_iter()
        .filter(|a| crate::agents::find(&a.command).is_some())
        .map(|a| json!({"id": a.id, "name": a.name}))
        .collect();
    Ok(json!({"projects": projects, "agents": agents}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::{SessionRecord, Workspace};
    use std::io::Write;
    use std::net::TcpStream;

    #[derive(Default)]
    struct Screen(Mutex<Vec<UiEvent>>);
    impl crate::Ui for Screen {
        fn emit(&self, e: UiEvent) {
            self.0.lock().unwrap().push(e);
        }
    }

    /// Pedido cru, para controlar cada cabeçalho. Devolve o código e o resto da resposta.
    fn ask(port: u16, line: &str, host: &str, extra: &str, body: &str) -> (u16, String) {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(s, "{line} HTTP/1.0\r\nHost: {host}\r\n{extra}Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        (out.split(' ').nth(1).unwrap().parse().unwrap(), out)
    }

    #[test]
    fn acesso_remoto_de_ponta_a_ponta() {
        let dir = tempfile::tempdir().unwrap();
        let screen = Arc::new(Screen::default());
        let core = Core::start(dir.path().join("dados"), screen.clone()).unwrap();
        let evil = "<img src=x onerror=alert(1)>";
        core.db
            .add_workspace(&Workspace { id: "w".into(), path: dir.path().display().to_string(), name: evil.into(), ui_state: "{}".into() })
            .unwrap();
        for (id, agent) in [("s", "claude"), ("t", launch::TERMINAL)] {
            core.db
                .save_session(&SessionRecord {
                    id: id.into(), workspace_id: "w".into(), agent_id: agent.into(), profile_id: None, shell: "powershell".into(),
                    title: evil.into(), native_id: None, created_at: 0, chat: true,
                })
                .unwrap();
        }
        let st = core.remote.start(core.clone(), 0, false).unwrap();
        let (port, host) = (st.port, format!("127.0.0.1:{}", st.port));
        let auth = format!("Authorization: Bearer {}\r\n", st.token);
        assert!(st.lan_url.is_none() && st.url.ends_with(&format!("/#token={}", st.token)), "o código não vai ao servidor no endereço");

        // A página sai sem dados e sem aceitar scripts de fora.
        let (code, page) = ask(port, "GET /", &host, "", "");
        assert_eq!(code, 200);
        assert!(page.contains("script-src 'nonce-") && !page.contains(evil) && !page.contains(&st.token) && !page.contains("{nonce}"));
        assert!(!PAGE.contains("innerHTML") && !PAGE.contains("onclick="));

        // Sem código, com código errado, por outro domínio ou a partir de outro site: nada.
        assert_eq!(ask(port, "GET /api/state", &host, "", "").0, 401);
        assert_eq!(ask(port, "GET /api/state", &host, "Authorization: Bearer x\r\n", "").0, 401);
        assert_eq!(ask(port, "GET /api/state", &format!("site.com:{port}"), &auth, "").0, 403);
        assert_eq!(ask(port, "GET /api/state", &host, &format!("{auth}Origin: http://site.com\r\n"), "").0, 403);

        let (code, body) = ask(port, "GET /api/state", &host, &format!("{auth}Origin: http://{host}\r\n"), "");
        assert_eq!(code, 200);
        let data: Value = serde_json::from_str(body.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(data["projects"][0]["sessions"].as_array().unwrap().len(), 1, "terminais não aparecem");
        assert!(data["projects"][0].get("path").is_none());

        let post = |path: &str, body: Value| ask(port, &format!("POST {path}"), &host, &auth, &body.to_string());
        assert!(post("/api/prompt", json!({"sessionId": "s", "text": "oi"})).1.contains("não está em execução"));
        assert!(post("/api/prompt", json!({"sessionId": "t", "text": "del *"})).1.contains("só dá para falar com agentes"));
        assert_eq!(post("/api/spawn", json!({"workspaceId": "w", "agentId": "terminal"})).0, 400);
        assert_eq!(post("/api/focus", json!({"workspaceId": "outro"})).0, 400);
        assert_eq!(post("/api/focus", json!({"workspaceId": "w"})).0, 200);
        assert_eq!(screen.0.lock().unwrap().len(), 1);

        // Pasta em que o usuário não disse confiar: o agente não abre e não sobra sessão morta.
        let before = core.db.sessions("w").unwrap().len();
        let err = core.start_session("s", crate::StartMode::New, 80, 24).unwrap_err().to_string();
        assert!(err.contains("confia nesta pasta"), "{err}");
        assert!(core.launch_agent("w", "claude", None).is_err());
        assert_eq!(core.db.sessions("w").unwrap().len(), before);

        // Desligar solta a porta na hora, e o código muda a cada vez.
        let again = core.remote.start(core.clone(), port, false).unwrap();
        assert!(again.port == port && again.token != st.token);
        core.remote.stop();
        assert!(TcpStream::connect(("127.0.0.1", port)).is_err() && !core.remote.status().running);
    }

    #[test]
    fn enderecos_aceitos() {
        for ok in ["127.0.0.1:37", "localhost:37", "192.168.0.5:37"] {
            assert!(known_host(ok, 37), "{ok}");
        }
        for bad in ["", "localhost", "127.0.0.1:38", "site.com:37", "127.0.0.1.nip.io:37"] {
            assert!(!known_host(bad, 37), "{bad}");
        }
    }
}
