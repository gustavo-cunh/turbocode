//! Dia a dia no modo simples: situação do projeto, salvar e desfazer versões, descartar com cópia de
//! segurança, guardar para depois e histórico.

use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;
use ts_rs::TS;

use super::{diff_of, run, run_with, stage, status, status_and_dir, with_paths, with_paths_env, GitDiff, Side};
use crate::github::{coded, parse_slug};

const BACKUPS: &str = "refs/epm/descartes";
const KEEP_DAYS: i64 = 30;
/// Cópias de segurança são internas; não usam a identidade do usuário.
const INTERNAL: [&str; 4] = ["-c", "user.name=EditorProMax", "-c", "user.email=editorpromax@localhost"];

#[derive(Clone, Debug, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct Overview {
    pub is_repo: bool,
    /// Vazio quando não há linha de trabalho ativa (HEAD solto).
    pub line: String,
    pub changes: Vec<Change>,
    pub to_send: u32,
    pub to_receive: u32,
    /// A linha de trabalho já existe no GitHub.
    pub published: bool,
    /// Tem algum endereço remoto, do GitHub ou não.
    pub has_remote: bool,
    /// dono/projeto, se o remoto é do GitHub.
    pub slug: Option<String>,
    /// merge, revert, rebase ou vazio.
    pub operation: String,
    /// Título da última versão, se ainda pode ser desfeita.
    pub can_undo: Option<String>,
    pub has_versions: bool,
    pub email: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct Change {
    pub path: String,
    pub old_path: Option<String>,
    /// new, modified, removed, renamed ou conflict.
    pub kind: String,
}

pub fn overview(root: &str) -> Result<Overview> {
    let Some((st, dir)) = status_and_dir(root)? else { return Ok(Overview::default()) };
    let mut o = Overview {
        is_repo: true,
        line: if st.branch == "(detached)" { String::new() } else { st.branch.clone() },
        published: st.upstream.is_some(),
        to_receive: st.behind,
        operation: operation_in(&dir),
        ..Default::default()
    };
    for (list, staged) in [(&st.staged, true), (&st.unstaged, false)] {
        for c in list {
            let kind = match c.code.as_str() {
                "U" => "conflict",
                "?" | "A" | "C" => "new",
                "D" => "removed",
                "R" => "renamed",
                _ => "modified",
            };
            match o.changes.iter_mut().find(|x| x.path == c.path) {
                // Preparado e depois apagado do disco: para o usuário, sumiu.
                Some(x) if !staged && kind == "removed" => x.kind = kind.into(),
                Some(x) if x.kind == "removed" && kind == "new" => x.kind = "modified".into(),
                Some(_) => {}
                None => o.changes.push(Change { path: c.path.clone(), old_path: c.old_path.clone(), kind: kind.into() }),
            }
        }
    }
    o.changes.sort_by(|a, b| a.path.to_lowercase().cmp(&b.path.to_lowercase()));
    let config = run(root, &["config", "--get-regexp", r"^(remote\..*\.url|user\.email)$"]).unwrap_or_default();
    for l in config.lines() {
        let (key, value) = l.split_once(' ').unwrap_or((l, ""));
        match key {
            "user.email" => o.email = value.into(),
            _ => {
                o.has_remote = true;
                if key == "remote.origin.url" {
                    o.slug = parse_slug(value);
                }
            }
        }
    }
    if let Ok(last) = run(root, &["log", "-1", "--format=%P%x1f%s"]) {
        o.has_versions = true;
        let unsent = run(root, &["rev-list", "--count", "HEAD", "--not", "--remotes"])?.trim().parse().unwrap_or(0);
        o.to_send = if o.published { st.ahead } else { unsent };
        let (parents, title) = last.trim_end().split_once('\u{1f}').unwrap_or_default();
        if unsent > 0 && o.operation.is_empty() && !parents.contains(' ') {
            o.can_undo = Some(title.into());
        }
    }
    Ok(o)
}

