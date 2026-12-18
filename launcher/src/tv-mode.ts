// FERNET: TV mode, the launcher full screen with big letters, used with the
// controller from the couch: Play, the profiles, a few switches and the last
// session. The controller is read with the browser's Gamepad API: the
// D-pad or the left stick moves, A chooses, B (or Esc) leaves TV mode, Menu
// plays. The keyboard's arrows, Enter and Esc work the same.
import { getCurrentWindow } from '@tauri-apps/api/window'
import { graphicsPresets, matchesPreset } from './graphics-presets'
import { saveConfig } from './persistence'
import { allPlayers, chosenPlayer } from './players'
import { compactGpuName } from './render'
import { state } from './state'
import type { LaunchOptions } from './types'
import { esc } from './ui'

const TOGGLES: [keyof LaunchOptions, string, string][] = [
  ['fpsGuard', 'Sostener 30 fps', 'Baja la distancia en la ciudad cuando hace falta'],
  ['lock30', '30 fps fijos', 'Cuadros parejos, ideal para la tele'],
  ['clips', 'Clips', 'View + RB guarda los últimos segundos'],
  ['fpsCounter', 'Contador de fps', 'Chiquito, en una esquina'],
]

let raf = 0
let ticker = 0
let lastDir = ''
let repeatAt = 0
let held: boolean[] = []

function overlay(): HTMLElement | null {
  return document.getElementById('fx-tv')
}

export function tvModeOn(): boolean {
  return !!overlay()
}

function backdrop(): string {
  const bg = document.getElementById('fx-backdrop')
  const image = bg ? getComputedStyle(bg).backgroundImage : ''
  return image && image !== 'none' ? image : ''
}

function tiles(): string {
  return graphicsPresets().map(p => `<button type="button" class="fx-tv-tile" data-tv data-tv-id="p-${esc(p.id)}"
      data-action="graphics-preset" data-profile="${esc(p.id)}" aria-pressed="false">
      <span class="fx-tv-tile-name">${esc(p.id === 'mypc' ? 'Mi PC' : p.label === 'Performance' ? 'Rendimiento' : p.label === 'Balanced' ? 'Equilibrado' : p.label === 'Quality' ? 'Calidad' : p.label)}</span>
      <span class="fx-tv-tile-desc">${esc(p.description)}</span>
    </button>`).join('')
}

function toggles(): string {
  return TOGGLES.map(([key, label, about]) => `<button type="button" class="fx-tv-tile fx-tv-toggle" data-tv data-tv-id="t-${key}"
      data-tv-toggle="${key}" aria-pressed="false">
      <span class="fx-tv-switch" aria-hidden="true"></span>
      <span class="fx-tv-tile-name">${esc(label)}</span>
      <span class="fx-tv-tile-desc">${esc(about)}</span>
    </button>`).join('')
}

function skeleton(): string {
  const bg = backdrop()
  return `<div class="fx-tv" id="fx-tv" role="dialog" aria-modal="true" aria-label="Modo TV">
    <div class="fx-tv-bg"${bg ? ` style='background-image:${bg}'` : ''}></div>
    <header class="fx-tv-top">
      <div class="fx-tv-brand">FERNET <span>modo TV</span></div>
      <div class="fx-tv-clock" id="fx-tv-clock"></div>
    </header>
    <main class="fx-tv-main">
      <h1 class="fx-tv-title">Grand Theft Auto VI</h1>
      <p class="fx-tv-sub" id="fx-tv-sub"></p>
      <div class="fx-tv-playrow">
        <button type="button" class="fx-tv-play" id="fx-tv-play" data-tv data-tv-id="play" data-action="topbar-launch">Jugar</button>
        <p class="fx-tv-status" id="fx-tv-status" role="status"></p>
      </div>
      <section class="fx-tv-row" id="fx-tv-players"><h2>¿Quién juega?</h2><div class="fx-tv-tiles">
        <button type="button" class="fx-tv-tile fx-tv-player" data-tv data-tv-id="player" data-action="next-player">
          <span class="fx-tv-tile-name" id="fx-tv-player-name"></span>
          <span class="fx-tv-tile-desc" id="fx-tv-player-desc"></span>
        </button>
      </div></section>
      <section class="fx-tv-row"><h2>Perfil de gráficos</h2><div class="fx-tv-tiles" id="fx-tv-profiles">${tiles()}</div></section>
      <section class="fx-tv-row"><h2>Opciones</h2><div class="fx-tv-tiles">${toggles()}</div></section>
      <section class="fx-tv-row fx-tv-bottom">
        <button type="button" class="fx-tv-small" data-tv data-tv-id="clips" data-action="open-clips-folder">Abrir clips y capturas</button>
        <button type="button" class="fx-tv-small" data-tv data-tv-id="exit" id="fx-tv-exit">Salir del modo TV</button>
      </section>
    </main>
    <footer class="fx-tv-help">
      <span><b class="fx-pad is-a">A</b> Elegir</span>
      <span><b class="fx-pad is-b">B</b> Salir del modo TV</span>
      <span><b class="fx-pad">☰</b> Jugar</span>
    </footer>
  </div>`
}

