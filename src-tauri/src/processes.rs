//! Gerenciador de portas e processos em execução nos projetos (Windows).

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::os::windows::process::CommandExt;
use std::process::Command;
use ts_rs::TS;

use crate::agents::CREATE_NO_WINDOW;

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub port: Option<u16>,
    pub command: String,
    pub workspace_id: Option<String>,
    pub memory_mb: u32,
}

#[derive(Deserialize)]
struct RawEntry {
    pid: u32,
    name: Option<String>,
    port: Option<u16>,
    cmd: Option<String>,
    mem: Option<u64>,
}

const DEV_PROCESSES: &[&str] = &[
    "node", "bun", "deno", "python", "python3", "uvicorn", "gunicorn", "flask",
    "cargo", "rustc", "go", "ruby", "rails", "php", "java", "dotnet", "esbuild",
    "vite", "next", "tsx", "ts-node", "webpack", "caddy", "nginx", "http-server",
    "live-server", "trunk", "tauri", "hugo", "astro", "svelte",
];

const PS_SCRIPT: &str = r#"
$ErrorActionPreference = 'SilentlyContinue'
$procs = @{}
Get-CimInstance Win32_Process | ForEach-Object {
  $procs[[int]$_.ProcessId] = @{
    name = $_.Name
    cmd  = if ($_.CommandLine) { $_.CommandLine } else { $_.Name }
    mem  = [uint64]$_.WorkingSetSize
  }
}
$seen = @{}
$out = [System.Collections.ArrayList]::new()
Get-NetTCPConnection -State Listen | Where-Object { $_.LocalPort -ge 1024 -and $_.OwningProcess -gt 4 } | ForEach-Object {
  $p = [int]$_.OwningProcess
  $port = [int]$_.LocalPort
  $key = "$p`:$port"
  if (-not $seen[$key]) {
    $seen[$key] = $true
    $info = $procs[$p]
    if ($info) {
      [void]$out.Add([pscustomobject]@{ pid = $p; name = $info.name; port = $port; cmd = $info.cmd; mem = $info.mem })
    }
  }
}
if ($out.Count -eq 0) { '[]' } else { ConvertTo-Json -InputObject @($out) -Compress }
"#;

pub fn list_processes(workspaces: &[(String, String)], filter_ws: Option<&str>) -> Result<Vec<ProcessInfo>> {
    let output = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", PS_SCRIPT])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .context("não foi possível consultar processos e portas")?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let trimmed = stdout.trim();
    if trimmed.is_empty() || trimmed == "[]" {
        return Ok(vec![]);
    }

    let raw: Vec<RawEntry> = serde_json::from_str(trimmed).unwrap_or_default();
    let self_pid = std::process::id();

    let mut list: Vec<ProcessInfo> = raw
        .into_iter()
        .filter(|r| r.pid != self_pid)
        .filter_map(|r| {
            let name = r.name.unwrap_or_default();
            let cmd = r.cmd.unwrap_or_else(|| name.clone());
            let cmd_low = cmd.to_lowercase();
            let name_stem = name.to_lowercase().trim_end_matches(".exe").to_string();

            let workspace_id = workspaces.iter().find_map(|(id, path)| {
                let norm = path.to_lowercase();
                let slash = norm.replace('\\', "/");
                if cmd_low.contains(&norm) || cmd_low.contains(&slash) {
                    Some(id.clone())
                } else {
                    None
                }
            });

            let is_dev = DEV_PROCESSES.iter().any(|d| name_stem == *d || name_stem.starts_with(d));
            if workspace_id.is_none() && !is_dev {
                return None;
            }
            if let Some(target) = filter_ws {
                if workspace_id.as_deref() != Some(target) && !is_dev {
                    return None;
                }
            }

            let memory_mb = (r.mem.unwrap_or(0) / (1024 * 1024)) as u32;
            Some(ProcessInfo {
                pid: r.pid,
                name,
                port: r.port,
                command: cmd,
                workspace_id,
                memory_mb,
            })
        })
        .collect();

    list.sort_by(|a, b| {
        let a_match = filter_ws.is_some() && a.workspace_id.as_deref() == filter_ws;
        let b_match = filter_ws.is_some() && b.workspace_id.as_deref() == filter_ws;
        b_match.cmp(&a_match).then_with(|| a.port.cmp(&b.port)).then_with(|| a.pid.cmp(&b.pid))
    });
    Ok(list)
}

pub fn kill_process(pid: u32) -> Result<()> {
    if pid == 0 || pid == std::process::id() {
        bail!("PID inválido");
    }
    let status = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .context("não foi possível encerrar o processo")?;
    if !status.success() {
        bail!("o processo {pid} não pôde ser encerrado (pode já ter terminado)");
    }
    Ok(())
}
