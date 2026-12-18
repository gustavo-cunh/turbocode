//! Histórico de conversas lido de onde cada CLI já o guarda. Só toca em arquivos de conversa;
//! quando a CLI guarda conversas e credenciais no mesmo banco, usa os comandos dela.

use anyhow::{anyhow, bail, Result};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, UNIX_EPOCH};
use ts_rs::TS;

const MAX_LIST: usize = 200;

#[derive(Clone, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
#[ts(export, export_to = "types.ts")]
pub struct HistoryDef {
    /// `claude-jsonl`, `sqlite` ou `command`.
    pub kind: String,
    /// Pasta de dados na conta do sistema (`{home}`) e dentro de um perfil (`{dir}`).
    pub root: String,
    pub profile_root: String,
    /// sqlite: arquivo (aceita `*`, vence o mais recente) e consulta com as colunas
    /// id, título, prévia, data em ms, pasta do projeto.
    pub list_file: String,
    pub list_sql: String,
    /// sqlite: consulta com `?1` = id e colunas papel (user/assistant), texto.
    pub messages_file: String,
    pub messages_sql: String,
    /// command: argumentos que devolvem JSON; `{id}` é a conversa.
    pub list_args: Vec<String>,
    pub messages_args: Vec<String>,
}

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct Conversation {
    pub id: String,
    pub agent_id: String,
    pub profile_id: String,
    pub title: String,
    pub preview: String,
    #[ts(type = "number")]
    pub updated_at: i64,
}

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct HistoryMessage {
    pub role: String,
    pub text: String,
}

/// Tudo que é preciso para ler o histórico de um agente com um perfil.
pub struct Source<'a> {
    pub def: &'a HistoryDef,
    pub agent_id: &'a str,
    pub profile_id: &'a str,
    pub profile_dir: Option<&'a str>,
    pub command: Option<PathBuf>,
    pub env: Vec<(String, String)>,
    pub cwd: &'a str,
}

