import { advancedEngineFields, graphicsTabFields, postfxFields, upscalingTabFields, worldFields } from './controls'
import { t } from './i18n'
import { flushSettingWrites, saveConfig } from './persistence'
import { formatChoiceLabel, isNvidiaGpu, settingValue } from './render'
import { state } from './state'
import { type LaunchOptions, type Values } from './types'
import { views } from './views'

type GraphicsPreset = {
  launch: Partial<LaunchOptions>
  settings: Values
}

// FERNET: profiles for an RTX 20 card at 1080p (DLSS, no frame generation),
// plus "Mi PC": what the F12 test applied on this PC.
const profiles = [
  {
    id: 'performance', label: 'Performance', mode: 'performance',
    settings: {
      texture_detail: '1 level down', draw_scale: '60%', crowd_density: '50%', traffic_density: '50%',
      pom_quality: 'low', particle_quality: 'low', subsurface_scatter_quality: 'low', volumetrics_quality: 'low',
      motion_blur: 'off', depth_of_field: 'off',
    },
    summary: ['Draw distance {0}|60%', 'Textures {0}|1 level down', 'Relief, particles, skin and fog low'],
  },
  {
    id: 'balanced', label: 'Balanced', mode: 'performance',
    settings: {
      texture_detail: 'full', draw_scale: '70%', crowd_density: '50%', traffic_density: '50%',
      pom_quality: 'low', particle_quality: 'low', subsurface_scatter_quality: 'low', volumetrics_quality: 'default',
      motion_blur: 'default', depth_of_field: 'default',
    },
    summary: ['Draw distance {0}|70%', 'Textures {0}|full', 'Relief, particles and skin low'],
  },
  {
    id: 'quality', label: 'Quality', mode: 'balanced',
    settings: {
      texture_detail: 'full', draw_scale: '90%', crowd_density: '85%', traffic_density: '85%',
      pom_quality: 'medium', particle_quality: 'medium', subsurface_scatter_quality: 'default', volumetrics_quality: 'default',
      motion_blur: 'default', depth_of_field: 'default',
    },
    summary: ['Draw distance {0}|90%', 'Textures {0}|full', 'Relief and particles medium'],
  },
]

function presetOverrides(): [string, string][] {
  const pins = state.config.linux?.pins
  if (!pins) return []
  return (['upscaler', 'upscaler_mode', 'frame_generation'] as const)
    .flatMap(key => pins[key] ? [[key, pins[key]]] : [])
}

function upscalingPreset(nvidia: boolean, mode: string): GraphicsPreset {
  const provider = nvidia ? 'dlss' : 'fsr'
  const settings: Values = { upscaler: provider, upscaler_mode: mode, frame_generation: 'off' }
  // Compute the writable subset once. Matching, preview and apply must agree.
  for (const [key] of presetOverrides()) delete settings[key]
  return { launch: {}, settings }
}

/** FERNET: the date of a test, as dd/mm. */
function shortDate(unix: number): string {
  const date = new Date(unix * 1000)
  return `${String(date.getDate()).padStart(2, '0')}/${String(date.getMonth() + 1).padStart(2, '0')}`
}

function graphicsPresets() {
  const nvidia = isNvidiaGpu()
  const list = profiles.map(profile => {
    const { launch, settings } = upscalingPreset(nvidia, profile.mode)
    launch.console = 'series-s'
    Object.assign(settings, profile.settings)
    const description = [
      upscalingPresetLabel(nvidia, profile.mode),
      ...profile.summary.map(line => {
        const [text, value] = line.split('|')
        return value ? t(text, formatChoiceLabel(value)) : t(text)
      }),
    ].join(' · ')
    return { id: profile.id, label: profile.label, description, launch, settings }
  })
  const mine = state.f12?.miPc
  // Only graphics: the screen, the frame cap and the rest stay the player's.
  const graphicsKeys = new Set([
    ...list.flatMap(item => Object.keys(item.settings)),
    ...(mine?.changes ?? []).map(change => change.key),
    ...worldFields, ...postfxFields, 'upscaler', 'upscaler_mode',
  ])
  // A key the test left at its default is written as 'default', so picking
  // Mi PC after another profile undoes what that profile lowered.
  const mineSettings: Values = Object.fromEntries([...list.flatMap(item => Object.keys(item.settings))].map(key => [key, 'default']))
  for (const [key, value] of Object.entries(mine?.settings ?? {})) {
    if (graphicsKeys.has(key)) mineSettings[key] = value
  }
  if (mine && Object.keys(mine.settings ?? {}).length) {
    const gain = (mine.gain_fps ?? 0) > 0.5 ? t('+{0} fps', Math.round(mine.gain_fps ?? 0)) : ''
    const origin = mine.imported ? t('From a friend ({0})', shortDate(mine.when)) : t('F12 test of {0}', shortDate(mine.when))
    const count = mine.imported ? t('{0} settings', Object.keys(mine.settings).length) : t('{0} changes', mine.changes.length)
    list.push({
      id: 'mypc', label: 'My PC',
      description: [origin, gain, count].filter(Boolean).join(' · '),
      launch: {}, settings: mineSettings,
    })
  }
  return list
}

