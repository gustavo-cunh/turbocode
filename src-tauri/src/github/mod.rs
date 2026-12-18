//! GitHub: contas, login e API. Tokens ficam só aqui e no Gerenciador de Credenciais do Windows.

pub mod api;
pub mod auth;
mod vault;

use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::db::Db;

/// Erro que a interface sabe explicar: `@CODIGO|detalhe`. Os textos ficam em `src/stores/text.svelte.ts`.
pub fn coded(code: &str, detail: impl AsRef<str>) -> anyhow::Error {
    anyhow!("@{code}|{}", detail.as_ref().trim())
}

/// Endereço do GitHub. Só a compilação de desenvolvimento aceita outro, para os testes.
fn base(var: &str, default: &str) -> String {
    if cfg!(debug_assertions) {
        if let Ok(v) = std::env::var(var) {
            return v;
        }
    }
    default.into()
}

pub fn web() -> String {
    base("EPM_GITHUB_WEB", "https://github.com")
}

pub fn api_url() -> String {
    base("EPM_GITHUB_API", "https://api.github.com")
}

/// Conta conectada. Não tem, nem pode ter, o token.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct GhAccount {
    #[ts(type = "number")]
    pub id: u64,
    pub login: String,
    pub nick: String,
    pub avatar: String,
    /// Identidade gravada nas versões salvas.
    pub name: String,
    pub email: String,
}

impl GhAccount {
    /// Endereço que o GitHub associa à conta sem revelar o e-mail dela.
    pub fn noreply(&self) -> String {
        format!("{}+{}@users.noreply.github.com", self.id, self.login)
    }

    pub fn owns_email(&self, email: &str) -> bool {
        let email = email.to_lowercase();
        email == self.email.to_lowercase()
            || email == self.noreply().to_lowercase()
            || email == format!("{}@users.noreply.github.com", self.login.to_lowercase())
    }
}

const ACCOUNTS: &str = "github.accounts";

pub fn accounts(db: &Db) -> Result<Vec<GhAccount>> {
    Ok(db.setting(ACCOUNTS)?.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default())
}

pub fn account(db: &Db, id: u64) -> Result<GhAccount> {
    accounts(db)?.into_iter().find(|a| a.id == id).ok_or_else(|| coded("NO_ACCOUNT", ""))
}

fn save_all(db: &Db, list: &[GhAccount]) -> Result<()> {
    db.set_setting(ACCOUNTS, Some(&serde_json::to_string(list)?))
}

pub fn save_account(db: &Db, a: GhAccount) -> Result<()> {
    let mut list = accounts(db)?;
    match list.iter_mut().find(|x| x.id == a.id) {
        Some(slot) => *slot = a,
        None => list.push(a),
    }
    save_all(db, &list)
}

/// Tira a conta do app, apaga o token e pede ao GitHub que o invalide. Devolve se o GitHub confirmou o pedido.
pub fn remove_account(db: &Db, id: u64) -> Result<bool> {
    let mut list = accounts(db)?;
    list.retain(|a| a.id != id);
    let revoked = match vault::read(id)? {
        Some(t) => api::revoke(&[Some(t.access), t.refresh].into_iter().flatten().collect::<Vec<_>>()).is_ok(),
        None => true,
    };
    vault::delete(id)?;
    save_all(db, &list)?;
    Ok(revoked)
}

/// `dono/projeto` a partir de qualquer forma de endereço do GitHub.
pub fn parse_slug(text: &str) -> Option<String> {
    let t = text.trim().trim_end_matches('/');
    let host = web().split("://").nth(1)?.to_string();
    let rest = if let Some((_, r)) = t.split_once(&format!("{host}/")) {
        r
    } else if let Some((_, r)) = t.split_once(&format!("{host}:")) {
        r
    } else {
        return None;
    };
    let mut parts = rest.split(['/', '?', '#']);
    let (owner, name) = (parts.next()?, parts.next()?);
    let name = name.strip_suffix(".git").unwrap_or(name);
    let ok = |s: &str| {
        !s.is_empty() && !s.starts_with('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    };
    (ok(owner) && ok(name)).then(|| format!("{owner}/{name}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enderecos_e_identidade() {
        for t in [
            "https://github.com/dono/proj", "https://github.com/dono/proj.git", "git@github.com:dono/proj.git",
            "github.com/dono/proj/tree/main?x=1", "https://user@github.com/dono/proj/",
        ] {
            assert_eq!(parse_slug(t).as_deref(), Some("dono/proj"), "{t}");
        }
        for t in ["dono/proj", "https://gitlab.com/a/b", "https://github.com/dono", "https://github.com/../x"] {
            assert_eq!(parse_slug(t), None, "{t}");
        }
        let db = Db::memory().unwrap();
        let a = GhAccount { id: 7, login: "Ana".into(), nick: "Ana".into(), avatar: String::new(), name: "Ana".into(), email: "ana@x.com".into() };
        save_account(&db, a.clone()).unwrap();
        save_account(&db, GhAccount { nick: "Trabalho".into(), ..a.clone() }).unwrap();
        assert_eq!(accounts(&db).unwrap().len(), 1);
        assert_eq!(account(&db, 7).unwrap().nick, "Trabalho");
        assert!(a.owns_email("7+ana@users.noreply.github.com") && a.owns_email("ANA@x.com") && !a.owns_email("b@x.com"));
    }
}
