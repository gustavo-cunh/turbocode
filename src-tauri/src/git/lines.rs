//! Linhas de trabalho (branches), sincronização com o GitHub e mudanças que se chocam (conflitos).

use anyhow::{anyhow, Result};
use serde::Serialize;
use ts_rs::TS;

use super::versions::{git_dir, has_versions, keep, mark_kept, operation, retire_kept};
use super::{branches, diff_of, run, run_with, status, with_paths, GitDiff, Side};
use crate::github::coded;

type Env = [(String, String)];

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct Lines {
    pub current: String,
    pub local: Vec<String>,
    /// Existem no GitHub e ainda não aqui, sem o prefixo do remoto.
    pub remote: Vec<String>,
}

pub fn lines(root: &str) -> Result<Lines> {
    let b = branches(root)?;
    let remote = b.remote.iter().filter_map(|r| r.strip_prefix("origin/"));
    let remote = remote.filter(|r| !b.local.iter().any(|l| l == r)).map(String::from).collect();
    Ok(Lines { current: b.current, remote, local: b.local })
}

/// Nome válido a partir do que a pessoa digitou: "Tela de login!" vira "tela-de-login".
pub fn line_name(text: &str) -> String {
    let plain = |c: char| match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        c if c.is_ascii_alphanumeric() || "/_.".contains(c) => c,
        _ => '-',
    };
    let raw: String = text.trim().to_lowercase().chars().map(plain).collect();
    let words: Vec<&str> = raw.split('-').filter(|w| !w.is_empty()).collect();
    words.join("-").replace("..", ".").trim_matches(['/', '.', '-']).to_string()
}

/// Troca ou cria. `set_aside` guarda as alterações antes; sem ele, elas vão junto.
pub fn change_line(root: &str, name: &str, create: bool, set_aside: bool) -> Result<String> {
    let name = if create { line_name(name) } else { name.to_string() };
    if name.is_empty() || name.starts_with('-') {
        return Err(coded("BAD_NAME", ""));
    }
    if !operation(root)?.is_empty() {
        return Err(coded("CONFLICT", ""));
    }
    let b = branches(root)?;
    let exists = b.local.contains(&name);
    if create && exists {
        return Err(coded("LINE_EXISTS", &name));
    }
    if set_aside {
        keep(root)?;
    }
    if create {
        run(root, &["switch", "-q", "-c", &name])?;
    } else if exists {
        run(root, &["switch", "-q", &name])?;
    } else {
        run(root, &["switch", "-q", "--track", &format!("origin/{name}")])?;
    }
    Ok(name)
}

/// Apaga uma linha de trabalho deste computador. Sem `force`, o git recusa se houver versões só nela.
pub fn delete_line(root: &str, name: &str, force: bool) -> Result<()> {
    if name.starts_with('-') {
        return Err(coded("BAD_NAME", ""));
    }
    run(root, &["branch", if force { "-D" } else { "-d" }, name]).map(drop)
}

/// Traz outra linha de trabalho para a atual.
pub fn join(root: &str, other: &str) -> Result<()> {
    let b = branches(root)?;
    let source = if b.local.iter().any(|l| l == other) { other.to_string() } else { format!("origin/{other}") };
    if source.starts_with('-') {
        return Err(coded("BAD_NAME", ""));
    }
    run(root, &["merge", "--no-edit", "--autostash", &source])?;
    after_autostash(root)
}

// --- GitHub ---

pub fn fetch(root: &str, env: &Env) -> Result<()> {
    run_with(root, &["fetch", "-q", "--prune", "origin"], None, env).map(drop)
}

/// Busca e junta as novidades. Alterações não salvas são guardadas e devolvidas no fim.
/// `rebase` (modo avançado) refaz as versões locais por cima das novidades, sem versão de junção.
pub fn update(root: &str, env: &Env, rebase: bool) -> Result<()> {
    if !operation(root)?.is_empty() {
        return Err(coded("CONFLICT", ""));
    }
    fetch(root, env)?;
    let st = status(root)?;
    if st.upstream.is_none() || st.behind == 0 {
        return Ok(());
    }
    let how: &[&str] = if rebase { &["rebase"] } else { &["merge", "--no-edit"] };
    run(root, &[how, &["--autostash", "@{upstream}"]].concat())?;
    after_autostash(root)
}

/// A junção deu certo, mas as alterações guardadas se chocaram com as novidades.
fn after_autostash(root: &str) -> Result<()> {
    if status(root)?.unstaged.iter().any(|c| c.code == "U") {
        if operation(root)?.is_empty() {
            mark_kept(root, run(root, &["rev-parse", "stash@{0}"])?.trim());
        }
        return Err(coded("CONFLICT", ""));
    }
    Ok(())
}

