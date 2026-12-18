//! Definições de agentes. Cada agente é um arquivo TOML: os embutidos vêm de `src-tauri/agents`
//! e o usuário pode acrescentar (ou sobrescrever, pelo `id`) outros na pasta de dados do app.

pub mod launch;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use ts_rs::TS;

pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const BUILTIN: &[&str] = &[
    include_str!("../../agents/claude.toml"),
    include_str!("../../agents/codex.toml"),
    include_str!("../../agents/opencode.toml"),
    include_str!("../../agents/antigravity.toml"),
    include_str!("../../agents/gemini.toml"),
];

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, export_to = "types.ts")]
pub struct AgentDef {
    pub id: String,
    pub name: String,
    /// Uma ou duas letras, ou um emoji, mostrados no ícone colorido.
    pub icon: String,
    pub color: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default = "default_shell")]
    pub shell: String,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// Variáveis herdadas do sistema que passariam por cima da conta do perfil.
    #[serde(default)]
    pub env_remove: Vec<String>,
    #[serde(default)]
    pub install: Install,
    #[serde(default)]
    pub profile: ProfileDef,
    #[serde(default)]
    pub login: LoginDef,
    #[serde(default)]
    pub resume: ResumeDef,
    #[serde(default)]
    pub status: StatusDef,
    #[serde(default)]
    pub mcp: McpDef,
    /// Sem esta seção, o agente só abre no terminal.
    #[serde(default)]
    pub chat: Option<ChatDef>,
    #[serde(default)]
    pub history: Option<crate::workspace::history::HistoryDef>,
}

fn default_shell() -> String {
    "powershell".into()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
#[ts(export, export_to = "types.ts")]
pub struct Install {
    pub commands: Vec<String>,
    pub docs: String,
    pub notes: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
#[ts(export, export_to = "types.ts")]
pub struct ProfileDef {
    /// Variáveis que apontam para a pasta do perfil (`{dir}`). Vazio = só uma conta.
    pub env: BTreeMap<String, String>,
    pub args: Vec<String>,
    pub note: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
#[ts(export, export_to = "types.ts")]
pub struct LoginDef {
    pub args: Vec<String>,
    pub hint: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
#[ts(export, export_to = "types.ts")]
pub struct ResumeDef {
    /// Permite escolher o id da conversa ao iniciar (`{id}`).
    pub start_with_id: Vec<String>,
    pub by_id: Vec<String>,
    pub last: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
#[ts(export, export_to = "types.ts")]
pub struct StatusDef {
    pub working: Vec<String>,
    pub awaiting: Vec<String>,
}

/// Como conversar com a CLI sem terminal.
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, export_to = "types.ts")]
pub struct ChatDef {
    /// claude, codex ou acp (Agent Client Protocol).
    pub protocol: String,
    /// Usados no lugar de `args`.
    #[serde(default)]
    pub args: Vec<String>,
}

/// Como apresentar o servidor MCP do app ao agente. Aceita `{url}`, `{token}` e `{file}`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
#[ts(export, export_to = "types.ts")]
pub struct McpDef {
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    /// Conteúdo gravado num arquivo temporário cujo caminho substitui `{file}`.
    pub file: String,
    /// Comando da CLI que registra o servidor na configuração dela (`{exe}`); só roda a pedido do usuário.
    pub register: Vec<String>,
    pub note: String,
}

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct Detection {
    pub agent_id: String,
    pub path: Option<String>,
    pub version: Option<String>,
}

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct ShellInfo {
    pub id: String,
    pub name: String,
    pub available: bool,
    pub note: String,
}

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct AgentCatalog {
    pub agents: Vec<AgentDef>,
    /// Problemas ao ler arquivos do usuário; a interface mostra em vez de ignorar.
    pub errors: Vec<String>,
}

pub fn load(user_dir: &Path) -> AgentCatalog {
    let mut agents: Vec<AgentDef> =
        BUILTIN.iter().map(|s| toml::from_str(s).expect("definição embutida inválida")).collect();
    let mut errors = vec![];
    let mut files: Vec<PathBuf> = std::fs::read_dir(user_dir)
        .map(|d| d.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "toml")).collect())
        .unwrap_or_default();
    files.sort();
    for file in files {
        match read_def(&file) {
            Ok(def) => match agents.iter_mut().find(|a| a.id == def.id) {
                Some(slot) => *slot = def,
                None => agents.push(def),
            },
            Err(e) => errors.push(format!("{}: {e:#}", file.display())),
        }
    }
    AgentCatalog { agents, errors }
}

fn read_def(file: &Path) -> Result<AgentDef> {
    let def: AgentDef = toml::from_str(&std::fs::read_to_string(file)?)?;
    for p in def.status.working.iter().chain(&def.status.awaiting) {
        regex::Regex::new(p).with_context(|| format!("padrão de status inválido: {p}"))?;
    }
    if let Some(chat) = &def.chat {
        anyhow::ensure!(crate::chat::PROTOCOLS.contains(&chat.protocol.as_str()), "protocolo de chat desconhecido: {}", chat.protocol);
    }
    anyhow::ensure!(def.id != launch::TERMINAL, "o id \"{}\" é reservado", launch::TERMINAL);
    anyhow::ensure!(
        def.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'),
        "o id só pode ter letras, números, - e _"
    );
    Ok(def)
}

/// PATH atual do registro somado ao do processo, para achar CLIs instaladas com o app aberto.
pub fn current_path() -> std::ffi::OsString {
    portable_pty::CommandBuilder::new("x")
        .get_env("PATH")
        .map(|p| p.to_os_string())
        .or_else(|| std::env::var_os("PATH"))
        .unwrap_or_default()
}

pub fn find(command: &str) -> Option<PathBuf> {
    which::which_in(command, Some(current_path()), "C:\\").ok()
}

pub fn detect(def: &AgentDef) -> Detection {
    let path = find(&def.command);
    let version = path.as_ref().and_then(|p| {
        let out = run_with_timeout(Command::new(p).arg("--version"), Duration::from_secs(15))?;
        out.lines().map(str::trim).find(|l| !l.is_empty()).map(str::to_string)
    });
    Detection { agent_id: def.id.clone(), path: path.map(|p| p.display().to_string()), version }
}

/// Executa sem abrir janela e devolve o stdout, desistindo (e matando) após o tempo limite.
pub fn run_with_timeout(cmd: &mut Command, limit: Duration) -> Option<String> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut buf = vec![];
        let _ = std::io::Read::read_to_end(&mut stdout, &mut buf);
        buf
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let out = reader.join().ok()?;
                return status.success().then(|| String::from_utf8_lossy(&out).into_owned());
            }
            Ok(None) if start.elapsed() < limit => std::thread::sleep(Duration::from_millis(30)),
            _ => {
                let _ = child.kill();
                return None;
            }
        }
    }
}

