//! Claude Code: `claude -p` com entrada e saída em `stream-json`.

use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

use super::model::*;
use super::Adapter;

#[derive(Default)]
pub struct Claude {
    message: String,
    /// Blocos em andamento: índice -> item.
    blocks: HashMap<u64, String>,
    /// Mensagens que já chegaram aos poucos; a versão completa não precisa repetir o texto.
    streamed: HashSet<String>,
    requests: HashMap<String, Value>,
    interrupted: bool,
    /// Houve texto nesta vez; se não, o resultado final é mostrado (comandos de barra).
    spoke: bool,
}

const MODES: &[(&str, &str, &str)] = &[
    ("default", "Perguntar antes", "Pede permissão para editar e executar"),
    ("acceptEdits", "Aceitar edições", "Edita sem perguntar; comandos ainda pedem permissão"),
    ("plan", "Planejar", "Só lê e propõe um plano"),
    ("auto", "Automático", "Um verificador decide o que precisa da sua permissão"),
];

impl Claude {
    fn control(&self, cx: &mut Cx, request: Value) {
        let id = cx.next_id("epm");
        cx.send(json!({"type": "control_request", "request_id": id, "request": request}));
    }

    fn respond(&self, cx: &mut Cx, request_id: &str, response: Value) {
        cx.send(json!({"type": "control_response", "response":
            {"subtype": "success", "request_id": request_id, "response": response}}));
    }

    fn on_stream(&mut self, cx: &mut Cx, ev: &Value) {
        let index = ev["index"].as_u64().unwrap_or(0);
        match s(ev, "type") {
            "message_start" => {
                self.message = s(&ev["message"], "id").into();
                self.blocks.clear();
                cx.meta().busy = true;
            }
            "content_block_start" => {
                let block = &ev["content_block"];
                let id = match s(block, "type") {
                    "tool_use" => {
                        let (id, name) = (s(block, "id").to_string(), s(block, "name"));
                        cx.tool(&id, |t| describe(t, name, &Value::Null));
                        id
                    }
                    _ => format!("{}:{index}", self.message),
                };
                self.blocks.insert(index, id);
            }
            "content_block_delta" => {
                let Some(id) = self.blocks.get(&index).cloned() else { return };
                let delta = &ev["delta"];
                match s(delta, "type") {
                    "text_delta" => {
                        self.streamed.insert(self.message.clone());
                        self.spoke = true;
                        cx.append(&id, "assistant", s(delta, "text"));
                    }
                    "thinking_delta" => cx.append(&id, "thinking", s(delta, "thinking")),
                    _ => {}
                }
            }
            "message_delta" => {
                let u = &ev["usage"];
                let used: u64 = ["input_tokens", "cache_read_input_tokens", "cache_creation_input_tokens", "output_tokens"]
                    .iter()
                    .filter_map(|k| u[k].as_u64())
                    .sum();
                if used > 0 {
                    cx.meta().usage.used = used;
                }
            }
            _ => {}
        }
    }

    fn on_result(&mut self, cx: &mut Cx, msg: &Value) {
        let size = msg["modelUsage"].as_object().and_then(|m| m.values().filter_map(|v| v["contextWindow"].as_u64()).max());
        if let Some(size) = size {
            cx.meta().usage.size = size;
        }
        let u = &msg["usage"];
        let inp: u64 = ["input_tokens", "cache_read_input_tokens", "cache_creation_input_tokens"]
            .iter()
            .filter_map(|k| u[k].as_u64())
            .sum();
        let out = u["output_tokens"].as_u64().unwrap_or(0);
        let cost = msg["total_cost_usd"].as_f64().unwrap_or(0.0);
        cx.record_usage(inp, out, cost);
        let failed = msg["is_error"] == true || s(msg, "subtype").starts_with("error");
        if self.interrupted {
            cx.say("notice", "Interrompido.");
        } else if failed {
            let errors: Vec<&str> = msg["errors"].as_array().into_iter().flatten().filter_map(|e| e.as_str()).collect();
            let text = msg["result"].as_str().map(String::from).filter(|t| !t.is_empty()).unwrap_or_else(|| errors.join("\n"));
            let text = if text.is_empty() { s(msg, "subtype").to_string() } else { text };
            // O Claude costuma dizer o erro também como resposta; vira um aviso só.
            match cx.state.items.last().filter(|i| i.kind == "assistant" && i.text.trim() == text.trim()).cloned() {
                Some(said) => cx.put(ChatItem { kind: "error".into(), ..said }),
                None => cx.say("error", text),
            }
        } else if !self.spoke && !s(msg, "result").trim().is_empty() {
            cx.say("assistant", s(msg, "result"));
        }
        self.interrupted = false;
        self.spoke = false;
        self.requests.clear();
        cx.turn_done();
    }

