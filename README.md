# EditorProMax

Editor para Windows feito em torno de agentes de código. Cada projeto é uma aba, e em cada aba rodam lado a lado Claude Code, Codex CLI, OpenCode, Antigravity e Gemini CLI, em chat ou em terminal.

- **Chat ou terminal.** O chat é o padrão: respostas formatadas, comparação das mudanças, pedidos de permissão em botões. Um clique no topo da sessão leva a mesma conversa para o terminal, e outro a traz de volta.
- **Várias contas por agente**, cada uma numa pasta própria, com troca em um clique.
- **Agentes que conversam entre si**, com log visível, limites contra loops e confirmação para pedidos destrutivos.
- **O resto de um editor**: arquivos, abas, busca, git, histórico de conversas e terminal.

O app nunca lê, copia, mostra nem guarda senhas ou tokens. O login é feito em cada CLI e fica na pasta dela.

## Requisitos

Para usar: Windows 10 (1809 ou mais novo) ou 11, e pelo menos uma das CLIs. O app mostra quais faltam e o comando para instalar.

Para desenvolver:

| Ferramenta | Instalação |
| --- | --- |
| Rust (toolchain MSVC) | `winget install Rustlang.Rustup` |
| Visual Studio Build Tools, carga "Desenvolvimento para desktop com C++" | `winget install Microsoft.VisualStudio.2022.BuildTools` |
| Node.js 22 ou mais novo | `winget install OpenJS.NodeJS.LTS` |
| WebView2 Runtime | já vem no Windows 11; no 10, `winget install Microsoft.EdgeWebView2Runtime` |
| Git for Windows | `winget install Git.Git` |

## Rodar

```powershell
npm install
npm run tauri dev
```

Verificações:

```powershell
npm run check              # tipos do frontend
cd src-tauri; cargo test   # backend; também regenera src/stores/types.ts
```

Os dados ficam em `%APPDATA%\com.editorpromax.app`. Para uma segunda cópia com dados separados, defina `EPM_DATA_DIR` antes de abrir.

## Gerar o instalador

```powershell
npm run tauri build
```

Saída em `src-tauri\target\release\bundle`:

- `nsis\EditorProMax_<versão>_x64-setup.exe`: instala só para o usuário, sem pedir administrador.
- `msi\EditorProMax_<versão>_x64_pt-BR.msi`: para distribuição em empresas.

Os dois baixam o WebView2 se ele faltar. Nenhum é assinado, então o SmartScreen avisa na primeira execução.

## Chat

Na primeira sessão de chat em cada pasta, o app pergunta se você confia nela. Os agentes executam arquivos e aplicam configurações do projeto, e no chat as CLIs não fazem essa pergunta.

Modelo, modo de permissão e esforço ficam embaixo do campo de texto. `/` lista os comandos da CLI. Mensagens enviadas enquanto o agente trabalha entram numa fila.

Para abrir sempre no terminal, clique no nome do agente e mude **Como abrir novas sessões**. O Antigravity só abre no terminal.

## Contas

1. Na barra **Agentes**, clique no nome do agente e em **Adicionar conta**.
2. Clique em **Fazer login** ao lado dela. A CLI abre no próprio fluxo de login.
3. Escolha a conta no seletor ao lado do agente. Ela vale para as próximas sessões em todos os projetos; marque **Conta própria neste projeto** para limitar a esta aba.

Se houver sessão rodando com outra conta, o app pergunta se você quer reiniciá-la ou abrir uma nova ao lado.

A conta "Sistema" é a que a CLI já usa fora do app. Uma conta nova começa sem as configurações dela.

