# Objetivo

Neste diretório, construa um editor de código focado em agentes de IA ("agent-first IDE"), usando **Tauri 2** (backend em Rust) para ficar leve e otimizado em memória e tamanho de binário. A plataforma é **Windows 10/11**. Tudo deve ser desenvolvido, testado e empacotado para Windows.

O editor funciona como um hub de agentes de código em CLI. Eu uso vários ao mesmo tempo e quero tudo num só lugar, sem alternar entre terminais.

---

# Stack

- **Backend:** Rust (Tauri 2). Responsável por processos, ptys, git, banco local e o barramento entre agentes.
- **Frontend:** TypeScript + React (ou Svelte, se justificar ser mais leve) + Vite.
- **Editor:** Monaco Editor.
- **Terminal:** xterm.js ligado a pseudo-terminais reais via crate `portable-pty` (ConPTY no Windows).
- **Git:** crate `git2` ou chamadas ao `git.exe`; escolha a opção mais robusta no Windows e justifique.
- **Persistência:** SQLite (`rusqlite` ou `sqlx`) para sessões, históricos, perfis e estado das abas.
- **Desempenho:** binário pequeno, baixo uso de RAM em repouso, abertura rápida. Carregue os workspaces das abas sob demanda (lazy) e descarregue o que estiver inativo.
- **Organização do backend:** módulos Rust independentes da camada Tauri (agentes, perfis, ptys, git, db, barramento). Os comandos do Tauri são só uma camada fina que chama esses módulos.

---

# Requisitos específicos de Windows

- Shell padrão: PowerShell. Permita escolher por agente entre PowerShell, cmd, Git Bash ou WSL.
- Trate caminhos do Windows (`C:\...`, espaços, caminhos longos), CRLF/LF e UTF-8 nos terminais.
- Detecte na inicialização se cada CLI está instalada (PATH, npm, winget) e mostre na interface o que falta, com instruções de instalação. Verifique os requisitos atuais de cada agente (ex.: Git for Windows ou WSL para o Claude Code).
- Ao encerrar uma sessão, mate toda a árvore de processos do agente (Job Objects) para não deixar processos órfãos.
- Instalador MSI ou NSIS via `tauri build`, com WebView2 Evergreen.
- Atalhos de teclado no padrão do Windows (Ctrl).

---

# Funcionalidades

## 1. Agentes suportados (todos via CLI)

- Claude Code
- OpenCode
- Antigravity (verifique se existe CLI; se não, diga qual é a melhor forma de integrar)
- Codex CLI
- Gemini CLI

Cada agente roda em seu próprio pty, numa sessão persistente. A arquitetura deve ser plugável: adicionar um novo agente deve exigir só um arquivo de configuração (nome, comando, argumentos, shell, ícone, variáveis de ambiente de perfil).

## 2. Contas e perfis com troca fácil (switch)

- Cada agente pode ter vários perfis de conta (ex.: "Pessoal", "Trabalho", "Conta 2").
- Na barra lateral, cada agente tem um seletor rápido de conta (dropdown ou toggle) mostrando a conta ativa. Trocar leva um clique.
- O isolamento é feito fazendo cada perfil usar seu próprio diretório de configuração e autenticação, apontado por variáveis de ambiente ou flags ao iniciar o processo (por exemplo, `CLAUDE_CONFIG_DIR` no Claude Code). Pesquise e documente, para cada CLI, qual é o mecanismo correto e atual de isolar a autenticação; não presuma.
- O app **nunca** lê, copia, exibe nem armazena tokens ou senhas. Os logins ficam dentro do diretório de cada CLI, e o app só aponta qual diretório usar. Para cada perfil, o primeiro login é feito no próprio CLI (botão "Fazer login" que abre o pty no fluxo de login).
- Trocar de conta vale para sessões novas. Se houver sessão rodando, pergunte se quer reiniciá-la com a nova conta ou abrir uma nova ao lado; nunca derrube a sessão sem avisar.
- Mostre o perfil ativo em cada sessão (badge ou cor), para eu saber de qual conta cada terminal está usando.
- Permita definir um perfil padrão por agente e, opcionalmente, um perfil diferente por projeto/aba.

## 3. Barra lateral de agentes

- Uma barra lateral lista todos os agentes e sessões do projeto atual, com status (ocioso, trabalhando, aguardando input, erro).
- Um clique abre o agente no painel principal. Também deve ser possível dividir a tela e ver vários ao mesmo tempo.
- Posso criar várias instâncias do mesmo agente, inclusive com contas diferentes lado a lado.

## 4. Comunicação entre agentes

- Um agente pode enviar tarefas e mensagens a outro, por exemplo o Claude Code delegando algo ao OpenCode e recebendo o resultado.
- Implemente isso com um servidor MCP local, rodando no backend Rust (escutando só em localhost), que cada agente enxerga como ferramenta, algo como `send_to_agent(nome, mensagem)` e `list_agents()`.
- Mostre na interface um log visível dessas trocas (quem falou com quem, quando).
- Defina limites para evitar loops infinitos entre agentes e peça confirmação para ações destrutivas.

## 5. Abas de projeto no topo (estilo navegador)

- Uma barra de abas no topo. Cada aba é um workspace com uma pasta/projeto diferente (posso ter 5 ou mais abertos).
- Cada aba tem seu próprio estado isolado: agentes e sessões, histórico de conversas, arquivos abertos, terminais e source control.
- Posso abrir, fechar, reordenar e restaurar abas ao reabrir o app.
- Abas inativas devem consumir o mínimo possível de recursos.

## 6. Dentro de cada aba (workspace)

- Histórico de conversas com cada agente, pesquisável e retomável.
- Source control com git: status, diff, stage, commit, branches.
- Explorador de arquivos, editor com abas e busca.
- Terminal integrado.

---

# Organização do código

- Rust: `src-tauri/src/{agents,profiles,workspace,bus,git,db}`
- Frontend: `src/{ui,features,stores}`
- Comunicação frontend e backend por comandos e eventos do Tauri, com tipos compartilhados.

---

# Como trabalhar

1. Comece com um plano curto: arquitetura, escolha de framework de frontend e lista de etapas. Me mostre antes de codar.
2. Depois entregue em etapas, cada uma funcionando no Windows antes de passar à próxima:
   1. Projeto Tauri rodando, com abas de projeto e um terminal PowerShell (xterm + ConPTY)
   2. Um agente rodando (Claude Code) na barra lateral, com detecção de instalação
   3. Perfis de conta com switch para esse agente
   4. Demais agentes, múltiplas instâncias e divisão de tela
   5. Editor Monaco, explorador de arquivos e persistência das abas
   6. Comunicação entre agentes via MCP
   7. Histórico de conversas e source control
3. Rode e teste cada etapa no Windows. Diga o que funciona e o que não.
4. Crie um README com pré-requisitos (Rust, Node, Visual Studio Build Tools, WebView2), como rodar em dev, como gerar o instalador, como adicionar um novo agente e como criar perfis de conta.