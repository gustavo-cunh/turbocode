//! Servidor MCP (HTTP, só em 127.0.0.1) e a ponte stdio para CLIs que não aceitam cabeçalho por sessão.

use anyhow::{anyhow, Result};
use serde_json::{json, Value};
use std::io::{BufRead, Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::time::Duration;
use tiny_http::{Header, Method, Request, Response, Server};

use super::Bus;

pub const ENV_URL: &str = "EPM_BUS_URL";
pub const ENV_TOKEN: &str = "EPM_BUS_TOKEN";
const PROTOCOL: &str = "2025-06-18";
pub const CREDENTIAL_PATH: &str = "/git-credential";
/// Resultado que é uma imagem, e não texto.
pub const JPEG: &str = "data:image/jpeg;base64,";
const MAX_BODY: u64 = 1024 * 1024;

const INSTRUCTIONS: &str = "Permite orquestrar e conversar com outros agentes de código no mesmo projeto do \
TurboCode. Use list_agents para ver quem está rodando, list_available_agents para ver quais CLIs estão \
instaladas, spawn_agent para disparar um novo agente (opcionalmente já com uma tarefa), send_to_agent para \
delegar tarefas, wait_for_reply para aguardar resultado e stop_agent para encerrar um subagente. Ao receber \
uma mensagem de outro agente, faça o que foi pedido e responda com reply. Para testar um app, use o navegador do \
TurboCode: browser_open, browser_snapshot, browser_click, browser_type e browser_logs. Para servidores, builds, \
testes e comandos demorados, use terminal_run em vez do seu terminal: assim o usuário acompanha a saída.";

/// Responde ao helper do git: bilhete -> credencial no formato do git, se ainda valer.
pub type Credentials = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

/// Sobe o servidor numa porta livre e devolve a URL.
pub fn serve(bus: Arc<Bus>, credentials: Credentials) -> Result<String> {
    let server = Server::http("127.0.0.1:0").map_err(|e| anyhow!("servidor MCP: {e}"))?;
    let port = server.server_addr().to_ip().ok_or_else(|| anyhow!("servidor MCP sem porta"))?.port();
    std::thread::Builder::new().name("mcp".into()).spawn(move || {
        for req in server.incoming_requests() {
            let (bus, credentials) = (bus.clone(), credentials.clone());
            // Uma thread por pedido: wait_for_reply fica bloqueado por até 50 s.
            let _ = std::thread::Builder::new().name("mcp-req".into()).spawn(move || handle(&bus, &credentials, req));
        }
    })?;
    Ok(format!("http://127.0.0.1:{port}/mcp"))
}

fn header<'a>(req: &'a Request, name: &'static str) -> Option<&'a str> {
    req.headers().iter().find(|h| h.field.equiv(name)).map(|h| h.value.as_str())
}

fn handle(bus: &Bus, credentials: &Credentials, mut req: Request) {
    let status = |code: u16| Response::from_string("").with_status_code(code);
    // Navegadores mandam Origin; nenhuma página deve conseguir falar com os agentes.
    if header(&req, "Origin").is_some() {
        let _ = req.respond(status(403));
        return;
    }
    let token = header(&req, "Authorization").and_then(|v| v.strip_prefix("Bearer ")).unwrap_or("").to_string();
    if req.url() == CREDENTIAL_PATH {
        let _ = match credentials(&token) {
            Some(answer) if *req.method() == Method::Post => req.respond(Response::from_string(answer)),
            _ => req.respond(status(401)),
        };
        return;
    }
    if !bus.authorized(&token) {
        let _ = req.respond(status(401));
        return;
    }
    if *req.method() != Method::Post {
        let _ = req.respond(status(405));
        return;
    }
    let mut body = String::new();
    if req.as_reader().take(MAX_BODY).read_to_string(&mut body).is_err() {
        let _ = req.respond(status(400));
        return;
    }
    let reply = match serde_json::from_str::<Value>(&body) {
        Ok(msg) => dispatch(&msg, |name, args| call(bus, &token, name, args)),
        Err(_) => Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "JSON inválido"}})),
    };
    let _ = match reply {
        Some(v) => {
            let ct = Header::from_bytes("Content-Type", "application/json").expect("cabeçalho fixo");
            req.respond(Response::from_string(v.to_string()).with_header(ct))
        }
        None => req.respond(status(202)),
    };
}