| CLI | Como o app separa as contas |
| --- | --- |
| Claude Code | `CLAUDE_CONFIG_DIR` |
| Codex CLI | `CODEX_HOME`, com `cli_auth_credentials_store=file` para o login ficar na pasta e não no cofre do Windows |
| OpenCode | `XDG_DATA_HOME` e `XDG_STATE_HOME` |
| Gemini CLI | `GEMINI_CLI_HOME` |
| Antigravity | Conta única: o login fica numa entrada fixa do cofre do Windows ([pedido em aberto](https://github.com/google-antigravity/antigravity-cli/issues/2276)) |

Variáveis como `ANTHROPIC_API_KEY` e `OPENAI_API_KEY`, que passariam por cima da conta escolhida, são retiradas das sessões.

## Adicionar um agente

Crie um arquivo `.toml` na pasta `agents` dos dados do app. O atalho é **Abrir a pasta de agentes personalizados**, na janela de qualquer agente. Depois, reabra o app. O mínimo:

```toml
id = "meuagente"
name = "Meu Agente"
icon = "M"
color = "#58b98b"
command = "meuagente"
```

Com isso ele já abre no terminal. O que mais dá para declarar:

```toml
# Chat, para CLIs que falam o Agent Client Protocol (https://agentclientprotocol.com)
[chat]
protocol = "acp"          # ou "claude" / "codex", os protocolos dessas CLIs
args = ["acp"]

# Contas: variáveis apontando para a pasta de cada uma
[profile]
env = { MEUAGENTE_HOME = "{dir}" }

[login]
args = ["login"]

# Retomar conversas no terminal
[resume]
byId = ["--resume", "{id}"]
last = ["--continue"]

# Textos na tela do terminal que dizem o que ele está fazendo (expressões regulares)
[status]
working = ["esc to interrupt"]
awaiting = ["Allow this"]

[install]
commands = ["npm install -g meuagente"]
docs = "https://exemplo.com"
```

Um agente ACP recebe o servidor de mensagens sozinho. Para os demais, veja a seção `[mcp]` em [src-tauri/agents](src-tauri/agents). Um arquivo com o `id` de um agente embutido o substitui. Arquivos com erro são avisados ao abrir o app.

## Conversa entre agentes

Cada sessão recebe um servidor MCP local com `list_agents`, `send_to_agent`, `wait_for_reply`, `reply` e `check_inbox`. Peça em português: "pergunte ao Codex CLI se ele concorda com este plano".

- O servidor escuta só em `127.0.0.1`, numa porta sorteada, e cada sessão tem um token próprio.
- Os agentes só enxergam os da mesma aba.
- Limites: 4 repasses por tarefa, 20 mensagens por conversa e 10 por minuto por agente.
- Mensagens que parecem destrutivas esperam a sua confirmação. O filtro reconhece palavras e comandos comuns. Ele ajuda, mas não substitui as permissões de cada CLI.
- O Antigravity não aceita esse servidor por sessão. Registre-o uma vez, na janela do agente.

## Atalhos

| Atalho | Ação |
| --- | --- |
| `Ctrl+Tab`, `Ctrl+Shift+Tab`, `Ctrl+1` a `Ctrl+9` | trocar de aba |
| `Ctrl+Shift+N`, `Ctrl+Shift+W` | abrir e fechar projeto |
| `Ctrl+Shift+A` / `E` / `F` / `G` / `H` | agentes, arquivos, busca, git, histórico |
| `Ctrl+'` | terminal |
| `Enter`, `Shift+Enter`, `Esc` no chat | enviar, pular linha, interromper |

## Limites conhecidos

- O editor colore e compara código, mas não tem IntelliSense nem depurador.
- O chat não aceita imagens. Comandos que abrem telas próprias da CLI só existem no terminal.
- Fechar uma sessão encerra tudo o que o agente iniciou, inclusive servidores e navegadores.
- A Gemini CLI não atende contas Google gratuitas, Pro ou Ultra [desde junho de 2026](https://github.com/google-gemini/gemini-cli/discussions/27274).
- O suporte a WSL e à Gemini CLI está escrito, mas ainda não foi testado.

## Organização do código

```
src-tauri/agents/      definição de cada agente
src-tauri/src/
  main.rs              comandos do Tauri, só repasse
  lib.rs               Core: junta os módulos
  agents/ profiles/    detecção, linha de comando, contas
  pty/ chat/           sessões em terminal e em chat (um adaptador por protocolo)
  bus/ git/ db/        mensagens entre agentes, git, SQLite
  workspace/           arquivos, busca, histórico
src/
  ui/ features/ stores/   componentes, painéis, estado (types.ts é gerado)
```

A biblioteca Rust não depende do Tauri. O git é o `git.exe` instalado, para valerem seus hooks, credenciais, assinatura e regras de fim de linha.
