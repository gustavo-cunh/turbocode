//! Servidores locais em execução: quem está ouvindo em cada porta, perguntado direto ao Windows.

use anyhow::{anyhow, bail, ensure, Result};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::mem::{size_of, zeroed};
use std::path::Path;
use std::ptr::{null_mut, read_unaligned};
use ts_rs::TS;
use windows_sys::Wdk::System::Threading::NtQueryInformationProcess;
use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, INVALID_HANDLE_VALUE, UNICODE_STRING};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER,
};
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows_sys::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, TerminateProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_TERMINATE,
};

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
    /// Quando começou. O Windows reaproveita números de processo; isto diz se ainda é o mesmo.
    #[serde(skip)]
    #[ts(skip)]
    started: u64,
}

const DEV_PROCESSES: &[&str] = &[
    "node", "bun", "deno", "python", "python3", "uvicorn", "gunicorn", "flask",
    "cargo", "rustc", "go", "ruby", "rails", "php", "java", "dotnet", "esbuild",
    "vite", "next", "tsx", "ts-node", "webpack", "caddy", "nginx", "http-server",
    "live-server", "trunk", "tauri", "hugo", "astro", "svelte",
];

struct Handle(HANDLE);

impl Handle {
    fn open(pid: u32, access: u32) -> Option<Self> {
        let h = unsafe { OpenProcess(access, 0, pid) };
        (!h.is_null()).then_some(Handle(h))
    }

    fn started(&self) -> u64 {
        unsafe {
            let mut t: [FILETIME; 4] = zeroed();
            let [created, exited, kernel, user] = &mut t;
            if GetProcessTimes(self.0, created, exited, kernel, user) == 0 {
                return 0;
            }
            (created.dwHighDateTime as u64) << 32 | created.dwLowDateTime as u64
        }
    }

    fn memory_mb(&self) -> u32 {
        unsafe {
            let mut m: PROCESS_MEMORY_COUNTERS = zeroed();
            GetProcessMemoryInfo(self.0, &mut m, size_of::<PROCESS_MEMORY_COUNTERS>() as u32);
            (m.WorkingSetSize / (1024 * 1024)) as u32
        }
    }

