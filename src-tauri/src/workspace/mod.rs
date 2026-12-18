//! Abas de projeto e acesso aos arquivos delas. Todo caminho vindo da interface é relativo
//! à pasta do projeto e não pode sair dela.

pub mod history;

use anyhow::{bail, ensure, Context, Result};
use ignore::WalkBuilder;
use regex::RegexBuilder;
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;
use ts_rs::TS;

const MAX_FILE: u64 = 10 * 1024 * 1024;
const MAX_HITS: usize = 500;

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct Workspace {
    pub id: String,
    pub path: String,
    pub name: String,
    /// JSON da interface (painéis, arquivos abertos); opaco para o backend.
    pub ui_state: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct SessionRecord {
    pub id: String,
    pub workspace_id: String,
    pub agent_id: String,
    pub profile_id: Option<String>,
    pub shell: String,
    pub title: String,
    /// Id da conversa na própria CLI, quando conhecido; permite retomar.
    pub native_id: Option<String>,
    #[ts(type = "number")]
    pub created_at: i64,
    /// Aberta como chat; se não, num terminal.
    pub chat: bool,
}

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct FileEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
}

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct FileContent {
    pub text: String,
    #[ts(type = "number")]
    pub mtime: i64,
}

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct SearchHit {
    pub path: String,
    pub line: u32,
    pub column: u32,
    pub text: String,
}

pub fn new_workspace(path: &str) -> Result<Workspace> {
    let p = Path::new(path);
    ensure!(p.is_dir(), "a pasta não existe: {path}");
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string());
    Ok(Workspace { id: uuid::Uuid::new_v4().to_string(), path: path.into(), name, ui_state: "{}".into() })
}

pub fn resolve(root: &str, rel: &str) -> Result<PathBuf> {
    let rel = Path::new(rel);
    ensure!(
        rel.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir)),
        "caminho fora do projeto"
    );
    Ok(long(&Path::new(root).join(rel)))
}

/// Prefixo `\\?\` para caminhos acima do limite clássico de 260 caracteres.
fn long(p: &Path) -> PathBuf {
    let s = p.to_string_lossy().replace('/', "\\");
    if s.len() < 240 || s.starts_with("\\\\") {
        PathBuf::from(s)
    } else {
        PathBuf::from(format!("\\\\?\\{s}"))
    }
}

fn mtime(p: &Path) -> Result<i64> {
    Ok(p.metadata()?.modified()?.duration_since(UNIX_EPOCH)?.as_millis() as i64)
}

pub fn list_dir(root: &str, rel: &str) -> Result<Vec<FileEntry>> {
    let dir = resolve(root, rel)?;
    let mut out: Vec<FileEntry> = std::fs::read_dir(&dir)
        .with_context(|| format!("não foi possível ler {}", dir.display()))?
        .flatten()
        .filter(|e| e.file_name() != ".git")
        .map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let path = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            FileEntry { name, path, is_dir: e.path().is_dir() }
        })
        .collect();
    out.sort_by_key(|e| (!e.is_dir, e.name.to_lowercase()));
    Ok(out)
}

/// Lista todos os arquivos do projeto (respeitando .gitignore) para Quick Open (Ctrl+P).
pub fn list_all_files(root: &str) -> Result<Vec<String>> {
    let base = Path::new(root);
    let mut out = Vec::new();
    for entry in WalkBuilder::new(base).hidden(false).filter_entry(|e| e.file_name() != ".git").build().flatten() {
        if !entry.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        if let Ok(rel) = entry.path().strip_prefix(base) {
            out.push(rel.to_string_lossy().replace('\\', "/"));
            if out.len() >= 4000 {
                break;
            }
        }
    }
    out.sort();
    Ok(out)
}

pub fn read_file(root: &str, rel: &str) -> Result<FileContent> {
    let p = resolve(root, rel)?;
    let size = p.metadata().with_context(|| format!("arquivo não encontrado: {rel}"))?.len();
    ensure!(size <= MAX_FILE, "arquivo grande demais para o editor ({} MB)", size / 1024 / 1024);
    let mtime = mtime(&p)?;
    match String::from_utf8(std::fs::read(&p)?) {
        Ok(text) if !text.contains('\0') => Ok(FileContent { text, mtime }),
        _ => bail!("{rel} é binário ou não está em UTF-8"),
    }
}

/// Salva só se o arquivo não mudou desde a leitura, para não apagar o que um agente escreveu.
/// `expected` vazio força a gravação.
pub fn write_file(root: &str, rel: &str, text: &str, expected: Option<i64>) -> Result<i64> {
    let p = resolve(root, rel)?;
    if let Some(expected) = expected {
        if p.exists() && mtime(&p)? != expected {
            bail!("CONFLITO");
        }
    }
    std::fs::write(&p, text).with_context(|| format!("não foi possível salvar {rel}"))?;
    mtime(&p)
}

