//! Agent Client Protocol (https://agentclientprotocol.com): OpenCode, Gemini CLI e outros.

use serde_json::{json, Value};
use std::collections::HashMap;

use super::codex::{compact, plan_text};
use super::model::*;
use super::{Adapter, Opening};

pub struct Acp {
    open: Opening,
    session: String,
    next: u64,
    sent: HashMap<u64, &'static str>,
    asked: HashMap<String, Value>,
    http_mcp: bool,
    /// A CLI está reenviando a conversa anterior.
    loading: bool,
    /// Texto em andamento quando a CLI não numera as mensagens: (tipo, id).
    current: (String, String),
}

impl Acp {
    pub(super) fn new(open: Opening) -> Self {
        Self {
            open,
            session: String::new(),
            next: 0,
            sent: HashMap::new(),
            asked: HashMap::new(),
            http_mcp: false,
            loading: false,
            current: Default::default(),
        }
    }

    fn call(&mut self, cx: &mut Cx, method: &'static str, params: Value) {
        self.next += 1;
        self.sent.insert(self.next, method);
        cx.send(json!({"jsonrpc": "2.0", "id": self.next, "method": method, "params": params}));
    }

    fn mcp_servers(&self) -> Value {
        let Some((url, token)) = &self.open.mcp else { return json!([]) };
        if self.http_mcp {
            let headers = json!([{"name": "Authorization", "value": format!("Bearer {token}")}]);
            return json!([{"type": "http", "name": "turbocode", "url": url, "headers": headers}]);
        }
        let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
        json!([{"name": "turbocode", "command": exe, "args": ["--mcp-stdio"], "env": [
            {"name": crate::bus::mcp::ENV_URL, "value": url}, {"name": crate::bus::mcp::ENV_TOKEN, "value": token}]}])
    }

    fn new_session(&mut self, cx: &mut Cx) {
        let params = json!({"cwd": self.open.cwd, "mcpServers": self.mcp_servers()});
        self.call(cx, "session/new", params);
    }

    fn on_response(&mut self, cx: &mut Cx, method: &str, msg: &Value) {
        let result = &msg["result"];
        if let Some(error) = msg.get("error") {
            let detail = error["data"]["message"].as_str().or(error["data"]["details"].as_str()).unwrap_or_default();
            let text = [s(error, "message"), detail].join(" ").trim().to_string();
            match method {
                "session/load" => {
                    self.loading = false;
                    cx.say("notice", format!("Não foi possível retomar a conversa ({text}). Começando outra."));
                    self.new_session(cx);
                }
                _ => {
                    cx.say("error", text);
                    cx.turn_done();
                    cx.meta().ready = true;
                }
            }
            return;
        }
        match method {
            "initialize" => {
                let caps = &result["agentCapabilities"];
                self.http_mcp = caps["mcpCapabilities"]["http"] == true;
                match self.open.resume.clone().filter(|_| caps["loadSession"] == true) {
                    Some(id) => {
                        self.loading = true;
                        self.session = id.clone();
                        let params = json!({"sessionId": id, "cwd": self.open.cwd, "mcpServers": self.mcp_servers()});
                        self.call(cx, "session/load", params);
                    }
                    None => self.new_session(cx),
                }
            }
            "session/new" | "session/load" => {
                if let Some(id) = result["sessionId"].as_str() {
                    self.session = id.into();
                }
                self.loading = false;
                self.current = Default::default();
                cx.native_id = Some(self.session.clone());
                // Ferramentas de uma conversa antiga não estão mais rodando.
                cx.turn_done();
                self.options(cx, result);
                cx.meta().ready = true;
            }
            "session/set_config_option" => self.options(cx, result),
            "session/prompt" => {
                match s(result, "stopReason") {
                    "cancelled" => cx.say("notice", "Interrompido."),
                    "refusal" => cx.say("notice", "O agente recusou o pedido."),
                    "max_tokens" | "max_turn_requests" => cx.say("notice", "O agente parou no limite desta vez. Peça para continuar."),
                    _ => {}
                }
                self.current = Default::default();
                self.asked.clear();
                cx.turn_done();
            }
            _ => {}
        }
    }