    fn image(&self) -> String {
        let mut buf = vec![0u16; 32768];
        let mut len = buf.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(self.0, 0, buf.as_mut_ptr(), &mut len) };
        if ok == 0 { String::new() } else { String::from_utf16_lossy(&buf[..len as usize]) }
    }

    fn command_line(&self) -> Option<String> {
        // ProcessCommandLineInformation: um UNICODE_STRING seguido do texto, do Windows 8.1 em diante.
        const COMMAND_LINE: i32 = 60;
        unsafe {
            let mut need = 0u32;
            NtQueryInformationProcess(self.0, COMMAND_LINE, null_mut(), 0, &mut need);
            if need == 0 || need > 1024 * 1024 {
                return None;
            }
            // u64 para o alinhamento do ponteiro dentro de UNICODE_STRING.
            let mut buf = vec![0u64; (need as usize).div_ceil(8).max(2)];
            let size = (buf.len() * 8) as u32;
            if NtQueryInformationProcess(self.0, COMMAND_LINE, buf.as_mut_ptr().cast(), size, &mut need) < 0 {
                return None;
            }
            let s = &*buf.as_ptr().cast::<UNICODE_STRING>();
            if s.Buffer.is_null() {
                return None;
            }
            Some(String::from_utf16_lossy(std::slice::from_raw_parts(s.Buffer, s.Length as usize / 2)))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

/// Linhas da tabela de portas TCP em escuta, para IPv4 ou IPv6.
fn listeners<R>(family: u16, pick: impl Fn(&R) -> (u32, u32)) -> Vec<(u32, u16)> {
    let mut size = 0u32;
    let mut buf: Vec<u32> = vec![];
    // A tabela pode crescer entre perguntar o tamanho e ler.
    for _ in 0..5 {
        let ptr = if buf.is_empty() { null_mut() } else { buf.as_mut_ptr().cast() };
        let code = unsafe { GetExtendedTcpTable(ptr, &mut size, 0, family as u32, TCP_TABLE_OWNER_PID_LISTENER, 0) };
        if code == 0 && !buf.is_empty() {
            let count = buf[0] as usize;
            let fit = (buf.len() * 4 - 4) / size_of::<R>();
            let rows = unsafe { buf.as_ptr().add(1).cast::<R>() };
            return (0..count.min(fit))
                .map(|i| {
                    let (pid, port) = pick(&unsafe { read_unaligned(rows.add(i)) });
                    // A porta vem na ordem de bytes da rede, nos 16 bits de baixo.
                    (pid, u16::from_be(port as u16))
                })
                .collect();
        }
        buf = vec![0; size as usize / 4 + 64];
        size = (buf.len() * 4) as u32;
    }
    vec![]
}

/// O caminho aparece no comando como pasta inteira: `C:\app` não vale para `C:\app2`.
fn mentions(command: &str, folder: &str) -> bool {
    let norm = |s: &str| s.to_lowercase().replace('/', "\\");
    let (command, folder) = (norm(command), norm(folder));
    let folder = folder.trim_end_matches('\\');
    !folder.is_empty()
        && command
            .match_indices(folder)
            .any(|(i, _)| command[i + folder.len()..].chars().next().is_none_or(|c| "\\\"' ;,".contains(c)))
}

fn is_dev(name: &str) -> bool {
    let stem = name.to_lowercase();
    let stem = stem.trim_end_matches(".exe");
    DEV_PROCESSES.iter().any(|d| stem.starts_with(d))
}

/// Todos os programas ouvindo em portas comuns, com o projeto a que pertencem.
fn all(workspaces: &[(String, String)]) -> Vec<ProcessInfo> {
    let mut found: HashSet<(u32, u16)> = HashSet::new();
    found.extend(listeners::<MIB_TCPROW_OWNER_PID>(AF_INET, |r| (r.dwOwningPid, r.dwLocalPort)));
    found.extend(listeners::<MIB_TCP6ROW_OWNER_PID>(AF_INET6, |r| (r.dwOwningPid, r.dwLocalPort)));
    let mut known: HashMap<u32, Option<ProcessInfo>> = HashMap::new();
    found
        .into_iter()
        .filter(|(pid, port)| *pid > 4 && *port >= 1024)
        .filter_map(|(pid, port)| {
            let info = known.entry(pid).or_insert_with(|| describe(pid, workspaces)).clone()?;
            Some(ProcessInfo { port: Some(port), ..info })
        })
        .collect()
}

fn describe(pid: u32, workspaces: &[(String, String)]) -> Option<ProcessInfo> {
    let h = Handle::open(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
    let image = h.image();
    let name = Path::new(&image).file_name()?.to_string_lossy().into_owned();
    let command = h.command_line().unwrap_or(image);
    let workspace_id = workspaces.iter().find(|(_, path)| mentions(&command, path)).map(|(id, _)| id.clone());
    Some(ProcessInfo { pid, name, port: None, command, workspace_id, memory_mb: h.memory_mb(), started: h.started() })
}

/// Servidores de desenvolvimento e os do projeto `first`, que vêm antes. Sem `first`, os de todos os projetos.
pub fn list_processes(workspaces: &[(String, String)], first: Option<&str>) -> Vec<ProcessInfo> {
    let own = std::process::id();
    let mut list = all(workspaces);
    list.retain(|p| {
        let mine = p.workspace_id.is_some() && (first.is_none() || p.workspace_id.as_deref() == first);
        p.pid != own && (mine || is_dev(&p.name))
    });
    list.sort_by_key(|p| (first.is_some() && p.workspace_id.as_deref() != first, p.port, p.pid));
    list
}

/// O processo que um agente pode pedir para encerrar: só os que servem o próprio projeto.
pub fn of_project(workspaces: &[(String, String)], workspace_id: &str, pid: u32) -> Result<ProcessInfo> {
    list_processes(workspaces, Some(workspace_id))
        .into_iter()
        .find(|p| p.pid == pid && p.workspace_id.as_deref() == Some(workspace_id))
        .ok_or_else(|| anyhow!("o processo {pid} não é um servidor deste projeto; veja list_processes"))
}

/// Encerra o processo e os que ele abriu, se ainda for o mesmo que foi mostrado.
pub fn kill(target: &ProcessInfo) -> Result<()> {
    let own = std::process::id();
    ensure!(target.pid > 4 && target.pid != own, "PID inválido");
    let h = Handle::open(target.pid, PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION);
    let Some(h) = h else {
        bail!("{} não pôde ser encerrado: já terminou ou exige permissão de administrador", target.name);
    };
    ensure!(h.started() == target.started, "{} já tinha terminado", target.name);
    let tree = children();
    ensure!(unsafe { TerminateProcess(h.0, 1) } != 0, "o Windows não deixou encerrar {}", target.name);
    let mut queue = vec![(target.pid, target.started)];
    while let Some((parent, born)) = queue.pop() {
        for &pid in tree.get(&parent).into_iter().flatten().filter(|p| **p != own && **p > 4) {
            let Some(h) = Handle::open(pid, PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION) else { continue };
            let started = h.started();
            // Mais velho que o "pai": o número do pai verdadeiro foi reaproveitado, e este não é filho.
            if started >= born {
                queue.push((pid, started));
                unsafe { TerminateProcess(h.0, 1) };
            }
        }
    }
    Ok(())
}

/// Pai -> filhos de todos os processos.
fn children() -> HashMap<u32, Vec<u32>> {
    let mut map: HashMap<u32, Vec<u32>> = HashMap::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return map;
        }
        let snap = Handle(snap);
        let mut e: PROCESSENTRY32W = zeroed();
        e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snap.0, &mut e) != 0;
        while more {
            map.entry(e.th32ParentProcessID).or_default().push(e.th32ProcessID);
            more = Process32NextW(snap.0, &mut e) != 0;
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command};

    /// Um servidor de verdade, em outro processo, cujo comando cita a pasta. Devolve também a porta.
    fn server(folder: &str) -> (Child, u16) {
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let script = format!(
            "$f='{folder}'; $l=[Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,{port}); $l.Start(); Start-Sleep 60"
        );
        let child = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .creation_flags(crate::agents::CREATE_NO_WINDOW)
            .spawn()
            .unwrap();
        (child, port)
    }

    #[test]
    fn acha_a_porta_em_ipv4_e_ipv6() {
        for addr in ["127.0.0.1:0", "[::1]:0"] {
            let l = TcpListener::bind(addr).unwrap();
            let port = l.local_addr().unwrap().port();
            let me = all(&[]).into_iter().find(|p| p.port == Some(port)).expect(addr);
            assert_eq!(me.pid, std::process::id());
            assert!(me.name.ends_with(".exe") && !me.command.is_empty() && me.memory_mb > 0 && me.started > 0);
            assert!(list_processes(&[], None).iter().all(|p| p.pid != me.pid), "o próprio app não entra na lista");
        }
    }

    #[test]
    fn agente_so_encerra_o_que_e_do_projeto() {
        let ws = vec![("a".to_string(), r"C:\epm-teste\app".to_string()), ("b".to_string(), r"C:\epm-teste\app2".to_string())];
        let (mut child, port) = server(r"C:\epm-teste\app2\server.js");
        let pid = child.id();
        let up = (0..200).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(100));
            list_processes(&ws, Some("b")).iter().any(|p| p.port == Some(port))
        });
        let wrong = of_project(&ws, "a", pid).is_err();
        let right = of_project(&ws, "b", pid);
        let stale = right.as_ref().ok().map(|p| kill(&ProcessInfo { started: p.started - 1, ..p.clone() }).is_err());
        let alive = child.try_wait().unwrap().is_none();
        let killed = right.as_ref().is_ok_and(|p| kill(p).is_ok());
        if !killed {
            let _ = child.kill();
        }
        let _ = child.wait();
        assert!(up, "o servidor de teste aparece na lista");
        assert!(wrong, "app não é app2");
        assert!(stale == Some(true) && alive, "número reaproveitado não é encerrado");
        assert!(killed);
        assert!(of_project(&ws, "b", std::process::id()).is_err());
    }

    #[test]
    fn pasta_no_comando() {
        assert!(mentions(r#"node "C:/Dev/App/server.js""#, r"c:\dev\app"));
        assert!(mentions(r"vite --root C:\Dev\App", r"C:\Dev\App\"));
        assert!(!mentions(r"node C:\Dev\App2\x.js", r"C:\Dev\App"));
        assert!(!mentions("node x.js", ""));
    }
}