// Preserve the player's output size, FPS cap and other independent choices.
// Track them alongside the preset so changing any graphics row also clears it.
function graphicsSnapshot(): string {
  return JSON.stringify([...graphicsTabFields, ...postfxFields, ...upscalingTabFields, ...worldFields, ...advancedEngineFields]
    .map(key => key in state.config.launch ? state.config.launch[key as keyof LaunchOptions] : settingValue(key)))
}

const snapshotKey = 'vodka.graphicsPreset'
let snapshot: string | null = null
function matchesPreset({ launch, settings }: GraphicsPreset): boolean {
  if (state.hardwarePending) return false
  if (!snapshot) {
    try { snapshot = localStorage.getItem(snapshotKey) } catch { /* session only */ }
  }
  return (!snapshot || snapshot === graphicsSnapshot()) &&
    Object.entries(launch).every(([key, value]) => state.config.launch[key as keyof LaunchOptions] === value) &&
    Object.entries(settings).every(([key, value]) => settingValue(key) === value)
}

function applyPreset({ launch, settings }: GraphicsPreset, label?: string): void {
  if (Object.keys(launch).length) {
    Object.assign(state.config.launch, launch)
    void saveConfig().catch(() => undefined) // saveConfig reports the error.
  }
  for (const [key, value] of Object.entries(settings)) {
    state.pendingSettingWrites[key] = value
    if (value === 'default') delete state.values[key]
    else state.values[key] = value
  }
  void flushSettingWrites(label)
}

function applyGraphicsPreset(id: string): void {
  const preset = graphicsPresets().find(item => item.id === id)
  if (!preset || state.hardwarePending) return
  applyPreset(preset, presetOverrides().length ? preset.description : t(preset.label))
  snapshot = graphicsSnapshot()
  try { localStorage.setItem(snapshotKey, snapshot) } catch { /* session only */ }
  views.refreshSettingsViewPreservingFocus()
}

// FERNET: DLSS (FSR off NVIDIA) without frame generation, which RTX 20
// cards do not have.
function upscalingPresetLabel(nvidia: boolean, mode = 'performance'): string {
  const overrides = presetOverrides()
  if (overrides.length) {
    const { settings } = upscalingPreset(nvidia, mode)
    const applied = ['upscaler', 'upscaler_mode', 'frame_generation']
      .filter(key => key in settings)
      .map(key => t('{0}: {1}', t(state.definitions.get(key)?.label ?? key), formatChoiceLabel(settings[key])))
    const excluded = overrides.map(([key, value]) =>
      t('{0}: {1}', t(state.definitions.get(key)?.label ?? key), formatChoiceLabel(value)))
    return [...applied, t('Unchanged by preset · {0}', excluded.join(', '))].join(' · ')
  }
  return t('{0} {1}', nvidia ? 'DLSS' : 'FSR', formatChoiceLabel(mode))
}

// The Settings shortcut changes only upscaling and frame generation.
function applyBestPreset(): void {
  if (state.hardwarePending) return
  const nvidia = isNvidiaGpu()
  applyPreset(upscalingPreset(nvidia, 'performance'), upscalingPresetLabel(nvidia))
  views.refreshSettingsViewPreservingFocus()
}

export { applyBestPreset, applyGraphicsPreset, applyPreset, graphicsPresets, matchesPreset, presetOverrides, upscalingPresetLabel }
