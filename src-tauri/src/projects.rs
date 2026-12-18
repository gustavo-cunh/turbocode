//! Liga cada projeto à sua conta do GitHub: credenciais para o git, baixar, publicar e pedidos de revisão.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::Duration;
use ts_rs::TS;

use crate::git::clone::CloneArgs;
use crate::git::versions::{self, Overview};
use crate::git::{self, credentials, lines};
use crate::github::api::{self, NewRepo, PullRequest, Repo, RepoPage};
use crate::github::{self, auth, coded, GhAccount};
use crate::{bus, Core, UiEvent};

const ACCOUNT: &str = "repo.account:";
const LOCAL: &str = "repo.local:";
const FOLDER: &str = "projects.dir";
/// O usuário preferiu a configuração de git que já tinha.
const OWN_SETUP: &str = "none";

type Env = Vec<(String, String)>;

/// De quem é a credencial que um processo do git pode pedir.
#[derive(Clone)]
enum Owner {
    Account(u64),
    /// Segue o projeto: se a conta dele mudar, a sessão passa a usar a nova.
    Session { id: String, root: String },
}

#[derive(Default)]
pub struct Tickets(Mutex<HashMap<String, Owner>>);

impl Tickets {
    fn issue(&self, owner: Owner) -> String {
        let ticket = uuid::Uuid::new_v4().simple().to_string();
        self.0.lock().unwrap().insert(ticket.clone(), owner);
        ticket
    }

    fn get(&self, ticket: &str) -> Option<Owner> {
        self.0.lock().unwrap().get(ticket).cloned()
    }

    pub fn end_session(&self, session: &str) {
        self.0.lock().unwrap().retain(|_, o| !matches!(o, Owner::Session { id, .. } if id == session));
    }

    fn any_session(&self) -> bool {
        self.0.lock().unwrap().values().any(|o| matches!(o, Owner::Session { .. }))
    }
}

/// Bilhete que deixa de valer no fim da operação, com sucesso ou não.
struct Pass<'a>(&'a Tickets, Option<String>);

impl Drop for Pass<'_> {
    fn drop(&mut self) {
        if let Some(t) = &self.1 {
            self.0 .0.lock().unwrap().remove(t);
        }
    }
}

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct GhState {
    /// O app já tem o Client ID, então o login funciona.
    pub configured: bool,
    pub git_installed: bool,
    pub accounts: Vec<GhAccount>,
    pub projects_dir: String,
    /// O usuário já confirmou a pasta de projetos.
    pub dir_chosen: bool,
}

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct ProjectState {
    #[serde(flatten)]
    pub overview: Overview,
    #[ts(type = "number | null")]
    pub account: Option<u64>,
    /// Já escolheu uma conta ou a configuração do próprio computador.
    pub account_asked: bool,
    /// O e-mail das versões não é de nenhuma conta conectada.
    pub strange_email: bool,
}

#[derive(Clone, Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct CloneRequest {
    /// Escolhido pela interface, para acompanhar e cancelar.
    pub id: String,
    #[ts(type = "number")]
    pub account: u64,
    pub slug: String,
    pub dir: String,
    pub branch: Option<String>,
    pub shallow: bool,
    pub parent: Option<String>,
}

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct PullsView {
    /// Projeto que recebe os pedidos: o original, quando este é uma cópia.
    pub target: String,
    pub base: String,
    pub pulls: Vec<PullRequest>,
}

fn path_key(prefix: &str, path: &str) -> String {
    format!("{prefix}{}", path.trim_end_matches(['\\', '/']).replace('/', "\\").to_lowercase())
}

fn url_of(slug: &str) -> String {
    format!("{}/{slug}.git", github::web())
}

impl Core {
    // --- credenciais ---

    /// Responde ao helper do git. `None` = bilhete inválido ou conta sem login válido.
    pub(crate) fn credential(&self, ticket: &str) -> Option<String> {
        let id = match self.tickets.get(ticket)? {
            Owner::Account(id) => id,
            Owner::Session { root, .. } => self.project_account(&root).ok()??,
        };
        let login = github::account(&self.db, id).ok()?.login;
        let token = self.auth.token(&self.db, id, 10).ok()?;
        Some(format!("username={login}\npassword={token}"))
    }