impl Source<'_> {
    fn root(&self) -> PathBuf {
        let home = std::env::var("USERPROFILE").unwrap_or_default();
        PathBuf::from(match self.profile_dir {
            Some(dir) => self.def.profile_root.replace("{dir}", dir),
            None => self.def.root.replace("{home}", &home),
        })
    }

    fn conv(&self, id: String, title: String, preview: String, updated_at: i64) -> Conversation {
        let title = if title.trim().is_empty() { preview.clone() } else { title };
        Conversation {
            id,
            agent_id: self.agent_id.into(),
            profile_id: self.profile_id.into(),
            title: one_line(&title, 120),
            preview: one_line(&preview, 240),
            updated_at,
        }
    }

    pub fn list(&self) -> Result<Vec<Conversation>> {
        let mut out = match self.def.kind.as_str() {
            "claude-jsonl" => self.list_claude(),
            "sqlite" => self.list_sqlite(),
            "command" => self.list_command(),
            k => bail!("tipo de histórico desconhecido: {k}"),
        }?;
        out.sort_by_key(|c| -c.updated_at);
        out.truncate(MAX_LIST);
        Ok(out)
    }

    pub fn messages(&self, id: &str) -> Result<Vec<HistoryMessage>> {
        match self.def.kind.as_str() {
            "claude-jsonl" => self.messages_claude(id),
            "sqlite" => self.messages_sqlite(id),
            "command" => self.messages_command(id),
            k => bail!("tipo de histórico desconhecido: {k}"),
        }
    }

    // --- Claude Code: um .jsonl por conversa em projects/<pasta com hífens> ---

    fn claude_dir(&self) -> PathBuf {
        let slug: String = self.cwd.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
        self.root().join("projects").join(slug)
    }

    pub fn claude_exists(&self, id: &str) -> bool {
        self.claude_dir().join(format!("{id}.jsonl")).is_file()
    }

    fn list_claude(&self) -> Result<Vec<Conversation>> {
        let Ok(dir) = std::fs::read_dir(self.claude_dir()) else { return Ok(vec![]) };
        let mut files: Vec<(i64, PathBuf)> = dir
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
            .map(|p| (modified_ms(&p), p))
            .collect();
        files.sort_by_key(|f| -f.0);
        files.truncate(MAX_LIST);
        Ok(files
            .into_iter()
            .filter_map(|(at, p)| {
                let id = p.file_stem()?.to_string_lossy().into_owned();
                let (mut title, mut first) = (String::new(), String::new());
                for l in lines(&p).ok()? {
                    // Só interpreta as linhas que interessam; as conversas podem ter muitos MB.
                    let is_title = l.contains("\"ai-title\"") || l.contains("\"custom-title\"") || l.contains("\"summary\"");
                    if !is_title && !(first.is_empty() && l.contains("\"user\"")) {
                        continue;
                    }
                    let Ok(v) = serde_json::from_str::<Value>(&l) else { continue };
                    match v["type"].as_str() {
                        Some("user") if first.is_empty() => first = claude_text(&v).unwrap_or_default(),
                        Some("ai-title" | "custom-title" | "summary") => {
                            if let Some(t) = ["customTitle", "aiTitle", "title", "summary"].iter().find_map(|k| v[k].as_str()) {
                                title = t.into();
                            }
                        }
                        _ => {}
                    }
                }
                (!first.is_empty()).then(|| self.conv(id, title, first, at))
            })
            .collect())
    }

    fn messages_claude(&self, id: &str) -> Result<Vec<HistoryMessage>> {
        if !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            bail!("id inválido");
        }
        let mut out = vec![];
        for l in lines(&self.claude_dir().join(format!("{id}.jsonl")))? {
            let Ok(v) = serde_json::from_str::<Value>(&l) else { continue };
            if let (Some(role @ ("user" | "assistant")), Some(text)) = (v["type"].as_str(), claude_text(&v)) {
                out.push(HistoryMessage { role: role.into(), text });
            }
        }
        Ok(out)
    }

    // --- SQLite, sempre aberto só para leitura ---

    fn open(&self, pattern: &str) -> Result<Option<Connection>> {
        let root = self.root();
        let (pre, post) = pattern.split_once('*').unwrap_or((pattern, ""));
        let file = std::fs::read_dir(&root).ok().and_then(|d| {
            d.flatten()
                .map(|e| e.path())
                .filter(|p| {
                    let n = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    if pattern.contains('*') { n.starts_with(pre) && n.ends_with(post) } else { n == pattern }
                })
                .max_by_key(|p| modified_ms(p))
        });
        let Some(file) = file else { return Ok(None) };
        let c = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        c.busy_timeout(Duration::from_secs(2))?;
        Ok(Some(c))
    }

    fn list_sqlite(&self) -> Result<Vec<Conversation>> {
        let Some(c) = self.open(&self.def.list_file)? else { return Ok(vec![]) };
        let mut st = c.prepare(&self.def.list_sql)?;
        let rows = st.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                r.get::<_, Option<i64>>(3)?.unwrap_or_default(),
                r.get::<_, Option<String>>(4)?.unwrap_or_default(),
            ))
        })?;
        Ok(rows
            .flatten()
            .filter(|r| same_dir(&r.4, self.cwd))
            .map(|(id, title, preview, at, _)| self.conv(id, title, preview, at))
            .collect())
    }

    fn messages_sqlite(&self, id: &str) -> Result<Vec<HistoryMessage>> {
        if self.def.messages_sql.is_empty() {
            return Ok(vec![]);
        }
        let Some(c) = self.open(&self.def.messages_file)? else { return Ok(vec![]) };
        let mut st = c.prepare(&self.def.messages_sql)?;
        let rows = st.query_map([id], |r| {
            Ok(HistoryMessage { role: r.get(0)?, text: r.get::<_, Option<String>>(1)?.unwrap_or_default() })
        })?;
        Ok(rows.flatten().filter(|m| !m.text.trim().is_empty()).collect())
    }

    // --- comandos da própria CLI que devolvem JSON ---

    fn run_json(&self, args: &[String], id: &str) -> Result<Value> {
        let exe = self.command.as_ref().ok_or_else(|| anyhow!("CLI não instalada"))?;
        let mut cmd = Command::new(exe);
        cmd.args(args.iter().map(|a| a.replace("{id}", id))).current_dir(self.cwd).envs(self.env.iter().cloned());
        let out = crate::agents::run_with_timeout(&mut cmd, Duration::from_secs(30))
            .ok_or_else(|| anyhow!("a CLI não respondeu ao pedido de histórico"))?;
        Ok(serde_json::from_str(out.trim_start_matches('\u{feff}').trim())?)
    }

    fn list_command(&self) -> Result<Vec<Conversation>> {
        let v = self.run_json(&self.def.list_args, "")?;
        Ok(v.as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| {
                let at = [&s["updated"], &s["time"]["updated"], &s["time_updated"]].iter().find_map(|t| t.as_i64());
                Some(self.conv(s["id"].as_str()?.into(), s["title"].as_str()?.into(), String::new(), at.unwrap_or(0)))
            })
            .collect())
    }

    fn messages_command(&self, id: &str) -> Result<Vec<HistoryMessage>> {
        if id.starts_with('-') || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
            bail!("id inválido");
        }
        Ok(export_messages(&self.run_json(&self.def.messages_args, id)?))
    }
}