/** The parts that change: the play button, the status, what is chosen. */
function update(): void {
  const root = overlay()
  if (!root) return
  const main = document.getElementById('topbar-launch') as HTMLButtonElement | null
  const play = root.querySelector<HTMLButtonElement>('#fx-tv-play')!
  const playing = !!state.process?.active
  play.textContent = main?.textContent?.trim() || (playing ? 'Cerrar el juego' : 'Jugar')
  play.disabled = !!main?.disabled
  play.classList.toggle('is-running', playing)
  const status = root.querySelector<HTMLElement>('#fx-tv-status')!
  status.textContent = playing
    ? (state.process?.kind === 'play' ? 'Jugando. Cuando cierres el juego, volvés acá.' : 'Preparando shaders…')
    : main?.title || ''
  const gpu = compactGpuName(state.hardware?.gpu)
  const chosen = graphicsPresets().find(matchesPreset)
  root.querySelector<HTMLElement>('#fx-tv-sub')!.textContent = [gpu, chosen ? `Perfil: ${chosen.id === 'mypc' ? 'Mi PC' : root.querySelector(`[data-tv-id="p-${chosen.id}"] .fx-tv-tile-name`)?.textContent ?? ''}` : 'Ajustes a mano'].filter(Boolean).join(' · ')
  for (const tile of root.querySelectorAll<HTMLButtonElement>('[data-profile]')) {
    tile.setAttribute('aria-pressed', String(tile.dataset.profile === chosen?.id))
  }
  const profiles = root.querySelector<HTMLElement>('#fx-tv-profiles')!
  if (profiles.querySelectorAll('[data-profile]').length !== graphicsPresets().length) {
    const focused = (document.activeElement as HTMLElement | null)?.dataset.tvId
    profiles.innerHTML = tiles()
    if (focused) root.querySelector<HTMLElement>(`[data-tv-id="${focused}"]`)?.focus()
  }
  for (const tile of root.querySelectorAll<HTMLButtonElement>('[data-tv-toggle]')) {
    const key = tile.dataset.tvToggle as keyof LaunchOptions
    tile.setAttribute('aria-pressed', String(!!state.config.launch[key]))
  }
  // Who plays: one tile goes round the players (hidden with only one).
  const everyone = allPlayers()
  const player = chosenPlayer()
  const players = root.querySelector<HTMLElement>('#fx-tv-players')!
  players.hidden = everyone.length < 2
  root.querySelector<HTMLElement>('#fx-tv-player-name')!.textContent = player ? `Juega: ${player.name}` : 'Elegí quién juega'
  root.querySelector<HTMLElement>('#fx-tv-player-desc')!.textContent = playing
    ? 'Se cambia cuando cierres el juego'
    : `${player && player.id && !player.hasSave ? 'Empieza desde el prólogo. ' : 'Cada uno con su partida. '}A para pasar al siguiente`
  root.querySelector<HTMLButtonElement>('[data-tv-id="player"]')!.disabled = playing
  root.querySelector<HTMLElement>('#fx-tv-clock')!.textContent =
    new Date().toLocaleTimeString('es-AR', { hour: '2-digit', minute: '2-digit', hour12: false })
}

function items(): HTMLElement[] {
  const root = overlay()
  if (!root) return []
  return [...root.querySelectorAll<HTMLElement>('[data-tv]')].filter(item => item.offsetParent !== null)
}