    fn git_env(&self, ticket: &str) -> Env {
        credentials::env(&self.mcp_url.replace("/mcp", bus::mcp::CREDENTIAL_PATH), ticket)
    }

    fn pass(&self, account: Option<u64>) -> Result<(Pass<'_>, Env)> {
        let Some(id) = account else { return Ok((Pass(&self.tickets, None), vec![])) };
        // Login vencido aparece já como tal, e não como uma falha qualquer do git.
        self.auth.token(&self.db, id, 10)?;
        let ticket = self.tickets.issue(Owner::Account(id));
        let env = self.git_env(&ticket);
        Ok((Pass(&self.tickets, Some(ticket)), env))
    }

    pub fn with_git<T>(&self, workspace: &str, f: impl FnOnce(&str, &[(String, String)]) -> Result<T>) -> Result<T> {
        let root = self.root(workspace)?;
        let account = self.project_account(&root)?;
        let (_pass, env) = self.pass(account)?;
        f(&root, &env).map_err(|e| self.why_refused(account, e))
    }

    /// O git só diz que a credencial foi recusada. Se o GitHub também não aceita mais o login (removido na página
    /// dele, por exemplo), o que resolve é entrar de novo, e não escolher outra conta.
    fn why_refused(&self, account: Option<u64>, e: anyhow::Error) -> anyhow::Error {
        let Some(id) = account.filter(|_| e.to_string().starts_with("@AUTH|")) else { return e };
        match self.auth.token(&self.db, id, 10).and_then(|t| api::get(&t, "/user")) {
            Err(login) if login.to_string().starts_with("@SESSION|") => login,
            _ => e,
        }
    }

    /// Variáveis para `git` e `gh` funcionarem no terminal dos agentes com a conta do projeto. Sem conta escolhida,
    /// nada muda: vale a configuração do computador.
    pub(crate) fn session_git_env(&self, session: &str, root: &str) -> Env {
        let Ok(Some(id)) = self.project_account(root) else { return vec![] };
        // Renovar invalida o token que outras sessões receberam, então só renova cedo se não houver nenhuma.
        let minutes = if self.tickets.any_session() { 10 } else { 300 };
        self.tickets.end_session(session);
        let ticket = self.tickets.issue(Owner::Session { id: session.into(), root: root.into() });
        let mut env = self.git_env(&ticket);
        // O gh não aceita helper: precisa do token no ambiente do processo. Nada é gravado.
        if let Ok(token) = self.auth.token(&self.db, id, minutes) {
            env.push(("GH_TOKEN".into(), token));
        }
        env
    }

    // --- contas ---

    pub fn gh_state(&self) -> Result<GhState> {
        let chosen = self.db.setting(FOLDER)?;
        let home = std::env::var("USERPROFILE").unwrap_or_else(|_| "C:".into());
        Ok(GhState {
            configured: auth::client_id(&self.db)?.is_some(),
            git_installed: git::find_git().is_some(),
            accounts: github::accounts(&self.db)?,
            dir_chosen: chosen.is_some(),
            projects_dir: chosen.unwrap_or_else(|| format!("{home}\\Projetos")),
        })
    }

    /// Projetos ligados à conta que ainda existem no computador.
    fn projects_of(&self, id: u64) -> Result<Vec<String>> {
        let id = id.to_string();
        Ok(self.db.settings(ACCOUNT)?.into_iter().filter(|(_, v)| *v == id).map(|(p, _)| p).collect())
    }

    pub fn update_account(&self, a: GhAccount) -> Result<()> {
        if a.name.trim().is_empty() || !a.email.contains('@') {
            return Err(coded("IDENTITY", ""));
        }
        github::account(&self.db, a.id)?;
        for p in self.projects_of(a.id)?.iter().filter(|p| Path::new(p).is_dir()) {
            let _ = versions::set_identity(p, (&a.name, &a.email));
        }
        github::save_account(&self.db, a)
    }

