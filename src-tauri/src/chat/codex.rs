//! Codex CLI: `codex app-server`, JSON-RPC com uma mensagem por linha.

use serde_json::{json, Value};
use std::collections::HashMap;

use super::model::*;
use super::{Adapter, Opening};

pub struct Codex {
    open: Opening,
    thread: String,
    turn: String,
    next: u64,
    /// Pedidos nossos à espera de resposta: id -> método.
    sent: HashMap<u64, &'static str>,
    /// Pedidos da CLI à espera do usuário.
    asked: HashMap<String, Value>,
    models: Vec<Value>,
    /// Política em vigor ao abrir, para voltar a ela depois de trocar de modo.
    initial: Value,
    /// Opções escolhidas na interface, enviadas na próxima vez do agente.
    overrides: serde_json::Map<String, Value>,
}

const DEFAULT: &str = "default";

const MODES: &[(&str, &str, &str)] = &[
    (DEFAULT, "Padrão da conta", "O que está no config.toml do Codex"),
    ("read", "Só leitura", "Pede permissão para editar e para executar"),
    ("workspace", "Editar o projeto", "Edita a pasta do projeto; fora dela, pede permissão"),
    ("full", "Acesso total", "Sem sandbox e sem perguntar. Use com cuidado"),
];

impl Codex {
    pub(super) fn new(open: Opening) -> Self {
        Self {
            open,
            thread: String::new(),
            turn: String::new(),
            next: 0,
            sent: HashMap::new(),
            asked: HashMap::new(),
            models: vec![],
            initial: Value::Null,
            overrides: Default::default(),
        }
    }

    fn call(&mut self, cx: &mut Cx, method: &'static str, params: Value) {
        self.next += 1;
        self.sent.insert(self.next, method);
        cx.send(json!({"jsonrpc": "2.0", "id": self.next, "method": method, "params": params}));
    }

    fn open_thread(&mut self, cx: &mut Cx) {
        let cwd = &self.open.cwd;
        // O usuário já disse ao app que confia na pasta. Um sandbox_mode no config.toml continua valendo.
        let mut params = json!({"cwd": cwd, "config": {"projects": {cwd: {"trust_level": "trusted"}}}});
        match self.open.resume.clone() {
            Some(id) => {
                params["threadId"] = json!(id);
                self.call(cx, "thread/resume", params);
            }
            None => self.call(cx, "thread/start", params),
        }
    }

    fn on_response(&mut self, cx: &mut Cx, method: &str, msg: &Value) {
        if let Some(error) = msg.get("error") {
            let text = readable_error(s(error, "message"));
            match method {
                "thread/resume" => {
                    cx.say("notice", format!("Não foi possível retomar a conversa ({text}). Começando outra."));
                    self.open.resume = None;
                    self.open_thread(cx);
                }
                "model/list" | "turn/interrupt" => {}
                _ => {
                    cx.say("error", text);
                    cx.turn_done();
                    cx.meta().ready = true;
                }
            }
            return;
        }
        let result = &msg["result"];
        match method {
            "initialize" => {
                cx.send(json!({"jsonrpc": "2.0", "method": "initialized"}));
                self.open_thread(cx);
                self.call(cx, "model/list", json!({}));
            }
            "thread/start" | "thread/resume" => {
                self.thread = s(&result["thread"], "id").into();
                cx.native_id = Some(self.thread.clone());
                self.initial = json!({"approvalPolicy": result["approvalPolicy"], "sandboxPolicy": result["sandbox"]});
                for turn in result["thread"]["turns"].as_array().into_iter().flatten() {
                    for item in turn["items"].as_array().into_iter().flatten() {
                        self.on_item(cx, item, true);
                    }
                }
                cx.set_option(ChatOption {
                    id: "mode".into(),
                    name: "Permissões".into(),
                    current: DEFAULT.into(),
                    choices: MODES.iter().map(|(v, n, d)| Choice { value: v.to_string(), name: n.to_string(), description: d.to_string() }).collect(),
                });
                cx.set_option(ChatOption {
                    id: "model".into(),
                    name: "Modelo".into(),
                    current: s(result, "model").into(),
                    choices: vec![Choice { value: s(result, "model").into(), name: s(result, "model").into(), ..Default::default() }],
                });
                self.refresh_models(cx, result["reasoningEffort"].as_str());
                cx.meta().ready = true;
            }
            "model/list" => {
                self.models = result["data"].as_array().cloned().unwrap_or_default();
                self.models.retain(|m| m["hidden"] != true);
                self.refresh_models(cx, None);
            }
            "turn/start" => self.turn = s(&result["turn"], "id").into(),
            _ => {}
        }
    }

