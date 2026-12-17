// FERNET: an "installed game" shortcut. It opens FERNET with quick play
// (no launcher window) and carries the player's own icon and name.
import { invoke } from '@tauri-apps/api/core'
import { open } from '@tauri-apps/plugin-dialog'
import { icons } from './controls'
import { setNotice } from './feedback'
import { state } from './state'
import { esc } from './ui'

const KEY = 'fernet.gameShortcut'

interface Saved { name: string; icon: string; startMenu: boolean }

function saved(): Saved {
  try {
    const value = JSON.parse(localStorage.getItem(KEY) ?? 'null') as Partial<Saved> | null
    if (value && typeof value === 'object') {
      return { name: value.name || 'Grand Theft Auto VI', icon: value.icon || '', startMenu: value.startMenu ?? true }
    }
  } catch { /* storage can be missing or full */ }
  return { name: 'Grand Theft Auto VI', icon: '', startMenu: true }
}

function remember(value: Saved): void {
  try { localStorage.setItem(KEY, JSON.stringify(value)) } catch { /* not important */ }
}

function dialogHtml(value: Saved): string {
  return `<dialog class="fx-dialog" id="fx-shortcut-dialog" aria-labelledby="fx-shortcut-title">
    <form method="dialog" class="fx-dialog-body" id="fx-shortcut-form">
      <div class="fx-dialog-head">
        <span class="fx-dialog-icon">${icons.shortcut}</span>
        <div>
          <h2 id="fx-shortcut-title">Acceso directo del juego</h2>
          <p>Aparece en el escritorio como el juego instalado y lo abre directo con FERNET, sin pasar por el launcher.</p>
        </div>
      </div>
      <label class="fx-field">
        <span>Nombre</span>
        <input class="input" id="fx-sc-name" maxlength="80" value="${esc(value.name)}" required>
      </label>
      <label class="fx-field">
        <span>Ícono (.ico)</span>
        <div class="fx-field-row">
          <input class="input" id="fx-sc-icon" value="${esc(value.icon)}" placeholder="Buscando un .ico…" spellcheck="false" dir="ltr">
          <button type="button" class="btn" id="fx-sc-browse">${icons.folder}<span>Elegir…</span></button>
        </div>
      </label>
      <label class="fx-check">
        <input type="checkbox" id="fx-sc-start"${value.startMenu ? ' checked' : ''}>
        <span>También en el menú Inicio (para buscarlo con la tecla Windows)</span>
      </label>
      <p class="fx-dialog-error" id="fx-sc-error" role="alert" hidden></p>
      <div class="fx-dialog-actions">
        <button type="button" class="btn ghost" id="fx-sc-cancel">Cancelar</button>
        <button type="submit" class="btn primary" id="fx-sc-create">${icons.check}<span>Crear acceso directo</span></button>
      </div>
    </form>
  </dialog>`
}

export async function openGameShortcut(): Promise<void> {
  document.getElementById('fx-shortcut-dialog')?.remove()
  const value = saved()
  document.body.insertAdjacentHTML('beforeend', dialogHtml(value))
  const dialog = document.getElementById('fx-shortcut-dialog') as HTMLDialogElement
  const name = dialog.querySelector<HTMLInputElement>('#fx-sc-name')!
  const icon = dialog.querySelector<HTMLInputElement>('#fx-sc-icon')!
  const start = dialog.querySelector<HTMLInputElement>('#fx-sc-start')!
  const error = dialog.querySelector<HTMLElement>('#fx-sc-error')!
  const create = dialog.querySelector<HTMLButtonElement>('#fx-sc-create')!
  const fail = (text: string): void => { error.textContent = text; error.hidden = false }
  dialog.querySelector('#fx-sc-cancel')!.addEventListener('click', () => dialog.close())
  dialog.addEventListener('close', () => dialog.remove())
  dialog.querySelector('#fx-sc-browse')!.addEventListener('click', async () => {
    const picked = await open({ multiple: false, directory: false, filters: [{ name: 'Íconos', extensions: ['ico'] }] })
    if (typeof picked === 'string') icon.value = picked
  })
  dialog.querySelector('#fx-shortcut-form')!.addEventListener('submit', async event => {
    event.preventDefault()
    error.hidden = true
    if (!icon.value.trim()) return fail('Elegí un archivo .ico.')
    create.disabled = true
    const next = { name: name.value.trim(), icon: icon.value.trim(), startMenu: start.checked }
    try {
      const made = await invoke<string[]>('create_game_shortcut', next)
      remember(next)
      dialog.close()
      setNotice(made.length > 1
        ? `Listo: "${next.name}" está en el escritorio y en el menú Inicio.`
        : `Listo: "${next.name}" está en el escritorio.`)
    } catch (e) {
      fail(String(e))
    } finally {
      create.disabled = false
    }
  })
  dialog.showModal()
  if (!icon.value) {
    try {
      const found = await invoke<string | null>('find_game_icon', { gameDir: state.config.paths.gameDir })
      if (found && !icon.value) icon.value = found
    } catch { /* the player can still pick one */ }
    icon.placeholder = 'Elegí tu archivo .ico'
  }
}