    pub fn remove_gh_account(&self, id: u64) -> Result<bool> {
        for p in self.projects_of(id)? {
            self.db.set_setting(&format!("{ACCOUNT}{p}"), None)?;
        }
        github::remove_account(&self.db, id)
    }

    fn project_account(&self, root: &str) -> Result<Option<u64>> {
        Ok(self.db.setting(&path_key(ACCOUNT, root))?.and_then(|v| v.parse().ok()))
    }

    /// Escolhe a conta do projeto; vazio = a configuração de git do próprio computador.
    pub fn set_project_account(&self, root: &str, account: Option<u64>) -> Result<()> {
        if let Some(id) = account {
            let a = github::account(&self.db, id)?;
            if git::status(root)?.is_repo {
                versions::set_identity(root, (&a.name, &a.email))?;
            }
        }
        let value = account.map_or(OWN_SETUP.into(), |id| id.to_string());
        self.db.set_setting(&path_key(ACCOUNT, root), Some(&value))
    }

    // --- projeto aberto ---

    pub fn project_state(&self, workspace: &str) -> Result<ProjectState> {
        let root = self.root(workspace)?;
        let overview = versions::overview(&root)?;
        if let Some(slug) = &overview.slug {
            self.remember(slug, &root)?;
        }
        let setting = self.db.setting(&path_key(ACCOUNT, &root))?;
        let accounts = github::accounts(&self.db)?;
        Ok(ProjectState {
            account: setting.as_deref().and_then(|v| v.parse().ok()),
            account_asked: setting.is_some(),
            strange_email: !overview.email.is_empty()
                && !accounts.is_empty()
                && !accounts.iter().any(|a| a.owns_email(&overview.email)),
            overview,
        })
    }

    fn remember(&self, slug: &str, root: &str) -> Result<()> {
        let key = format!("{LOCAL}{}", slug.to_lowercase());
        // A primeira pasta vale, enquanto existir.
        match self.db.setting(&key)? {
            Some(p) if Path::new(&p).join(".git").exists() => Ok(()),
            _ => self.db.set_setting(&key, Some(root)),
        }
    }

    fn with_local(&self, mut r: Repo) -> Repo {
        let path = self.db.setting(&format!("{LOCAL}{}", r.slug.to_lowercase())).ok().flatten();
        r.local = path.filter(|p| Path::new(p).join(".git").exists());
        r
    }

    /// Conta e endereço do projeto aberto, para usar a API.
    fn online(&self, workspace: &str) -> Result<(String, GhAccount, String, Overview)> {
        let root = self.root(workspace)?;
        let id = self.project_account(&root)?.ok_or_else(|| coded("CHOOSE_ACCOUNT", ""))?;
        let o = versions::overview(&root)?;
        let slug = o.slug.clone().ok_or_else(|| coded("NOT_PUBLISHED", ""))?;
        let a = github::account(&self.db, id)?;
        Ok((self.auth.token(&self.db, id, 10)?, a, slug, o))
    }

    // --- projetos no GitHub ---

    pub fn repos(&self, account: u64, page: u32) -> Result<RepoPage> {
        let mut p = api::repos(&self.auth.token(&self.db, account, 10)?, page)?;
        p.repos = p.repos.into_iter().map(|r| self.with_local(r)).collect();
        Ok(p)
    }

    pub fn repo(&self, account: u64, link: &str) -> Result<Repo> {
        let slug = github::parse_slug(link).ok_or_else(|| coded("BAD_LINK", ""))?;
        Ok(self.with_local(api::repo_info(&self.auth.token(&self.db, account, 10)?, &slug)?))
    }

    pub fn fork(&self, account: u64, slug: &str) -> Result<Repo> {
        let repo = api::fork(&self.auth.token(&self.db, account, 10)?, slug)?;
        // O GitHub prepara a cópia em segundo plano; baixar antes traria um projeto vazio.
        let (_pass, env) = self.pass(Some(account))?;
        let home = self.data_dir.display().to_string();
        for _ in 0..20 {
            if git::has_remote_lines(&home, &url_of(&repo.slug), &env) {
                break;
            }
            std::thread::sleep(Duration::from_secs(2));
        }
        Ok(self.with_local(repo))
    }