    /// Opções atuais (`configOptions`) ou, em CLIs mais antigas, `modes` e `models`.
    fn options(&mut self, cx: &mut Cx, v: &Value) {
        let choice = |o: &Value, id: &str| Choice { value: s(o, id).into(), name: s(o, "name").into(), description: s(o, "description").into() };
        if let Some(list) = v["configOptions"].as_array().filter(|l| !l.is_empty()) {
            for o in list {
                let mut choices = vec![];
                for c in o["options"].as_array().into_iter().flatten() {
                    match c["options"].as_array() {
                        Some(group) => choices.extend(group.iter().map(|c| choice(c, "value"))),
                        None => choices.push(choice(c, "value")),
                    }
                }
                cx.set_option(ChatOption { id: s(o, "id").into(), name: s(o, "name").into(), current: s(o, "currentValue").into(), choices });
            }
            return;
        }
        for (key, id, name, list, item, current) in [
            ("models", "models", "Modelo", "availableModels", "modelId", "currentModelId"),
            ("modes", "modes", "Modo", "availableModes", "id", "currentModeId"),
        ] {
            let v = &v[key];
            let choices = v[list].as_array().into_iter().flatten().map(|o| choice(o, item)).collect();
            cx.set_option(ChatOption { id: id.into(), name: name.into(), current: s(v, current).into(), choices });
        }
    }

    fn text(&mut self, cx: &mut Cx, kind: &str, u: &Value) {
        let content = &u["content"];
        let id = match u["messageId"].as_str() {
            Some(m) => format!("{kind}-{m}"),
            None if self.current.0 == kind => self.current.1.clone(),
            None => cx.next_id(kind),
        };
        self.current = (kind.into(), id.clone());
        match s(content, "type") {
            "text" => cx.append(&id, kind, s(content, "text")),
            "resource_link" => cx.append(&id, kind, &format!("[{}]({})", s(content, "name"), s(content, "uri"))),
            _ => {}
        }
    }

    fn on_update(&mut self, cx: &mut Cx, u: &Value) {
        match s(u, "sessionUpdate") {
            "agent_message_chunk" => self.text(cx, "assistant", u),
            "agent_thought_chunk" => self.text(cx, "thinking", u),
            "user_message_chunk" if self.loading => self.text(cx, "user", u),
            "tool_call" | "tool_call_update" => {
                self.current = Default::default();
                cx.tool(s(u, "toolCallId"), |t| fill_tool(t, u));
            }
            "plan" => {
                let steps = u["entries"].as_array().into_iter().flatten().map(|e| (s(e, "content"), s(e, "status")));
                let text = plan_text(steps);
                cx.put(ChatItem { id: "plan".into(), kind: "plan".into(), text, tool: None });
            }
            "available_commands_update" => {
                let list = u["availableCommands"].as_array().into_iter().flatten();
                let commands = list.map(|c| Choice { value: s(c, "name").into(), name: s(c, "name").into(), description: s(c, "description").into() });
                cx.set_commands(commands.collect());
            }
            "config_option_update" => self.options(cx, u),
            "current_mode_update" => cx.choose("modes", s(u, "currentModeId")),
            "usage_update" => {
                let used = u["used"].as_u64().unwrap_or(0);
                let prev = cx.state.meta.usage.used;
                cx.meta().usage = ChatUsage { used, size: u["size"].as_u64().unwrap_or(0) };
                let cost = &u["cost"];
                let total = cost["amount"].as_f64().filter(|_| cost["currency"] == "USD");
                if used > prev || total.is_some() {
                    cx.record_usage(used.saturating_sub(prev), 0, total);
                }
            }
            _ => {}
        }
    }
}

