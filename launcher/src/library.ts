// FERNET: the library page's cover and the play stats under it (Steam-like).
import { invoke } from '@tauri-apps/api/core'
import { open } from '@tauri-apps/plugin-dialog'
import defaultCover from './assets/portada-fernet.jpg'
import { setNotice } from './feedback'
import { state } from './state'
import { esc } from './ui'

interface PlayStats {
  totalSeconds: number
  sessions: number
  lastStart: number | null
  lastSeconds: number
  lastAvgFps: number | null
  bestAvgFps: number | null
}

let stats: PlayStats | null = null
let customCover = false

export const libIcons = {
  clock: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/></svg>`,
  calendar: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><rect x="3.5" y="5" width="17" height="15" rx="2.5"/><path d="M3.5 10h17M8 3v4M16 3v4"/></svg>`,
  gauge: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><path d="M4.5 17a8.5 8.5 0 1 1 15 0"/><path d="m12 13 4-5"/><circle cx="12" cy="13.5" r="1.3" fill="currentColor"/></svg>`,
  chip: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><rect x="6" y="6" width="12" height="12" rx="2"/><path d="M9 3v3M15 3v3M9 18v3M15 18v3M3 9h3M3 15h3M18 9h3M18 15h3"/></svg>`,
  image: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="4.5" width="18" height="15" rx="2.5"/><circle cx="9" cy="10" r="1.8"/><path d="m4 18 5.5-5 4 3.5L17 13l3.5 3"/></svg>`,
  gear: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z"/></svg>`,
  link: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3.5" y="3.5" width="17" height="17" rx="4"/><path d="M9.5 14.5 15 9M10 9h5v5"/></svg>`,
  info: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 11v5.5M12 7.6v.1"/></svg>`,
}

function playTime(seconds: number): string {
  if (seconds < 60) return '0 minutos'
  const minutes = Math.round(seconds / 60)
  if (minutes < 60) return `${minutes} ${minutes === 1 ? 'minuto' : 'minutos'}`
  const hours = seconds / 3600
  return `${hours < 10 ? hours.toFixed(1).replace('.', ',') : Math.round(hours)} horas`
}

function lastSession(start: number | null): string {
  if (!start) return 'Nunca'
  const date = new Date(start * 1000)
  const today = new Date()
  const days = Math.floor((new Date(today.toDateString()).getTime() - new Date(date.toDateString()).getTime()) / 86400000)
  if (days <= 0) return 'Hoy'
  if (days === 1) return 'Ayer'
  if (days < 7) return `Hace ${days} días`
  return date.toLocaleDateString('es-AR', { day: 'numeric', month: 'short' })
}

function stat(icon: string, label: string, value: string, extra = ''): string {
  return `<div class="fx-stat">${icon}<div><span class="fx-stat-label">${esc(label)}</span><span class="fx-stat-value${extra}">${esc(value)}</span></div></div>`
}

/** The stats beside the Play button (cheap: called with every chrome update). */
export function drawStats(): void {
  const host = document.getElementById('fx-stats')
  if (!host) return
  const playing = !!state.process?.active && state.process.kind === 'play'
  const s = stats
  const fps = s?.lastAvgFps != null ? `${Math.round(s.lastAvgFps)} fps` : '—'
  const html = [
    stat(libIcons.calendar, 'Última sesión', playing ? 'Jugando ahora' : lastSession(s?.lastStart ?? null), playing ? ' is-live' : ''),
    stat(libIcons.clock, 'Tiempo de juego', playTime(s?.totalSeconds ?? 0)),
    stat(libIcons.gauge, 'FPS promedio', fps),
    stat(libIcons.chip, 'Motor FERNET', state.boot?.appVersion ? `v${state.boot.appVersion}` : '—'),
  ].join('')
  if (host.dataset.html !== html) {
    host.innerHTML = html
    host.dataset.html = html
  }
}

export async function refreshStats(): Promise<void> {
  try {
    stats = await invoke<PlayStats>('play_stats')
  } catch {
    stats = null
  }
  drawStats()
  const sessions = document.getElementById('fx-sessions')
  if (sessions) sessions.innerHTML = sessionsHtml()
}

export function sessionsHtml(): string {
  const s = stats
  if (!s || !s.sessions) return '<p class="fx-muted">Todavía no jugaste con FERNET.</p>'
  const best = s.bestAvgFps != null ? `${Math.round(s.bestAvgFps)} fps` : '—'
  const last = s.lastSeconds ? playTime(s.lastSeconds) : '—'
  return `<dl class="fx-dl">
    <div><dt>Partidas</dt><dd>${s.sessions}</dd></div>
    <div><dt>Última partida</dt><dd>${esc(last)}</dd></div>
    <div><dt>Mejor promedio</dt><dd>${esc(best)}</dd></div>
  </dl>`
}

function paintCover(url: string): void {
  for (const id of ['fx-lib-cover', 'fx-backdrop']) {
    const node = document.getElementById(id)
    if (node) node.style.backgroundImage = `url("${url}")`
  }
  document.getElementById('app-frame')?.classList.toggle('has-custom-cover', customCover)
  const reset = document.getElementById('fx-cover-reset')
  if (reset) reset.hidden = !customCover
}

export async function loadCover(): Promise<void> {
  let url: string | null = null
  try {
    url = await invoke<string | null>('get_cover')
  } catch { /* fall back to ours */ }
  customCover = !!url
  paintCover(url ?? defaultCover)
}

export async function pickCover(): Promise<void> {
  const picked = await open({ multiple: false, directory: false, filters: [{ name: 'Imágenes', extensions: ['jpg', 'jpeg', 'png', 'webp'] }] })
  if (typeof picked !== 'string') return
  try {
    await invoke<void>('set_cover', { path: picked })
    await loadCover()
    setNotice('Portada cambiada.')
  } catch (e) {
    setNotice(String(e), true)
  }
}

export async function resetCover(): Promise<void> {
  try {
    await invoke<void>('set_cover', { path: '' })
    await loadCover()
  } catch (e) {
    setNotice(String(e), true)
  }
}

export function libraryHtml(): string {
  return `<section class="fx-lib" id="fx-lib" aria-label="Grand Theft Auto VI">
    <div class="fx-lib-cover" id="fx-lib-cover"></div>
    <div class="fx-lib-shade"></div>
    <div class="fx-lib-head">
      <span class="fx-eyebrow">Xbox Series · motor FERNET</span>
      <h2 class="fx-lib-title">Grand Theft Auto VI</h2>
    </div>
    <div class="fx-lib-corner">
      <button type="button" class="fx-chip-btn" data-action="fx-cover" title="Elegir una imagen de tu PC">${libIcons.image}<span>Cambiar portada</span></button>
      <button type="button" class="fx-chip-btn" id="fx-cover-reset" data-action="fx-cover-reset" title="Volver a la portada de FERNET" hidden>Restaurar</button>
    </div>
  </section>`
}

export function toolsHtml(): string {
  return `<div class="fx-tools">
    <button type="button" class="fx-icon-btn" data-action="game-shortcut" title="Acceso directo con ícono" aria-label="Acceso directo con ícono">${libIcons.link}</button>
    <button type="button" class="fx-icon-btn" data-action="fx-cover" title="Cambiar portada" aria-label="Cambiar portada">${libIcons.image}</button>
    <button type="button" class="fx-icon-btn" data-jump-settings="graphics" title="Ajustes" aria-label="Ajustes">${libIcons.gear}</button>
    <button type="button" class="fx-icon-btn" data-tab="System" title="Sistema" aria-label="Sistema">${libIcons.info}</button>
  </div>`
}
