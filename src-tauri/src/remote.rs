//! Servidor HTTP de Acesso Remoto (ADE Remote Control) — controla todas as janelas, projetos e agentes
//! pelo celular ou outro navegador na rede local, protegido por token Bearer.

use anyhow::{anyhow, Result};
use serde::Serialize;
use serde_json::{json, Value};
use std::io::Read;
use std::net::UdpSocket;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tiny_http::{Header, Method, Request, Response, Server};
use ts_rs::TS;

use crate::{Core, NewSession, StartMode, UiEvent};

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

struct ActiveRemote {
    stop: Arc<AtomicBool>,
    status: RemoteStatus,
}

#[derive(Default)]
pub struct RemoteServer {
    inner: Mutex<Option<ActiveRemote>>,
}

fn local_lan_ip() -> Option<String> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    let ip = sock.local_addr().ok()?.ip();
    if ip.is_loopback() { None } else { Some(ip.to_string()) }
}

impl RemoteServer {
    pub fn status(&self) -> RemoteStatus {
        self.inner.lock().unwrap().as_ref().map_or_else(RemoteStatus::default, |a| a.status.clone())
    }

    pub fn stop(&self) {
        if let Some(active) = self.inner.lock().unwrap().take() {
            active.stop.store(true, Ordering::SeqCst);
        }
    }

    pub fn start(&self, core: Arc<Core>, port: u16, lan: bool) -> Result<RemoteStatus> {
        self.stop();
        let bind = if lan { format!("0.0.0.0:{port}") } else { format!("127.0.0.1:{port}") };
        let server = Server::http(&bind).map_err(|e| anyhow!("não foi possível abrir porta {port}: {e}"))?;
        let actual_port = server.server_addr().to_ip().map_or(port, |a| a.port());
        let token: String = uuid::Uuid::new_v4().simple().to_string().chars().take(16).collect();
        let url = format!("http://127.0.0.1:{actual_port}/?token={token}");
        let lan_url = if lan {
            local_lan_ip().map(|ip| format!("http://{ip}:{actual_port}/?token={token}"))
        } else {
            None
        };
        let status = RemoteStatus { running: true, port: actual_port, token: token.clone(), url, lan_url };
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = stop.clone();

        std::thread::Builder::new().name("remote-ctrl".into()).spawn(move || {
            while !stop_bg.load(Ordering::SeqCst) {
                match server.recv_timeout(Duration::from_millis(250)) {
                    Ok(Some(req)) => handle(&core, &token, req),
                    Ok(None) => continue,
                    Err(_) => break,
                }
            }
        })?;

        *self.inner.lock().unwrap() = Some(ActiveRemote { stop, status: status.clone() });
        Ok(status)
    }
}

fn json_resp(val: Value, code: u16) -> Response<std::io::Cursor<Vec<u8>>> {
    let ct = Header::from_bytes("Content-Type", "application/json; charset=utf-8").unwrap();
    Response::from_string(val.to_string()).with_status_code(code).with_header(ct)
}

fn authorized(req: &Request, token: &str) -> bool {
    req.headers()
        .iter()
        .find(|h| h.field.equiv("Authorization"))
        .and_then(|h| h.value.as_str().strip_prefix("Bearer "))
        .is_some_and(|t| t == token)
}

fn read_json(req: &mut Request) -> Result<Value> {
    let mut s = String::new();
    req.as_reader().take(256 * 1024).read_to_string(&mut s)?;
    Ok(serde_json::from_str(&s)?)
}