    /// Junta a lista de modelos com o modelo em uso, chegue qual chegar primeiro.
    fn refresh_models(&mut self, cx: &mut Cx, effort: Option<&str>) {
        let Some(option) = cx.state.meta.options.iter().find(|o| o.id == "model") else { return };
        let current = option.current.clone();
        if self.models.is_empty() {
            return;
        }
        let mut choices: Vec<Choice> = self
            .models
            .iter()
            .map(|m| Choice { value: s(m, "model").into(), name: s(m, "displayName").into(), description: s(m, "description").into() })
            .collect();
        if !choices.iter().any(|c| c.value == current) {
            let description = "Definido no config.toml; não está na lista desta versão do Codex";
            choices.insert(0, Choice { value: current.clone(), name: current.clone(), description: description.into() });
        }
        cx.set_option(ChatOption { id: "model".into(), name: "Modelo".into(), current: current.clone(), choices });

        let model = self.models.iter().find(|m| s(m, "model") == current).cloned().unwrap_or_default();
        let efforts: Vec<Choice> = model["supportedReasoningEfforts"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|e| Choice {
                value: s(e, "reasoningEffort").into(),
                name: s(e, "reasoningEffort").into(),
                description: s(e, "description").into(),
            })
            .collect();
        let known = cx.state.meta.options.iter().find(|o| o.id == "effort").map(|o| o.current.clone());
        let wanted = effort.map(String::from).or(known).filter(|w| efforts.iter().any(|e| e.value == *w));
        let current = wanted.unwrap_or_else(|| s(&model, "defaultReasoningEffort").into());
        cx.meta().options.retain(|o| o.id != "effort" || !efforts.is_empty());
        cx.set_option(ChatOption { id: "effort".into(), name: "Esforço".into(), current, choices: efforts });
    }

    fn on_item(&mut self, cx: &mut Cx, item: &Value, replay: bool) {
        let id = s(item, "id").to_string();
        let text_item = |cx: &mut Cx, kind: &str, text: String| {
            if !text.trim().is_empty() {
                cx.put(ChatItem { id: id.clone(), kind: kind.into(), text, tool: None });
            }
        };
        let status = match s(item, "status") {
            "completed" => "done",
            "failed" | "declined" => "failed",
            _ => "running",
        };
        match s(item, "type") {
            "userMessage" if replay => {
                let parts = item["content"].as_array().into_iter().flatten().filter_map(|c| c["text"].as_str());
                text_item(cx, "user", parts.collect::<Vec<_>>().join("\n"));
            }
            "agentMessage" => text_item(cx, "assistant", s(item, "text").into()),
            "plan" => text_item(cx, "plan", s(item, "text").into()),
            "reasoning" => {
                let parts = item["summary"].as_array().into_iter().flatten().filter_map(|c| c.as_str());
                text_item(cx, "thinking", parts.collect::<Vec<_>>().join("\n\n"));
            }
            "commandExecution" => cx.tool(&id, |t| {
                t.name = "Comando".into();
                t.kind = "execute".into();
                // Sem o `powershell.exe -Command` que o Codex põe em volta.
                t.title = item["commandActions"][0]["command"].as_str().unwrap_or(s(item, "command")).into();
                t.status = status.into();
                if let Some(out) = item["aggregatedOutput"].as_str() {
                    t.output = out.into();
                }
            }),
            "fileChange" => cx.tool(&id, |t| {
                t.name = "Editar".into();
                t.kind = "edit".into();
                t.diffs = changes(&item["changes"]);
                t.title = t.diffs.iter().map(|d| d.path.as_str()).collect::<Vec<_>>().join(", ");
                t.status = status.into();
            }),
            "mcpToolCall" => cx.tool(&id, |t| {
                t.name = format!("{}: {}", s(item, "server"), s(item, "tool"));
                t.title = compact(&item["arguments"]);
                t.status = status.into();
                let parts = item["result"]["content"].as_array().into_iter().flatten().filter_map(|c| c["text"].as_str());
                t.output = match item["error"]["message"].as_str() {
                    Some(e) => e.into(),
                    None => parts.collect::<Vec<_>>().join("\n"),
                };
            }),
            "webSearch" => cx.tool(&id, |t| {
                t.name = "Busca na web".into();
                t.kind = "search".into();
                t.title = s(item, "query").into();
                // Este item não traz status: se tem consulta, terminou.
                t.status = if t.title.is_empty() { "running" } else { "done" }.into();
            }),
            "contextCompaction" => text_item(cx, "notice", "A conversa foi resumida para caber no contexto.".into()),
            _ => {}
        }
    }

