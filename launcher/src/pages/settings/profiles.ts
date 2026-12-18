// FERNET: the profiles at the top of Settings (Rendimiento, Equilibrado,
// Calidad and "Mi PC" from the F12 test), and the cost of each option as F12
// measured it on this PC.
import { invoke } from '@tauri-apps/api/core'
import { graphicsPresets, matchesPreset } from '../../graphics-presets'
import { t } from '../../i18n'
import { formatChoiceLabel, tx } from '../../render'
import { state } from '../../state'
import type { F12Data } from '../../types'
import { esc } from '../../ui'
import { views } from '../../views'

/** Reads what F12 left beside settings.ini; redraws what shows it. */
export async function loadF12(): Promise<void> {
  const dataDir = state.config?.paths?.dataDir
  if (!dataDir) return
  try {
    const data = await invoke<F12Data>('load_f12_profile', { dataDir })
    state.f12 = { miPc: data?.miPc ?? null, f12: data?.f12 ?? null }
  } catch {
    return
  }
  views.refreshSettingsViewPreservingFocus()
}

export function renderProfiles(): string {
  const presets = graphicsPresets()
  const current = presets.find(matchesPreset)
  const cards = presets.map(item => `
    <button type="button" class="fx-profile${item.id === 'mypc' ? ' is-mine' : ''}" role="radio"
      data-action="graphics-preset" data-profile="${esc(item.id)}" aria-checked="${item === current}"
      ${state.hardwarePending ? ' disabled' : ''}>
      <span class="fx-profile-name">${tx(item.label)}</span>
      <span class="fx-profile-desc">${esc(item.description)}</span>
    </button>`)
  if (!presets.some(item => item.id === 'mypc')) {
    cards.push(`<div class="fx-profile is-mine is-empty" aria-disabled="true">
      <span class="fx-profile-name">${tx('My PC')}</span>
      <span class="fx-profile-desc">${tx('In the game, stand still on a street, press F12 and apply what it suggests: it is saved here.')}</span>
    </div>`)
  }
  return `<div class="fx-profiles-wrap">
    <h3 class="adv-section-title">${tx('Profiles')}</h3>
    <div class="fx-profiles" role="radiogroup" aria-label="${tx('Profiles')}">${cards.join('')}</div>
    <p class="setting-desc fx-profiles-note">${tx(current ? 'Profiles change graphics only: resolution, controls and the frame cap stay as they are.' : 'Your current mix matches no profile.')}</p>
    <div class="fx-share" data-setting-key="shareProfile">
      <button type="button" class="btn sm" data-action="share-profile"${state.f12?.miPc ? '' : ' disabled'} title="${tx('Copies a code with your My PC profile to paste to a friend with the same card.')}">${tx('Copy My PC code')}</button>
      <button type="button" class="btn sm ghost" data-action="import-profile">${tx('Use a friend\'s code')}</button>
    </div>
  </div>`
}

/** "F12: Bajo +7 fps" beside an option F12 measured, if it saved time. */
export function f12Cost(key: string): string {
  const result = state.f12?.f12?.results?.find(item => item.key === key)
  if (!result || !Number.isFinite(result.fps)) return ''
  const fps = Math.round(result.fps * 10) / 10
  const clear = result.clear === true && fps >= 0.5
  const text = clear
    ? t('F12: {0} +{1} fps', formatChoiceLabel(result.to), fps.toLocaleString(undefined, { maximumFractionDigits: 1 }))
    : t('F12: {0} ≈ same', formatChoiceLabel(result.to))
  const title = t('Measured by the F12 test on this PC')
  return `<span class="fx-cost${clear ? ' is-gain' : ''}" title="${esc(title)}">${esc(text)}</span>`
}