fn fill_tool(t: &mut ToolCall, u: &Value) {
    if let Some(kind) = u["kind"].as_str() {
        t.kind = match kind {
            "edit" | "delete" | "move" => "edit",
            "fetch" | "search" => "search",
            "execute" | "read" => kind,
            _ => "other",
        }
        .into();
    }
    if let Some(title) = u["title"].as_str() {
        // O primeiro título costuma ser o nome da ferramenta; os seguintes, o que ela faz.
        if t.name.is_empty() {
            t.name = title.into();
        } else if title != t.name {
            t.title = title.into();
        }
    }
    let input = &u["rawInput"];
    let keys = ["command", "filePath", "file_path", "path", "pattern", "query", "url", "description"];
    if let Some(main) = keys.iter().find_map(|k| input[k].as_str()) {
        t.title = main.into();
    } else if t.title.is_empty() && t.kind == "other" {
        t.title = compact(input);
    }
    if let Some(status) = u["status"].as_str() {
        t.status = match status {
            "completed" => "done",
            "failed" => "failed",
            _ => "running",
        }
        .into();
    }
    if let Some(content) = u["content"].as_array() {
        let (mut texts, mut diffs) = (vec![], vec![]);
        for c in content {
            match s(c, "type") {
                "content" => texts.extend(c["content"]["text"].as_str()),
                "diff" => diffs.push(FileDiff { path: s(c, "path").into(), diff: simple_diff(s(c, "oldText"), s(c, "newText")) }),
                _ => {}
            }
        }
        if !texts.is_empty() {
            t.output = texts.join("\n");
        }
        if !diffs.is_empty() {
            t.diffs = diffs;
        }
    }
}

impl Adapter for Acp {
    fn start(&mut self, cx: &mut Cx) {
        let info = json!({"name": "turbocode", "title": "TurboCode", "version": env!("CARGO_PKG_VERSION")});
        let caps = json!({"fs": {"readTextFile": false, "writeTextFile": false}, "terminal": false});
        self.call(cx, "initialize", json!({"protocolVersion": 1, "clientCapabilities": caps, "clientInfo": info}));
    }

    fn on_message(&mut self, cx: &mut Cx, msg: &Value) {
        match s(msg, "method") {
            "" => {
                if let Some(sent) = msg["id"].as_u64().and_then(|id| self.sent.remove(&id)) {
                    self.on_response(cx, sent, msg);
                }
            }
            "session/update" => self.on_update(cx, &msg["params"]["update"]),
            "session/request_permission" => {
                let p = &msg["params"];
                let id = s(&p["toolCall"], "toolCallId");
                // O pedido pode trazer detalhes que a chamada ainda não mostrou.
                cx.tool(id, |t| fill_tool(t, &p["toolCall"]));
                let tool = cx.item(id).and_then(|i| i.tool.clone()).unwrap_or_default();
                let options = p["options"].as_array().into_iter().flatten().map(|o| {
                    let (kind, label) = match s(o, "kind") {
                        "allow_once" => ("allow", "Permitir"),
                        "allow_always" => ("always", "Permitir sempre"),
                        "reject_always" => ("deny", "Recusar sempre"),
                        _ => ("deny", "Recusar"),
                    };
                    ApprovalOption::new(s(o, "optionId"), label, kind)
                });
                let options = options.collect();
                let title = match tool.kind.as_str() {
                    "execute" => "Executar este comando?".into(),
                    "edit" => "Aplicar esta mudança?".into(),
                    _ => format!("Permitir {}?", tool.name),
                };
                let key = format!("rpc-{}", msg["id"]);
                self.asked.insert(key.clone(), msg["id"].clone());
                cx.ask(Approval { id: key, title, detail: tool.title, diffs: tool.diffs, options, questions: vec![] });
            }
            _ if !msg["id"].is_null() => {
                let error = json!({"code": -32601, "message": "não suportado pelo TurboCode"});
                cx.send(json!({"jsonrpc": "2.0", "id": msg["id"], "error": error}));
            }
            _ => {}
        }
    }

    fn prompt(&mut self, cx: &mut Cx, text: &str) {
        if self.session.is_empty() {
            cx.say("error", "A CLI não abriu a conversa. Confira o login pelo terminal.");
            return cx.turn_done();
        }
        self.current = Default::default();
        let params = json!({"sessionId": self.session, "prompt": [{"type": "text", "text": text}]});
        self.call(cx, "session/prompt", params);
    }