    /// Baixa e devolve a pasta.
    pub fn clone_repo(&self, r: CloneRequest) -> Result<String> {
        // Vem da interface e vira endereço: só aceita dono/projeto.
        let slug = github::parse_slug(&url_of(&r.slug)).ok_or_else(|| coded("BAD_LINK", ""))?;
        let dir = PathBuf::from(&r.dir);
        if !dir.is_absolute() {
            return Err(coded("FOLDER", &r.dir));
        }
        let (_pass, env) = self.pass(Some(r.account))?;
        let args = CloneArgs { url: &url_of(&slug), dir: &dir, branch: r.branch.as_deref(), shallow: r.shallow, env: &env };
        self.clones.run(&r.id, args, |percent| self.emit(UiEvent::Clone { id: r.id.clone(), percent }))
            .map_err(|e| self.why_refused(Some(r.account), e))?;
        let root = dir.display().to_string();
        self.set_project_account(&root, Some(r.account))?;
        self.remember(&slug, &root)?;
        if let Some(parent) = r.parent.and_then(|p| github::parse_slug(&url_of(&p))) {
            git::add_remote(&root, "upstream", &url_of(&parent))?;
        }
        Ok(root)
    }

    /// Cria o projeto no GitHub a partir da pasta aberta e envia tudo.
    pub fn publish(&self, workspace: &str, account: u64, new: NewRepo) -> Result<()> {
        let root = self.root(workspace)?;
        if new.name.trim().is_empty() {
            return Err(coded("BAD_NAME", ""));
        }
        if versions::overview(&root)?.has_remote {
            return Err(coded("HAS_REMOTE", ""));
        }
        let a = github::account(&self.db, account)?;
        let token = self.auth.token(&self.db, account, 10)?;
        versions::prepare(&root, (&a.name, &a.email))?;
        let repo = api::create_repo(&token, &new)?;
        git::add_remote(&root, "origin", &url_of(&repo.slug))?;
        self.set_project_account(&root, Some(account))?;
        self.remember(&repo.slug, &root)?;
        self.with_git(workspace, lines::send)
    }

    pub fn pulls(&self, workspace: &str) -> Result<PullsView> {
        let (token, _, slug, _) = self.online(workspace)?;
        let mut repo = api::repo_info(&token, &slug)?;
        if let Some(parent) = &repo.parent {
            repo = api::repo_info(&token, parent)?;
        }
        Ok(PullsView { pulls: api::pulls(&token, &repo.slug)?, base: repo.default_branch, target: repo.slug })
    }

    /// Envia o que falta e abre o pedido de revisão da linha atual.
    pub fn create_pull(&self, workspace: &str, title: &str, body: &str, base: &str) -> Result<PullRequest> {
        if title.trim().is_empty() {
            return Err(coded("NO_TITLE", ""));
        }
        let (token, _, slug, o) = self.online(workspace)?;
        if o.line.is_empty() {
            return Err(coded("NO_LINE", ""));
        }
        let target = api::repo_info(&token, &slug)?.parent.unwrap_or_else(|| slug.clone());
        if target == slug && o.line == base {
            return Err(coded("PR_SAME", ""));
        }
        if !o.published || o.to_send > 0 {
            self.with_git(workspace, lines::send)?;
        }
        let owner = slug.split('/').next().unwrap_or_default();
        api::create_pull(&token, &target, title.trim(), body.trim(), &format!("{owner}:{}", o.line), base)
    }
}

/// Instala o Git for Windows pelo winget. O Windows pede permissão ao usuário.
pub fn install_git() -> Result<()> {
    let out = Command::new("winget")
        .args(["install", "--id", "Git.Git", "-e", "--source", "winget", "--silent"])
        .args(["--accept-package-agreements", "--accept-source-agreements"])
        .creation_flags(crate::agents::CREATE_NO_WINDOW)
        .output()
        .map_err(|_| coded("INSTALL", "winget"))?;
    if git::find_git().is_none() {
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        return Err(coded("INSTALL", text.lines().last().unwrap_or_default()));
    }
    Ok(())
}
