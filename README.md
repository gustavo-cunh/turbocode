# TurboCode

Editor para Windows feito em torno de agentes de código. Cada projeto é uma aba, e em cada aba rodam lado a lado Claude Code, Codex CLI, OpenCode, Antigravity e Gemini CLI, em chat ou em terminal.

- **Chat ou terminal.** O chat é o padrão: respostas formatadas, comparação das mudanças, pedidos de permissão em botões. Um clique no topo da sessão leva a mesma conversa para o terminal, e outro a traz de volta.
- **Várias contas por agente**, cada uma numa pasta própria, com troca em um clique.
- **Agentes que conversam entre si**, com log visível, limites contra loops e confirmação para pedidos destrutivos.
- **GitHub sem terminal**: baixar, salvar versões, enviar, resolver conflitos e pedir revisão, com várias contas.
- **Navegador para testar o app**: celular, tablet e computador, com console e rede. Os agentes entram, clicam e preenchem à sua vista.
- **O resto de um editor**: arquivos, abas, busca, histórico de conversas, terminal e custos estimados.

Senhas e tokens:

- **Agentes.** O login é feito em cada CLI e fica na pasta dela. O app não lê, copia nem mostra essas credenciais.
- **GitHub.** O app nunca pede a sua senha. O token do login fica só no Gerenciador de Credenciais do Windows, fora do banco de dados, dos logs, da interface e do `.git/config`.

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
npm test                   # lógica do frontend
cd src-tauri; cargo test   # backend; também regenera src/stores/types.ts
```

Os dados ficam em `%APPDATA%\com.turbocode.app`. Para uma segunda cópia com dados separados, defina `EPM_DATA_DIR` antes de abrir.

## Gerar o instalador

```powershell
npm run tauri build
```

Saída em `src-tauri\target\release\bundle`:

- `nsis\TurboCode_<versão>_x64-setup.exe`: instala só para o usuário, sem pedir administrador.
- `msi\TurboCode_<versão>_x64_pt-BR.msi`: para distribuição em empresas.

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

## GitHub

Na tela inicial, clique em **Entrar com o GitHub**, copie o código que aparece e cole-o na página que abre no navegador. Para conectar outra conta, clique no nome da conta nessa mesma tela. Cada projeto tem a sua conta, escolhida no canto esquerdo da barra do projeto.

A interface usa palavras comuns, e a dica de cada botão mostra o termo do Git:

| No app | No Git |
| --- | --- |
| Baixar projeto | clone |
| Salvar versão | commit |
| Enviar para o GitHub | push |
| Buscar novidades, Atualizar | fetch, pull |
| Linha de trabalho | branch |
| Juntar linhas de trabalho | merge |
| Guardar para depois | stash |
| Mudanças que se chocam | conflito |
| Pedir revisão | pull request |

O **Modo avançado**, na engrenagem do painel de versões, troca para os termos do Git.

Como as credenciais funcionam:

- As permissões pedidas são `repo` (ler e enviar projetos, inclusive privados), `workflow` (enviar mudanças em `.github/workflows`) e `offline_access` (renovar o login).
- O git recebe o token só na hora de usar. O `~/.gitconfig` não é alterado.
- Agentes e terminais abertos num projeto com conta usam essa conta no `git`. Para o comando `gh`, o token vai na variável `GH_TOKEN` da sessão, então **o agente consegue lê-lo**. Se não quiser isso, escolha "Nenhuma" na conta do projeto.
- Remover uma conta apaga o token do Windows e pede ao GitHub que o cancele.

### Usar o seu próprio registro no GitHub

O app já vem com um Client ID. Para usar outro, por exemplo numa versão sua:

1. Crie um OAuth App em [github.com/settings/applications/new](https://github.com/settings/applications/new). Em "Homepage URL" e "Authorization callback URL", `http://localhost` basta.
2. Marque **Enable Device Flow** e copie o **Client ID**. Ele é público. Não é preciso gerar "client secret".
3. Defina `EPM_GITHUB_CLIENT_ID` ao compilar.

Organizações podem exigir que um administrador aprove o app, ou uma confirmação por SSO. O app avisa quando for o caso.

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

Cada sessão recebe um servidor MCP local, e os agentes passam a trabalhar juntos. Peça em português: "pergunte ao Codex CLI se ele concorda com este plano". São 49 ferramentas:

| Para quê | Ferramentas |
| --- | --- |
| Conversar | `list_agents`, `send_to_agent`, `wait_for_reply`, `reply`, `check_inbox`, `broadcast_agents`, `handoff_submit` |
| Abrir e encerrar agentes | `list_available_agents`, `spawn_agent`, `squad_spawn`, `stop_agent` |
| Memória compartilhada | `memory_set`, `memory_get`, `memory_search`, `memory_list`, `memory_delete` |
| Projeto | `workspace_info`, `list_files`, `read_file`, `write_file`, `search_code`, `git_status`, `git_diff`, `git_branches` |
| Servidores locais | `list_processes`, `kill_process` |
| Terminais à vista | `terminal_run`, `terminal_read`, `terminal_write`, `terminal_stop` |
| Navegador: ver | `browser_open`, `browser_snapshot`, `browser_screenshot`, `browser_logs`, `browser_wait` |
| Navegador: usar | `browser_click`, `browser_type`, `browser_key`, `browser_scroll`, `browser_go`, `browser_upload`, `browser_dialog`, `browser_device`, `browser_eval` |
| Interface | `open_file_in_editor`, `notify_user` |
| Skills e prompts | `list_skills`, `get_skill`, `list_prompts` |