pub fn send(root: &str, env: &Env) -> Result<()> {
    if !has_versions(root) {
        return Err(coded("NO_VERSIONS", ""));
    }
    if status(root)?.branch == "(detached)" {
        return Err(coded("NO_LINE", ""));
    }
    let published = status(root)?.upstream.is_some();
    let args: &[&str] = if published { &["push", "-q"] } else { &["push", "-q", "-u", "origin", "HEAD"] };
    run_with(root, args, None, env).map(drop)
}

// --- conflitos ---

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct Conflicts {
    /// De onde vem o outro lado: github, line, kept ou other.
    pub source: String,
    /// Nome da outra linha, quando `source` é line.
    pub name: String,
    /// Dá para cancelar e voltar ao que era antes.
    pub can_cancel: bool,
    pub files: Vec<ConflictFile>,
}

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct ConflictFile {
    pub path: String,
    /// Falso quando aquele lado apagou o arquivo.
    pub has_mine: bool,
    pub has_other: bool,
}

/// Estágios do git: 2 é o que estava aqui, 3 é o que chega. Ao devolver alterações guardadas e no rebase é o
/// inverso: o que chega é o trabalho do usuário.
fn stages(operation: &str) -> (&'static str, &'static str) {
    if matches!(operation, "" | "rebase") { ("3", "2") } else { ("2", "3") }
}

pub fn conflicts(root: &str) -> Result<Conflicts> {
    let raw = run(root, &["ls-files", "-u", "-z"])?;
    let op = operation(root)?;
    let message = std::fs::read_to_string(git_dir(root)?.join("MERGE_MSG")).unwrap_or_default();
    let first = message.lines().next().unwrap_or_default();
    let quoted = first.split('\'').nth(1).unwrap_or_default();
    let (source, name) = match op.as_str() {
        "" => ("kept", ""),
        "merge" if first.contains("remote-tracking") || first.contains(" of ") => ("github", ""),
        "merge" if !quoted.is_empty() => ("line", quoted),
        "rebase" => ("github", ""),
        _ => ("other", ""),
    };
    let (mine, other) = stages(&op);
    let mut files: Vec<ConflictFile> = vec![];
    for entry in raw.split('\0').filter(|e| !e.is_empty()) {
        let Some((meta, path)) = entry.split_once('\t') else { continue };
        let stage = meta.rsplit(' ').next().unwrap_or_default();
        if files.last().is_none_or(|f| f.path != path) {
            files.push(ConflictFile { path: path.into(), has_mine: false, has_other: false });
        }
        let f = files.last_mut().expect("acabou de entrar");
        f.has_mine |= stage == mine;
        f.has_other |= stage == other;
    }
    Ok(Conflicts { source: source.into(), name: name.into(), can_cancel: !op.is_empty(), files })
}

pub fn conflict_diff(root: &str, path: &str) -> Result<GitDiff> {
    let (mine, other) = stages(&operation(root)?);
    diff_of(root, path, Side::Git(&format!(":{mine}:./{path}")), Side::Git(&format!(":{other}:./{path}")))
}

/// `how`: mine, other ou manual (o arquivo em disco, já editado).
pub fn resolve_conflict(root: &str, path: &str, how: &str) -> Result<()> {
    let c = conflicts(root)?;
    let f = c.files.iter().find(|f| f.path == path).ok_or_else(|| anyhow!("{path} já foi resolvido"))?;
    let only = [path.to_string()];
    let (mine, _) = stages(&operation(root)?);
    let (exists, stage) = match how {
        "mine" => (f.has_mine, mine),
        "other" => (f.has_other, if mine == "2" { "3" } else { "2" }),
        _ => {
            let file = crate::workspace::resolve(root, path)?;
            let text = std::fs::read(&file).unwrap_or_default();
            if text.split(|b| *b == b'\n').any(|l| l.starts_with(b"<<<<<<< ") || l.starts_with(b">>>>>>> ")) {
                return Err(coded("MARKERS", path));
            }
            return with_paths(root, &["add", "-A"], &only);
        }
    };
    if !exists {
        return with_paths(root, &["rm", "-q", "--ignore-unmatch"], &only);
    }
    with_paths(root, &["checkout", "-q", if stage == "2" { "--ours" } else { "--theirs" }], &only)?;
    with_paths(root, &["add", "-A"], &only)
}

pub fn conclude(root: &str) -> Result<()> {
    if !conflicts(root)?.files.is_empty() {
        return Err(coded("CONFLICT", ""));
    }
    match operation(root)?.as_str() {
        // As alterações guardadas voltam a ser alterações comuns, não salvas.
        "" => run(root, &["reset", "-q"]).and_then(|r| retire_kept(root).map(|_| r)),
        "rebase" => run(root, &["-c", "core.editor=true", "rebase", "--continue"]),
        _ => run(root, &["commit", "-q", "--no-edit"]),
    }
    .map(drop)?;
    after_autostash(root)
}

pub fn cancel_join(root: &str) -> Result<()> {
    match operation(root)?.as_str() {
        "" => Err(anyhow!("não há nada para cancelar")),
        op => run(root, &[op, "--abort"]).map(drop),
    }
}
