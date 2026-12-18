// FERNET: who plays. Each player has a saved game of their own: the first
// one keeps the game's usual saves, and someone added here starts the game
// from the beginning (the prologue) without touching anyone else's game.
// The choice is `launch.player` (the engine gets it as FERNET_JUGADOR);
// the folders and names are the native side's (`jugadores.rs`).
import { invoke } from '@tauri-apps/api/core'
import { icons } from './controls'
import { setNotice } from './feedback'
import { saveConfig } from './persistence'
import { state } from './state'
import { esc } from './ui'

const PLUS = '<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" aria-hidden="true"><path d="M8 3v10M3 8h10"/></svg>'
const PERSON = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="8" r="4"/><path d="M4 21c1.2-4 4.3-6 8-6s6.8 2 8 6"/></svg>'

export interface Player {
  /** "" for the first player. */
  id: string
  name: string
  hasSave: boolean
  /** Seconds since 1970 of the newest save file. */
  lastPlayed: number | null
}

let players: Player[] = []
let loaded = false
const listeners: (() => void)[] = []

/** Something to redraw when the players or the choice change. */
export function onPlayersChanged(listener: () => void): void {
  listeners.push(listener)
}

function changed(): void {
  const box = document.getElementById('fx-players')
  if (box) box.innerHTML = playersInner()
  const chip = document.getElementById('fx-player-chip')
  if (chip) chip.outerHTML = playerChip()
  for (const listener of listeners) listener()
}

export function allPlayers(): Player[] {
  return players
}

export function chosenId(): string {
  return state.config?.launch?.player ?? ''
}

/** The player who plays next, if they are still there. */
export function chosenPlayer(): Player | undefined {
  return players.find(p => p.id === chosenId())
}

function playing(): boolean {
  return !!state.process?.active
}

export async function refreshPlayers(): Promise<void> {
  const dataDir = state.config?.paths?.dataDir
  if (!dataDir) return
  try {
    players = await invoke<Player[]>('list_players', { dataDir })
    loaded = true
  } catch {
    // No data folder yet (first run): nobody to show.
    players = []
  }
  changed()
}

/** "hoy", "ayer", "hace 3 días", or the date. */
export function whenPlayed(seconds: number | null, now = Date.now()): string {
  if (!seconds) return ''
  const day = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime()
  const then = new Date(seconds * 1000)
  const days = Math.round((day(new Date(now)) - day(then)) / 86_400_000)
  if (days <= 0) return 'hoy'
  if (days === 1) return 'ayer'
  if (days < 30) return `hace ${days} días`
  return then.toLocaleDateString('es-AR', { day: 'numeric', month: 'short', year: 'numeric' })
}

function initial(name: string): string {
  return (Array.from(name.trim())[0] ?? '?').toUpperCase()
}

function about(p: Player): string {
  if (!p.hasSave) return p.id ? 'Empieza desde el prólogo' : 'Sin partida todavía'
  const when = whenPlayed(p.lastPlayed)
  return when ? `Partida guardada · ${when}` : 'Partida guardada'
}

function playersInner(): string {
  if (!loaded) return '<p class="fx-muted">Cargando…</p>'
  const busy = playing()
  const chosen = chosenPlayer()
  const missing = !chosen && chosenId() !== ''
  const list = players.map(p => {
    const on = p.id === chosenId()
    return `<button type="button" class="fx-player${on ? ' is-on' : ''}" role="radio" aria-checked="${on}"
        data-action="choose-player" data-player="${esc(p.id)}"${busy ? ' disabled' : ''}>
      <span class="fx-player-avatar" aria-hidden="true">${esc(initial(p.name))}</span>
      <span class="fx-player-text"><span class="fx-player-name">${esc(p.name)}</span><span class="fx-player-about">${esc(about(p))}</span></span>
      ${on ? `<span class="fx-player-check" aria-hidden="true">${icons.check}</span>` : ''}
    </button>`
  }).join('')
  return `${missing ? '<p class="fx-player-warn" role="alert">El jugador elegido ya no está. Elegí quién juega.</p>' : ''}
    <div class="fx-player-list" role="radiogroup" aria-label="Quién juega">${list}</div>
    <div class="fx-player-actions">
      <button type="button" class="btn sm" data-action="add-player"${busy ? ' disabled' : ''}>${PLUS}<span>Agregar jugador</span></button>
      ${chosen ? `<button type="button" class="btn sm ghost" data-action="edit-player"${busy ? ' disabled' : ''}><span>Nombre o borrar</span></button>` : ''}
    </div>
    <p class="fx-player-note">${busy
      ? 'Mientras el juego está abierto no se puede cambiar de jugador.'
      : 'Cada jugador tiene su propia partida guardada. Uno nuevo empieza el juego desde el principio, sin tocar la de los demás.'}</p>`
}

/** Play page: the card body. */
export function playersHtml(): string {
  return `<div id="fx-players">${playersInner()}</div>`
}

/** Top bar: who plays next (opens the choice on the Play page). */
export function playerChip(): string {
  const p = chosenPlayer()
  if (players.length < 2 && !p?.id) return '<span id="fx-player-chip" hidden></span>'
  const name = p?.name ?? 'Elegí jugador'
  return `<button type="button" class="btn sm ghost fx-player-chip" id="fx-player-chip" data-action="show-players"
      title="Quién juega: cada jugador tiene su propia partida">
    <span class="fx-player-avatar is-small" aria-hidden="true">${esc(p ? initial(p.name) : '?')}</span><span>Juega: ${esc(name)}</span>
  </button>`
}