/// Data de modificação de cada arquivo; 0 quando não existe mais.
pub fn stat(root: &str, rels: &[String]) -> Vec<i64> {
    rels.iter().map(|r| resolve(root, r).and_then(|p| mtime(&p)).unwrap_or(0)).collect()
}

pub fn create(root: &str, rel: &str, dir: bool) -> Result<()> {
    let p = resolve(root, rel)?;
    ensure!(!p.exists(), "já existe: {rel}");
    if dir {
        std::fs::create_dir_all(p)?;
    } else {
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::File::create_new(p)?;
    }
    Ok(())
}

pub fn rename(root: &str, from: &str, to: &str) -> Result<()> {
    let (a, b) = (resolve(root, from)?, resolve(root, to)?);
    let case_only = from.eq_ignore_ascii_case(to);
    ensure!(case_only || !b.exists(), "já existe: {to}");
    Ok(std::fs::rename(a, b)?)
}

/// Manda para a Lixeira; nunca apaga de vez.
pub fn recycle(root: &str, rel: &str) -> Result<()> {
    use windows_sys::Win32::UI::Shell::*;
    ensure!(!rel.is_empty(), "não é possível excluir a pasta do projeto");
    let p = resolve(root, rel)?;
    ensure!(p.exists(), "não existe: {rel}");
    let from: Vec<u16> = p.to_string_lossy().encode_utf16().chain([0, 0]).collect();
    unsafe {
        let mut op: SHFILEOPSTRUCTW = std::mem::zeroed();
        op.wFunc = FO_DELETE;
        op.pFrom = from.as_ptr();
        op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI | FOF_WANTNUKEWARNING) as _;
        let code = SHFileOperationW(&mut op);
        ensure!(code == 0 && op.fAnyOperationsAborted == 0, "não foi possível enviar para a Lixeira (código {code})");
    }
    Ok(())
}

pub fn search(root: &str, query: &str, is_regex: bool, case: bool) -> Result<Vec<SearchHit>> {
    if query.is_empty() {
        return Ok(vec![]);
    }
    let pattern = if is_regex { query.to_string() } else { regex::escape(query) };
    let re = RegexBuilder::new(&pattern).case_insensitive(!case).build().context("expressão inválida")?;
    let mut hits = vec![];
    for entry in WalkBuilder::new(root).hidden(false).filter_entry(|e| e.file_name() != ".git").build().flatten() {
        if !entry.file_type().is_some_and(|t| t.is_file()) || entry.metadata().is_ok_and(|m| m.len() > 2 * 1024 * 1024) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(entry.path()) else { continue };
        if text.contains('\0') {
            continue;
        }
        let rel = entry.path().strip_prefix(root).unwrap_or(entry.path()).to_string_lossy().replace('\\', "/");
        for (i, l) in text.lines().enumerate() {
            if let Some(m) = re.find(l) {
                let start = l[..m.start()].chars().count();
                hits.push(SearchHit {
                    path: rel.clone(),
                    line: i as u32 + 1,
                    column: l[..m.start()].encode_utf16().count() as u32 + 1,
                    text: l.chars().skip(start.saturating_sub(40)).take(200).collect(),
                });
                if hits.len() >= MAX_HITS {
                    return Ok(hits);
                }
            }
        }
    }
    Ok(hits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arquivos_crlf_conflito_busca_e_limites() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_str().unwrap();
        create(root, "a dir/ação.txt", false).unwrap();
        let m = write_file(root, "a dir/ação.txt", "um\r\ndois Çedilha\r\n", None).unwrap();
        let f = read_file(root, "a dir/ação.txt").unwrap();
        assert_eq!((f.text.as_str(), f.mtime), ("um\r\ndois Çedilha\r\n", m));
        assert_eq!(write_file(root, "a dir/ação.txt", "x", Some(m - 5)).unwrap_err().to_string(), "CONFLITO");

        let hits = search(root, "çedilha", false, false).unwrap();
        assert_eq!((hits[0].path.as_str(), hits[0].line, hits[0].column), ("a dir/ação.txt", 2, 6));

        assert!(read_file(root, "../fora.txt").is_err());
        assert!(read_file(root, "C:\\Windows\\win.ini").is_err());
        rename(root, "a dir/ação.txt", "b.txt").unwrap();
        assert_eq!(list_dir(root, "").unwrap().len(), 2);

        let deep = vec!["pasta-comprida-de-teste"; 14].join("/");
        create(root, &format!("{deep}/f.txt"), false).unwrap();
        write_file(root, &format!("{deep}/f.txt"), "ok", None).unwrap();
        assert_eq!(read_file(root, &format!("{deep}/f.txt")).unwrap().text, "ok");
    }
}