/** Moves the focus to the nearest item that way. */
function move(dir: string): void {
  const all = items()
  if (!all.length) return
  const current = document.activeElement as HTMLElement | null
  if (!current || !all.includes(current)) {
    all[0].focus()
    return
  }
  const from = current.getBoundingClientRect()
  const cx = from.left + from.width / 2
  const cy = from.top + from.height / 2
  let best: HTMLElement | null = null
  let score = Infinity
  for (const item of all) {
    if (item === current) continue
    const r = item.getBoundingClientRect()
    const x = r.left + r.width / 2 - cx
    const y = r.top + r.height / 2 - cy
    const [along, across] = dir === 'up' ? [-y, x] : dir === 'down' ? [y, x] : dir === 'left' ? [-x, y] : [x, y]
    if (along <= 4) continue
    const s = along + 2.5 * Math.abs(across)
    if (s < score) {
      score = s
      best = item
    }
  }
  best?.focus()
  best?.scrollIntoView({ block: 'nearest', behavior: 'smooth' })
}

function activate(): void {
  const current = document.activeElement as HTMLElement | null
  if (current && items().includes(current)) current.click()
}

function poll(now: number): void {
  raf = requestAnimationFrame(poll)
  if (!document.hasFocus()) return
  const pad = [...(navigator.getGamepads?.() ?? [])].find(p => p?.connected)
  if (!pad) return
  const down = (i: number): boolean => !!pad.buttons[i]?.pressed
  const ax = pad.axes[0] ?? 0
  const ay = pad.axes[1] ?? 0
  const dir = down(12) || ay < -0.6 ? 'up' : down(13) || ay > 0.6 ? 'down' : down(14) || ax < -0.6 ? 'left' : down(15) || ax > 0.6 ? 'right' : ''
  if (dir && (dir !== lastDir || now >= repeatAt)) {
    move(dir)
    repeatAt = now + (dir !== lastDir ? 380 : 140)
  }
  lastDir = dir
  const pressed = (i: number): boolean => down(i) && !held[i]
  if (pressed(0)) activate()
  if (pressed(1)) exitTvMode()
  if (pressed(9)) document.getElementById('fx-tv-play')?.click()
  held = pad.buttons.map(b => b.pressed)
}

function onKey(event: KeyboardEvent): void {
  const dirs: Record<string, string> = { ArrowUp: 'up', ArrowDown: 'down', ArrowLeft: 'left', ArrowRight: 'right' }
  if (dirs[event.key]) {
    event.preventDefault()
    move(dirs[event.key])
  } else if (event.key === 'Escape') {
    event.preventDefault()
    exitTvMode()
  }
}

async function onClick(event: MouseEvent): Promise<void> {
  const button = (event.target as HTMLElement).closest<HTMLButtonElement>('button')
  if (!button) return
  if (button.id === 'fx-tv-exit') {
    exitTvMode()
    return
  }
  const key = button.dataset.tvToggle as keyof LaunchOptions | undefined
  if (key) {
    const launch = state.config.launch as unknown as Record<string, unknown>
    launch[key] = !launch[key]
    update()
    await saveConfig()
  }
  window.setTimeout(update, 120)
}

async function fullscreen(on: boolean): Promise<void> {
  try {
    await getCurrentWindow().setFullscreen(on)
  } catch { /* the window stays as it is */ }
}

export function enterTvMode(): void {
  if (tvModeOn()) return
  const app = document.getElementById('app') ?? document.body
  app.insertAdjacentHTML('beforeend', skeleton())
  const root = overlay()!
  root.addEventListener('keydown', onKey)
  root.addEventListener('click', event => { void onClick(event) })
  document.documentElement.classList.add('is-tv')
  update()
  ticker = window.setInterval(update, 1000)
  held = []
  raf = requestAnimationFrame(poll)
  void fullscreen(true)
  root.querySelector<HTMLElement>('#fx-tv-play')?.focus()
}

export function exitTvMode(): void {
  const root = overlay()
  if (!root) return
  cancelAnimationFrame(raf)
  window.clearInterval(ticker)
  root.remove()
  document.documentElement.classList.remove('is-tv')
  void fullscreen(false)
}
