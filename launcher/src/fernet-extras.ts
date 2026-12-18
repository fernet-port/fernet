// FERNET 0.8: clips and screenshots, the "Mi PC" profile as a code for a
// friend, the daily save backup and "Novedades" after an update.
import { invoke } from '@tauri-apps/api/core'
import { open } from '@tauri-apps/plugin-dialog'
import { icons } from './controls'
import { setNotice } from './feedback'
import { saveConfig } from './persistence'
import { loadF12 } from './pages/settings/profiles'
import { refreshPlayers } from './players'
import { state } from './state'
import { esc } from './ui'
import { views } from './views'

// ── Clips ───────────────────────────────────────────────────────────────

type Kind = 'clip' | 'grabacion' | 'captura'
interface Capture { name: string; kind: Kind; bytes: number; modified: number }
interface Captures { folder: string; items: Capture[] }

let captures: Captures | null = null

const KIND: Record<Kind, string> = { clip: 'Clip', grabacion: 'Grabación', captura: 'Captura' }

function clipsDir(): string {
  return (state.config?.launch?.clipsDir ?? '').trim()
}

function when(seconds: number): string {
  const date = new Date(seconds * 1000)
  const today = new Date()
  const days = Math.floor((new Date(today.toDateString()).getTime() - new Date(date.toDateString()).getTime()) / 86400000)
  const time = date.toLocaleTimeString('es-AR', { hour: '2-digit', minute: '2-digit', hour12: false })
  if (days <= 0) return `Hoy ${time}`
  if (days === 1) return `Ayer ${time}`
  return date.toLocaleDateString('es-AR', { day: 'numeric', month: 'short' }) + ` ${time}`
}

function size(bytes: number): string {
  if (bytes < 1024 * 1024) return `${Math.max(1, Math.round(bytes / 1024))} KB`
  const mb = bytes / (1024 * 1024)
  return mb < 1024 ? `${Math.round(mb)} MB` : `${(mb / 1024).toFixed(1).replace('.', ',')} GB`
}

export async function refreshCaptures(): Promise<void> {
  try {
    captures = await invoke<Captures>('list_captures', { dir: clipsDir() })
  } catch {
    captures = null
  }
  const host = document.getElementById('fx-captures')
  if (host) host.innerHTML = capturesHtml()
  const folder = document.getElementById('fx-clips-folder')
  if (folder) folder.innerHTML = clipsFolderInner()
}

/** The Play page's card: the newest captures and the controls. */
export function capturesHtml(): string {
  const items = captures?.items.slice(0, 5) ?? []
  const list = items.length
    ? `<ul class="fx-captures">${items.map(item => `<li>
        <button type="button" class="fx-capture" data-action="open-capture" data-name="${esc(item.name)}" title="${esc(item.name)}">
          <span class="fx-capture-kind is-${item.kind}">${KIND[item.kind]}</span>
          <span class="fx-capture-when">${esc(when(item.modified))}</span>
          <span class="fx-capture-size">${esc(size(item.bytes))}</span>
        </button></li>`).join('')}</ul>`
    : '<p class="fx-muted">Todavía no guardaste clips ni capturas.</p>'
  return `${list}
    <dl class="fx-keys">
      <div><dt>Clip</dt><dd>View + RB · Alt + F8</dd></div>
      <div><dt>Grabar</dt><dd>View + LB · Alt + F7</dd></div>
      <div><dt>Captura</dt><dd>View + Y · Alt + F6</dd></div>
    </dl>
    <button type="button" class="btn sm" data-action="open-clips-folder">${icons.folder}<span>Abrir carpeta</span></button>`
}

function clipsFolderInner(): string {
  const custom = clipsDir()
  const shown = custom || captures?.folder || 'Videos\\FERNET'
  return `<input class="input" dir="ltr" readonly value="${esc(shown)}" title="${esc(shown)}" aria-label="Carpeta de clips">
    <button type="button" class="btn sm" data-action="open-clips-folder">${icons.folder}<span>Abrir</span></button>
    <button type="button" class="btn sm" data-action="pick-clips-dir"><span>Cambiar…</span></button>
    ${custom ? '<button type="button" class="btn sm ghost" data-action="reset-clips-dir"><span>Predeterminada</span></button>' : ''}`
}

