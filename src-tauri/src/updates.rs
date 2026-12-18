//! Verificador de atualizações das CLIs de agentes e versão do app.

use regex::Regex;
use serde::Serialize;
use std::time::Duration;
use ts_rs::TS;

use crate::agents::{AgentDef, Detection};

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct CliUpdate {
    pub agent_id: String,
    pub name: String,
    pub current: Option<String>,
    pub latest: Option<String>,
    pub has_update: bool,
    pub update_command: Option<String>,
    pub error: Option<String>,
}

pub fn app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

fn npm_package(agent_id: &str) -> Option<(&'static str, &'static str)> {
    match agent_id {
        "claude" => Some(("@anthropic-ai/claude-code", "npm install -g @anthropic-ai/claude-code@latest")),
        "codex" => Some(("@openai/codex", "npm install -g @openai/codex@latest")),
        "gemini" => Some(("@google/gemini-cli", "npm install -g @google/gemini-cli@latest")),
        "opencode" => Some(("opencode-ai", "npm install -g opencode-ai@latest")),
        _ => None,
    }
}

fn extract_semver(text: &str) -> Option<(u64, u64, u64)> {
    let re = Regex::new(r"(\d+)\.(\d+)\.(\d+)").ok()?;
    let cap = re.captures(text)?;
    Some((cap[1].parse().ok()?, cap[2].parse().ok()?, cap[3].parse().ok()?))
}

fn fetch_npm_latest(pkg: &str) -> Result<String, String> {
    let url = format!("https://registry.npmjs.org/{pkg}/latest");
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    let config = ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(Duration::from_secs(6)))
        .user_agent("EditorProMax")
        .build();
    let agent: ureq::Agent = config.into();
    let mut resp = agent
        .get(&url)
        .header("Accept", "application/json")
        .call()
        .map_err(|e| e.to_string())?;
    let body = resp.body_mut().read_to_string().map_err(|e| e.to_string())?;
    let val: serde_json::Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    val["version"]
        .as_str()
        .map(String::from)
        .ok_or_else(|| "versão não encontrada".into())
}

pub fn check_cli_updates(agents: &[AgentDef], detections: &[Detection]) -> Vec<CliUpdate> {
    let items: Vec<_> = agents
        .iter()
        .map(|a| {
            let det = detections.iter().find(|d| d.agent_id == a.id);
            let installed = det.and_then(|d| d.path.as_ref()).is_some();
            let current = det.and_then(|d| d.version.clone());
            let fallback_cmd = a.install.commands.first().cloned();
            (a.id.clone(), a.name.clone(), installed, current, fallback_cmd)
        })
        .collect();

    std::thread::scope(|scope| {
        let handles: Vec<_> = items
            .into_iter()
            .map(|(id, name, installed, current, fallback_cmd)| {
                scope.spawn(move || {
                    if !installed {
                        return CliUpdate {
                            agent_id: id,
                            name,
                            current: None,
                            latest: None,
                            has_update: false,
                            update_command: fallback_cmd,
                            error: None,
                        };
                    }
                    let Some((pkg, update_cmd)) = npm_package(&id) else {
                        return CliUpdate {
                            agent_id: id,
                            name,
                            current: current.and_then(|v| extract_semver(&v).map(|(a, b, c)| format!("{a}.{b}.{c}"))).or(None),
                            latest: None,
                            has_update: false,
                            update_command: fallback_cmd,
                            error: None,
                        };
                    };
                    let cur_ver = current.as_deref().and_then(extract_semver);
                    let cur_str = cur_ver.map(|(a, b, c)| format!("{a}.{b}.{c}")).or(current);
                    match fetch_npm_latest(pkg) {
                        Ok(latest) => {
                            let lat_ver = extract_semver(&latest);
                            let has_update = match (cur_ver, lat_ver) {
                                (Some(c), Some(l)) => l > c,
                                _ => false,
                            };
                            CliUpdate {
                                agent_id: id,
                                name,
                                current: cur_str,
                                latest: Some(latest),
                                has_update,
                                update_command: Some(update_cmd.to_string()),
                                error: None,
                            }
                        }
                        Err(err) => CliUpdate {
                            agent_id: id,
                            name,
                            current: cur_str,
                            latest: None,
                            has_update: false,
                            update_command: Some(update_cmd.to_string()),
                            error: Some(err),
                        },
                    }
                })
            })
            .collect();
        handles.into_iter().filter_map(|h| h.join().ok()).collect()
    })
}