pub(super) fn git_dir(root: &str) -> Result<std::path::PathBuf> {
    Ok(run(root, &["rev-parse", "--absolute-git-dir"])?.trim().into())
}

pub(super) fn operation(root: &str) -> Result<String> {
    Ok(operation_in(&git_dir(root)?))
}

fn operation_in(dir: &Path) -> String {
    let found = [("MERGE_HEAD", "merge"), ("REVERT_HEAD", "revert"), ("rebase-merge", "rebase"), ("rebase-apply", "rebase")];
    found.iter().find(|(f, _)| dir.join(f).exists()).map_or("", |(_, op)| op).into()
}

fn ensure_calm(root: &str) -> Result<()> {
    if operation(root)?.is_empty() && !status(root)?.unstaged.iter().any(|c| c.code == "U") {
        Ok(())
    } else {
        Err(coded("CONFLICT", ""))
    }
}

pub(super) fn has_versions(root: &str) -> bool {
    run(root, &["rev-parse", "--verify", "-q", "HEAD"]).is_ok()
}

/// No modo simples quem escolhe o que entra são as caixas de seleção, não o índice do git.
fn clear_index(root: &str) -> Result<()> {
    if has_versions(root) { run(root, &["reset", "-q"]) } else { run(root, &["read-tree", "--empty"]) }.map(drop)
}

pub fn save(root: &str, paths: &[String], title: &str, description: &str) -> Result<()> {
    if title.trim().is_empty() {
        return Err(coded("NO_TITLE", ""));
    }
    if paths.is_empty() {
        return Err(coded("NOTHING", ""));
    }
    ensure_calm(root)?;
    clear_index(root)?;
    stage(root, paths)?;
    super::commit(root, &format!("{}\n\n{}", title.trim(), description.trim()))
}

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct Message {
    pub title: String,
    pub description: String,
}

/// Desfaz a última versão que ainda não foi enviada. Os arquivos ficam como estão.
pub fn undo(root: &str) -> Result<Message> {
    ensure_calm(root)?;
    if overview(root)?.can_undo.is_none() {
        return Err(coded("ALREADY_SENT", ""));
    }
    let text = run(root, &["log", "-1", "--format=%s%x1f%b"])?;
    if run(root, &["rev-parse", "--verify", "-q", "HEAD~1"]).is_ok() {
        run(root, &["reset", "-q", "--mixed", "HEAD~1"])?;
    } else {
        run(root, &["update-ref", "-d", "HEAD"])?;
        clear_index(root)?;
    }
    let (title, description) = text.split_once('\u{1f}').unwrap_or((&text, ""));
    Ok(Message { title: title.trim().into(), description: description.trim().into() })
}

// --- descartar, com cópia de segurança ---

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct Backup {
    pub id: String,
    #[ts(type = "number")]
    pub at: i64,
    pub files: Vec<String>,
}

/// Guarda o estado atual dos arquivos num commit fora de qualquer linha de trabalho.
fn backup(root: &str, paths: &[String]) -> Result<()> {
    let index = git_dir(root)?.join(format!("epm-index-{}", uuid::Uuid::new_v4().simple()));
    let env = [("GIT_INDEX_FILE".to_string(), index.display().to_string())];
    let made = (|| {
        let head = has_versions(root);
        run_with(root, if head { &["read-tree", "HEAD"] } else { &["read-tree", "--empty"] }, None, &env)?;
        with_paths_env(root, &["add", "-A"], paths, &env)?;
        let tree = String::from_utf8(run_with(root, &["write-tree"], None, &env)?)?;
        // Nomes únicos mesmo em cópias no mesmo milissegundo.
        let parent = if head { "HEAD".into() } else { empty_commit(root)? };
        let commit = run(root, &[&INTERNAL[..], &["commit-tree", tree.trim(), "-p", &parent, "-m", "descarte"]].concat())?;
        let name = format!("{BACKUPS}/{}-{}", crate::now_ms(), &uuid::Uuid::new_v4().simple().to_string()[..6]);
        run(root, &["update-ref", &name, commit.trim()]).map(drop)
    })();
    let _ = std::fs::remove_file(&index);
    made
}