    fn on_request(&mut self, cx: &mut Cx, msg: &Value) {
        let (method, p) = (s(msg, "method"), &msg["params"]);
        let key = format!("rpc-{}", msg["id"]);
        let yes_always_no = || {
            vec![
                ApprovalOption::new("allow", "Permitir", "allow"),
                ApprovalOption::new("always", "Permitir nesta sessão", "always"),
                ApprovalOption::new("deny", "Recusar", "deny"),
            ]
        };
        let mut a = Approval { id: key.clone(), detail: s(p, "reason").into(), options: yes_always_no(), ..Default::default() };
        match method {
            "item/commandExecution/requestApproval" => {
                a.title = "Executar este comando?".into();
                let command = p["commandActions"][0]["command"].as_str().unwrap_or(s(p, "command"));
                let network = s(&p["networkApprovalContext"], "host");
                if !network.is_empty() {
                    a.title = format!("Permitir acesso a {network}?");
                }
                a.detail = [command, s(p, "reason")].iter().filter(|t| !t.is_empty()).copied().collect::<Vec<_>>().join("\n\n");
            }
            "item/fileChange/requestApproval" => {
                a.title = "Aplicar estas mudanças?".into();
                a.diffs = cx.item(s(p, "itemId")).and_then(|i| i.tool.as_ref()).map(|t| t.diffs.clone()).unwrap_or_default();
            }
            "item/permissions/requestApproval" => {
                a.title = "Liberar mais permissões?".into();
                a.detail = format!("{}\n{}", a.detail, compact(&p["permissions"])).trim().into();
            }
            "item/tool/requestUserInput" => {
                a.title = "O Codex precisa de uma decisão sua".into();
                a.options.clear();
                let questions = p["questions"].as_array().into_iter().flatten();
                a.questions = questions
                    .map(|q| Question {
                        id: s(q, "id").into(),
                        text: s(q, "question").into(),
                        multi: false,
                        choices: q["options"].as_array().into_iter().flatten().map(|o| Choice {
                            value: s(o, "label").into(),
                            name: s(o, "label").into(),
                            description: s(o, "description").into(),
                        }).collect(),
                    })
                    .collect();
            }
            "mcpServer/elicitation/request" => {
                a.title = s(p, "message").into();
                let needs_form = p["requestedSchema"]["required"].as_array().is_some_and(|r| !r.is_empty());
                let can_persist = p["_meta"]["persist"].as_array().is_some_and(|l| l.iter().any(|x| x == "session"));
                a.options.retain(|o| o.kind == "deny" || (!needs_form && (o.kind == "allow" || can_persist)));
                a.detail = match s(p, "url") {
                    "" if needs_form => "Este pedido exige um formulário, que só o terminal sabe mostrar.".into(),
                    url => url.into(),
                };
            }
            _ => {
                let error = json!({"code": -32601, "message": "não suportado pelo EditorProMax"});
                return cx.send(json!({"jsonrpc": "2.0", "id": msg["id"], "error": error}));
            }
        }
        self.asked.insert(key, msg.clone());
        cx.ask(a);
    }
}

