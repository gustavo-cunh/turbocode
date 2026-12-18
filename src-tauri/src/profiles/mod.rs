//! Perfis de conta. O app só cria uma pasta vazia por perfil e aponta a CLI para ela;
//! nunca abre, copia ou lista o conteúdo dessas pastas para fins de autenticação.

use anyhow::{bail, ensure, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use ts_rs::TS;

use crate::agents::AgentDef;
use crate::db::Db;

/// Conta que a CLI já usa fora do app (nenhuma variável é definida).
pub const SYSTEM: &str = "default";

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct Profile {
    pub id: String,
    pub agent_id: String,
    pub name: String,
    pub color: String,
    pub dir: Option<String>,
}

pub struct ProfileLaunch {
    pub env: Vec<(String, String)>,
    pub args: Vec<String>,
}

pub fn create(db: &Db, root: &Path, def: &AgentDef, name: &str, color: &str) -> Result<Profile> {
    ensure!(!def.profile.env.is_empty(), "{} aceita só uma conta. {}", def.name, def.profile.note);
    let name = name.trim();
    ensure!(!name.is_empty(), "dê um nome ao perfil");
    let id = uuid::Uuid::new_v4().to_string();
    let dir: PathBuf = root.join(&def.id).join(&id);
    std::fs::create_dir_all(&dir)?;
    let p = Profile {
        id,
        agent_id: def.id.clone(),
        name: name.into(),
        color: color.into(),
        dir: Some(dir.display().to_string()),
    };
    db.save_profile(&p)?;
    Ok(p)
}

/// Perfil em vigor: o do projeto, senão o padrão do agente, senão a conta do sistema.
pub fn active(db: &Db, agent_id: &str, workspace_id: &str) -> Result<String> {
    for key in [format!("profile:{agent_id}:{workspace_id}"), format!("profile:{agent_id}")] {
        if let Some(id) = db.setting(&key)? {
            return Ok(id);
        }
    }
    Ok(SYSTEM.into())
}

pub fn set_active(db: &Db, agent_id: &str, workspace_id: Option<&str>, profile_id: Option<&str>) -> Result<()> {
    let key = match workspace_id {
        Some(ws) => format!("profile:{agent_id}:{ws}"),
        None => format!("profile:{agent_id}"),
    };
    db.set_setting(&key, profile_id)
}

pub fn launch(db: &Db, def: &AgentDef, profile_id: Option<&str>) -> Result<ProfileLaunch> {
    let id = profile_id.unwrap_or(SYSTEM);
    if id == SYSTEM {
        return Ok(ProfileLaunch { env: vec![], args: vec![] });
    }
    let Some(p) = db.profiles()?.into_iter().find(|p| p.id == id && p.agent_id == def.id) else {
        bail!("o perfil desta sessão foi removido");
    };
    let dir = p.dir.unwrap_or_default();
    let mut env = vec![];
    for (k, v) in &def.profile.env {
        let value = v.replace("{dir}", &dir);
        std::fs::create_dir_all(&value)?;
        env.push((k.clone(), value));
    }
    Ok(ProfileLaunch { env, args: def.profile.args.clone() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perfil_do_projeto_vence_o_padrao_e_pastas_sao_isoladas() {
        let db = Db::memory().unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let cat = crate::agents::load(tmp.path());
        let claude = cat.agents.iter().find(|a| a.id == "claude").unwrap();
        let a = create(&db, tmp.path(), claude, "Pessoal", "#fff").unwrap();
        let b = create(&db, tmp.path(), claude, "Trabalho", "#000").unwrap();
        assert_eq!(active(&db, "claude", "w1").unwrap(), SYSTEM);
        set_active(&db, "claude", None, Some(&a.id)).unwrap();
        set_active(&db, "claude", Some("w1"), Some(&b.id)).unwrap();
        assert_eq!(active(&db, "claude", "w1").unwrap(), b.id);
        assert_eq!(active(&db, "claude", "w2").unwrap(), a.id);

        let ea = launch(&db, claude, Some(&a.id)).unwrap().env;
        let eb = launch(&db, claude, Some(&b.id)).unwrap().env;
        assert_eq!(ea[0].0, "CLAUDE_CONFIG_DIR");
        assert_ne!(ea[0].1, eb[0].1);
        assert!(launch(&db, claude, None).unwrap().env.is_empty());

        db.remove_profile(&b.id).unwrap();
        assert_eq!(active(&db, "claude", "w1").unwrap(), a.id);
        assert!(launch(&db, claude, Some(&b.id)).is_err());

        let agy = cat.agents.iter().find(|a| a.id == "antigravity").unwrap();
        assert!(create(&db, tmp.path(), agy, "Outra", "#fff").is_err());
    }
}