/** Settings → FERNET: where the clips go. */
export function renderClipsFolderRow(): string {
  return `<div class="setting-row is-path-row" data-setting-key="clipsFolder">
    <div class="setting-path-head"><div class="setting-info">
      <div class="setting-label-row"><span class="setting-label">Carpeta de clips</span></div>
      <p class="setting-desc">Clips, grabaciones y capturas del juego. Si no elegís otra, Videos\\FERNET.</p>
    </div></div>
    <div class="path-input-group" id="fx-clips-folder">${clipsFolderInner()}</div>
  </div>`
}

async function setClipsDir(dir: string): Promise<void> {
  state.config.launch.clipsDir = dir
  await saveConfig()
  await refreshCaptures()
}

export async function runClipsAction(name: string, button?: HTMLButtonElement): Promise<void> {
  try {
    switch (name) {
      case 'open-clips-folder':
        await invoke('open_clips_folder', { dir: clipsDir() })
        break
      case 'open-capture':
        await invoke('open_capture', { dir: clipsDir(), name: button?.dataset.name ?? '' })
        break
      case 'pick-clips-dir': {
        const picked = await open({ directory: true, multiple: false, defaultPath: clipsDir() || captures?.folder || undefined })
        if (typeof picked === 'string' && picked) await setClipsDir(picked)
        break
      }
      case 'reset-clips-dir':
        await setClipsDir('')
        break
    }
  } catch (error) {
    setNotice(error, true)
  }
}

// ── Sharing the "Mi PC" profile ─────────────────────────────────────────

export async function shareProfile(): Promise<void> {
  try {
    const code = await invoke<string>('export_profile', { dataDir: state.config.paths.dataDir })
    await navigator.clipboard.writeText(code)
    setNotice('Código de "Mi PC" copiado. Pegáselo a un amigo con la misma placa: lo carga en Ajustes → FERNET → Usar código.')
  } catch (error) {
    setNotice(error, true)
  }
}

export function openImportProfile(): void {
  document.getElementById('fx-import-dialog')?.remove()
  document.body.insertAdjacentHTML('beforeend', `<dialog class="fx-dialog" id="fx-import-dialog" aria-labelledby="fx-import-title">
    <form method="dialog" class="fx-dialog-body" id="fx-import-form">
      <div class="fx-dialog-head">
        <span class="fx-dialog-icon">${icons.copy}</span>
        <div>
          <h2 id="fx-import-title">Usar el perfil de un amigo</h2>
          <p>Pegá el código que te pasaron (empieza con FERNET1-). Reemplaza tu perfil "Mi PC"; podés volver a hacer la prueba F12 cuando quieras.</p>
        </div>
      </div>
      <label class="fx-field">
        <span>Código</span>
        <textarea class="input fx-code" id="fx-import-code" rows="4" spellcheck="false" dir="ltr" placeholder="FERNET1-…" required></textarea>
      </label>
      <p class="fx-dialog-error" id="fx-import-error" role="alert" hidden></p>
      <div class="fx-dialog-actions">
        <button type="button" class="btn ghost" id="fx-import-cancel">Cancelar</button>
        <button type="submit" class="btn primary" id="fx-import-apply">${icons.check}<span>Usar este perfil</span></button>
      </div>
    </form>
  </dialog>`)
  const dialog = document.getElementById('fx-import-dialog') as HTMLDialogElement
  const code = dialog.querySelector<HTMLTextAreaElement>('#fx-import-code')!
  const error = dialog.querySelector<HTMLElement>('#fx-import-error')!
  dialog.querySelector('#fx-import-cancel')!.addEventListener('click', () => dialog.close())
  dialog.addEventListener('close', () => dialog.remove())
  dialog.querySelector('#fx-import-form')!.addEventListener('submit', async event => {
    event.preventDefault()
    try {
      const count = await invoke<number>('import_profile', { dataDir: state.config.paths.dataDir, code: code.value })
      dialog.close()
      await loadF12()
      setNotice(`Perfil cargado (${count} ajustes). Elegí "Mi PC" en los perfiles para usarlo.`)
    } catch (e) {
      error.textContent = String(e)
      error.hidden = false
    }
  })
  dialog.showModal()
  code.focus()
}