fn empty_commit(root: &str) -> Result<String> {
    let tree = String::from_utf8(run_with(root, &["mktree"], Some(""), &[])?)?;
    Ok(run(root, &[&INTERNAL[..], &["commit-tree", tree.trim(), "-m", "vazio"]].concat())?.trim().into())
}

pub fn discard_safely(root: &str, changes: &[ChangeRef]) -> Result<()> {
    ensure_calm(root)?;
    let all: Vec<String> = changes.iter().flat_map(|c| c.old_path.iter().chain([&c.path])).cloned().collect();
    // Renomeado: o caminho antigo volta e o novo sai.
    clear_index(root)?;
    let now = status(root)?.unstaged;
    let (new, tracked): (Vec<String>, Vec<String>) =
        all.into_iter().filter(|p| now.iter().any(|c| c.path == *p)).partition(|p| now.iter().any(|c| c.path == *p && c.code == "?"));
    if new.is_empty() && tracked.is_empty() {
        return Ok(());
    }
    backup(root, &[new.clone(), tracked.clone()].concat())?;
    if !tracked.is_empty() {
        with_paths(root, &["checkout", "-q"], &tracked)?;
    }
    for p in &new {
        crate::workspace::recycle(root, p)?;
    }
    Ok(())
}

#[derive(Clone, Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct ChangeRef {
    pub path: String,
    pub old_path: Option<String>,
}

/// Arquivos de um commit em relação ao pai, como (letra, caminho antigo, caminho).
fn files_of(root: &str, rev: &str) -> Result<Vec<Change>> {
    let args = ["show", "--first-parent", "-m", "-M", "--name-status", "--relative", "-z", "--format=", rev, "--"];
    let raw = run(root, &args)?;
    let mut parts = raw.split('\0').filter(|s| !s.is_empty());
    let mut out = vec![];
    while let Some(code) = parts.next() {
        let code = code.trim();
        let (kind, two) = match code.chars().next() {
            Some('A') => ("new", false),
            Some('D') => ("removed", false),
            Some('R') => ("renamed", true),
            Some('C') => ("new", true),
            _ => ("modified", false),
        };
        let old = if two { parts.next().map(String::from) } else { None };
        let Some(path) = parts.next() else { break };
        out.push(Change { path: path.into(), old_path: old.filter(|_| kind == "renamed"), kind: kind.into() });
    }
    Ok(out)
}

pub fn backups(root: &str) -> Result<Vec<Backup>> {
    let refs = run(root, &["for-each-ref", "--sort=-refname", "--format=%(refname)", BACKUPS])?;
    let mut out = vec![];
    for id in refs.lines() {
        let at: i64 = id.rsplit('/').next().and_then(|n| n.split('-').next()).and_then(|n| n.parse().ok()).unwrap_or(0);
        if crate::now_ms() - at > KEEP_DAYS * 86_400_000 {
            run(root, &["update-ref", "-d", id])?;
            continue;
        }
        out.push(Backup { id: id.into(), at, files: files_of(root, id)?.into_iter().map(|c| c.path).collect() });
    }
    Ok(out)
}

pub fn restore_backup(root: &str, id: &str) -> Result<()> {
    if !id.starts_with(BACKUPS) {
        return Err(anyhow!("cópia inválida"));
    }
    let files = files_of(root, id)?;
    let now = status(root)?;
    // O que estiver no lugar agora também ganha uma cópia antes de ser trocado.
    let touched: Vec<String> = files
        .iter()
        .flat_map(|c| c.old_path.iter().chain([&c.path]))
        .filter(|p| now.unstaged.iter().chain(&now.staged).any(|x| x.path == **p))
        .cloned()
        .collect();
    if !touched.is_empty() {
        backup(root, &touched)?;
    }
    let (gone, back): (Vec<_>, Vec<_>) = files.into_iter().partition(|c| c.kind == "removed");
    if !back.is_empty() {
        let paths: Vec<String> = back.iter().map(|c| c.path.clone()).collect();
        with_paths(root, &["restore", "--worktree", &format!("--source={id}")], &paths)?;
    }
    for p in gone.iter().map(|c| &c.path).chain(back.iter().filter_map(|c| c.old_path.as_ref())) {
        if crate::workspace::resolve(root, p)?.exists() {
            crate::workspace::recycle(root, p)?;
        }
    }
    run(root, &["update-ref", "-d", id]).map(drop)
}