impl Adapter for Codex {
    fn start(&mut self, cx: &mut Cx) {
        let info = json!({"name": "editorpromax", "title": "EditorProMax", "version": env!("CARGO_PKG_VERSION")});
        self.call(cx, "initialize", json!({"clientInfo": info, "capabilities": {}}));
    }

    fn on_message(&mut self, cx: &mut Cx, msg: &Value) {
        let method = s(msg, "method");
        if method.is_empty() {
            if let Some(sent) = msg["id"].as_u64().and_then(|id| self.sent.remove(&id)) {
                self.on_response(cx, sent, msg);
            }
            return;
        }
        let p = &msg["params"];
        // Subagentes têm conversas próprias; só a nossa aparece aqui.
        if p["threadId"].as_str().is_some_and(|t| !self.thread.is_empty() && t != self.thread) && msg["id"].is_null() {
            return;
        }
        if !msg["id"].is_null() {
            return self.on_request(cx, msg);
        }
        match method {
            "turn/started" => {
                self.turn = s(&p["turn"], "id").into();
                cx.meta().busy = true;
            }
            "item/started" | "item/completed" => self.on_item(cx, &p["item"], false),
            "item/agentMessage/delta" => cx.append(s(p, "itemId"), "assistant", s(p, "delta")),
            "item/plan/delta" => cx.append(s(p, "itemId"), "plan", s(p, "delta")),
            "item/reasoning/summaryTextDelta" => cx.append(s(p, "itemId"), "thinking", s(p, "delta")),
            "item/reasoning/summaryPartAdded" if cx.item(s(p, "itemId")).is_some() => {
                cx.append(s(p, "itemId"), "thinking", "\n\n");
            }
            // Só o começo ao vivo; a saída inteira chega quando o comando termina.
            "item/commandExecution/outputDelta"
                if cx.item(s(p, "itemId")).and_then(|i| i.tool.as_ref()).is_some_and(|t| t.output.len() < 4000) =>
            {
                cx.tool(s(p, "itemId"), |t| t.output.push_str(s(p, "delta")));
            }
            "turn/plan/updated" => {
                let steps = p["plan"].as_array().into_iter().flatten().map(|x| (s(x, "step"), s(x, "status")));
                let text = plan_text(steps);
                cx.put(ChatItem { id: format!("plan-{}", s(p, "turnId")), kind: "plan".into(), text, tool: None });
            }
            "thread/tokenUsage/updated" => {
                let u = &p["tokenUsage"];
                let last_in = u["last"]["inputTokens"].as_u64().unwrap_or(0);
                let last_out = u["last"]["outputTokens"].as_u64().unwrap_or(0);
                let total = u["last"]["totalTokens"].as_u64().unwrap_or(last_in + last_out);
                cx.meta().usage = ChatUsage {
                    used: total,
                    size: u["modelContextWindow"].as_u64().unwrap_or(0),
                };
                if last_in > 0 || last_out > 0 {
                    cx.record_usage(last_in, last_out, 0.0);
                } else if total > 0 {
                    cx.record_usage(total, 0, 0.0);
                }
            }
            "serverRequest/resolved" => {
                let key = format!("rpc-{}", p["requestId"]);
                self.asked.remove(&key);
                cx.drop_approval(&key);
            }
            "turn/completed" => {
                let turn = &p["turn"];
                match s(turn, "status") {
                    "failed" => cx.say("error", readable_error(s(&turn["error"], "message"))),
                    "interrupted" => cx.say("notice", "Interrompido."),
                    _ => {}
                }
                self.asked.clear();
                cx.turn_done();
            }
            _ => {}
        }
    }