    fn on_permission(&mut self, cx: &mut Cx, id: &str, req: &Value) {
        let (name, input) = (s(req, "tool_name"), &req["input"]);
        self.requests.insert(id.into(), req.clone());
        if name == "AskUserQuestion" {
            let questions = input["questions"].as_array().into_iter().flatten().map(|q| Question {
                id: s(q, "question").into(),
                text: s(q, "question").into(),
                multi: q["multiSelect"] == true,
                choices: q["options"].as_array().into_iter().flatten().map(|o| Choice {
                    value: s(o, "label").into(),
                    name: s(o, "label").into(),
                    description: s(o, "description").into(),
                }).collect(),
            });
            let questions = questions.collect();
            return cx.ask(Approval { id: id.into(), title: "O Claude precisa de uma decisão sua".into(), questions, ..Default::default() });
        }
        if name == "ExitPlanMode" {
            return cx.ask(Approval {
                id: id.into(),
                title: "Plano pronto. Posso executar?".into(),
                detail: s(input, "plan").into(),
                options: vec![
                    ApprovalOption::new("allow", "Executar o plano", "allow"),
                    ApprovalOption::new("deny", "Continuar planejando", "deny"),
                ],
                ..Default::default()
            });
        }
        let mut tool = ToolCall::default();
        describe(&mut tool, name, input);
        let mut options = vec![ApprovalOption::new("allow", "Permitir", "allow")];
        if req["permission_suggestions"].as_array().is_some_and(|a| !a.is_empty()) {
            options.push(ApprovalOption::new("always", "Permitir e não perguntar de novo", "always"));
        }
        options.push(ApprovalOption::new("deny", "Recusar", "deny"));
        cx.ask(Approval {
            id: id.into(),
            title: permission_title(&tool),
            detail: if tool.diffs.is_empty() { tool.title.clone() } else { String::new() },
            diffs: tool.diffs,
            options,
            ..Default::default()
        });
    }
}

impl Adapter for Claude {
    fn start(&mut self, cx: &mut Cx) {
        cx.send(json!({"type": "control_request", "request_id": "init", "request": {"subtype": "initialize"}}));
    }

    fn on_message(&mut self, cx: &mut Cx, msg: &Value) {
        // Mensagens de subagentes aparecem só como a ferramenta que os iniciou.
        let nested = msg["parent_tool_use_id"].is_string();
        match s(msg, "type") {
            "control_response" => {
                let r = &msg["response"];
                if s(r, "request_id") != "init" {
                    if s(r, "subtype") == "error" {
                        cx.say("error", s(r, "error"));
                    }
                    return;
                }
                let info = &r["response"];
                let list = |key: &str, value: &str, name: &str| -> Vec<Choice> {
                    let it = info[key].as_array().into_iter().flatten();
                    it.map(|m| Choice { value: s(m, value).into(), name: s(m, name).into(), description: s(m, "description").into() })
                        .collect()
                };
                cx.set_option(ChatOption {
                    id: "model".into(),
                    name: "Modelo".into(),
                    current: "default".into(),
                    choices: list("models", "value", "displayName"),
                });
                let mode = info["current_permission_mode"].as_str().unwrap_or("default");
                cx.set_option(ChatOption {
                    id: "mode".into(),
                    name: "Permissões".into(),
                    current: mode.into(),
                    choices: MODES.iter().map(|(v, n, d)| Choice { value: v.to_string(), name: n.to_string(), description: d.to_string() }).collect(),
                });
                cx.set_commands(list("commands", "name", "name"));
                cx.meta().ready = true;
            }
            "control_request" => {
                let (id, req) = (s(msg, "request_id"), &msg["request"]);
                if s(req, "subtype") == "can_use_tool" {
                    self.on_permission(cx, id, req);
                } else {
                    cx.send(json!({"type": "control_response", "response":
                        {"subtype": "error", "request_id": id, "error": "não suportado pelo EditorProMax"}}));
                }
            }
            "control_cancel_request" => {
                let id = s(msg, "request_id");
                self.requests.remove(id);
                cx.drop_approval(id);
            }
            "stream_event" if !nested => self.on_stream(cx, &msg["event"]),
            "assistant" if !nested => {
                let m = &msg["message"];
                let known = self.streamed.contains(s(m, "id"));
                for b in m["content"].as_array().into_iter().flatten() {
                    match s(b, "type") {
                        "tool_use" => cx.tool(s(b, "id"), |t| describe(t, s(b, "name"), &b["input"])),
                        "text" if !known && !s(b, "text").is_empty() => {
                            self.spoke = true;
                            cx.say("assistant", s(b, "text"));
                        }
                        _ => {}
                    }
                }
            }
            "user" if !nested => {
                for b in msg["message"]["content"].as_array().into_iter().flatten() {
                    if s(b, "type") == "tool_result" {
                        let id = s(b, "tool_use_id");
                        if cx.item(id).is_some() {
                            let ok = b["is_error"] != true;
                            cx.tool(id, |t| {
                                t.output = block_text(&b["content"]);
                                t.status = if ok { "done" } else { "failed" }.into();
                            });
                        }
                    }
                }
            }
            "system" => {
                if let Some(mode) = msg["permissionMode"].as_str() {
                    cx.choose("mode", mode);
                }
                if s(msg, "subtype") == "compact_boundary" {
                    cx.say("notice", "A conversa foi resumida para caber no contexto.");
                }
            }
            "rate_limit_event" if s(&msg["rate_limit_info"], "status") == "rejected" => {
                cx.say("error", "Limite de uso da conta atingido.");
            }
            "result" => self.on_result(cx, msg),
            _ => {}
        }
    }