/// Trata uma mensagem JSON-RPC. Notificações não têm resposta.
fn dispatch(msg: &Value, call: impl Fn(&str, &Value) -> Result<String>) -> Option<Value> {
    let id = msg.get("id")?.clone();
    let params = &msg["params"];
    let result = match msg["method"].as_str().unwrap_or_default() {
        "initialize" => json!({
            "protocolVersion": params["protocolVersion"].as_str().unwrap_or(PROTOCOL),
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "turbocode", "version": env!("CARGO_PKG_VERSION")},
            "instructions": INSTRUCTIONS,
        }),
        "ping" => json!({}),
        "tools/list" => json!({"tools": tools()}),
        "tools/call" => {
            let (text, is_error): (String, bool) = match call(params["name"].as_str().unwrap_or_default(), &params["arguments"]) {
                Ok(t) => (t, false),
                Err(e) => (format!("{e:#}"), true),
            };
            let content = match text.strip_prefix(JPEG) {
                Some(data) => json!({"type": "image", "data": data, "mimeType": "image/jpeg"}),
                None => json!({"type": "text", "text": text}),
            };
            json!({"content": [content], "isError": is_error})
        }
        other => {
            let error = json!({"code": -32601, "message": format!("método não suportado: {other}")});
            return Some(json!({"jsonrpc": "2.0", "id": id, "error": error}));
        }
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

fn tools() -> Value {
    let tool = |name: &str, description: &str, props: Value, required: &[&str], read_only: bool| {
        json!({
            "name": name,
            "description": description,
            "inputSchema": {"type": "object", "properties": props, "required": required},
            "annotations": {"readOnlyHint": read_only, "openWorldHint": false},
        })
    };
    let devices = json!({"type": "string", "enum": ["celular", "celular-pequeno", "tablet", "notebook", "desktop", "painel"]});
    let item = json!({"type": "integer", "description": "Número do item em browser_snapshot"});
    json!([
        tool("list_agents", "Lista os outros agentes em execução neste projeto, com nome e status.", json!({}), &[], true),
        tool(
            "send_to_agent",
            "Envia uma tarefa ou mensagem a outro agente. Devolve o id da mensagem.",
            json!({
                "agent": {"type": "string", "description": "Nome exato mostrado por list_agents"},
                "message": {"type": "string", "description": "Tarefa completa, com o contexto necessário: o outro agente não vê esta conversa"}
            }),
            &["agent", "message"],
            false
        ),
        tool(
            "wait_for_reply",
            "Espera a resposta de uma mensagem enviada, por até 50 segundos. Pode ser chamada de novo.",
            json!({
                "message_id": {"type": "integer"},
                "timeout_seconds": {"type": "integer", "description": "Padrão 45, máximo 50"}
            }),
            &["message_id"],
            true
        ),
        tool(
            "reply",
            "Responde a uma mensagem recebida de outro agente.",
            json!({"message_id": {"type": "integer"}, "message": {"type": "string"}}),
            &["message_id", "message"],
            false
        ),
        tool("check_inbox", "Lê mensagens de outros agentes que ainda não chegaram a esta conversa.", json!({}), &[], true),
        tool("list_available_agents", "Lista os tipos de agentes instalados neste computador que podem ser disparados com spawn_agent.", json!({}), &[], true),
        tool(
            "spawn_agent",
            "Dispara uma nova sessão de outro agente neste projeto e opcionalmente já envia uma tarefa inicial.",
            json!({
                "agent_id": {"type": "string", "description": "ID do agente retornado por list_available_agents (ex: claude, codex, gemini, opencode, antigravity)"},
                "title": {"type": "string", "description": "Nome opcional da sessão (ex: Revisor, Testes, Frontend)"},
                "task": {"type": "string", "description": "Tarefa inicial opcional para já enviar ao agente recém-iniciado"}
            }),
            &["agent_id"],
            false
        ),
        tool(
            "stop_agent",
            "Encerra um agente em execução neste projeto pelo nome. Se não foi você quem o abriu, o usuário precisa permitir.",
            json!({"agent": {"type": "string", "description": "Nome exato do agente retornado por list_agents"}}),
            &["agent"],
            false
        ),
        tool(
            "broadcast_agents",
            "Envia uma mensagem ou tarefa para todos os outros agentes em execução no projeto.",
            json!({"message": {"type": "string"}}),
            &["message"],
            false
        ),
        tool(
            "memory_set",
            "Salva ou atualiza uma entrada na memória compartilhada persistente entre sessões e agentes.",
            json!({
                "key": {"type": "string", "description": "Chave curta (ex: arquitetura, decisao-auth, bugs-conhecidos)"},
                "content": {"type": "string", "description": "Conteúdo a memorizar"},
                "tags": {"type": "string", "description": "Tags separadas por vírgula (opcional)"},
                "global": {"type": "boolean", "description": "Se true, vale para todos os projetos, e o usuário precisa permitir"}
            }),
            &["key", "content"],
            false
        ),
        tool("memory_get", "Lê uma entrada da memória compartilhada pela chave.", json!({"key": {"type": "string"}}), &["key"], true),
        tool("memory_search", "Busca na memória compartilhada persistente por texto ou tag.", json!({"query": {"type": "string"}}), &["query"], true),
        tool("memory_list", "Lista todas as chaves salvas na memória compartilhada deste projeto e global.", json!({}), &[], true),
        tool("memory_delete", "Remove uma entrada da memória deste projeto pela chave. As globais só o usuário remove.", json!({"key": {"type": "string"}}), &["key"], false),
        tool("workspace_info", "Retorna nome, pasta raiz e resumo do projeto atual.", json!({}), &[], true),
        tool("list_files", "Lista arquivos do projeto (respeitando .gitignore).", json!({"filter": {"type": "string"}}), &[], true),
        tool("read_file", "Lê um arquivo do projeto pelo caminho relativo.", json!({"path": {"type": "string"}}), &["path"], true),
        tool("write_file", "Grava conteúdo em um arquivo do projeto. Se o arquivo já existe, leia antes com read_file; se ele mudou desde então, a gravação é recusada.", json!({"path": {"type": "string"}, "content": {"type": "string"}}), &["path", "content"], false),
        tool("search_code", "Busca texto ou regex nos arquivos do projeto.", json!({"query": {"type": "string"}, "regex": {"type": "boolean"}}), &["query"], true),
        tool("git_status", "Retorna branch atual e arquivos alterados no Git.", json!({}), &[], true),
        tool("git_diff", "Retorna o diff Git de um arquivo específico.", json!({"path": {"type": "string"}}), &["path"], true),
        tool("git_branches", "Lista branches locais e remotas do repositório.", json!({}), &[], true),
        tool("list_processes", "Lista portas locais e processos de desenvolvimento em execução.", json!({}), &[], true),
        tool("kill_process", "Encerra um processo deste projeto que esteja usando uma porta, pelo PID mostrado em list_processes. O usuário precisa permitir.", json!({"pid": {"type": "integer"}}), &["pid"], false),
        tool("list_skills", "Lista as skills instaladas e ativas no Marketplace do TurboCode.", json!({}), &[], true),
        tool("get_skill", "Obtém as instruções completas de uma skill instalada pelo id ou nome.", json!({"name": {"type": "string"}}), &["name"], true),
        tool("list_prompts", "Lista os prompts salvos na biblioteca do projeto.", json!({}), &[], true),
        tool("open_file_in_editor", "Abre um arquivo no editor Monaco do TurboCode (opcionalmente numa linha).", json!({"path": {"type": "string"}, "line": {"type": "integer"}}), &["path"], false),
        tool("browser_open", "Abre uma página no navegador embutido do TurboCode, à vista do usuário, e espera carregar. É um navegador de verdade, com login e cookies próprios do projeto. Servidores deste computador abrem direto; outros sites pedem a permissão do usuário. Comece por aqui para testar um app.", json!({"url": {"type": "string", "description": "Ex: http://localhost:5173"}, "device": devices}), &["url"], false),
        tool("browser_snapshot", "Lê a página aberta: textos e itens que dá para usar, cada um com um número [ref]. Peça de novo depois de a página mudar.", json!({}), &[], true),
        tool("browser_click", "Clica (ou toca, no celular) num item.", json!({"ref": item, "double": {"type": "boolean"}}), &["ref"], false),
        tool("browser_type", "Preenche um campo, ou escolhe uma opção de uma lista. Datas em AAAA-MM-DD.", json!({"ref": item, "text": {"type": "string"}, "clear": {"type": "boolean", "description": "Apaga o que estava lá; padrão true"}, "submit": {"type": "boolean", "description": "Aperta Enter no fim"}}), &["ref", "text"], false),
        tool("browser_key", "Aperta uma tecla ou atalho na página: Enter, Escape, Tab, ArrowDown, Control+A…", json!({"key": {"type": "string"}}), &["key"], false),
        tool("browser_scroll", "Rola a página em pixels (negativo sobe) ou até um item.", json!({"pixels": {"type": "integer"}, "ref": item}), &[], false),
        tool("browser_go", "Volta, avança ou recarrega.", json!({"to": {"type": "string", "enum": ["back", "forward", "reload"]}}), &["to"], false),
        tool("browser_device", "Muda o tamanho da tela e o tipo de aparelho, para testar celular, tablet e computador.", json!({"device": devices, "width": {"type": "integer"}, "height": {"type": "integer"}}), &[], false),
        tool("browser_logs", "Console, erros de JavaScript e pedidos de rede da página.", json!({"kind": {"type": "string", "enum": ["all", "errors", "console", "network"]}, "clear": {"type": "boolean"}}), &[], true),
        tool("browser_screenshot", "Imagem da página, para conferir o visual. Para ler ou clicar, prefira browser_snapshot.", json!({"full": {"type": "boolean", "description": "A página inteira, e não só a parte visível"}}), &[], true),
        tool("browser_wait", "Espera um texto aparecer, ou só um tempo.", json!({"text": {"type": "string"}, "seconds": {"type": "integer", "description": "Padrão 10, máximo 45"}}), &[], true),
        tool("browser_upload", "Escolhe um arquivo do projeto num campo de arquivo.", json!({"ref": item, "path": {"type": "string"}}), &["ref", "path"], false),
        tool("browser_dialog", "Responde a um aviso (alert, confirm, prompt) aberto pela página.", json!({"accept": {"type": "boolean"}, "text": {"type": "string"}}), &["accept"], false),
        tool("browser_eval", "Executa JavaScript na página e devolve o resultado.", json!({"code": {"type": "string"}}), &["code"], false),
        tool("terminal_run", "Roda um comando num terminal visível no TurboCode: o usuário acompanha a saída ao vivo. Prefira-o para servidores, builds, testes e tudo que demore; o terminal continua aberto. O mesmo nome reaproveita o terminal e encerra o que rodava nele.", json!({"command": {"type": "string"}, "name": {"type": "string", "description": "Nome da aba, ex: servidor, testes"}, "shell": {"type": "string", "enum": ["powershell", "bash"], "description": "Padrão powershell, que não aceita &&; bash é o do Git"}, "wait_seconds": {"type": "integer", "description": "Quanto esperar pelo fim antes de devolver a saída; padrão 10, máximo 45"}}), &["command"], false),
        tool("terminal_read", "Lê a saída de um terminal do projeto.", json!({"name": {"type": "string"}, "lines": {"type": "integer", "description": "Padrão 80"}}), &["name"], true),
        tool("terminal_write", "Digita num terminal aberto por terminal_run e aperta Enter. Para interromper, envie ^C.", json!({"name": {"type": "string"}, "text": {"type": "string"}}), &["name", "text"], false),
        tool("terminal_stop", "Encerra um terminal aberto por terminal_run, com tudo o que roda nele.", json!({"name": {"type": "string"}}), &["name"], false),
        tool(
            "squad_spawn",
            "Dispara vários agentes em paralelo, lado a lado na tela. Até 8 ao mesmo tempo no projeto; eles não podem abrir outros. Cada um responde com reply; use wait_for_reply para acompanhar.",
            json!({
                "workers": {
                    "type": "array",
                    "description": "Lista de agentes a disparar em paralelo",
                    "items": {
                        "type": "object",
                        "properties": {
                            "agent_id": {"type": "string", "description": "claude, codex, gemini, opencode ou antigravity"},
                            "role": {"type": "string", "description": "Papel exibido no pane (ex: backend-archit, security-audit)"},
                            "task": {"type": "string", "description": "Tarefa completa para este worker executar"}
                        },
                        "required": ["agent_id", "role", "task"]
                    }
                }
            }),
            &["workers"],
            false
        ),
        tool(
            "handoff_submit",
            "Entrega o resultado estruturado de um worker ao Maestro, salva na memória compartilhada e opcionalmente abre a URL de preview no browser.",
            json!({
                "summary": {"type": "string", "description": "Resumo objetivo do que foi entregue"},
                "artifacts": {"type": "string", "description": "Arquivos ou artefatos criados (opcional)"},
                "preview_url": {"type": "string", "description": "URL do app para abrir automaticamente no Browser Pane LIVE (opcional)"}
            }),
            &["summary"],
            false
        ),
        tool("notify_user", "Exibe uma notificação discreta na interface do TurboCode.", json!({"message": {"type": "string"}}), &["message"], false),
    ])
}

fn call(bus: &Bus, token: &str, name: &str, args: &Value) -> Result<String> {
    let text = |k: &str| args[k].as_str().ok_or_else(|| anyhow!("falta o argumento \"{k}\""));
    let id = || {
        let v = &args["message_id"];
        v.as_u64()
            .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
            .map(|n| n as u32)
            .ok_or_else(|| anyhow!("falta o argumento \"message_id\""))
    };
    match name {
        "list_agents" => {
            let peers = bus.list_agents(token)?;
            if peers.is_empty() {
                return Ok("Nenhum outro agente em execução neste projeto.".into());
            }
            Ok(serde_json::to_string_pretty(&peers)?)
        }
        "send_to_agent" => bus.send(token, text("agent")?, text("message")?),
        "wait_for_reply" => {
            bus.wait_for_reply(token, id()?, Duration::from_secs(args["timeout_seconds"].as_u64().unwrap_or(45)))
        }
        "reply" => bus.reply(token, id()?, text("message")?),
        "check_inbox" => {
            let all = bus.check_inbox(token)?;
            Ok(if all.is_empty() { "Nenhuma mensagem.".into() } else { all.join("\n\n") })
        }
        "list_available_agents" => {
            let list: Vec<Value> = bus
                .available_agents(token)?
                .into_iter()
                .map(|(id, name)| json!({"id": id, "name": name}))
                .collect();
            Ok(serde_json::to_string_pretty(&list)?)
        }
        "spawn_agent" => bus.spawn_agent(
            token,
            text("agent_id")?,
            args["title"].as_str().map(String::from),
            args["task"].as_str(),
        ),
        "squad_spawn" => {
            let list = args["workers"].as_array().ok_or_else(|| anyhow!("falta o argumento \"workers\""))?;
            let workers = list.iter().map(|w| {
                let s = |k: &str| w[k].as_str().map(String::from);
                Ok(super::Worker {
                    agent_id: s("agent_id").ok_or_else(|| anyhow!("falta agent_id em um dos workers"))?,
                    role: s("role").or_else(|| s("title")),
                    task: s("task").unwrap_or_default(),
                })
            });
            bus.squad(token, workers.collect::<Result<_>>()?)
        }
        "stop_agent" => bus.stop_agent(token, text("agent")?),
        "broadcast_agents" => bus.broadcast(token, text("message")?),
        "memory_set"
        | "memory_get"
        | "memory_search"
        | "memory_list"
        | "memory_delete"
        | "workspace_info"
        | "list_files"
        | "read_file"
        | "write_file"
        | "search_code"
        | "git_status"
        | "git_diff"
        | "git_branches"
        | "list_processes"
        | "kill_process"
        | "list_skills"
        | "get_skill"
        | "list_prompts"
        | "open_file_in_editor"
        | "handoff_submit"
        | "notify_user" => bus.call_ade(token, name, args),
        n if n.starts_with("browser_") || n.starts_with("terminal_") => bus.call_ade(token, n, args),
        other => Err(anyhow!("ferramenta desconhecida: {other}")),
    }
}

/// `turbocode.exe --mcp-stdio`: repassa JSON-RPC do stdin para o servidor do app.
/// Fora do app não há variáveis de ambiente, e o servidor aparece sem ferramentas.
pub fn stdio_bridge() {
    let target = std::env::var(ENV_URL).ok().zip(std::env::var(ENV_TOKEN).ok());
    let mut stdout = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let reply = match &target {
            Some((url, token)) => post(url, token, &line).unwrap_or_else(|e| {
                let id = serde_json::from_str::<Value>(&line).ok().and_then(|v| v.get("id").cloned());
                id.map(|id| json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32000, "message": e.to_string()}}).to_string())
                    .unwrap_or_default()
            }),
            None => offline(&line),
        };
        if !reply.is_empty() && writeln!(stdout, "{reply}").and_then(|_| stdout.flush()).is_err() {
            break;
        }
    }
}

