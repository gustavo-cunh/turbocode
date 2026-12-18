//! Cliente da API do GitHub. Nenhuma mensagem de erro daqui inclui cabeçalhos ou tokens.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::OnceLock;
use std::time::Duration;
use ts_rs::TS;
use ureq::http::{Method, Request};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use super::{api_url, coded, web};

pub struct Reply {
    pub body: Value,
    pub has_next: bool,
}

fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        // TLS e certificados do próprio Windows: menor, e respeita os certificados da empresa.
        let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
        ureq::Agent::config_builder()
            .tls_config(tls)
            .timeout_global(Some(Duration::from_secs(30)))
            .http_status_as_error(false)
            .user_agent("EditorProMax")
            .build()
            .into()
    })
}

fn send(method: Method, url: &str, token: Option<&str>, body: Option<&Value>) -> Result<Reply> {
    let mut req = Request::builder()
        .method(method)
        .uri(url)
        .header("Accept", if url.starts_with(&web()) { "application/json" } else { "application/vnd.github+json" });
    if let Some(t) = token {
        req = req.header("Authorization", format!("Bearer {t}")).header("X-GitHub-Api-Version", "2022-11-28");
    }
    if body.is_some() {
        req = req.header("Content-Type", "application/json");
    }
    let req = req.body(body.map(Value::to_string).unwrap_or_default())?;
    let mut res = agent().run(req).map_err(|e| coded("OFFLINE", e.to_string()))?;
    let head = |name: &str| res.headers().get(name).and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
    let (status, sso, link, left) =
        (res.status().as_u16(), head("x-github-sso"), head("link"), head("x-ratelimit-remaining"));
    let text = res.body_mut().read_to_string().map_err(|e| coded("OFFLINE", e.to_string()))?;
    let body: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if (200..300).contains(&status) {
        return Ok(Reply { body, has_next: link.contains("rel=\"next\"") });
    }
    // No login, os erros esperados vêm no corpo e quem chama os interpreta.
    if token.is_none() && body["error"].is_string() {
        return Ok(Reply { body, has_next: false });
    }
    let message = body["message"].as_str().unwrap_or_default();
    let first = body["errors"][0]["message"].as_str().unwrap_or_default();
    Err(match status {
        401 => coded("SESSION", ""),
        403 if sso.contains("url=") => {
            coded("SSO", sso.split("url=").nth(1).unwrap_or_default().split([';', ',']).next().unwrap_or_default())
        }
        403 if message.contains("SAML") => coded("SSO", ""),
        403 if message.contains("OAuth App access restrictions") => coded("ORG_BLOCK", ""),
        403 | 429 if left == "0" || message.contains("rate limit") => coded("RATE", ""),
        403 => coded("FORBIDDEN", message),
        404 => coded("NOT_FOUND", ""),
        422 if first.contains("already exists") => coded(if message.contains("Validation") && first.contains("pull request") { "PR_EXISTS" } else { "EXISTS" }, first),
        422 if first.contains("No commits between") => coded("PR_EMPTY", ""),
        500.. => coded("GITHUB_DOWN", ""),
        _ => coded("GITHUB", format!("{message} {first}")),
    })
}

pub fn get(token: &str, path: &str) -> Result<Reply> {
    send(Method::GET, &format!("{}{path}", api_url()), Some(token), None)
}

fn post(token: &str, path: &str, body: Value) -> Result<Value> {
    Ok(send(Method::POST, &format!("{}{path}", api_url()), Some(token), Some(&body))?.body)
}

pub fn oauth(path: &str, body: &Value) -> Result<Value> {
    Ok(send(Method::POST, &format!("{}{path}", web()), None, Some(body))?.body)
}

