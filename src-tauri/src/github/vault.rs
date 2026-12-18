//! Tokens no Gerenciador de Credenciais do Windows, cifrados para o usuário atual.

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use windows_sys::Win32::Foundation::ERROR_NOT_FOUND;
use windows_sys::Win32::Security::Credentials::*;

/// De propósito sem `Debug`: não pode acabar num log.
#[derive(Clone, Serialize, Deserialize)]
pub struct Tokens {
    pub access: String,
    pub refresh: Option<String>,
    /// Milissegundos desde 1970; vazio quando o token não expira.
    pub expires_at: Option<i64>,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn target(id: u64) -> Vec<u16> {
    // A compilação de desenvolvimento usa outra gaveta, para os testes não tocarem em contas reais.
    wide(&format!("EditorProMax{}:github:{id}", if cfg!(debug_assertions) { "-dev" } else { "" }))
}

pub fn write(id: u64, t: &Tokens) -> Result<()> {
    let mut blob = serde_json::to_vec(t)?;
    let (mut target, mut user) = (target(id), wide("GitHub"));
    let ok = unsafe {
        let mut c: CREDENTIALW = std::mem::zeroed();
        c.Type = CRED_TYPE_GENERIC;
        c.TargetName = target.as_mut_ptr();
        c.UserName = user.as_mut_ptr();
        c.CredentialBlob = blob.as_mut_ptr();
        c.CredentialBlobSize = blob.len() as u32;
        c.Persist = CRED_PERSIST_LOCAL_MACHINE;
        CredWriteW(&c, 0)
    };
    if ok == 0 {
        bail!("o Windows não guardou a credencial: {}", std::io::Error::last_os_error());
    }
    Ok(())
}

pub fn read(id: u64) -> Result<Option<Tokens>> {
    unsafe {
        let mut p: *mut CREDENTIALW = std::ptr::null_mut();
        if CredReadW(target(id).as_ptr(), CRED_TYPE_GENERIC, 0, &mut p) == 0 {
            let e = std::io::Error::last_os_error();
            if e.raw_os_error() == Some(ERROR_NOT_FOUND as i32) {
                return Ok(None);
            }
            bail!("o Windows não leu a credencial: {e}");
        }
        let c = &*p;
        let t = serde_json::from_slice(std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize));
        CredFree(p as *const _);
        Ok(t.ok())
    }
}

pub fn delete(id: u64) -> Result<()> {
    let ok = unsafe { CredDeleteW(target(id).as_ptr(), CRED_TYPE_GENERIC, 0) };
    let e = std::io::Error::last_os_error();
    if ok == 0 && e.raw_os_error() != Some(ERROR_NOT_FOUND as i32) {
        bail!("o Windows não apagou a credencial: {e}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grava_le_e_apaga() {
        let id = u64::MAX - 1;
        write(id, &Tokens { access: "segredo".into(), refresh: None, expires_at: Some(5) }).unwrap();
        assert!(read(id).unwrap().is_some_and(|t| t.access == "segredo" && t.expires_at == Some(5)));
        delete(id).unwrap();
        delete(id).unwrap();
        assert!(read(id).unwrap().is_none());
    }
}