Limites e confirmações:

- O servidor escuta só em `127.0.0.1`, numa porta sorteada, e cada sessão tem um token próprio.
- Os agentes só enxergam os da mesma aba.
- 4 repasses por tarefa, 20 mensagens por conversa e 10 por minuto por agente.
- Até 8 agentes abertos por outros agentes ao mesmo tempo, em cada projeto. Um agente aberto assim não abre outros.
- `kill_process` só vale para servidores do projeto e sempre pede a sua permissão. Encerrar um agente que o outro não abriu e gravar na memória global também pedem.
- `write_file` recusa a gravação se o arquivo não foi lido antes ou mudou desde a leitura.
- Mensagens que parecem destrutivas esperam a sua confirmação. O filtro reconhece palavras e comandos comuns. Ele ajuda, mas não substitui as permissões de cada CLI.
- O Antigravity não aceita esse servidor por sessão. Registre-o uma vez, na janela do agente.

## Navegador e terminais

Abra o navegador com `Ctrl+Shift+B` ou peça a um agente: "abra o app em localhost:5173 no tamanho de celular, entre com o usuário de teste e veja se há erros".

- **Tamanhos**: celular, celular pequeno, tablet, notebook, desktop ou a medida que você digitar. A página é reduzida para caber no painel, mas continua vendo o tamanho real. Nos tamanhos de celular e tablet ela também recebe toque.
- **Registros**: console, erros de JavaScript e pedidos de rede. O agente lê os mesmos.
- **Logins**: ficam guardados por projeto, separados do seu navegador do dia a dia. A lixeira na barra os apaga, e fechar a aba do projeto também.
- **Permissão**: servidores deste computador (`localhost`) são livres para os agentes. Qualquer outro site pede a sua permissão, que vale até a sessão do agente ser fechada.
- **Senhas**: um agente só entra num site se você der a ele o usuário e a senha, ou se você mesmo entrar antes. Use contas de teste.

Os comandos que os agentes rodam aparecem no painel de baixo:

- Servidores, builds e testes abrem num terminal próprio, onde você vê a saída ao vivo e pode digitar. Na primeira vez o app pede permissão para aquele agente. Comandos que parecem destrutivos pedem sempre.
- **Comandos dos agentes** reúne o que os agentes em chat rodam com a ferramenta deles. Os agentes em terminal já mostram isso na própria tela.

## Acesso remoto

Mostra os agentes e permite mandar mensagens e pará-los pelo navegador do celular. Vem desligado. O botão fica no alto da janela.

- Ligado, ele atende só neste computador. Para usar no celular, marque a opção de Wi-Fi.
- O endereço tem um código secreto. Quem o tiver pode dar ordens aos seus agentes, então não o compartilhe.
- **A conexão pelo Wi-Fi não é criptografada.** Use só em redes de confiança e desligue ao terminar.

## Atalhos

| Atalho | Ação |
| --- | --- |
| `Ctrl+Tab`, `Ctrl+Shift+Tab`, `Ctrl+1` a `Ctrl+9` | trocar de aba |
| `Ctrl+Shift+N`, `Ctrl+Shift+W` | abrir e fechar projeto |
| `Ctrl+P`, `Ctrl+K` | ir para um arquivo, comandos |
| `Ctrl+Shift+A` | mostrar ou esconder os agentes |
| `Ctrl+Shift+E` / `F` / `G` / `H` / `P` / `C` | arquivos, busca, versões, histórico, prompts, custos |
| `Ctrl+Shift+B` | navegador embutido |
| `Ctrl+,` | configurações |
| `Ctrl+'` | terminal |
| `Enter`, `Shift+Enter`, `Esc` no chat | enviar, pular linha, interromper |

## Limites conhecidos

- O editor colore e compara código, mas não tem IntelliSense nem depurador.
- O chat não aceita imagens. Comandos que abrem telas próprias da CLI só existem no terminal.
- O navegador embutido usa o WebView2 do Windows (Chromium). Ele simula tamanho, toque e identificação de um celular, mas não é um iPhone nem um Android.
- Janelas extras abertas por um site, como as de login com outro serviço, funcionam para você, mas os agentes não as controlam.
- Com o cursor dentro de uma página, os atalhos do app não funcionam. Clique fora dela antes.
- Os custos são estimativas. O valor que vale é o da sua conta em cada serviço.
- Trocar a conta do GitHub de um projeto não muda o `gh` das sessões já abertas. Reinicie-as.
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
  bus/ db/             mensagens entre agentes e ferramentas MCP, SQLite
  git/ github/         versões e credenciais do git; contas, login e API do GitHub
  projects.rs          liga cada projeto à sua conta do GitHub
  browser/             navegador embutido: estado, registros e ferramentas dos agentes
  browser_window.rs    a janela nativa dele (WebView2)
  processes.rs         portas e servidores locais
  remote.rs            acesso remoto (a página é remote.html)
  updates.rs           versões novas das CLIs
  workspace/           arquivos, busca, histórico
src/
  ui/ features/ stores/   componentes, painéis, estado (types.ts é gerado)
```

A biblioteca Rust não depende do Tauri. O git é o `git.exe` instalado, para valerem seus hooks, credenciais, assinatura e regras de fim de linha.