export async function choosePlayer(id: string): Promise<void> {
  if (playing() || id === chosenId()) return
  if (id !== '' && !players.some(p => p.id === id)) return
  state.config.launch.player = id
  changed()
  await saveConfig()
  const p = chosenPlayer()
  if (p) setNotice(p.id && !p.hasSave ? `Juega ${p.name}: empieza desde el prólogo.` : `Juega ${p.name}.`)
}

/** The next player (TV mode: one button goes round them). */
export async function nextPlayer(): Promise<void> {
  if (players.length < 2) return
  const at = players.findIndex(p => p.id === chosenId())
  await choosePlayer(players[(at + 1) % players.length].id)
}

function dialog(id: string, title: string, about: string, body: string, actions: string): HTMLDialogElement {
  document.getElementById(id)?.remove()
  document.body.insertAdjacentHTML('beforeend', `<dialog class="fx-dialog" id="${id}" aria-labelledby="${id}-title">
    <form method="dialog" class="fx-dialog-body" id="${id}-form">
      <div class="fx-dialog-head">
        <span class="fx-dialog-icon">${PERSON}</span>
        <div><h2 id="${id}-title">${esc(title)}</h2><p>${esc(about)}</p></div>
      </div>
      ${body}
      <p class="fx-dialog-error" id="${id}-error" role="alert" hidden></p>
      <div class="fx-dialog-actions">${actions}</div>
    </form>
  </dialog>`)
  const box = document.getElementById(id) as HTMLDialogElement
  box.addEventListener('close', () => box.remove())
  return box
}

function fail(box: HTMLDialogElement, error: unknown): void {
  const out = box.querySelector<HTMLElement>('.fx-dialog-error')!
  out.textContent = String(error).replace(/^Error:\s*/, '')
  out.hidden = false
}

export function openAddPlayer(): void {
  const box = dialog('fx-add-player', 'Agregar jugador',
    'Tiene su propia partida: empieza el juego desde el prólogo, como la primera vez. Las partidas de los demás no se tocan.',
    `<label class="fx-field"><span>Nombre</span>
      <input class="input" id="fx-player-name" maxlength="24" autocomplete="off" spellcheck="false" placeholder="Por ejemplo: Papá" required></label>`,
    `<button type="button" class="btn ghost" data-close>Cancelar</button>
     <button type="submit" class="btn primary">${icons.check}<span>Agregar y elegir</span></button>`)
  const input = box.querySelector<HTMLInputElement>('#fx-player-name')!
  box.querySelector('[data-close]')!.addEventListener('click', () => box.close())
  box.querySelector('form')!.addEventListener('submit', async event => {
    event.preventDefault()
    try {
      const added = await invoke<Player>('add_player', { dataDir: state.config.paths.dataDir, name: input.value })
      box.close()
      await refreshPlayers()
      await choosePlayer(added.id)
    } catch (e) {
      fail(box, e)
    }
  })
  box.showModal()
  input.focus()
}

export function openEditPlayer(): void {
  const p = chosenPlayer()
  if (!p) return
  const box = dialog('fx-edit-player', `Jugador: ${p.name}`,
    p.id ? 'Podés cambiarle el nombre o borrarlo. Su partida no se pierde: queda guardada aparte, en la carpeta de datos (jugadores\\_borrados).'
      : 'El jugador principal usa la partida de siempre. Podés cambiarle el nombre; no se puede borrar.',
    `<label class="fx-field"><span>Nombre</span>
      <input class="input" id="fx-player-rename" maxlength="24" autocomplete="off" spellcheck="false" value="${esc(p.name)}" required></label>
     <div class="fx-player-confirm" id="fx-player-confirm" hidden>
       <p>¿Borrar a ${esc(p.name)}? Deja de aparecer acá y su partida se mueve a jugadores\\_borrados (no se borra del disco).</p>
       <button type="button" class="btn danger" id="fx-player-remove-yes"><span>Sí, borrar a ${esc(p.name)}</span></button>
     </div>`,
    `${p.id ? '<button type="button" class="btn ghost danger-text" id="fx-player-remove"><span>Borrar jugador</span></button>' : ''}
     <span class="fx-dialog-gap"></span>
     <button type="button" class="btn ghost" data-close>Cancelar</button>
     <button type="submit" class="btn primary">${icons.check}<span>Guardar nombre</span></button>`)
  const input = box.querySelector<HTMLInputElement>('#fx-player-rename')!
  box.querySelector('[data-close]')!.addEventListener('click', () => box.close())
  box.querySelector('#fx-player-remove')?.addEventListener('click', () => {
    box.querySelector<HTMLElement>('#fx-player-confirm')!.hidden = false
    box.querySelector<HTMLElement>('#fx-player-remove-yes')!.focus()
  })
  box.querySelector('#fx-player-remove-yes')?.addEventListener('click', async () => {
    try {
      await invoke('remove_player', { dataDir: state.config.paths.dataDir, id: p.id })
      box.close()
      state.config.launch.player = ''
      await saveConfig()
      await refreshPlayers()
      const first = chosenPlayer()
      setNotice(`Se borró a ${p.name}. Ahora juega ${first?.name ?? 'el jugador principal'}.`)
    } catch (e) {
      fail(box, e)
    }
  })
  box.querySelector('form')!.addEventListener('submit', async event => {
    event.preventDefault()
    try {
      await invoke('rename_player', { dataDir: state.config.paths.dataDir, id: p.id, name: input.value })
      box.close()
      await refreshPlayers()
    } catch (e) {
      fail(box, e)
    }
  })
  box.showModal()
  input.select()
}

/** Redraws what depends on whether the game is open (choices are locked). */
export function updatePlayers(): void {
  const box = document.getElementById('fx-players')
  if (!box) return
  const busy = playing()
  if (box.dataset.busy !== String(busy)) {
    box.dataset.busy = String(busy)
    box.innerHTML = playersInner()
  }
}
