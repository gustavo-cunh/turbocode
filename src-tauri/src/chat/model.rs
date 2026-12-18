//! O que a interface desenha, igual para todas as CLIs, e o contexto que os adaptadores usam para mudá-lo.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use ts_rs::TS;

/// Limite de saída de ferramenta guardada; o começo e o fim são o que interessa.
const MAX_OUTPUT: usize = 60_000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct ChatItem {
    pub id: String,
    /// user, assistant, thinking, tool, plan, notice ou error.
    pub kind: String,
    pub text: String,
    pub tool: Option<ToolCall>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct ToolCall {
    pub name: String,
    /// Uma linha que diz o que a ferramenta faz: o comando, o arquivo, a busca.
    pub title: String,
    /// execute, edit, read, search, agent ou other.
    pub kind: String,
    /// running, done ou failed.
    pub status: String,
    pub output: String,
    pub diffs: Vec<FileDiff>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct FileDiff {
    pub path: String,
    /// Linhas começadas por `+`, `-`, espaço ou `@`.
    pub diff: String,
}

#[derive(Clone, Debug, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct Approval {
    pub id: String,
    pub title: String,
    pub detail: String,
    pub diffs: Vec<FileDiff>,
    pub options: Vec<ApprovalOption>,
    /// Quando o agente faz perguntas em vez de pedir permissão.
    pub questions: Vec<Question>,
}

#[derive(Clone, Debug, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct ApprovalOption {
    pub id: String,
    pub label: String,
    /// allow, always ou deny.
    pub kind: String,
}

impl ApprovalOption {
    pub fn new(id: &str, label: &str, kind: &str) -> Self {
        Self { id: id.into(), label: label.into(), kind: kind.into() }
    }
}

#[derive(Clone, Debug, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct Question {
    pub id: String,
    pub text: String,
    pub multi: bool,
    pub choices: Vec<Choice>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct Choice {
    pub value: String,
    pub name: String,
    pub description: String,
}

/// Um seletor da conversa: modelo, modo, esforço.
#[derive(Clone, Debug, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct ChatOption {
    pub id: String,
    pub name: String,
    pub current: String,
    pub choices: Vec<Choice>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct ChatUsage {
    #[ts(type = "number")]
    pub used: u64,
    #[ts(type = "number")]
    pub size: u64,
}

#[derive(Clone, Debug, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct ChatMeta {
    /// A CLI terminou de abrir e aceita mensagens.
    pub ready: bool,
    pub busy: bool,
    pub approvals: Vec<Approval>,
    pub queued: Vec<String>,
    pub options: Vec<ChatOption>,
    pub usage: ChatUsage,
}

#[derive(Clone, Debug, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct ChatState {
    /// Cresce a cada mudança; a interface descarta eventos que o estado já contém.
    #[ts(type = "number")]
    pub rev: u64,
    pub items: Vec<ChatItem>,
    pub meta: ChatMeta,
    /// Comandos de barra oferecidos pela CLI.
    pub commands: Vec<Choice>,
}

#[derive(Clone, Debug, Serialize, TS)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub enum ChatPatch {
    Item { item: ChatItem },
    Append { item_id: String, text: String },
    Meta { meta: ChatMeta },
    Commands { commands: Vec<Choice> },
}

#[derive(Clone, Debug, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct Answer {
    pub approval_id: String,
    pub option_id: String,
    /// Resposta por id de pergunta.
    pub answers: BTreeMap<String, String>,
    /// Orientação opcional ao recusar.
    pub note: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UsageDelta {
    pub input_tokens: u64,
    pub output_tokens: u64,
    /// Gasto da conversa inteira até aqui, quando a CLI informa. Não é o desta resposta.
    pub total_cost_usd: Option<f64>,
}

/// Entregue aos adaptadores a cada chamada. Junta o que mudou, o que enviar à CLI e o id da conversa.
#[derive(Default)]
pub struct Cx {
    pub state: ChatState,
    pub out: Vec<Value>,
    pub patches: Vec<ChatPatch>,
    pub native_id: Option<String>,
    pub usage_events: Vec<UsageDelta>,
    meta_changed: bool,
    seq: u64,
}

impl Cx {
    pub fn send(&mut self, msg: Value) {
        self.out.push(msg);
    }

    pub fn meta(&mut self) -> &mut ChatMeta {
        self.meta_changed = true;
        &mut self.state.meta
    }

    pub fn record_usage(&mut self, input_tokens: u64, output_tokens: u64, total_cost_usd: Option<f64>) {
        if input_tokens > 0 || output_tokens > 0 || total_cost_usd.is_some() {
            self.usage_events.push(UsageDelta { input_tokens, output_tokens, total_cost_usd });
        }
    }

    pub fn next_id(&mut self, prefix: &str) -> String {
        self.seq += 1;
        format!("{prefix}-{}", self.seq)
    }

    pub fn item(&self, id: &str) -> Option<&ChatItem> {
        self.state.items.iter().rev().find(|i| i.id == id)
    }

    pub fn put(&mut self, item: ChatItem) {
        match self.state.items.iter_mut().rev().find(|i| i.id == item.id) {
            Some(slot) if *slot == item => return,
            Some(slot) => *slot = item.clone(),
            None => self.state.items.push(item.clone()),
        }
        self.patches.push(ChatPatch::Item { item });
    }

