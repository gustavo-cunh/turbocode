<script lang="ts">
  import { app } from '../stores/app.svelte'
  import { settings } from '../stores/settings.svelte'
  import { theme } from '../stores/theme.svelte'
  import Icon from '../ui/Icon.svelte'

  const close = () => (app.settingsDialog = false)
  const modal = (el: HTMLDialogElement) => el.showModal()
</script>

{#if app.settingsDialog}
  <dialog use:modal onclose={close} aria-label="Configurações do TurboCode">
    <div class="top">
      <div class="grow">
        <div class="kicker">PREFERÊNCIAS</div>
        <h2>Configurações</h2>
      </div>
      <button class="ib" aria-label="Fechar" onclick={close}><Icon name="close" /></button>
    </div>

    <div class="grid">
      <div class="mgk-card row-opt">
        <div class="grow">
          <strong>Tema da interface</strong>
          <p class="muted">MANGEKYOU escuro (padrão) ou modo claro.</p>
        </div>
        <button class="btn" onclick={() => theme.toggle()}>{theme.dark ? 'Escuro' : 'Claro'}</button>
      </div>

      <div class="mgk-card row-opt">
        <div class="grow">
          <strong>Salvamento automático</strong>
          <p class="muted">Salva sozinho quando você para de digitar ou troca de arquivo.</p>
        </div>
        <button class="switch" class:on={settings.autoSave} role="switch" aria-checked={settings.autoSave} aria-label="Salvamento automático"
          onclick={() => settings.update('autoSave', !settings.autoSave)}><span></span></button>
      </div>

      <div class="mgk-card row-opt">
        <div class="grow">
          <strong>Tamanho da fonte</strong>
          <p class="muted">Tamanho do texto no editor de código (px).</p>
        </div>
        <select class="field ctl tnum" value={settings.fontSize} onchange={(e) => settings.update('fontSize', Number(e.currentTarget.value))}>
          {#each [11, 12, 13, 14, 15, 16, 18] as n}<option value={n}>{n}px</option>{/each}
        </select>
      </div>

      <div class="mgk-card row-opt">
        <div class="grow">
          <strong>Recuo do código</strong>
          <p class="muted">Quantos espaços a tecla Tab vale.</p>
        </div>
        <select class="field ctl tnum" value={settings.tabSize} onchange={(e) => settings.update('tabSize', Number(e.currentTarget.value))}>
          <option value={2}>2 espaços</option>
          <option value={4}>4 espaços</option>
        </select>
      </div>

      <div class="mgk-card row-opt">
        <div class="grow">
          <strong>Quebrar linhas longas</strong>
          <p class="muted">Continua na linha de baixo em vez de sair da tela.</p>
        </div>
        <button class="switch" class:on={settings.wordWrap === 'on'} role="switch" aria-checked={settings.wordWrap === 'on'} aria-label="Quebrar linhas longas"
          onclick={() => settings.update('wordWrap', settings.wordWrap === 'on' ? 'off' : 'on')}><span></span></button>
      </div>

      <div class="mgk-card row-opt">
        <div class="grow">
          <strong>Minimapa</strong>
          <p class="muted">Exibe visão geral do arquivo à direita do editor.</p>
        </div>
        <button class="switch" class:on={settings.minimap} role="switch" aria-checked={settings.minimap} aria-label="Alternar Minimapa"
          onclick={() => settings.update('minimap', !settings.minimap)}><span></span></button>
      </div>

      <div class="mgk-card row-opt">
        <div class="grow">
          <strong>Números de linha</strong>
          <p class="muted">Padrão ou relativos ao cursor.</p>
        </div>
        <select class="field ctl" value={settings.lineNumbers} onchange={(e) => settings.update('lineNumbers', e.currentTarget.value as 'on' | 'relative')}>
          <option value="on">Normal</option>
          <option value="relative">Relativo</option>
        </select>
      </div>

      <div class="mgk-card row-opt">
        <div class="grow">
          <strong>Ligaduras de fonte</strong>
          <p class="muted">Combina operadores como =&gt;, !== e &lt;= no JetBrains Mono.</p>
        </div>
        <button class="switch" class:on={settings.fontLigatures} role="switch" aria-checked={settings.fontLigatures} aria-label="Alternar Ligaduras"
          onclick={() => settings.update('fontLigatures', !settings.fontLigatures)}><span></span></button>
      </div>
    </div>
  </dialog>
{/if}

<style>
  dialog {
    width: min(560px, 94vw); max-height: 86vh; overflow: auto; padding: 20px 22px; color: var(--text);
    background: var(--surface-1); border: 1px solid var(--border-strong); border-radius: var(--radius-card);
    box-shadow: var(--shadow-modal);
  }
  dialog::backdrop { background: var(--backdrop); backdrop-filter: blur(4px); }
  .top { display: flex; align-items: flex-start; gap: 8px; margin-bottom: 14px; }
  h2 { font-size: 16px; font-weight: 600; letter-spacing: -0.02em; margin-top: 2px; }
  .grid { display: grid; gap: 8px; }
  .row-opt { display: flex; align-items: center; gap: 12px; padding: 10px 12px; }
  .row-opt p { font-size: 12px; margin-top: 2px; }
  .ctl { width: auto; min-width: 108px; padding: 5px 8px; font-size: 12px; }
  .switch {
    width: 36px; height: 20px; border-radius: 999px; flex: none; position: relative;
    background: var(--surface-3); border: 1px solid var(--border-strong); transition: background-color 150ms ease;
  }
  .switch.on { background: var(--ok); border-color: var(--ok); }
  .switch span {
    position: absolute; top: 2px; left: 2px; width: 14px; height: 14px; border-radius: 50%;
    background: #ffffff; transition: transform 150ms ease;
  }
  .switch.on span { transform: translateX(16px); }
</style>