fn offline(line: &str) -> String {
    let Ok(msg) = serde_json::from_str::<Value>(line) else { return String::new() };
    if msg["method"] == "tools/list" && msg.get("id").is_some() {
        return json!({"jsonrpc": "2.0", "id": msg["id"], "result": {"tools": []}}).to_string();
    }
    dispatch(&msg, |_, _| Err(anyhow!("disponível só dentro do TurboCode"))).map(|v| v.to_string()).unwrap_or_default()
}

/// Cliente HTTP mínimo: só fala com o nosso próprio servidor local.
pub(crate) fn post(url: &str, token: &str, body: &str) -> Result<String> {
    let rest = url.strip_prefix("http://").ok_or_else(|| anyhow!("URL inválida"))?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let mut s = TcpStream::connect(host)?;
    s.set_read_timeout(Some(Duration::from_secs(60)))?;
    write!(
        s,
        "POST /{path} HTTP/1.0\r\nHost: {host}\r\nAuthorization: Bearer {token}\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )?;
    let mut out = String::new();
    s.read_to_string(&mut out)?;
    let (head, body) = out.split_once("\r\n\r\n").ok_or_else(|| anyhow!("resposta inválida"))?;
    let code = head.split(' ').nth(1).unwrap_or_default();
    anyhow::ensure!(code.starts_with('2'), "o TurboCode recusou o pedido ({code})");
    Ok(body.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_com_token_e_ferramentas() {
        let (bus, _, a, b) = crate::bus::tests::setup();
        let url = serve(bus, Arc::new(|t| (t == "bilhete").then(|| "password=x".into()))).unwrap();
        let rpc = |token: &str, method: &str, params: Value| {
            post(&url, token, &json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).to_string())
                .map(|r| serde_json::from_str::<Value>(&r).unwrap())
        };
        assert!(rpc("errado", "ping", json!({})).unwrap_err().to_string().contains("401"));
        assert_eq!(rpc(&a, "initialize", json!({"protocolVersion": "2025-03-26"})).unwrap()["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(
            rpc(&a, "tools/list", json!({})).unwrap()["result"]["tools"].as_array().unwrap().len(),
            tools().as_array().unwrap().len()
        );
        let r = rpc(&a, "tools/call", json!({"name": "send_to_agent", "arguments": {"agent": "B", "message": "ação"}})).unwrap();
        assert_eq!(r["result"]["isError"], false);
        let r = rpc(&b, "tools/call", json!({"name": "check_inbox", "arguments": {}})).unwrap();
        assert!(r["result"]["content"][0]["text"].as_str().unwrap().contains("ação"));
        assert_eq!(post(&url, &a, r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).unwrap(), "");
        let cred = url.replace("/mcp", CREDENTIAL_PATH);
        assert_eq!(post(&cred, "bilhete", "").unwrap(), "password=x");
        assert!(post(&cred, &a, "").is_err(), "o token do barramento não abre credenciais");
        let r = rpc(&a, "nada", json!({})).unwrap();
        assert_eq!(r["error"]["code"], -32601);
    }

    #[test]
    fn ponte_fora_do_app_nao_oferece_ferramentas() {
        let r: Value = serde_json::from_str(&offline(r#"{"jsonrpc":"2.0","id":7,"method":"tools/list"}"#)).unwrap();
        assert_eq!((r["id"].as_i64(), r["result"]["tools"].as_array().unwrap().len()), (Some(7), 0));
        assert!(offline(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_empty());
    }
}