    pub fn say(&mut self, kind: &str, text: impl Into<String>) {
        let id = self.next_id(kind);
        self.put(ChatItem { id, kind: kind.into(), text: text.into(), tool: None });
    }

    /// Acrescenta texto a um item, criando-o se ainda não existe.
    pub fn append(&mut self, id: &str, kind: &str, text: &str) {
        if text.is_empty() {
            return;
        }
        match self.state.items.iter_mut().rev().find(|i| i.id == id) {
            Some(i) => {
                i.text.push_str(text);
                self.patches.push(ChatPatch::Append { item_id: id.into(), text: text.into() });
            }
            None => self.put(ChatItem { id: id.into(), kind: kind.into(), text: text.into(), tool: None }),
        }
    }

    pub fn tool(&mut self, id: &str, change: impl FnOnce(&mut ToolCall)) {
        let mut item = self.item(id).cloned().unwrap_or_else(|| ChatItem {
            id: id.into(),
            kind: "tool".into(),
            text: String::new(),
            tool: Some(ToolCall { kind: "other".into(), status: "running".into(), ..Default::default() }),
        });
        let tool = item.tool.get_or_insert_with(ToolCall::default);
        change(tool);
        tool.output = clip(&tool.output);
        self.put(item);
    }

    pub fn ask(&mut self, approval: Approval) {
        self.meta().approvals.push(approval);
    }

    pub fn drop_approval(&mut self, id: &str) {
        self.meta().approvals.retain(|a| a.id != id);
    }

    /// Fim da vez do agente: nada fica girando nem esperando resposta.
    pub fn turn_done(&mut self) {
        let meta = self.meta();
        meta.busy = false;
        meta.approvals.clear();
        let running: Vec<String> = self
            .state
            .items
            .iter()
            .filter(|i| i.tool.as_ref().is_some_and(|t| t.status == "running"))
            .map(|i| i.id.clone())
            .collect();
        for id in running {
            self.tool(&id, |t| t.status = "failed".into());
        }
    }

    pub fn set_option(&mut self, option: ChatOption) {
        if option.choices.is_empty() {
            return;
        }
        let options = &mut self.meta().options;
        match options.iter_mut().find(|o| o.id == option.id) {
            Some(slot) => *slot = option,
            None => options.push(option),
        }
    }

    pub fn choose(&mut self, id: &str, value: &str) {
        if let Some(o) = self.meta().options.iter_mut().find(|o| o.id == id) {
            o.current = value.into();
        }
    }

    pub fn set_commands(&mut self, commands: Vec<Choice>) {
        if commands != self.state.commands {
            self.state.commands = commands.clone();
            self.patches.push(ChatPatch::Commands { commands });
        }
    }

    /// O que mudou desde a última vez, pronto para a interface.
    pub fn take_patches(&mut self) -> Vec<(u64, ChatPatch)> {
        if std::mem::take(&mut self.meta_changed) {
            self.patches.push(ChatPatch::Meta { meta: self.state.meta.clone() });
        }
        let patches = std::mem::take(&mut self.patches);
        patches
            .into_iter()
            .map(|p| {
                self.state.rev += 1;
                (self.state.rev, p)
            })
            .collect()
    }
}

fn clip(s: &str) -> String {
    if s.len() <= MAX_OUTPUT {
        return s.to_string();
    }
    let chars: Vec<char> = s.chars().collect();
    let half = MAX_OUTPUT / 3;
    if chars.len() <= half * 2 {
        return s.to_string();
    }
    let (head, tail) = (&chars[..half], &chars[chars.len() - half..]);
    format!("{}\n[…]\n{}", head.iter().collect::<String>(), tail.iter().collect::<String>())
}

pub fn s<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default()
}

/// Comparação simples: tira o começo e o fim iguais e mostra o miolo como removido e adicionado.
pub fn simple_diff(old: &str, new: &str) -> String {
    let (a, b): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let pre = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let max = a.len().min(b.len()) - pre;
    let post = a.iter().rev().zip(b.iter().rev()).take(max).take_while(|(x, y)| x == y).count();
    let mut out = vec![];
    out.extend(a[pre.saturating_sub(2)..pre].iter().map(|l| format!(" {l}")));
    out.extend(a[pre..a.len() - post].iter().map(|l| format!("-{l}")));
    out.extend(b[pre..b.len() - post].iter().map(|l| format!("+{l}")));
    out.extend(a[a.len() - post..].iter().take(2).map(|l| format!(" {l}")));
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_e_revisoes() {
        assert_eq!(simple_diff("a\nb\nc\nd\ne", "a\nb\nX\nd\ne"), " a\n b\n-c\n+X\n d\n e");
        assert_eq!(simple_diff("", "oi"), "+oi");
        assert_eq!(simple_diff("a\na", "a\na\na"), " a\n a\n+a");

        let mut cx = Cx::default();
        cx.append("m", "assistant", "o");
        cx.append("m", "assistant", "i");
        cx.tool("t", |t| t.name = "x".into());
        cx.turn_done();
        let revs: Vec<u64> = cx.take_patches().iter().map(|p| p.0).collect();
        assert_eq!(revs, vec![1, 2, 3, 4, 5]);
        assert_eq!(cx.state.items[0].text, "oi");
        assert_eq!(cx.state.items[1].tool.as_ref().unwrap().status, "failed");
        assert!(cx.take_patches().is_empty());
    }
}