// --- guardar para depois ---

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct Kept {
    pub id: String,
    #[ts(type = "number")]
    pub at: i64,
    pub text: String,
}

pub fn keep(root: &str) -> Result<()> {
    ensure_calm(root)?;
    if !has_versions(root) {
        return Err(coded("NO_VERSIONS", ""));
    }
    let line = status(root)?.branch;
    let mut args: Vec<&str> = if run(root, &["config", "user.email"]).is_ok() { vec![] } else { INTERNAL.to_vec() };
    let text = format!("Guardado em {line}");
    args.extend(["stash", "push", "-q", "--include-untracked", "-m", &text]);
    run(root, &args).map(drop)
}

pub fn kept(root: &str) -> Result<Vec<Kept>> {
    let raw = run(root, &["stash", "list", "--format=%gd%x1f%at%x1f%gs"])?;
    let one = |l: &str| {
        let mut f = l.split('\u{1f}');
        let (id, at, text) = (f.next()?, f.next()?.parse::<i64>().ok()?, f.next()?);
        // O git prefixa com "On linha: ".
        let text = text.split_once(": ").map_or(text, |(_, t)| t);
        Some(Kept { id: id.into(), at: at * 1000, text: text.into() })
    };
    Ok(raw.lines().filter_map(one).collect())
}

pub fn restore_kept(root: &str, id: &str) -> Result<()> {
    if !kept(root)?.iter().any(|k| k.id == id) {
        return Err(anyhow!("não está mais guardado"));
    }
    ensure_calm(root)?;
    let commit = run(root, &["rev-parse", id])?;
    let popped = run(root, &["stash", "pop", "-q", id]);
    if popped.is_err() && status(root)?.unstaged.iter().any(|c| c.code == "U") {
        mark_kept(root, commit.trim());
        return Err(coded("CONFLICT", ""));
    }
    popped.map(drop)
}

const KEPT_MARK: &str = "epm-guardado";

/// Ao se chocar, o git mantém o item guardado. Anota qual é, para tirá-lo da lista quando tudo se resolver.
pub(super) fn mark_kept(root: &str, commit: &str) {
    if let Ok(dir) = git_dir(root) {
        let _ = std::fs::write(dir.join(KEPT_MARK), commit);
    }
}

/// O conteúdo já voltou para os arquivos: o item sai da lista e vira cópia de segurança.
pub(super) fn retire_kept(root: &str) -> Result<()> {
    let mark = git_dir(root)?.join(KEPT_MARK);
    let Ok(commit) = std::fs::read_to_string(&mark) else { return Ok(()) };
    let list = run(root, &["stash", "list", "--format=%H"])?;
    if let Some(i) = list.lines().position(|l| l == commit) {
        run(root, &["update-ref", &format!("{BACKUPS}/{}-stash", crate::now_ms()), &commit])?;
        run(root, &["stash", "drop", "-q", &format!("stash@{{{i}}}")])?;
    }
    Ok(std::fs::remove_file(mark)?)
}

// --- histórico ---

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct Version {
    pub id: String,
    pub author: String,
    #[ts(type = "number")]
    pub at: i64,
    pub title: String,
    pub description: String,
    pub sent: bool,
}

