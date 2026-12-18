//! Entrega da credencial ao git. O processo do git recebe só um bilhete que vale enquanto o app está aberto;
//! o token passa do app ao git pelo stdout deste helper e não fica em arquivo, variável ou URL.

use std::io::Read;

use crate::bus::mcp::post;
use crate::github::web;

const ENV_URL: &str = "EPM_GIT_URL";
const ENV_TICKET: &str = "EPM_GIT_TICKET";

/// Variáveis que fazem o git usar o helper do app para o GitHub, sem tocar em nenhum .gitconfig.
pub fn env(server: &str, ticket: &str) -> Vec<(String, String)> {
    let exe = std::env::current_exe().map(|p| p.display().to_string().replace('\\', "/")).unwrap_or_default();
    let helper = format!("!'{}' --git-credential", exe.replace('\'', "'\\''"));
    let key = format!("credential.{}.helper", web());
    let host = web().split("://").nth(1).unwrap_or_default().to_string();
    let https = format!("url.{}/.insteadOf", web());
    // Quem abriu o app pode já ter variáveis destas; as nossas entram depois.
    let first: usize = std::env::var("GIT_CONFIG_COUNT").ok().and_then(|n| n.parse().ok()).unwrap_or(0);
    let mut out = vec![
        ("GIT_CONFIG_COUNT".into(), (first + 4).to_string()),
        (ENV_URL.into(), server.into()),
        (ENV_TICKET.into(), ticket.into()),
    ];
    // O valor vazio descarta os helpers anteriores (como o Git Credential Manager), que usariam outra conta.
    // Projetos com endereço SSH passam por HTTPS, para valer a conta escolhida e não a chave da máquina.
    let config = [
        (&key, String::new()),
        (&key, helper),
        (&https, format!("git@{host}:")),
        (&https, format!("ssh://git@{host}/")),
    ];
    for (i, (key, value)) in config.into_iter().enumerate() {
        out.push((format!("GIT_CONFIG_KEY_{}", first + i), key.clone()));
        out.push((format!("GIT_CONFIG_VALUE_{}", first + i), value));
    }
    out
}

/// `editorpromax.exe --git-credential get`, chamado pelo git.
pub fn helper(action: &str) {
    let mut ask = String::new();
    let _ = std::io::stdin().read_to_string(&mut ask);
    let field = |k: &str| ask.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('=')).unwrap_or_default();
    let ours = format!("{}://{}", field("protocol"), field("host")) == web();
    if action != "get" || !ours {
        return;
    }
    if let (Ok(url), Ok(ticket)) = (std::env::var(ENV_URL), std::env::var(ENV_TICKET)) {
        match post(&url, &ticket, "") {
            Ok(answer) => println!("{answer}"),
            // Encerra a busca: sem isto o git pediria usuário e senha no terminal.
            Err(_) => println!("quit=1"),
        }
    }
}