/// Invalida tokens. Este endereço não aceita autenticação e vale para os tokens do próprio usuário:
/// https://docs.github.com/en/rest/credentials/revoke
pub fn revoke(tokens: &[String]) -> Result<()> {
    send(Method::POST, &format!("{}/credentials/revoke", api_url()), None, Some(&json!({"credentials": tokens}))).map(drop)
}

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct Repo {
    pub slug: String,
    pub name: String,
    pub owner: String,
    pub description: String,
    pub private: bool,
    pub fork: bool,
    /// Pode enviar versões direto para ele.
    pub can_push: bool,
    pub default_branch: String,
    /// Data ISO da última atividade.
    pub pushed_at: String,
    /// Projeto de onde esta cópia saiu.
    pub parent: Option<String>,
    /// Pasta no computador, se já foi baixado.
    pub local: Option<String>,
}

fn repo(v: &Value) -> Repo {
    let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    Repo {
        slug: s("full_name"),
        name: s("name"),
        owner: v["owner"]["login"].as_str().unwrap_or_default().into(),
        description: s("description"),
        private: v["private"] == true,
        fork: v["fork"] == true,
        can_push: v["permissions"]["push"] == true,
        default_branch: s("default_branch"),
        pushed_at: s("pushed_at"),
        parent: v["parent"]["full_name"].as_str().map(String::from),
        local: None,
    }
}

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct RepoPage {
    pub repos: Vec<Repo>,
    pub has_next: bool,
}

pub fn repos(token: &str, page: u32) -> Result<RepoPage> {
    let path = format!("/user/repos?affiliation=owner,collaborator,organization_member&sort=pushed&per_page=100&page={page}");
    let r = get(token, &path)?;
    Ok(RepoPage { repos: r.body.as_array().into_iter().flatten().map(repo).collect(), has_next: r.has_next })
}

pub fn repo_info(token: &str, slug: &str) -> Result<Repo> {
    Ok(repo(&get(token, &format!("/repos/{slug}"))?.body))
}

#[derive(Clone, Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct NewRepo {
    /// Vazio = na própria conta; se não, o nome da organização.
    pub org: String,
    pub name: String,
    pub description: String,
    pub private: bool,
}

pub fn create_repo(token: &str, new: &NewRepo) -> Result<Repo> {
    let path = if new.org.is_empty() { "/user/repos".into() } else { format!("/orgs/{}/repos", new.org) };
    Ok(repo(&post(token, &path, json!({"name": new.name, "description": new.description, "private": new.private}))?))
}

pub fn fork(token: &str, slug: &str) -> Result<Repo> {
    Ok(repo(&post(token, &format!("/repos/{slug}/forks"), json!({}))?))
}

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct PullRequest {
    pub number: u32,
    pub title: String,
    pub author: String,
    /// open, draft, merged ou closed.
    pub state: String,
    pub url: String,
    pub head: String,
    pub base: String,
    pub created_at: String,
}

fn pull(v: &Value) -> PullRequest {
    let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    let state = if v["merged_at"].is_string() {
        "merged"
    } else if v["state"] == "closed" {
        "closed"
    } else if v["draft"] == true {
        "draft"
    } else {
        "open"
    };
    PullRequest {
        number: v["number"].as_u64().unwrap_or(0) as u32,
        title: s("title"),
        author: v["user"]["login"].as_str().unwrap_or_default().into(),
        state: state.into(),
        url: s("html_url"),
        head: v["head"]["ref"].as_str().unwrap_or_default().into(),
        base: v["base"]["ref"].as_str().unwrap_or_default().into(),
        created_at: s("created_at"),
    }
}

pub fn pulls(token: &str, slug: &str) -> Result<Vec<PullRequest>> {
    let r = get(token, &format!("/repos/{slug}/pulls?state=all&sort=updated&direction=desc&per_page=50"))?;
    Ok(r.body.as_array().into_iter().flatten().map(pull).collect())
}

pub fn create_pull(token: &str, slug: &str, title: &str, body: &str, head: &str, base: &str) -> Result<PullRequest> {
    let args = json!({"title": title, "body": body, "head": head, "base": base});
    Ok(pull(&post(token, &format!("/repos/{slug}/pulls"), args)?))
}