/// Aceita mensagens com `text`, `content[]` ou `parts[]`, e o papel em `role`, `type` ou `info.role`.
fn export_messages(v: &Value) -> Vec<HistoryMessage> {
    v["messages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| {
            let role = [&m["role"], &m["info"]["role"], &m["type"]].iter().find_map(|r| r.as_str())?;
            let text = m["text"].as_str().map(String::from).or_else(|| {
                let parts = m["parts"].as_array().or_else(|| m["content"].as_array())?;
                Some(text_parts(parts))
            })?;
            (matches!(role, "user" | "assistant") && !text.trim().is_empty())
                .then(|| HistoryMessage { role: role.into(), text })
        })
        .collect()
}

fn text_parts(parts: &[Value]) -> String {
    let texts: Vec<&str> = parts.iter().filter(|p| p["type"] == "text").filter_map(|p| p["text"].as_str()).collect();
    texts.join("\n")
}

/// Texto digitado ou respondido; ignora resultados de ferramentas, subagentes e metadados.
fn claude_text(v: &Value) -> Option<String> {
    if v["isSidechain"] == true || v["isMeta"] == true {
        return None;
    }
    let content = &v["message"]["content"];
    let text = match content {
        Value::String(s) => s.clone(),
        Value::Array(parts) => text_parts(parts),
        _ => return None,
    };
    let t = text.trim();
    (!t.is_empty() && !t.starts_with("<command-") && !t.starts_with("<local-command") && !t.starts_with("<system-reminder>"))
        .then(|| t.to_string())
}

fn lines(p: &Path) -> Result<impl Iterator<Item = String>> {
    let mut r = BufReader::new(std::fs::File::open(p)?);
    Ok(std::iter::from_fn(move || {
        let mut buf = vec![];
        match r.read_until(b'\n', &mut buf) {
            Ok(n) if n > 0 => Some(String::from_utf8_lossy(&buf).into_owned()),
            _ => None,
        }
    }))
}

fn modified_ms(p: &Path) -> i64 {
    p.metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as i64)
}

fn one_line(s: &str, max: usize) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}

/// `stored` pode ser um caminho, um caminho `\\?\` ou uma lista JSON de URIs `file:///`.
fn same_dir(stored: &str, cwd: &str) -> bool {
    let norm = |s: &str| {
        let s = percent_decode(s.trim_start_matches("file:///"));
        s.trim_start_matches("\\\\?\\").replace('/', "\\").trim_end_matches('\\').to_lowercase()
    };
    let cwd = norm(cwd);
    match serde_json::from_str::<Vec<String>>(stored) {
        Ok(list) => list.iter().any(|s| norm(s) == cwd),
        Err(_) => norm(stored) == cwd,
    }
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Filtra por título e prévia e, se `deep`, também pelo texto das conversas.
pub fn matches(src: &Source, c: &Conversation, query: &str, deep: bool) -> bool {
    let q = query.to_lowercase();
    c.title.to_lowercase().contains(&q)
        || c.preview.to_lowercase().contains(&q)
        || (deep && src.messages(&c.id).is_ok_and(|ms| ms.iter().any(|m| m.text.to_lowercase().contains(&q))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compara_pastas_em_todos_os_formatos() {
        let cwd = "C:\\Users\\Eu\\Meu Projeto";
        assert!(same_dir("c:/users/eu/meu projeto/", cwd));
        assert!(same_dir("\\\\?\\C:\\Users\\Eu\\Meu Projeto", cwd));
        assert!(same_dir("[\"file:///c%3A/Users/Eu/Meu%20Projeto\"]", cwd));
        assert!(!same_dir("C:\\Users\\Eu", cwd));
    }

    #[test]
    fn le_conversa_do_claude() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("projects").join("C--a-b");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("abc.jsonl"),
            concat!(
                "{\"type\":\"user\",\"isMeta\":true,\"message\":{\"content\":\"meta\"}}\n",
                "{\"type\":\"user\",\"message\":{\"content\":\"oi  mundo\"}}\n",
                "{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"resposta rara\"}]}}\n",
                "{\"type\":\"user\",\"message\":{\"content\":[{\"type\":\"tool_result\",\"content\":\"x\"}]}}\n",
                "{\"type\":\"ai-title\",\"aiTitle\":\"Saudação\"}\n",
            ),
        )
        .unwrap();
        let def = HistoryDef { kind: "claude-jsonl".into(), profile_root: "{dir}".into(), ..Default::default() };
        let src = Source {
            def: &def,
            agent_id: "claude",
            profile_id: "p",
            profile_dir: tmp.path().to_str(),
            command: None,
            env: vec![],
            cwd: "C:\\a b",
        };
        let l = src.list().unwrap();
        assert_eq!((l[0].title.as_str(), l[0].preview.as_str()), ("Saudação", "oi mundo"));
        assert_eq!(src.messages("abc").unwrap().len(), 2);
        assert!(matches(&src, &l[0], "RARA", true) && !matches(&src, &l[0], "rara", false));
        assert!(src.messages("..\\x").is_err());
    }
}