    fn prompt(&mut self, cx: &mut Cx, text: &str) {
        cx.send(json!({"type": "user", "message": {"role": "user", "content": text}}));
    }

    fn interrupt(&mut self, cx: &mut Cx) {
        self.interrupted = true;
        self.control(cx, json!({"subtype": "interrupt"}));
    }

    fn answer(&mut self, cx: &mut Cx, a: &Answer) {
        let Some(req) = self.requests.remove(&a.approval_id) else { return };
        let mut input = req["input"].clone();
        let question = s(&req, "tool_name") == "AskUserQuestion";
        if a.option_id == "deny" {
            let why = if a.note.trim().is_empty() { "O usuário recusou." } else { a.note.trim() };
            return self.respond(cx, &a.approval_id, json!({"behavior": "deny", "message": why}));
        }
        if question {
            input["answers"] = json!(a.answers);
        }
        let mut response = json!({"behavior": "allow", "updatedInput": input});
        if a.option_id == "always" {
            response["updatedPermissions"] = req["permission_suggestions"].clone();
        }
        self.respond(cx, &a.approval_id, response);
    }

    fn set_option(&mut self, cx: &mut Cx, id: &str, value: &str) {
        match id {
            "model" => self.control(cx, json!({"subtype": "set_model", "model": value})),
            "mode" => self.control(cx, json!({"subtype": "set_permission_mode", "mode": value})),
            _ => return,
        }
        cx.choose(id, value);
    }
}

fn block_text(content: &Value) -> String {
    match content {
        Value::String(t) => t.clone(),
        Value::Array(parts) => parts.iter().filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join("\n"),
        _ => String::new(),
    }
}

fn permission_title(t: &ToolCall) -> String {
    match t.kind.as_str() {
        "execute" => "Executar este comando?".into(),
        "edit" => "Aplicar esta mudança?".into(),
        "read" => "Ler este arquivo?".into(),
        _ => format!("Usar {}?", t.name),
    }
}