fn handle(core: &Core, token: &str, mut req: Request) {
    let path = req.url().split('?').next().unwrap_or("/");
    if *req.method() == Method::Get && path == "/" {
        let ct = Header::from_bytes("Content-Type", "text/html; charset=utf-8").unwrap();
        let _ = req.respond(Response::from_string(REMOTE_HTML).with_header(ct));
        return;
    }
    if !authorized(&req, token) {
        let _ = req.respond(json_resp(json!({"error": "Token inválido"}), 401));
        return;
    }
    let res: Result<Value> = match (req.method(), path) {
        (Method::Get, "/api/state") => {
            let workspaces = core.db.workspaces().unwrap_or_default();
            let projects: Vec<Value> = workspaces
                .into_iter()
                .map(|w| {
                    let sessions = core.sessions(&w.id).unwrap_or_default();
                    let mem_count = core.db.list_memory(Some(&w.id), None).map_or(0, |v| v.len());
                    json!({ "id": w.id, "name": w.name, "path": w.path, "sessions": sessions, "memoryCount": mem_count })
                })
                .collect();
            let agents: Vec<Value> = core
                .reload_agents()
                .agents
                .into_iter()
                .filter(|a| crate::agents::find(&a.command).is_some())
                .map(|a| json!({ "id": a.id, "name": a.name, "color": a.color }))
                .collect();
            Ok(json!({ "version": crate::updates::app_version(), "projects": projects, "agents": agents }))
        }
        (Method::Post, "/api/spawn") => read_json(&mut req).and_then(|b| {
            let ws = b["workspaceId"].as_str().ok_or_else(|| anyhow!("falta workspaceId"))?.to_string();
            let ag = b["agentId"].as_str().ok_or_else(|| anyhow!("falta agentId"))?.to_string();
            let title = b["title"].as_str().filter(|s| !s.trim().is_empty()).map(String::from);
            let prompt = b["prompt"].as_str().unwrap_or_default().trim().to_string();
            let info = core.create_session(NewSession {
                workspace_id: ws,
                agent_id: ag,
                profile_id: None,
                shell: None,
                native_id: None,
                title,
                chat: None,
            })?;
            let sid = info.record.id.clone();
            let is_chat = info.record.chat;
            core.start_session(&sid, StartMode::New, 120, 30)?;
            core.emit(UiEvent::SessionCreated { session: info.clone(), open_in_grid: true });
            if !prompt.is_empty() {
                if is_chat {
                    let _ = core.chat_prompt(&sid, &prompt);
                } else {
                    let _ = core.input(&sid, &format!("{prompt}\r"));
                }
            }
            Ok(json!({ "ok": true, "session": info }))
        }),
        (Method::Post, "/api/prompt") => read_json(&mut req).and_then(|b| {
            let sid = b["sessionId"].as_str().ok_or_else(|| anyhow!("falta sessionId"))?;
            let text = b["text"].as_str().ok_or_else(|| anyhow!("falta text"))?;
            if core.chats.is_running(sid) {
                core.chat_prompt(sid, text)?;
            } else {
                core.input(sid, &format!("{text}\r"))?;
            }
            Ok(json!({ "ok": true }))
        }),
        (Method::Post, "/api/stop") => read_json(&mut req).and_then(|b| {
            let sid = b["sessionId"].as_str().ok_or_else(|| anyhow!("falta sessionId"))?;
            core.stop_and_wait(sid);
            Ok(json!({ "ok": true }))
        }),
        (Method::Post, "/api/ui") => read_json(&mut req).and_then(|b| {
            let ws = b["workspaceId"].as_str().unwrap_or_default().to_string();
            let action = b["action"].as_str().ok_or_else(|| anyhow!("falta action"))?.to_string();
            let payload = b["payload"].as_str().unwrap_or_default().to_string();
            core.emit(UiEvent::UiAction { workspace_id: ws, action, payload });
            Ok(json!({ "ok": true }))
        }),
        _ => Err(anyhow!("rota não encontrada")),
    };
    match res {
        Ok(v) => {
            let _ = req.respond(json_resp(v, 200));
        }
        Err(e) => {
            let _ = req.respond(json_resp(json!({ "error": format!("{e:#}") }), 400));
        }
    }
}