    fn prompt(&mut self, cx: &mut Cx, text: &str) {
        if self.thread.is_empty() {
            cx.say("error", "O Codex não abriu a conversa. Feche a sessão e abra de novo, ou use o terminal.");
            return cx.turn_done();
        }
        let mut params = std::mem::take(&mut self.overrides);
        params.insert("threadId".into(), json!(self.thread));
        params.insert("input".into(), json!([{"type": "text", "text": text, "text_elements": []}]));
        self.call(cx, "turn/start", params.into());
    }

    fn interrupt(&mut self, cx: &mut Cx) {
        self.asked.clear();
        let params = json!({"threadId": self.thread, "turnId": self.turn});
        self.call(cx, "turn/interrupt", params);
    }

    fn answer(&mut self, cx: &mut Cx, a: &Answer) {
        let Some(req) = self.asked.remove(&a.approval_id) else { return };
        let (allow, always) = (a.option_id != "deny", a.option_id == "always");
        let result = match s(&req, "method") {
            "item/permissions/requestApproval" => json!({
                "permissions": if allow { req["params"]["permissions"].clone() } else { json!({}) },
                "scope": if always { "session" } else { "turn" },
            }),
            "item/tool/requestUserInput" => {
                let answers: serde_json::Map<String, Value> =
                    a.answers.iter().map(|(k, v)| (k.clone(), json!({"answers": [v]}))).collect();
                json!({"answers": answers})
            }
            "mcpServer/elicitation/request" => json!({
                "action": if allow { "accept" } else { "decline" },
                "content": if allow { json!({}) } else { Value::Null },
                "_meta": if always { json!({"persist": "session"}) } else { Value::Null },
            }),
            _ => json!({"decision": if always { "acceptForSession" } else if allow { "accept" } else { "decline" }}),
        };
        cx.send(json!({"jsonrpc": "2.0", "id": req["id"], "result": result}));
    }

    fn set_option(&mut self, cx: &mut Cx, id: &str, value: &str) {
        match id {
            "model" => {
                self.overrides.insert("model".into(), json!(value));
                self.overrides.remove("effort");
            }
            "effort" => {
                self.overrides.insert("effort".into(), json!(value));
            }
            "mode" => {
                let root = &self.open.cwd;
                let policy = match value {
                    "read" => json!({"approvalPolicy": "on-request", "sandboxPolicy": {"type": "readOnly", "networkAccess": false}}),
                    "workspace" => json!({"approvalPolicy": "on-request", "sandboxPolicy": {"type": "workspaceWrite",
                        "writableRoots": [root], "networkAccess": false, "excludeTmpdirEnvVar": false, "excludeSlashTmp": false}}),
                    "full" => json!({"approvalPolicy": "never", "sandboxPolicy": {"type": "dangerFullAccess"}}),
                    _ => self.initial.clone(),
                };
                for (k, v) in policy.as_object().into_iter().flatten() {
                    self.overrides.insert(k.clone(), v.clone());
                }
            }
            _ => return,
        }
        cx.choose(id, value);
        if id == "model" {
            self.refresh_models(cx, None);
        }
    }
}

/// Erros da API chegam como JSON dentro do texto; mostra só a frase.
fn readable_error(text: &str) -> String {
    let inner = text.find('{').and_then(|i| serde_json::from_str::<Value>(&text[i..]).ok());
    let found = inner.and_then(|v| v["error"]["message"].as_str().or(v["detail"].as_str()).map(String::from));
    found.unwrap_or_else(|| if text.is_empty() { "erro sem descrição".into() } else { text.into() })
}

pub(super) fn plan_text<'a>(steps: impl Iterator<Item = (&'a str, &'a str)>) -> String {
    let line = |(text, status): (&str, &str)| match status {
        "completed" => format!("- [x] {text}"),
        "inProgress" | "in_progress" => format!("- [ ] **{text}**"),
        _ => format!("- [ ] {text}"),
    };
    steps.map(line).collect::<Vec<_>>().join("\n")
}

