//! Monta a linha de comando de uma sessão para cada shell do Windows.

use anyhow::{anyhow, bail, Result};
use std::path::Path;

use super::{find, git_bash, wsl_distros};

/// `agent_id` das sessões que são só um terminal.
pub const TERMINAL: &str = "terminal";

const PS_UTF8: &str = "[Console]::InputEncoding=[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false);";

#[derive(Debug, PartialEq)]
pub struct CommandLine {
    pub program: String,
    pub args: Vec<String>,
}

fn line(program: impl Into<String>, args: &[&str]) -> CommandLine {
    CommandLine { program: program.into(), args: args.iter().map(|s| s.to_string()).collect() }
}

fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

fn bash_path() -> Result<String> {
    Ok(git_bash().ok_or_else(|| anyhow!("Git Bash não encontrado. Instale com: winget install Git.Git"))?
        .display()
        .to_string())
}

fn require_wsl() -> Result<()> {
    if wsl_distros().is_empty() {
        bail!("Nenhuma distribuição WSL instalada. Instale com: wsl --install");
    }
    Ok(())
}

pub fn terminal(shell: &str, cwd: &str) -> Result<CommandLine> {
    Ok(match shell {
        "powershell" | "direct" => line("powershell.exe", &["-NoLogo", "-NoExit", "-Command", PS_UTF8]),
        "cmd" => line("cmd.exe", &["/d", "/k", "chcp", "65001", ">nul"]),
        "gitbash" => line(bash_path()?, &["--login", "-i"]),
        "wsl" => {
            require_wsl()?;
            line("wsl.exe", &["--cd", cwd])
        }
        other => bail!("shell desconhecido: {other}"),
    })
}

/// Por onde o comando de um agente chega ao terminal: evita qualquer problema de aspas.
pub const ENV_COMMAND: &str = "TURBOCODE_COMMAND";

/// Um terminal que roda o comando de `ENV_COMMAND`, diz como ele acabou e continua aberto para o usuário.
pub fn terminal_command(shell: &str) -> Result<CommandLine> {
    Ok(match shell {
        "bash" => {
            let script = format!(
                "c=${ENV_COMMAND}; unset {ENV_COMMAND}; printf '\\033[36m> %s\\033[0m\\n' \"$c\"; eval \"$c\"; \
                 printf '\\n\\033[90m[fim do comando, código %s]\\033[0m\\n' \"$?\"; exec bash -i"
            );
            line(bash_path()?, &["--login", "-c", &script])
        }
        _ => {
            let script = format!(
                "{PS_UTF8} $c = $env:{ENV_COMMAND}; $env:{ENV_COMMAND} = $null; Write-Host ('> ' + $c) -ForegroundColor Cyan; \
                 $global:LASTEXITCODE = 0; try {{ Invoke-Expression $c }} \
                 catch {{ Write-Host $_ -ForegroundColor Red; $global:LASTEXITCODE = 1 }}; \
                 Write-Host ([char]10 + '[fim do comando, código ' + $LASTEXITCODE + ']') -ForegroundColor DarkGray"
            );
            line("powershell.exe", &["-NoLogo", "-NoExit", "-ExecutionPolicy", "Bypass", "-Command", &script])
        }
    })
}

pub fn agent(shell: &str, command: &str, args: &[String], cwd: &str) -> Result<CommandLine> {
    if shell == "wsl" {
        require_wsl()?;
        // Dentro do WSL o comando é o do Linux, procurado no PATH de lá.
        let mut l = line("wsl.exe", &["--cd", cwd, "--exec", "bash", "-lic", "exec \"$0\" \"$@\"", command]);
        l.args.extend_from_slice(args);
        return Ok(l);
    }
    let path = find(command).ok_or_else(|| anyhow!("\"{command}\" não está instalado ou não está no PATH"))?;
    with_path(shell, &path, args)
}

fn with_path(shell: &str, path: &Path, args: &[String]) -> Result<CommandLine> {
    let exe = path.display().to_string();
    let is_script = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"));
    Ok(match shell {
        "powershell" => {
            let mut script = format!("{PS_UTF8} & {}", ps_quote(&exe));
            for a in args {
                script.push(' ');
                script.push_str(&ps_quote(a));
            }
            script.push_str("; exit $LASTEXITCODE");
            line("powershell.exe", &["-NoLogo", "-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script])
        }
        "cmd" => cmd_line(&exe, args),
        // Um .cmd precisa do cmd.exe de qualquer forma.
        "direct" if is_script => cmd_line(&exe, args),
        "direct" => CommandLine { program: exe, args: args.to_vec() },
        "gitbash" => {
            let mut l = line(bash_path()?, &["--login", "-c", "exec \"$0\" \"$@\"", &exe]);
            l.args.extend_from_slice(args);
            l
        }
        other => bail!("shell desconhecido: {other}"),
    })
}

/// Peças separadas: assim só o que tem espaço recebe aspas, e o cmd interpreta o `&&`.
fn cmd_line(exe: &str, args: &[String]) -> CommandLine {
    let mut l = line("cmd.exe", &["/d", "/c", "chcp", "65001", ">nul", "&&", exe]);
    l.args.extend_from_slice(args);
    l
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn powershell_escapa_aspas_e_espacos() {
        let l = with_path("powershell", Path::new("C:\\D'Arc Dir\\x.exe"), &["a b".into()]).unwrap();
        assert!(l.args.last().unwrap().contains("& 'C:\\D''Arc Dir\\x.exe' 'a b'; exit"));
    }

    #[test]
    fn script_cmd_direto_passa_pelo_cmd() {
        let l = with_path("direct", Path::new("C:\\n\\opencode.cmd"), &[]).unwrap();
        assert_eq!(l.program, "cmd.exe");
        let l = with_path("direct", Path::new("C:\\n\\claude.exe"), &[]).unwrap();
        assert_eq!(l.program, "C:\\n\\claude.exe");
    }
}