pub fn git_bash() -> Option<PathBuf> {
    // Git\cmd\git.exe -> Git\bin\bash.exe. Não usa `which bash`, que acharia o bash do WSL.
    let git = find("git")?;
    let root = git.parent()?.parent()?;
    [root.join("bin\\bash.exe"), root.join("..\\bin\\bash.exe")].into_iter().find(|p| p.is_file())
}

pub fn wsl_distros() -> Vec<String> {
    if find("wsl").is_none() {
        return vec![];
    }
    let mut cmd = Command::new("wsl.exe");
    cmd.args(["-l", "-q"]).env("WSL_UTF8", "1");
    run_with_timeout(&mut cmd, Duration::from_secs(8))
        .unwrap_or_default()
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty() && !l.starts_with("docker-desktop"))
        .collect()
}

pub fn shells() -> Vec<ShellInfo> {
    let shell = |id: &str, name: &str, available: bool, note: &str| ShellInfo {
        id: id.into(),
        name: name.into(),
        available,
        note: if available { String::new() } else { note.into() },
    };
    vec![
        shell("powershell", "PowerShell", true, ""),
        shell("cmd", "Prompt de comando (cmd)", true, ""),
        shell("gitbash", "Git Bash", git_bash().is_some(), "Instale o Git for Windows: winget install Git.Git"),
        shell("wsl", "WSL", !wsl_distros().is_empty(), "Nenhuma distribuição Linux instalada: wsl --install"),
        shell("direct", "Direto, sem shell (usa menos memória)", true, ""),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn definicoes_embutidas_e_do_usuario() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("meu.toml"),
            "id='meu'\nname='Meu'\nicon='M'\ncolor='#fff'\ncommand='meu'\n",
        )
        .unwrap();
        std::fs::write(dir.path().join("ruim.toml"), "id = 1").unwrap();
        let cat = load(dir.path());
        assert_eq!(cat.agents.len(), BUILTIN.len() + 1);
        assert_eq!(cat.agents.last().unwrap().shell, "powershell");
        assert_eq!(cat.errors.len(), 1);
        for a in &cat.agents {
            for p in a.status.working.iter().chain(&a.status.awaiting) {
                regex::Regex::new(p).unwrap();
            }
            assert!(a.chat.as_ref().is_none_or(|c| crate::chat::PROTOCOLS.contains(&c.protocol.as_str())));
        }
    }
}
