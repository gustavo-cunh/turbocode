//! Login pelo Device Flow e renovação de tokens. O app não usa `client_secret`:
//! https://docs.github.com/en/apps/oauth-apps/building-oauth-apps/authorizing-oauth-apps#device-flow

use anyhow::{anyhow, Result};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ts_rs::TS;

use super::vault::{self, Tokens};
use super::{api, coded, GhAccount};
use crate::db::Db;

/// repo: ler e escrever projetos, inclusive privados. workflow: sem ele o GitHub recusa envios que mexam em
/// automações. offline_access: token curto, renovado pelo app.
pub const SCOPES: &str = "repo workflow offline_access";

const CLIENT_ID: &str = "github.clientId";
const DEFAULT_CLIENT_ID: &str = "Ov23liYf5jhBHb51Ddtz";

/// O Client ID é público. Vem da configuração, da compilação (`EPM_GITHUB_CLIENT_ID`) ou do padrão embutido.
pub fn client_id(db: &Db) -> Result<Option<String>> {
    let built_in = option_env!("EPM_GITHUB_CLIENT_ID")
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_CLIENT_ID)
        .to_string();
    Ok(Some(db.setting(CLIENT_ID)?.filter(|s| !s.is_empty()).unwrap_or(built_in)))
}

pub fn set_client_id(db: &Db, id: &str) -> Result<()> {
    let id = id.trim();
    if !(10..=64).contains(&id.len()) || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '.') {
        return Err(coded("BAD_CLIENT_ID", ""));
    }
    db.set_setting(CLIENT_ID, Some(id))
}

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct LoginCode {
    /// O que o usuário digita no navegador. O código do dispositivo nunca sai do backend.
    pub code: String,
    pub url: String,
    pub minutes: u32,
}

struct Pending {
    client_id: String,
    device_code: String,
    interval: u64,
    until: Instant,
}

#[derive(Default)]
pub struct Auth {
    pending: Mutex<Option<Arc<Pending>>>,
    /// Um por conta: duas renovações ao mesmo tempo invalidariam uma à outra.
    locks: Mutex<HashMap<u64, Arc<Mutex<()>>>>,
}

fn tokens(v: &Value) -> Option<Tokens> {
    Some(Tokens {
        access: v["access_token"].as_str()?.into(),
        refresh: v["refresh_token"].as_str().map(String::from),
        expires_at: v["expires_in"].as_i64().map(|s| crate::now_ms() + s * 1000),
    })
}

impl Auth {
    pub fn start(&self, db: &Db) -> Result<LoginCode> {
        let client_id = client_id(db)?.ok_or_else(|| coded("NO_CLIENT_ID", ""))?;
        let r = api::oauth("/login/device/code", &json!({"client_id": client_id, "scope": SCOPES}))?;
        let Some(device_code) = r["device_code"].as_str() else {
            return Err(match r["error"].as_str().unwrap_or_default() {
                "device_flow_disabled" => coded("DEVICE_FLOW_OFF", ""),
                _ => coded("BAD_CLIENT_ID", ""),
            });
        };
        let seconds = r["expires_in"].as_u64().unwrap_or(900);
        *self.pending.lock().unwrap() = Some(Arc::new(Pending {
            client_id,
            device_code: device_code.into(),
            interval: r["interval"].as_u64().unwrap_or(5),
            until: Instant::now() + Duration::from_secs(seconds),
        }));
        Ok(LoginCode {
            code: r["user_code"].as_str().unwrap_or_default().into(),
            url: r["verification_uri"].as_str().unwrap_or_default().into(),
            minutes: (seconds / 60) as u32,
        })
    }

    pub fn cancel(&self) {
        self.pending.lock().unwrap().take();
    }

    /// Espera a autorização no navegador e guarda a conta. Bloqueia até concluir, expirar ou cancelar.
    pub fn finish(&self, db: &Db) -> Result<GhAccount> {
        let p = self.pending.lock().unwrap().clone().ok_or_else(|| coded("CANCELLED", ""))?;
        let current = || self.pending.lock().unwrap().as_ref().is_some_and(|x| Arc::ptr_eq(x, &p));
        let mut interval = p.interval;
        loop {
            let wake = Instant::now() + Duration::from_secs(interval);
            while Instant::now() < wake {
                if !current() {
                    return Err(coded("CANCELLED", ""));
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            if Instant::now() > p.until {
                self.cancel();
                return Err(coded("CODE_EXPIRED", ""));
            }
            let body = json!({"client_id": p.client_id, "device_code": p.device_code,
                "grant_type": "urn:ietf:params:oauth:grant-type:device_code"});
            // Uma queda de rede no meio não desperdiça o código: tenta de novo até ele expirar.
            let Ok(r) = api::oauth("/login/oauth/access_token", &body) else { continue };
            if let Some(t) = tokens(&r) {
                self.cancel();
                return store(db, t);
            }
            match r["error"].as_str().unwrap_or_default() {
                "authorization_pending" => {}
                "slow_down" => interval = r["interval"].as_u64().unwrap_or(interval + 5),
                error => {
                    self.cancel();
                    return Err(match error {
                        "expired_token" => coded("CODE_EXPIRED", ""),
                        "access_denied" => coded("DENIED", ""),
                        other => coded("LOGIN", other),
                    });
                }
            }
        }
    }

    /// Token válido por pelo menos `minutes`, renovado se preciso.
    pub fn token(&self, db: &Db, id: u64, minutes: i64) -> Result<String> {
        let lock = self.locks.lock().unwrap().entry(id).or_default().clone();
        let _one = lock.lock().unwrap();
        let expired = || coded("SESSION", id.to_string());
        let t = vault::read(id)?.ok_or_else(expired)?;
        if t.expires_at.is_none_or(|at| at - crate::now_ms() > minutes * 60_000) {
            return Ok(t.access);
        }
        let refresh = t.refresh.ok_or_else(expired)?;
        let client_id = client_id(db)?.ok_or_else(|| coded("NO_CLIENT_ID", ""))?;
        let body = json!({"client_id": client_id, "grant_type": "refresh_token", "refresh_token": refresh});
        let new = tokens(&api::oauth("/login/oauth/access_token", &body)?).ok_or_else(expired)?;
        vault::write(id, &new)?;
        Ok(new.access)
    }
}

fn store(db: &Db, t: Tokens) -> Result<GhAccount> {
    let u = api::get(&t.access, "/user")?.body;
    let id = u["id"].as_u64().ok_or_else(|| anyhow!("o GitHub não informou a conta"))?;
    let text = |k: &str| u[k].as_str().filter(|s| !s.is_empty()).map(String::from);
    let login = text("login").unwrap_or_default();
    let name = text("name").unwrap_or_else(|| login.clone());
    let mut a = GhAccount {
        id,
        nick: name.clone(),
        avatar: text("avatar_url").unwrap_or_default(),
        name,
        email: String::new(),
        login,
    };
    a.email = text("email").unwrap_or_else(|| a.noreply());
    // Entrar de novo na mesma conta mantém o apelido e a identidade que o usuário ajustou.
    if let Ok(old) = super::account(db, id) {
        a = GhAccount { nick: old.nick, name: old.name, email: old.email, ..a };
    }
    vault::write(id, &t)?;
    super::save_account(db, a.clone())?;
    Ok(a)
}
