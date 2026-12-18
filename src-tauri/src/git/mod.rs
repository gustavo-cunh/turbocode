//! Source control via `git.exe`: respeita hooks, credenciais, SSH, assinatura e autocrlf do usuário.

use anyhow::{anyhow, bail, Result};
use serde::Serialize;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use ts_rs::TS;

use crate::agents::CREATE_NO_WINDOW;

#[derive(Clone, Debug, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct GitStatus {
    pub is_repo: bool,
    pub branch: String,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub staged: Vec<GitChange>,
    pub unstaged: Vec<GitChange>,
}

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct GitChange {
    pub path: String,
    pub old_path: Option<String>,
    /// Letra do git: M, A, D, R, C, U (conflito) ou ? (novo).
    pub code: String,
}

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct GitDiff {
    pub original: String,
    pub modified: String,
}

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct GitBranches {
    pub current: String,
    pub local: Vec<String>,
    pub remote: Vec<String>,
}

fn run_bytes(root: &str, args: &[&str], stdin: Option<&str>) -> Result<Vec<u8>> {
    let mut child = Command::new("git")
        .args(["-c", "core.quotepath=false", "-c", "core.longpaths=true"])
        .args(args)
        .current_dir(root)
        // Sem terminal para digitar senha: falha com mensagem em vez de travar.
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|_| anyhow!("git não encontrado. Instale com: winget install Git.Git"))?;
    if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
        pipe.write_all(text.as_bytes())?;
    }
    let out = child.wait_with_output()?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let err = if err.trim().is_empty() { String::from_utf8_lossy(&out.stdout) } else { err };
        bail!("{}", err.trim());
    }
    Ok(out.stdout)
}

fn run(root: &str, args: &[&str]) -> Result<String> {
    Ok(String::from_utf8_lossy(&run_bytes(root, args, None)?).into_owned())
}

pub fn status(root: &str) -> Result<GitStatus> {
    // Só vale se a pasta do projeto é a raiz do repositório ou está dentro de um.
    if run(root, &["rev-parse", "--is-inside-work-tree"]).is_err() {
        return Ok(GitStatus::default());
    }
    // `.` e relativo à pasta atual: funciona quando a aba é um subdiretório do repositório.
    let prefix = run(root, &["rev-parse", "--show-prefix"])?.trim().to_string();
    let raw = run(root, &["status", "--porcelain=v2", "--branch", "-z", "--untracked-files=all", "--", "."])?;
    Ok(parse_status(&raw, &prefix))
}

fn parse_status(raw: &str, prefix: &str) -> GitStatus {
    let mut s = GitStatus { is_repo: true, ..Default::default() };
    let rel = |p: &str| p.strip_prefix(prefix).unwrap_or(p).to_string();
    let mut parts = raw.split('\0');
    while let Some(l) = parts.next() {
        let Some((kind, rest)) = l.split_once(' ') else { continue };
        match kind {
            "#" => {
                if let Some(b) = rest.strip_prefix("branch.head ") {
                    s.branch = b.into();
                } else if let Some(u) = rest.strip_prefix("branch.upstream ") {
                    s.upstream = Some(u.into());
                } else if let Some((a, b)) = rest.strip_prefix("branch.ab ").and_then(|ab| ab.split_once(' ')) {
                    s.ahead = a.trim_start_matches('+').parse().unwrap_or(0);
                    s.behind = b.trim_start_matches('-').parse().unwrap_or(0);
                }
            }
            "?" => s.unstaged.push(GitChange { path: rel(rest), old_path: None, code: "?".into() }),
            "u" => {
                let path = rest.splitn(10, ' ').last().unwrap_or_default();
                s.unstaged.push(GitChange { path: rel(path), old_path: None, code: "U".into() });
            }
            "1" | "2" => {
                let fields = if kind == "1" { 8 } else { 9 };
                let path = rest.splitn(fields, ' ').last().unwrap_or_default();
                let old_path = (kind == "2").then(|| parts.next().map(rel)).flatten();
                let mut xy = rest.chars();
                let (x, y) = (xy.next().unwrap_or('.'), xy.next().unwrap_or('.'));
                for (code, list) in [(x, &mut s.staged), (y, &mut s.unstaged)] {
                    if code != '.' {
                        list.push(GitChange { path: rel(path), old_path: old_path.clone(), code: code.into() });
                    }
                }
            }
            _ => {}
        }
    }
    s
}

pub fn init(root: &str) -> Result<()> {
    run(root, &["init"]).map(drop)
}

/// Caminhos por stdin: sem limite de tamanho da linha de comando e sem interpretar curingas.
fn with_paths(root: &str, args: &[&str], paths: &[String]) -> Result<()> {
    let mut all = vec!["--literal-pathspecs"];
    all.extend(args);
    all.extend(["--pathspec-from-file=-", "--pathspec-file-nul"]);
    run_bytes(root, &all, Some(&paths.join("\0"))).map(drop)
}

pub fn stage(root: &str, paths: &[String]) -> Result<()> {
    with_paths(root, &["add", "-A"], paths)
}

