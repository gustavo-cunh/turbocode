//! Source control via `git.exe`: respeita hooks, credenciais, SSH, assinatura e autocrlf do usuário.

#[cfg(test)]
mod tests;

pub mod clone;
pub mod credentials;
pub mod lines;
pub mod versions;

use anyhow::{bail, Result};
use base64::Engine;
use serde::Serialize;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use ts_rs::TS;

use crate::agents::CREATE_NO_WINDOW;
use crate::github::coded;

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
    /// Nas imagens, os dois lados são endereços `data:` (vazio = não existe daquele lado).
    pub image: bool,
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

/// Onde está o git. Procura de novo enquanto não achar: ele pode ser instalado com o app aberto.
pub fn find_git() -> Option<PathBuf> {
    static FOUND: Mutex<Option<PathBuf>> = Mutex::new(None);
    let mut found = FOUND.lock().unwrap();
    if found.is_none() {
        *found = crate::agents::find("git");
    }
    found.clone()
}

fn command() -> Result<Command> {
    let mut cmd = Command::new(find_git().ok_or_else(|| coded("NO_GIT", ""))?);
    cmd.args(["-c", "core.quotepath=false", "-c", "core.longpaths=true"])
        // Sem terminal para digitar senha: falha com mensagem em vez de travar.
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        // Mensagens em inglês, que `explain` reconhece.
        .env("LC_ALL", "C.UTF-8")
        .creation_flags(CREATE_NO_WINDOW);
    Ok(cmd)
}

/// Transforma a saída do git num erro que a interface sabe explicar. O texto original vai no detalhe.
fn explain(text: &str) -> anyhow::Error {
    const KNOWN: &[(&str, &str)] = &[
        ("CONFLICT (", "CONFLICT"),
        ("fix conflicts", "CONFLICT"),
        ("unmerged files", "CONFLICT"),
        ("needs merge", "CONFLICT"),
        ("GH013", "SECRET"),
        ("push protection", "SECRET"),
        ("GH001", "BIG_FILE"),
        ("GH006", "PROTECTED"),
        ("protected branch", "PROTECTED"),
        ("without `workflow` scope", "WORKFLOW"),
        ("SAML SSO", "SSO"),
        ("fetch first", "REJECTED"),
        ("non-fast-forward", "REJECTED"),
        ("Could not resolve host", "OFFLINE"),
        ("Failed to connect", "OFFLINE"),
        ("Connection was reset", "OFFLINE"),
        ("Authentication failed", "AUTH"),
        ("could not read Username", "AUTH"),
        ("could not read Password", "AUTH"),
        ("credential helper", "AUTH"),
        ("Repository not found", "NOT_FOUND"),
        ("returned error: 403", "FORBIDDEN"),
        ("would be overwritten", "OVERWRITE"),
        ("index.lock", "BUSY"),
        ("dubious ownership", "OWNERSHIP"),
        ("not fully merged", "NOT_MERGED"),
        ("tell me who you are", "IDENTITY"),
        ("auto-detect email", "IDENTITY"),
        ("empty ident", "IDENTITY"),
        ("unrelated histories", "UNRELATED"),
        ("Filename too long", "LONG_PATH"),
        ("No space left", "DISK"),
        ("nothing to commit", "NOTHING"),
        ("no changes added to commit", "NOTHING"),
        ("Remote branch", "NO_BRANCH"),
    ];
    coded(KNOWN.iter().find(|(t, _)| text.contains(t)).map_or("GIT", |(_, c)| c), text)
}

fn run_with(root: &str, args: &[&str], stdin: Option<&str>, env: &[(String, String)]) -> Result<Vec<u8>> {
    let mut child = command()?
        .args(args)
        .current_dir(root)
        .envs(env.iter().cloned())
        .stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
        pipe.write_all(text.as_bytes())?;
    }
    let out = child.wait_with_output()?;
    if !out.status.success() {
        let text = [&out.stderr, &out.stdout].map(|b| String::from_utf8_lossy(b).trim().to_string()).join("\n");
        return Err(explain(text.trim()));
    }
    Ok(out.stdout)
}

fn run(root: &str, args: &[&str]) -> Result<String> {
    Ok(String::from_utf8_lossy(&run_with(root, args, None, &[])?).into_owned())
}

pub fn status(root: &str) -> Result<GitStatus> {
    Ok(status_and_dir(root)?.map(|(s, _)| s).unwrap_or_default())
}