const REMOTE_HTML: &str = r#"<!doctype html>
<html lang="pt-BR">
<head>
<meta charset="utf-8" /><meta name="viewport" content="width=device-width,initial-scale=1" />
<title>TurboCode Remote ADE</title>
<style>
  :root{--bg:#060608;--s1:#0c0c10;--s2:#111116;--bd:rgba(255,255,255,.08);--bds:rgba(255,255,255,.15);--tx:#ededf0;--tx2:#a1a1aa;--tx3:#63636e;--red:#e11d2e;--ok:#3fb950;--warn:#e3a008;--down:#f85149}
  *{box-sizing:border-box} body{margin:0;background:var(--bg);color:var(--tx);font:14px/1.5 -apple-system,BlinkMacSystemFont,'Segoe UI',sans-serif;padding:16px;max-width:860px;margin-inline:auto}
  .kicker{font:10.5px/1.2 ui-monospace,Consolas,monospace;letter-spacing:.12em;text-transform:uppercase;color:var(--tx3)}
  h1{margin:4px 0 14px;font-size:18px;letter-spacing:-.02em}
  .card{background:var(--s1);border:1px solid var(--bd);border-radius:10px;padding:14px;margin-bottom:12px}
  .row{display:flex;gap:8px;align-items:center;flex-wrap:wrap}
  input,select,textarea{width:100%;background:var(--s2);color:var(--tx);border:1px solid var(--bds);border-radius:8px;padding:8px 10px;font:inherit}
  button{background:var(--s2);color:var(--tx);border:1px solid var(--bds);border-radius:8px;padding:7px 12px;cursor:pointer;font:600 12px inherit}
  button.primary{background:var(--red);border-color:var(--red);color:#fff}
  button.danger{border-color:rgba(248,81,73,.4);color:var(--down);background:rgba(248,81,73,.1)}
  .pill{font:10px ui-monospace,Consolas,monospace;text-transform:uppercase;padding:2px 8px;border-radius:999px;border:1px solid var(--bds);color:var(--tx2)}
  .pill.working{color:var(--ok);border-color:rgba(63,185,80,.4)} .pill.awaiting{color:var(--warn);border-color:rgba(227,160,8,.4)}
  .sess{border-top:1px solid var(--bd);padding:10px 0;display:grid;gap:8px}
</style>
</head>
<body>
  <div class="kicker">TURBOCODE ADE · REMOTE CONTROL</div>
  <h1>Controle Remoto de Agentes e Janelas</h1>
  <div id="auth" class="card" style="display:none">
    <div class="kicker">AUTENTICAÇÃO</div>
    <p style="color:var(--tx2)">Cole o token exibido no TurboCode:</p>
    <div class="row"><input id="tok" placeholder="Token de acesso" /><button class="primary" onclick="saveTok()">Conectar</button></div>
  </div>
  <div id="app"></div>
<script>
let token = new URLSearchParams(location.search).get('token') || localStorage.getItem('tc_remote_token') || '';
if (token) localStorage.setItem('tc_remote_token', token);
async function req(url, body) {
  const r = await fetch(url, { method: body ? 'POST' : 'GET', headers: { Authorization: 'Bearer ' + token, 'Content-Type': 'application/json' }, body: body ? JSON.stringify(body) : undefined });
  if (r.status === 401) { document.getElementById('auth').style.display = 'block'; throw new Error('401'); }
  return r.json();
}
function saveTok(){ token = document.getElementById('tok').value.trim(); localStorage.setItem('tc_remote_token', token); document.getElementById('auth').style.display='none'; load(); }
async function spawn(wsId){
  const ag = document.getElementById('ag-'+wsId).value;
  const prompt = document.getElementById('pr-'+wsId).value.trim();
  await req('/api/spawn', { workspaceId: wsId, agentId: ag, prompt });
  document.getElementById('pr-'+wsId).value = '';
  load();
}
async function send(sid){
  const el = document.getElementById('in-'+sid);
  if (!el.value.trim()) return;
  await req('/api/prompt', { sessionId: sid, text: el.value.trim() });
  el.value = '';
  load();
}
async function stop(sid){ await req('/api/stop', { sessionId: sid }); load(); }
async function focusWs(wsId){ await req('/api/ui', { workspaceId: wsId, action: 'focusWorkspace', payload: wsId }); }
async function load(){
  if (!token) { document.getElementById('auth').style.display = 'block'; return; }
  const data = await req('/api/state');
  const opts = data.agents.map(a => `<option value="${a.id}">${a.name}</option>`).join('');
  document.getElementById('app').innerHTML = data.projects.map(p => `
    <div class="card">
      <div class="row" style="justify-content:space-between;margin-bottom:10px">
        <div><div class="kicker">PROJETO · ${p.memoryCount} MEMÓRIAS</div><strong>${p.name}</strong></div>
        <button onclick="focusWs('${p.id}')">Focar Janela</button>
      </div>
      <div class="row" style="margin-bottom:10px">
        <select id="ag-${p.id}" style="width:auto">${opts}</select>
        <input id="pr-${p.id}" style="flex:1" placeholder="Disparar novo agente com tarefa..." />
        <button class="primary" onclick="spawn('${p.id}')">Disparar</button>
      </div>
      ${p.sessions.filter(s => s.agentId !== 'terminal').map(s => `
        <div class="sess">
          <div class="row" style="justify-content:space-between">
            <strong>${s.title}</strong>
            <div class="row"><span class="pill ${s.status}">${s.status}</span><button class="danger" onclick="stop('${s.id}')">Parar</button></div>
          </div>
          <div class="row">
            <input id="in-${s.id}" style="flex:1" placeholder="Enviar mensagem para ${s.title}..." onkeydown="if(event.key==='Enter')send('${s.id}')" />
            <button onclick="send('${s.id}')">Enviar</button>
          </div>
        </div>
      `).join('') || '<p style="color:var(--tx3);margin:0">Nenhum agente aberto neste projeto.</p>'}
    </div>
  `).join('') || '<p style="color:var(--tx3)">Nenhum projeto aberto.</p>';
}
load(); setInterval(() => token && load().catch(()=>{}), 4000);
</script>
</body>
</html>"#;