// ── Daily save backup ───────────────────────────────────────────────────

let backedUp = false

/** Once a launch: a backup of the saves if they changed and the newest
 * backup is a day old (the Saves page lists it). */
export async function dailySaveBackup(): Promise<void> {
  const dataDir = state.config?.paths?.dataDir
  if (backedUp || !dataDir) return
  backedUp = true
  try {
    await invoke<boolean>('daily_save_backup', { dataDir })
  } catch { /* the next launch tries again */ }
}

// ── "Novedades" after an update ─────────────────────────────────────────

const SEEN = 'fernet.notesSeen'
const notes = import.meta.glob('../../.github/release-notes/*.md', { query: '?raw', import: 'default', eager: true }) as Record<string, string>

function notesFor(version: string): string | null {
  const entry = Object.entries(notes).find(([path]) => path.endsWith(`/v${version}.md`))
  return entry ? entry[1] : null
}

/** A small Markdown: headings, paragraphs, lists, bold and links. */
function markdown(text: string): string {
  const inline = (line: string): string => esc(line)
    .replace(/\*\*(.+?)\*\*/g, '<strong>$1</strong>')
    .replace(/\[([^\]]+)\]\((https:\/\/[^)\s]+)\)/g, '<a href="$2" target="_blank" rel="noreferrer">$1</a>')
    .replace(/\[([^\]]+)\]\([^)]*\)/g, '$1')
    .replace(/`([^`]+)`/g, '<code>$1</code>')
  const out: string[] = []
  let list = false
  for (const raw of text.split('\n')) {
    const line = raw.trimEnd()
    const item = /^\s*[-*] (.*)$/.exec(line)
    if (item) {
      if (!list) out.push('<ul>')
      list = true
      out.push(`<li>${inline(item[1])}</li>`)
      continue
    }
    if (list) {
      out.push('</ul>')
      list = false
    }
    const heading = /^(#{1,3}) (.*)$/.exec(line)
    if (heading) out.push(`<h${heading[1].length + 1}>${inline(heading[2])}</h${heading[1].length + 1}>`)
    else if (line.trim()) out.push(`<p>${inline(line)}</p>`)
  }
  if (list) out.push('</ul>')
  return out.join('')
}

/** After an update (a version not seen before), its notes once. A new
 * install (still setting up) only remembers the version. */
export function showNewsOnce(): void {
  const version = state.boot?.appVersion
  if (!version) return
  let seen: string | null = null
  try { seen = localStorage.getItem(SEEN) } catch { /* no storage */ }
  try { localStorage.setItem(SEEN, version) } catch { /* no storage */ }
  if (seen === version || (!seen && state.firstRunPending)) return
  const text = notesFor(version)
  if (!text) return
  showNews(version, text)
}

export function showNews(version: string, text = notesFor(version) ?? ''): void {
  if (!text) return
  document.getElementById('fx-news-dialog')?.remove()
  document.body.insertAdjacentHTML('beforeend', `<dialog class="fx-dialog fx-news" id="fx-news-dialog" aria-labelledby="fx-news-title">
    <div class="fx-dialog-body">
      <div class="fx-dialog-head">
        <span class="fx-dialog-icon">${icons.check}</span>
        <div><h2 id="fx-news-title">Novedades de FERNET ${esc(version)}</h2><p>Se instaló sola. Esto es lo nuevo:</p></div>
      </div>
      <div class="fx-news-body">${markdown(text.replace(/^## .*\n/, ''))}</div>
      <div class="fx-dialog-actions">
        <button type="button" class="btn primary" id="fx-news-ok">${icons.check}<span>Buenísimo</span></button>
      </div>
    </div>
  </dialog>`)
  const dialog = document.getElementById('fx-news-dialog') as HTMLDialogElement
  dialog.querySelector('#fx-news-ok')!.addEventListener('click', () => dialog.close())
  dialog.addEventListener('close', () => dialog.remove())
  dialog.showModal()
}

export function refreshAfterPlay(): void {
  void refreshCaptures()
  void refreshPlayers()
  views.updateChrome()
}