/// Situação e pasta `.git`. `None` = a pasta não está num repositório.
fn status_and_dir(root: &str) -> Result<Option<(GitStatus, PathBuf)>> {
    let info = match run(root, &["rev-parse", "--absolute-git-dir", "--is-inside-work-tree", "--show-prefix"]) {
        Ok(info) => info,
        Err(e) if ["@NO_GIT", "@OWNERSHIP"].iter().any(|c| e.to_string().starts_with(c)) => return Err(e),
        Err(_) => return Ok(None),
    };
    let mut info = info.lines();
    let (dir, inside, prefix) = (info.next(), info.next(), info.next().unwrap_or_default());
    let Some(dir) = dir.filter(|_| inside == Some("true")) else { return Ok(None) };
    // `.` é relativo à pasta atual: funciona quando a aba é um subdiretório do repositório.
    let raw = run(root, &["status", "--porcelain=v2", "--branch", "-z", "--untracked-files=all", "--", "."])?;
    Ok(Some((parse_status(&raw, prefix), dir.into())))
}

fn parse_status(raw: &str, prefix: &str) -> GitStatus {
    let mut s = GitStatus { is_repo: true, ..Default::default() };
    let mut compared = false;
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
                    compared = true;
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
    // Configurado, mas ainda não existe no remoto (projeto vazio ou linha apagada lá).
    if !compared {
        s.upstream = None;
    }
    s
}

pub fn init(root: &str) -> Result<()> {
    run(root, &["init"]).map(drop)
}

/// Caminhos por stdin: sem limite de tamanho da linha de comando e sem interpretar curingas.
fn with_paths(root: &str, args: &[&str], paths: &[String]) -> Result<()> {
    with_paths_env(root, args, paths, &[])
}

fn with_paths_env(root: &str, args: &[&str], paths: &[String], env: &[(String, String)]) -> Result<()> {
    let mut all = vec!["--literal-pathspecs"];
    all.extend(args);
    all.extend(["--pathspec-from-file=-", "--pathspec-file-nul"]);
    run_with(root, &all, Some(&paths.join("\0")), env).map(drop)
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
    run_with(root, &["commit", "-q", "-F", "-"], Some(message), &[]).map(drop)
}

pub fn diff(root: &str, path: &str, old_path: Option<&str>, staged: bool) -> Result<GitDiff> {
    let index = format!(":./{path}");
    if staged {
        diff_of(root, path, Side::Git(&format!("HEAD:./{}", old_path.unwrap_or(path))), Side::Git(&index))
    } else {
        diff_of(root, path, Side::Git(&index), Side::Disk)
    }
}

/// Um lado da comparação: um objeto do git (`HEAD:./arquivo`) ou o arquivo em disco.
enum Side<'a> {
    Git(&'a str),
    Disk,
}

const MAX_DIFF: usize = 10 * 1024 * 1024;

fn diff_of(root: &str, path: &str, before: Side, after: Side) -> Result<GitDiff> {
    let load = |side: Side| -> Result<Vec<u8>> {
        let bytes = match side {
            // Falha = o arquivo não existe daquele lado.
            Side::Git(spec) => run_with(root, &["show", "--textconv", spec], None, &[]).unwrap_or_default(),
            Side::Disk => match crate::workspace::resolve(root, path)? {
                p if p.is_file() => std::fs::read(p)?,
                _ => vec![],
            },
        };
        if bytes.len() > MAX_DIFF { Err(coded("BIG_DIFF", path)) } else { Ok(bytes) }
    };
    let (a, b) = (load(before)?, load(after)?);
    let ext = path.rsplit('.').next().unwrap_or_default().to_lowercase();
    let mime = match ext.as_str() {
        "png" | "gif" | "webp" | "bmp" | "avif" => ext.as_str(),
        "jpg" | "jpeg" => "jpeg",
        "ico" => "x-icon",
        _ => "",
    };
    if !mime.is_empty() {
        let url = |b: Vec<u8>| match b.is_empty() {
            true => String::new(),
            false => format!("data:image/{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(b)),
        };
        return Ok(GitDiff { image: true, original: url(a), modified: url(b) });
    }
    let text = |b: Vec<u8>| String::from_utf8(b).ok().filter(|t| !t.contains('\0')).ok_or_else(|| coded("BINARY", path));
    Ok(GitDiff { image: false, original: text(a)?, modified: text(b)? })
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

pub fn add_remote(root: &str, name: &str, url: &str) -> Result<()> {
    run(root, &["remote", "add", name, url]).map(drop)
}

/// O projeto remoto já tem alguma linha de trabalho.
pub fn has_remote_lines(dir: &str, url: &str, env: &[(String, String)]) -> bool {
    run_with(dir, &["ls-remote", "--heads", url], None, env).is_ok_and(|out| !out.is_empty())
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

#[cfg(test)]
mod basic_tests {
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