pub fn history(root: &str, skip: u32) -> Result<Vec<Version>> {
    if !has_versions(root) {
        return Ok(vec![]);
    }
    let unsent = run(root, &["rev-list", "HEAD", "--not", "--remotes"])?;
    let skip = format!("--skip={skip}");
    let raw = run(root, &["log", "-n", "60", &skip, "--format=%H%x1f%an%x1f%at%x1f%s%x1f%b%x1e"])?;
    let one = |r: &str| {
        let f: Vec<&str> = r.trim_start().split('\u{1f}').collect();
        let [id, author, at, title, description] = f[..] else { return None };
        Some(Version {
            id: id.into(),
            author: author.into(),
            at: at.parse::<i64>().ok()? * 1000,
            title: title.into(),
            description: description.trim().into(),
            sent: !unsent.lines().any(|u| u == id),
        })
    };
    Ok(raw.split('\u{1e}').filter_map(one).collect())
}

fn check_rev(id: &str) -> Result<()> {
    if id.len() >= 7 && id.chars().all(|c| c.is_ascii_hexdigit()) { Ok(()) } else { Err(anyhow!("versão inválida")) }
}

pub fn version_files(root: &str, id: &str) -> Result<Vec<Change>> {
    check_rev(id)?;
    files_of(root, id)
}

pub fn version_diff(root: &str, id: &str, path: &str, old_path: Option<&str>) -> Result<GitDiff> {
    check_rev(id)?;
    let before = format!("{id}^:./{}", old_path.unwrap_or(path));
    diff_of(root, path, Side::Git(&before), Side::Git(&format!("{id}:./{path}")))
}

/// O que mudou num arquivo desde a última versão.
pub fn change_diff(root: &str, path: &str, old_path: Option<&str>) -> Result<GitDiff> {
    diff_of(root, path, Side::Git(&format!("HEAD:./{}", old_path.unwrap_or(path))), Side::Disk)
}

/// Deixa os arquivos como estavam numa versão antiga, criando uma versão nova. O histórico não muda.
pub fn go_back(root: &str, id: &str) -> Result<()> {
    check_rev(id)?;
    ensure_calm(root)?;
    let st = status(root)?;
    if !st.staged.is_empty() || !st.unstaged.is_empty() {
        return Err(coded("DIRTY", ""));
    }
    let title = run(root, &["log", "-1", "--format=%s", id])?;
    run(root, &["restore", &format!("--source={id}"), "--staged", "--worktree", "--", ":/"])?;
    if run(root, &["diff", "--cached", "--quiet"]).is_ok() {
        return Err(coded("SAME_VERSION", ""));
    }
    let made = super::commit(root, &format!("Volta à versão \"{}\"", title.trim()));
    if made.is_err() {
        run(root, &["reset", "-q", "--hard", "HEAD"])?;
    }
    made
}

/// Regras para o que não deve ir para o GitHub, quando a pasta ainda não tem nenhuma.
const IGNORE: &str = "# Criado pelo EditorProMax: estes arquivos ficam só no seu computador\r\n\
node_modules/\r\ndist/\r\nbuild/\r\ntarget/\r\n__pycache__/\r\n.venv/\r\nvenv/\r\n\
.env\r\n.env.*\r\n!.env.example\r\n*.pem\r\n*.key\r\n*.pfx\r\n*.log\r\nThumbs.db\r\ndesktop.ini\r\n";

/// Prepara uma pasta comum para ser publicada: cria o controle de versões e a primeira versão.
pub fn prepare(root: &str, identity: (&str, &str)) -> Result<()> {
    if !status(root)?.is_repo {
        run(root, &["init", "-q", "-b", "main"])?;
    }
    set_identity(root, identity)?;
    if has_versions(root) {
        return Ok(());
    }
    let ignore = Path::new(root).join(".gitignore");
    if !ignore.exists() {
        std::fs::write(&ignore, IGNORE)?;
    }
    run(root, &["add", "-A"])?;
    super::commit(root, "Primeira versão")
}

/// Só neste projeto: o .gitconfig do usuário não muda.
pub fn set_identity(root: &str, (name, email): (&str, &str)) -> Result<()> {
    run(root, &["config", "--local", "user.name", name])?;
    run(root, &["config", "--local", "user.email", email]).map(drop)
}