/// Preenche nome, tipo, resumo e diff a partir do nome e da entrada da ferramenta.
fn describe(t: &mut ToolCall, name: &str, input: &Value) {
    t.name = match name.strip_prefix("mcp__") {
        Some(rest) => rest.replacen("__", ": ", 1),
        None => name.into(),
    };
    t.kind = match name {
        "Bash" | "PowerShell" | "BashOutput" | "KillShell" => "execute",
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => "edit",
        "Read" => "read",
        "Grep" | "Glob" | "WebSearch" | "WebFetch" | "ToolSearch" => "search",
        "Task" | "Agent" => "agent",
        _ => "other",
    }
    .into();
    if input.is_null() {
        return;
    }
    let keys = ["command", "file_path", "notebook_path", "pattern", "query", "url", "description", "prompt", "skill"];
    let question = input["questions"][0]["question"].as_str();
    t.title = keys.iter().find_map(|k| input[k].as_str()).or(question).map(String::from).unwrap_or_else(|| {
        if input.as_object().is_some_and(|o| o.is_empty()) { String::new() } else { input.to_string() }
    });
    let path = s(input, "file_path").to_string();
    let diff = match name {
        "Write" => Some(simple_diff("", s(input, "content"))),
        "Edit" => Some(simple_diff(s(input, "old_string"), s(input, "new_string"))),
        "MultiEdit" => {
            let edits = input["edits"].as_array().into_iter().flatten();
            Some(edits.map(|e| simple_diff(s(e, "old_string"), s(e, "new_string"))).collect::<Vec<_>>().join("\n@\n"))
        }
        _ => None,
    };
    if let Some(diff) = diff {
        t.diffs = vec![FileDiff { path, diff }];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(a: &mut Claude, cx: &mut Cx, msgs: &[Value]) {
        for m in msgs {
            a.on_message(cx, m);
        }
    }

    #[test]
    fn turno_com_ferramenta_permissao_e_texto() {
        let (mut a, mut cx) = (Claude::default(), Cx::default());
        a.start(&mut cx);
        feed(&mut a, &mut cx, &[
            json!({"type":"control_response","response":{"subtype":"success","request_id":"init","response":{
                "models":[{"value":"default","displayName":"Padrão","description":""}],
                "commands":[{"name":"compact","description":"Resume"}],"current_permission_mode":"default"}}}),
        ]);
        assert!(cx.state.meta.ready);
        assert_eq!(cx.state.meta.options.len(), 2);
        feed(&mut a, &mut cx, &[
            json!({"type":"stream_event","event":{"type":"message_start","message":{"id":"m1"}}}),
            json!({"type":"stream_event","event":{"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"t1","name":"Edit","input":{}}}}),
            json!({"type":"assistant","message":{"id":"m1","content":[{"type":"tool_use","id":"t1","name":"Edit","input":{"file_path":"C:\\a.txt","old_string":"x","new_string":"y"}}]}}),
            json!({"type":"control_request","request_id":"r1","request":{"subtype":"can_use_tool","tool_name":"Edit",
                "input":{"file_path":"C:\\a.txt","old_string":"x","new_string":"y"},"permission_suggestions":[{"type":"setMode"}]}}),
        ]);
        assert_eq!(cx.state.meta.approvals[0].options.len(), 3);
        assert_eq!(cx.state.meta.approvals[0].diffs[0].diff, "-x\n+y");
        cx.out.clear();
        a.answer(&mut cx, &Answer { approval_id: "r1".into(), option_id: "always".into(), ..Default::default() });
        let r = &cx.out[0]["response"]["response"];
        assert_eq!((r["behavior"].as_str(), r["updatedPermissions"][0]["type"].as_str()), (Some("allow"), Some("setMode")));
        feed(&mut a, &mut cx, &[
            json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"feito"}]}}),
            json!({"type":"stream_event","event":{"type":"message_start","message":{"id":"m2"}}}),
            json!({"type":"stream_event","event":{"type":"content_block_start","index":0,"content_block":{"type":"text"}}}),
            json!({"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Pro"}}}),
            json!({"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"nto"}}}),
            json!({"type":"assistant","message":{"id":"m2","content":[{"type":"text","text":"Pronto"}]}}),
            json!({"type":"result","subtype":"success","is_error":false,"result":"Pronto"}),
        ]);
        let kinds: Vec<_> = cx.state.items.iter().map(|i| (i.kind.as_str(), i.text.as_str())).collect();
        assert_eq!(kinds, vec![("tool", ""), ("assistant", "Pronto")], "o texto não se repete");
        assert_eq!(cx.state.items[0].tool.as_ref().unwrap().status, "done");
        assert!(!cx.state.meta.busy);
    }

    #[test]
    fn perguntas_interrupcao_e_comando_de_barra() {
        let (mut a, mut cx) = (Claude::default(), Cx::default());
        a.on_message(&mut cx, &json!({"type":"control_request","request_id":"q","request":{"subtype":"can_use_tool",
            "tool_name":"AskUserQuestion","input":{"questions":[{"question":"Qual?","options":[{"label":"A"},{"label":"B"}]}]}}}));
        assert_eq!(cx.state.meta.approvals[0].questions[0].choices.len(), 2);
        a.answer(&mut cx, &Answer {
            approval_id: "q".into(), option_id: "allow".into(),
            answers: [("Qual?".to_string(), "B".to_string())].into(), ..Default::default()
        });
        assert_eq!(cx.out[0]["response"]["response"]["updatedInput"]["answers"]["Qual?"], "B");
        a.on_message(&mut cx, &json!({"type":"result","subtype":"success","result":"saída do /context"}));
        assert_eq!(cx.state.items[0].text, "saída do /context");
        a.interrupt(&mut cx);
        a.on_message(&mut cx, &json!({"type":"result","subtype":"error_during_execution","is_error":true}));
        assert_eq!(cx.state.items[1].kind, "notice");
    }
}
