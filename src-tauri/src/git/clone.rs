//! Baixar um projeto, com progresso e cancelamento.

use anyhow::Result;
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex};

use super::{command, explain};
use crate::github::coded;
use crate::pty::Job;

#[derive(Default)]
pub struct Clones(Mutex<HashMap<String, Arc<Job>>>);

pub struct CloneArgs<'a> {
    pub url: &'a str,
    pub dir: &'a Path,
    pub branch: Option<&'a str>,
    pub shallow: bool,
    pub env: &'a [(String, String)],
}

impl Clones {
    pub fn run(&self, id: &str, a: CloneArgs, on_progress: impl Fn(u32)) -> Result<()> {
        // Nunca mistura com arquivos que já estavam lá, e assim pode limpar o que baixou pela metade.
        if a.dir.exists() {
            return Err(coded("FOLDER_EXISTS", a.dir.display().to_string()));
        }
        let parent = a.dir.parent().ok_or_else(|| coded("FOLDER", ""))?;
        std::fs::create_dir_all(parent).map_err(|e| coded("FOLDER", e.to_string()))?;
        let mut cmd = command()?;
        cmd.args(["clone", "--progress", "-c", "core.longpaths=true"]).envs(a.env.iter().cloned()).current_dir(parent);
        if a.shallow {
            cmd.args(["--depth", "1"]);
        }
        if let Some(b) = a.branch.filter(|b| !b.is_empty()) {
            cmd.arg(format!("--branch={b}"));
        }
        cmd.arg("--").arg(a.url).arg(a.dir).stdout(Stdio::null()).stderr(Stdio::piped());
        let job = Arc::new(Job::new()?);
        let mut child = cmd.spawn()?;
        job.assign(child.id())?;
        self.0.lock().unwrap().insert(id.into(), job);

        // O git redesenha a linha de progresso com \r.
        let (mut text, mut line, mut shown) = (String::new(), vec![], 0);
        if let Some(mut err) = child.stderr.take() {
            let mut buf = [0u8; 4096];
            while let Ok(n) = err.read(&mut buf) {
                if n == 0 {
                    break;
                }
                for &b in &buf[..n] {
                    if b != b'\r' && b != b'\n' {
                        line.push(b);
                        continue;
                    }
                    let l = String::from_utf8_lossy(&line).into_owned();
                    line.clear();
                    match percent(&l) {
                        Some(p) if p > shown => {
                            shown = p;
                            on_progress(p);
                        }
                        Some(_) => {}
                        None => text = format!("{text}{l}\n"),
                    }
                }
            }
            text.push_str(&String::from_utf8_lossy(&line));
        }
        let ok = child.wait()?.success();
        let cancelled = self.0.lock().unwrap().remove(id).is_none();
        if ok && !cancelled {
            return Ok(());
        }
        // Só existe porque nós criamos. O Windows pode demorar a soltar os arquivos do git encerrado.
        for _ in 0..20 {
            if std::fs::remove_dir_all(a.dir).is_ok() || !a.dir.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(150));
        }
        Err(if cancelled { coded("CANCELLED", "") } else { explain(&text) })
    }

    pub fn cancel(&self, id: &str) {
        if let Some(job) = self.0.lock().unwrap().remove(id) {
            job.kill();
        }
    }
}

/// Receber é quase todo o trabalho; montar os arquivos fica com o fim da barra.
fn percent(line: &str) -> Option<u32> {
    let (stage, rest) = line.trim().rsplit_once(": ").map_or((line, ""), |(s, r)| (s, r));
    let (from, size) = if line.contains("Receiving objects") {
        (0, 85)
    } else if line.contains("Resolving deltas") {
        (85, 10)
    } else if line.contains("Updating files") {
        (95, 5)
    } else {
        return (stage.contains("ing objects") || line.starts_with("Cloning into")).then_some(0);
    };
    let rest = if rest.is_empty() { line } else { rest };
    let n: u32 = rest.split('%').next()?.trim().rsplit(' ').next()?.parse().ok()?;
    Some(from + size * n.min(100) / 100)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progresso_e_pasta_existente() {
        assert_eq!(percent("Receiving objects:  50% (5/10), 1.2 MiB | 2.00 MiB/s"), Some(42));
        assert_eq!(percent("Resolving deltas: 100% (9/9), done."), Some(95));
        assert_eq!(percent("remote: Counting objects: 100% (9/9), done."), Some(0));
        assert_eq!(percent("fatal: repository not found"), None);

        let tmp = tempfile::tempdir().unwrap();
        let (src, dst) = (tmp.path().join("origem"), tmp.path().join("a b\\destino"));
        std::fs::create_dir(&src).unwrap();
        crate::git::init(src.to_str().unwrap()).unwrap();
        let url = src.to_str().unwrap();
        let args = || CloneArgs { url, dir: &dst, branch: None, shallow: false, env: &[] };
        Clones::default().run("1", args(), |_| {}).unwrap();
        assert!(dst.join(".git").is_dir());
        assert!(Clones::default().run("2", args(), |_| {}).unwrap_err().to_string().contains("FOLDER_EXISTS"));
        assert!(dst.join(".git").is_dir(), "não apaga o que já existia");
        let gone = tmp.path().join("novo");
        assert!(Clones::default().run("3", CloneArgs { url: "C:\\nao\\existe", dir: &gone, ..args() }, |_| {}).is_err());
        assert!(!gone.exists());
    }
}