pub(super) fn compact(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::Object(o) if o.is_empty() => String::new(),
        _ => v.to_string(),
    }
}

fn changes(list: &Value) -> Vec<FileDiff> {
    let one = |c: &Value| {
        let raw = s(c, "diff");
        // Arquivo novo ou apagado vem como conteúdo puro, sem os sinais do diff.
        let diff = match s(&c["kind"], "type") {
            "add" if !raw.starts_with("@@") => simple_diff("", raw),
            "delete" if !raw.starts_with("@@") => simple_diff(raw, ""),
            _ => raw.into(),
        };
        FileDiff { path: s(c, "path").into(), diff }
    };
    list.as_array().into_iter().flatten().map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opened() -> (Codex, Cx) {
        let mut a = Codex::new(Opening { cwd: "C:\\p".into(), resume: Some("t1".into()), mcp: None });
        let mut cx = Cx::default();
        a.start(&mut cx);
        a.on_message(&mut cx, &json!({"id": 1, "result": {}}));
        a.on_message(&mut cx, &json!({"id": 3, "result": {"data": [{"model": "m2", "displayName": "M2",
            "supportedReasoningEfforts": [{"reasoningEffort": "low"}], "defaultReasoningEffort": "low"}]}}));
        a.on_message(&mut cx, &json!({"id": 2, "result": {"model": "m1", "approvalPolicy": "on-request",
            "thread": {"id": "t1", "turns": [{"items": [
                {"type": "userMessage", "id": "u", "content": [{"type": "text", "text": "oi"}]},
                {"type": "agentMessage", "id": "a", "text": "olá"}]}]}}}));
        (a, cx)
    }

    #[test]
    fn retoma_lista_modelos_e_troca() {
        let (mut a, mut cx) = opened();
        assert_eq!(cx.native_id.as_deref(), Some("t1"));
        assert_eq!(cx.state.items.iter().map(|i| i.text.as_str()).collect::<Vec<_>>(), vec!["oi", "olá"]);
        let model = cx.state.meta.options.iter().find(|o| o.id == "model").unwrap();
        assert_eq!(model.choices.len(), 2, "o modelo do config continua escolhível");
        a.set_option(&mut cx, "model", "m2");
        assert!(cx.state.meta.options.iter().any(|o| o.id == "effort" && o.current == "low"));
        cx.out.clear();
        a.prompt(&mut cx, "vai");
        assert_eq!(cx.out[0]["params"]["model"], "m2");
        assert_eq!(cx.out[0]["params"]["input"][0]["text"], "vai");
    }

    #[test]
    fn permissao_diff_e_erro_legivel() {
        let (mut a, mut cx) = opened();
        a.on_message(&mut cx, &json!({"method": "item/started", "params": {"threadId": "t1", "item": {"type": "fileChange",
            "id": "f", "status": "inProgress", "changes": [{"path": "a.txt", "kind": {"type": "add"}, "diff": "x\ny\n"}]}}}));
        a.on_message(&mut cx, &json!({"id": 9, "method": "item/fileChange/requestApproval", "params": {"threadId": "t1", "itemId": "f"}}));
        assert_eq!(cx.state.meta.approvals[0].diffs[0].diff, "+x\n+y");
        cx.out.clear();
        a.answer(&mut cx, &Answer { approval_id: "rpc-9".into(), option_id: "always".into(), ..Default::default() });
        assert_eq!((cx.out[0]["id"].as_u64(), cx.out[0]["result"]["decision"].as_str()), (Some(9), Some("acceptForSession")));
        a.on_message(&mut cx, &json!({"method": "turn/completed", "params": {"threadId": "t1", "turn": {"status": "failed",
            "error": {"message": "400: {\"error\":{\"message\":\"modelo inválido\"}}"}}}}));
        assert_eq!(cx.state.items.last().unwrap().text, "modelo inválido");
    }
}