    fn interrupt(&mut self, cx: &mut Cx) {
        for (_, id) in std::mem::take(&mut self.asked) {
            cx.send(json!({"jsonrpc": "2.0", "id": id, "result": {"outcome": {"outcome": "cancelled"}}}));
        }
        cx.send(json!({"jsonrpc": "2.0", "method": "session/cancel", "params": {"sessionId": self.session}}));
    }

    fn answer(&mut self, cx: &mut Cx, a: &Answer) {
        if let Some(id) = self.asked.remove(&a.approval_id) {
            let outcome = json!({"outcome": "selected", "optionId": a.option_id});
            cx.send(json!({"jsonrpc": "2.0", "id": id, "result": {"outcome": outcome}}));
        }
    }

    fn set_option(&mut self, cx: &mut Cx, id: &str, value: &str) {
        let session = self.session.clone();
        match id {
            "models" => self.call(cx, "session/set_model", json!({"sessionId": session, "modelId": value})),
            "modes" => self.call(cx, "session/set_mode", json!({"sessionId": session, "modeId": value})),
            _ => self.call(cx, "session/set_config_option", json!({"sessionId": session, "configId": id, "value": value})),
        }
        cx.choose(id, value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retoma_usa_ferramenta_pede_permissao_e_cancela() {
        let mcp = Some(("http://127.0.0.1:1/mcp".to_string(), "tok".to_string()));
        let mut a = Acp::new(Opening { cwd: "C:\\p".into(), resume: Some("s1".into()), mcp });
        let mut cx = Cx::default();
        a.start(&mut cx);
        a.on_message(&mut cx, &json!({"id": 1, "result": {"agentCapabilities": {"loadSession": true, "mcpCapabilities": {"http": true}}}}));
        assert_eq!(cx.out[1]["method"], "session/load");
        assert_eq!(cx.out[1]["params"]["mcpServers"][0]["headers"][0]["value"], "Bearer tok");
        let up = |u: Value| json!({"method": "session/update", "params": {"update": u}});
        a.on_message(&mut cx, &up(json!({"sessionUpdate": "user_message_chunk", "content": {"type": "text", "text": "oi"}})));
        a.on_message(&mut cx, &json!({"id": 2, "result": {"configOptions": [{"id": "model", "name": "Model", "currentValue": "x",
            "options": [{"value": "x", "name": "X"}]}]}}));
        assert!(cx.state.meta.ready);
        assert_eq!(cx.native_id.as_deref(), Some("s1"));
        a.prompt(&mut cx, "vai");
        // Eco da própria mensagem não pode duplicar o que a interface já mostrou.
        a.on_message(&mut cx, &up(json!({"sessionUpdate": "user_message_chunk", "content": {"type": "text", "text": "vai"}})));
        for t in ["o", "lá"] {
            a.on_message(&mut cx, &up(json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": t}})));
        }
        a.on_message(&mut cx, &up(json!({"sessionUpdate": "tool_call", "toolCallId": "t", "title": "bash", "kind": "execute", "status": "pending"})));
        a.on_message(&mut cx, &json!({"id": "p1", "method": "session/request_permission", "params": {
            "toolCall": {"toolCallId": "t", "rawInput": {"command": "dir"}},
            "options": [{"optionId": "once", "kind": "allow_once", "name": "Allow"}]}}));
        let texts: Vec<_> = cx.state.items.iter().map(|i| i.text.as_str()).collect();
        assert_eq!(texts, vec!["oi", "olá", ""]);
        assert_eq!(cx.state.meta.approvals[0].detail, "dir");
        cx.out.clear();
        a.interrupt(&mut cx);
        assert_eq!(cx.out[0]["id"], "p1");
        assert_eq!(cx.out[0]["result"]["outcome"]["outcome"], "cancelled");
        assert_eq!(cx.out[1]["method"], "session/cancel");
    }
}