fn has_head(root: &str) -> bool {
    run(root, &["rev-parse", "--verify", "-q", "HEAD"]).is_ok()
}

pub fn unstage(root: &str, paths: &[String]) -> Result<()> {
    if has_head(root) {
        with_paths(root, &["reset", "-q"], paths)
    } else {
        with_paths(root, &["rm", "-q", "--cached", "-r"], paths)
    }
}

/// Descarta alterações de um arquivo. Arquivo novo vai para a Lixeira.
pub fn discard(root: &str, path: &str, untracked: bool) -> Result<()> {
    if untracked {
        return crate::workspace::recycle(root, path);
    }
    with_paths(root, &["checkout", "-q"], &[path.to_string()])
}

pub fn commit(root: &str, message: &str) -> Result<()> {
    if message.trim().is_empty() {
        bail!("escreva a mensagem do commit");
    }
    run_bytes(root, &["commit", "-F", "-"], Some(message)).map(drop)
}

pub fn diff(root: &str, path: &str, old_path: Option<&str>, staged: bool) -> Result<GitDiff> {
    let show = |spec: String| run(root, &["show", "--textconv", &spec]).unwrap_or_default();
    let old = old_path.unwrap_or(path);
    let (original, modified) = if staged {
        (show(format!("HEAD:./{old}")), show(format!(":./{path}")))
    } else {
        let disk = match crate::workspace::read_file(root, path) {
            Ok(f) => f.text,
            Err(e) if crate::workspace::resolve(root, path)?.exists() => return Err(e),
            Err(_) => String::new(),
        };
        (show(format!(":./{path}")), disk)
    };
    if original.contains('\0') || modified.contains('\0') {
        bail!("{path} é binário");
    }
    Ok(GitDiff { original, modified })
}

pub fn branches(root: &str) -> Result<GitBranches> {
    let list = |r: &str| -> Result<Vec<String>> {
        Ok(run(root, &["for-each-ref", "--sort=-committerdate", "--format=%(refname:lstrip=2)", r])?
            .lines()
            .filter(|l| !l.ends_with("/HEAD"))
            .map(String::from)
            .collect())
    };
    Ok(GitBranches {
        current: run(root, &["branch", "--show-current"])?.trim().into(),
        local: list("refs/heads")?,
        remote: list("refs/remotes")?,
    })
}

pub fn switch(root: &str, branch: &str, create: bool) -> Result<()> {
    if branch.starts_with('-') {
        bail!("nome de branch inválido");
    }
    if create {
        run(root, &["switch", "-c", branch])
    } else if branches(root)?.local.iter().any(|b| b == branch) {
        run(root, &["switch", branch])
    } else {
        run(root, &["switch", "--track", branch])
    }
    .map(drop)
}

pub fn push(root: &str) -> Result<()> {
    if status(root)?.upstream.is_some() {
        run(root, &["push"]).map(drop)
    } else {
        run(root, &["push", "-u", "origin", "HEAD"]).map(drop)
    }
}

pub fn pull(root: &str) -> Result<()> {
    run(root, &["pull", "--ff-only"]).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ciclo_completo() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_str().unwrap();
        assert!(!status(root).unwrap().is_repo);
        init(root).unwrap();
        run(root, &["config", "user.name", "Teste"]).unwrap();
        run(root, &["config", "user.email", "teste@example.com"]).unwrap();
        run(root, &["config", "commit.gpgsign", "false"]).unwrap();
        run(root, &["config", "core.autocrlf", "false"]).unwrap();

        let name = "com espaço/ação [1].txt".to_string();
        crate::workspace::create(root, &name, false).unwrap();
        crate::workspace::write_file(root, &name, "a\r\n", None).unwrap();
        assert_eq!(status(root).unwrap().unstaged[0].path, name);
        stage(root, &[name.clone()]).unwrap();
        assert_eq!(status(root).unwrap().staged[0].code, "A");
        unstage(root, &[name.clone()]).unwrap();
        assert!(status(root).unwrap().staged.is_empty());
        stage(root, &[name.clone()]).unwrap();
        commit(root, "primeiro\n\ncorpo com \"aspas\"").unwrap();
        assert!(status(root).unwrap().unstaged.is_empty());

        crate::workspace::write_file(root, &name, "b\r\n", None).unwrap();
        let d = diff(root, &name, None, false).unwrap();
        assert_eq!((d.original.as_str(), d.modified.as_str()), ("a\r\n", "b\r\n"));
        let sub = format!("{root}\\com espaço");
        assert_eq!(status(&sub).unwrap().unstaged[0].path, "ação [1].txt");
        discard(root, &name, false).unwrap();
        assert!(status(root).unwrap().unstaged.is_empty());

        run(root, &["mv", &name, "novo.txt"]).unwrap();
        let s = status(root).unwrap();
        assert_eq!((s.staged[0].code.as_str(), s.staged[0].old_path.as_deref()), ("R", Some(name.as_str())));
        commit(root, "renomeia").unwrap();

        switch(root, "teste", true).unwrap();
        let b = branches(root).unwrap();
        assert_eq!((b.current.as_str(), b.local.len()), ("teste", 2));
    }
}
