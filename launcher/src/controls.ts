import type { Definition, LaunchOptions, PathCheckState, Paths, ProcessKind, SettingsTab } from './types'

const requiredPaths: Record<ProcessKind, (keyof Paths)[]> = {
  play: ['gameDir', 'larpExe', 'dataDir', 'cacheDir'],
  shaders: ['gameDir', 'larpExe', 'cacheDir'],
  profile: ['larpExe'],
}

export function pathsReady(kind: ProcessKind, states: Record<keyof Paths, PathCheckState>): boolean {
  return requiredPaths[kind].every(key => states[key].state === 'ok')
}

export interface PathFieldMeta {
  key: keyof Paths
  label: string
  shortLabel: string
  optional?: boolean
  advanced?: boolean
  ext?: string
  help: string
}

export const pathFields: PathFieldMeta[] = [
  {
    key: 'gameDir',
    label: 'Game Folder',
    shortLabel: 'Game',
    help: 'Folder containing game_scarlett_master.exe',
  },
  {
    key: 'larpExe',
    label: 'FERNET core',
    shortLabel: 'FERNET core',
    ext: 'exe',
    help: 'Path to the FERNET core',
  },
  {
    key: 'dataDir',
    label: 'Data Directory',
    shortLabel: 'Data',
    help: 'Saves and settings.ini',
  },
  {
    key: 'cacheDir',
    label: 'Shader Cache Directory',
    shortLabel: 'Cache',
    help: 'Compiled shaders and pipeline cache',
  },
  {
    key: 'bindings',
    label: 'Mouse & Keyboard Bindings',
    shortLabel: 'Bindings',
    optional: true,
    ext: 'ini',
    help: 'Optional custom bindings.ini file',
  },
  {
    key: 'shaderReplace',
    label: 'Shader Replacements Folder',
    shortLabel: 'Shaders',
    optional: true,
    advanced: true,
    help: 'Leave blank to use bundled shader-replace/',
  },
]

export type LaunchControlType = 'segmented' | 'select' | 'toggle' | 'integer' | 'decimal' | 'dll'

export interface LaunchFieldMeta {
  key: keyof LaunchOptions
  label: string
  description: string
  control: LaunchControlType
  choices?: [string, string][]
  placeholder?: string
  unit?: string
  min?: number
  max?: number
}

const pairChoices = (...values: string[]): [string, string][] => values.map(v => [v, v])

export const launchFields: LaunchFieldMeta[] = [
  {
    key: 'console',
    label: 'Console Profile',
    description: 'Series S uses less video memory. Series X shows more detail.',
    control: 'segmented',
    choices: [
      ['series-s', 'Series S'],
      ['series-x', 'Series X'],
    ],
  },
  {
    key: 'useMfgUnlocker',
    label: 'Frame generation unlocker',
    description: 'Enables DLSS frame generation on RTX 20, 30 and 40 series cards.',
    control: 'toggle',
  },
  {
    key: 'perfOverlay',
    label: 'Performance Overlay',
    description: 'Press F9 to show FPS, frame time and video memory use.',
    control: 'toggle',
  },
  {
    key: 'hidePipelineBanner',
    label: 'Hide compilation progress',
    description: 'Hides the progress bar. Compilation continues in the background.',
    control: 'toggle',
  },
  {
    key: 'dsInput',
    label: 'PlayStation input',
    description: 'Auto keeps your input overrides. Try SDL if your controller does not respond.',
    control: 'select',
    choices: [
      ['auto', 'Auto'],
      ['native', 'Native input'],
      ['sdl', 'SDL'],
    ],
  },
  {
    key: 'dsTriggers',
    label: 'DualSense Adaptive Triggers',
    description: '',
    control: 'toggle',
  },
  {
    key: 'dsTriggerStrength',
    label: 'Trigger Strength',
    description: '',
    control: 'select',
    choices: [
      ['strong', 'Strong (PS5)'],
      ['medium', 'Medium'],
      ['weak', 'Weak'],
      ['off', 'Off'],
    ],
  },
  {
    key: 'dsLightbar',
    label: 'Light Bar',
    description: '',
    control: 'select',
    choices: [
      ['dynamic', 'Dynamic (game)'],
      ['off', 'Off'],
      ['blue', 'Blue'],
      ['red', 'Red'],
      ['amber', 'Amber'],
      ['magenta', 'Magenta'],
      ['white', 'White'],
    ],
  },
  {
    key: 'dsHaptics',
    label: 'DualSense Haptics (USB)',
    description: 'Connect by USB for detailed vibration effects.',
    control: 'toggle',
  },
  {
    key: 'ultrawide',
    label: 'Ultrawide',
    description: '',
    control: 'toggle',
  },
  {
    key: 'allowTearing',
    label: 'Allow tearing',
    description: 'Reduces input delay. Turn off if you see horizontal lines.',
    control: 'toggle',
  },
  {
    key: 'vsync',
    label: 'VSync',
    description: 'Prevents screen tearing but can add input delay.',
    control: 'toggle',
  },
  {
    key: 'gameLanguage',
    label: 'Game Language',
    description: '',
    control: 'select',
    choices: [
      ['auto', 'System Default'],
      ['en-US', 'English'],
      ['fr-FR', 'Français'],
      ['de-DE', 'Deutsch'],
      ['it-IT', 'Italiano'],
      ['es-ES', 'Español (España)'],
      ['es-MX', 'Español (Latinoamérica)'],
      ['pt-BR', 'Português (Brasil)'],
      ['pt-PT', 'Português (Portugal)'],
      ['ru-RU', 'Русский'],
      ['pl-PL', 'Polski'],
      ['ko-KR', '한국어'],
      ['zh-CN', '简体中文'],
      ['zh-TW', '繁體中文'],
    ],
  },
  {
    key: 'fpsGuard',
    label: 'Hold 30 fps',
    description: 'In heavy places (the city, driving) FERNET lowers the draw distance a little while you are under 30 fps, and gives it back when there is room. Your saved setting does not change.',
    control: 'toggle',
  },
  {
    key: 'lock30',
    label: '30 fps fixed',
    description: 'Caps the game at 30 fps with even frames. Smoother than jumping between 25 and 40, above all on a TV.',
    control: 'toggle',
  },
  {
    key: 'fpsCounter',
    label: 'Small fps counter',
    description: 'Shows only the frame rate, small, in a corner (and REC while recording). F9 cycles counter, panel and full panel.',
    control: 'toggle',
  },
  {
    key: 'clips',
    label: 'Clips',
    description: 'Keeps the last seconds ready to save as a clip: View + RB on the controller, Alt + F8 on the keyboard. Uses the card\'s video encoder, not the game\'s power. View + LB records, View + Y takes a screenshot.',
    control: 'toggle',
  },
  {
    key: 'clipSeconds',
    label: 'Clip length',
    description: 'How much of what just happened a clip keeps.',
    control: 'select',
    choices: [
      ['15', '15 seconds'],
      ['30', '30 seconds'],
      ['60', '1 minute'],
      ['90', '1 and a half minutes'],
    ],
  },
  {
    key: 'clipQuality',
    label: 'Video quality',
    description: 'Higher quality makes bigger files. It does not change the game\'s frame rate.',
    control: 'select',
    choices: [
      ['liviana', 'Light (10 Mbps)'],
      ['normal', 'Normal (16 Mbps)'],
      ['alta', 'High (24 Mbps)'],
    ],
  },
  {
    key: 'clipsAudio',
    label: 'Clip sound',
    description: 'Only the game leaves out Discord, music and other apps.',
    control: 'select',
    choices: [
      ['juego', 'Only the game'],
      ['todo', 'Everything on the PC'],
      ['no', 'No sound'],
    ],
  },
  {
    key: 'tvMode',
    label: 'Open in TV mode',
    description: 'The launcher opens full screen, with big letters, to use with the controller from the couch.',
    control: 'toggle',
  },
  {
    key: 'overlayGlass',
    label: 'Glass panels',
    description: 'The in-game panels (F9, F10, F12) show the game blurred behind them. Turn it off if they look black or flicker.',
    control: 'toggle',
  },
  {
    key: 'discordPresence',
    label: 'Discord status',
    description: 'Shows on Discord that you are playing, with your card, frame rate and play time.',
    control: 'toggle',
  },
  {
    key: 'autoMinimize',
    label: 'Minimize Launcher While Playing',
    description: 'Restores the launcher when you quit the game.',
    control: 'toggle',
  },
  {
    key: 'skipIntro',
    label: 'Skip Intro Movies',
    description: '',
    control: 'toggle',
  },
  {
    key: 'weatherFix',
    label: 'Dynamic Weather Fix (Experimental)',
    description: 'Try this if the weather stops changing.',
    control: 'toggle',
  },
  {
    key: 'rainFix',
    label: 'Rain Fix (Experimental)',
    description: 'Restores missing rain in free roam on build 1.0.2.1. Missions and cutscenes keep their own weather.',
    control: 'toggle',
  },
  {
    key: 'asyncCompute',
    label: 'Async Compute Queue',
    description: 'Can improve smoothness. Turn off if your graphics driver crashes.',
    control: 'toggle',
  },
  {
    key: 'prepareMode',
    label: 'Shader preparation',
    description: 'Full prepares the most before play. Balanced uses your play history. Fast saves time but may cause more stutter in new areas.',
    control: 'select',
    choices: [['full', 'Full'], ['balanced', 'Balanced'], ['fast', 'Fast']],
  },
  {
    key: 'gpuCrashDiagnostics',
    label: 'GPU crash details',
    description: 'Save extra details in launcher.log after a GPU crash. May reduce performance.',
    control: 'toggle',
  },
  {
    key: 'lazyPipelines',
    label: 'Lazy Pipeline Compilation',
    description: 'Loads faster but new areas may stutter the first time.',
    control: 'toggle',
  },
  {
    key: 'subrenderWorkers',
    label: 'Rendering threads',
    description: 'Choose Auto to match your CPU or select 5 to 8 rendering threads.',
    control: 'select',
    choices: [['0', 'Auto'], ...pairChoices('5', '6', '7', '8')],
  },
  {
    key: 'dlssPreset',
    label: 'DLSS model preset',
    description: 'Changes how DLSS rebuilds the image. Leave on Auto if unsure.',
    control: 'select',
    choices: [['default', 'Default (K; E en RTX 20)'], ...pairChoices('M', 'L', 'K', 'J', 'E', 'D', 'C', 'B', 'A')],
  },
  {
    key: 'dlssInt8',
    label: 'DLSS INT8 Acceleration (RTX 20/30)',
    description: 'Speeds up DLSS on RTX 20 and 30 series cards. Replaces the frame generation unlocker when active.',
    control: 'select',
    choices: [
      ['off', 'Off (Stock FP16)'],
      ['auto-precision', 'Auto · Precision (INT8)'],
      ['auto-performance', 'Auto · Performance (INT8 2:4)'],
      ['m-int8', 'Preset M · Precision (INT8)'],
      ['m-perf', 'Preset M · Performance (INT8 2:4)'],
      ['l-int8', 'Preset L · Precision (INT8)'],
      ['l-perf', 'Preset L · Performance (INT8 2:4)'],
    ],
  },
  {
    key: 'mipBias',
    label: 'Texture Mip Bias',
    description: 'Lower values sharpen textures but may cause shimmer.',
    control: 'decimal',
    placeholder: 'Auto',
  },
  {
    key: 'streamBudget',
    label: 'Stream Budget',
    description: '',
    control: 'integer',
    min: 1,
    placeholder: 'Default',
    unit: 'MB',
  },
  {
    key: 'cardBudget',
    label: 'Video memory limit',
    description: '',
    control: 'integer',
    min: 1,
    placeholder: 'Default',
    unit: 'MB',
  },
  {
    key: 'keptMipsMb',
    label: 'Texture cache',
    description: 'Keeps textures in video memory to reduce reloading. Leave blank for Auto.',
    control: 'integer',
    min: 1,
    placeholder: 'Auto',
    unit: 'MiB',
  },
  {
    key: 'dstorageCacheGb',
    label: 'DirectStorage Cache Cap',
    description: '',
    control: 'integer',
    min: 0,
    placeholder: '256',
    unit: 'GB',
  },
  {
    key: 'mfgUnlocker',
    label: 'Custom MFG-Unlocker DLL',
    description: 'Leave blank to use the built-in file.',
    control: 'dll',
  },
  {
    key: 'ultimateEdition',
    label: 'Ultimate Edition',
    description: 'Enable if you own this edition.',
    control: 'toggle',
  },
  {
    key: 'viceCityPack',
    label: 'Vice City Pack',
    description: 'Enable if you own this pack.',
    control: 'toggle',
  },
]

export const settingsTabs: { id: SettingsTab; label: string }[] = [
  { id: 'fernet', label: 'FERNET' },
  { id: 'graphics', label: 'Display' },
  { id: 'upscaling', label: 'Upscaling & Frame Gen' },
  { id: 'quality', label: 'Quality & World' },
  { id: 'effects', label: 'Effects & Camera' },
  { id: 'keybinds', label: 'Mouse & Keyboard' },
  { id: 'controller', label: 'Controller' },
  { id: 'game', label: 'Game & Launcher' },
  { id: 'folders', label: 'Folders' },
  { id: 'advanced', label: 'Advanced' },
  { id: 'experimental', label: 'Experimental' },
]

export interface KeybindActionMeta {
  key: string
  label: string
  pad: string
  description: string
}

export interface KeybindGroupMeta {
  title: string
  collapsible?: boolean
  actions: KeybindActionMeta[]
}

export const sprintModeOptions: SegmentedOption[] = [
  { value: 'tap', label: 'Tap A' },
  { value: 'holda', label: 'Hold A' },
  { value: 'click', label: 'Click LS' },
  { value: 'hold', label: 'Hold LS' },
]

export const promptStyleOptions: SegmentedOption[] = [
  { value: 'auto', label: 'Auto (PC)' },
  { value: 'keys', label: 'PC Keys' },
  { value: 'xbox', label: 'Xbox' },
  { value: 'playstation', label: 'PlayStation' },
]

export const autoCenterOptions: SegmentedOption[] = [
  { value: 'auto', label: 'Auto (1.5s)' },
  { value: 'off', label: 'Off' },
  { value: 'on', label: 'Stock' },
]

// This changes how on-foot bindings are interpreted. It has no key capture.
export const autoPadLayoutControl = {
  key: 'autoPadLayout',
  label: 'Automatic controller layout',
  description: 'Match on-foot keyboard controls to the in-game controller layout. Turn off to use your button bindings directly.',
} as const

export const keybindGroups: KeybindGroupMeta[] = [
  {
    title: 'Native PC Actions',
    actions: [
      { key: 'Headlights', label: 'Headlights', pad: 'Native action', description: 'Toggles vehicle headlights without ducking (H by default).' },
      { key: 'QuickThrow', label: 'Quick Throw / Detonate', pad: 'Native action', description: 'Throws equipped throwable while aiming and detonates explosives (G by default).' },
      { key: 'SwitchShoulder', label: 'Swap Camera Shoulder', pad: 'Native action', description: 'Swaps left/right aiming shoulder without jumping (X by default).' },
      { key: 'Dive', label: 'Dive Underwater', pad: 'Native action', description: 'Dives underwater while swimming (Ctrl by default).' },
      { key: 'VehicleAim', label: 'Drive-By Aim', pad: 'Native action', description: 'Aims from cars and boats without braking or opening the Weapon Wheel (RMB by default).' },
      { key: 'Focus', label: 'Focus / Special Ability', pad: 'LS+RS', description: 'Single-button Focus / Special trigger (CapsLock or Mouse4 by default).' },
    ],
  },
  {
    title: 'Vehicles & Aircraft',
    actions: [
      { key: 'Horn', label: 'Horn', pad: 'LS', description: '' },
      { key: 'Handbrake', label: 'Handbrake', pad: 'Car A', description: 'Car handbrake while driving; Space stays Jump on foot and boats.' },
      { key: 'AircraftYawLeft', label: 'Aircraft Yaw Left', pad: 'Air X', description: 'Rudder yaw left while flying planes, helicopters, or blimps (Q by default).' },
      { key: 'AircraftYawRight', label: 'Aircraft Yaw Right', pad: 'Air B', description: 'Rudder yaw right while flying planes, helicopters, or blimps (E by default).' },
      { key: 'AircraftPitchForward', label: 'Aircraft Pitch Forward', pad: 'LS Up', description: 'Lower the nose. Bind both pitch directions to use forward/back for throttle.' },
      { key: 'AircraftPitchBack', label: 'Aircraft Pitch Back', pad: 'LS Down', description: 'Raise the nose. Clear either pitch direction to restore forward/back for pitch.' },
      { key: 'AircraftGear', label: 'Aircraft Landing Gear', pad: 'LS', description: 'Toggle landing gear while piloting. This key takes priority over Quick Throw.' },
    ],
  },
  {
    title: 'Movement & Sprint',
    actions: [
      { key: 'MoveUp', label: 'Move Forward / Accelerate', pad: 'LS Up', description: '' },
      { key: 'MoveDown', label: 'Move Backward / Brake', pad: 'LS Down', description: '' },
      { key: 'MoveLeft', label: 'Move Left / Steer Left', pad: 'LS Left', description: '' },
      { key: 'MoveRight', label: 'Move Right / Steer Right', pad: 'LS Right', description: '' },
      { key: 'Sprint', label: 'Auto-Sprint Key (Optional)', pad: 'Sprint', description: '' },
    ],
  },
  {
    title: 'Combat & Actions',
    actions: [
      { key: 'RT', label: 'Fire / Attack', pad: 'RT', description: 'Fire or increase throttle. Hold O for 50% in detected trigger minigames. Elsewhere (including single-axis throttle or missed prompts), also hold RightStickMouse (default Alt). With O held, use top-row 9/0 for less/more pressure. Release digits to maintain pressure, O to reset. Bound keys keep their actions.' },
      { key: 'LT', label: 'Aim / Brake', pad: 'LT', description: 'Aim or brake. Hold U for 50% in detected trigger minigames. Elsewhere (including single-axis throttle or missed prompts), also hold RightStickMouse (default Alt). With U held, use top-row 7/8 for less/more pressure. Release digits to maintain pressure, U to reset. Bound keys keep their actions.' },
      { key: 'A', label: 'Run / Sprint / Confirm', pad: 'A', description: 'Shift sprints. Enter confirms menus.' },
      { key: 'B', label: 'Reload / Cancel / Melee', pad: 'B', description: '' },
      { key: 'X', label: 'Jump / Climb / Boat Jump', pad: 'X', description: '' },
      { key: 'Y', label: 'Enter / Exit Vehicle', pad: 'Y', description: '' },
      { key: 'LB', label: 'Weapon Wheel', pad: 'LB', description: 'Hold Tab for Weapon Wheel (mouse selects; scroll cycles items).' },
      { key: 'RB', label: 'Cover / Car Fire', pad: 'RB', description: '' },
      { key: 'LS', label: 'Crouch / Gear', pad: 'LS', description: 'Ctrl and Shift only lean while driving.' },
      { key: 'RS', label: 'Look Behind', pad: 'RS', description: 'Look behind on foot and in vehicles (C or Middle Click).' },
    ],
  },
  {
    title: 'Menus & D-Pad',
    actions: [
      { key: 'Menu', label: 'Pause Menu', pad: 'Menu', description: '' },
      { key: 'View', label: 'Map / View', pad: 'View', description: 'Sends the View button to open the map. For Quick Navigation, hold D-Pad Down and press Space to cycle cameras. Press F7 for first-person view.' },
      { key: 'DpadUp', label: 'D-Pad Up / Phone', pad: 'D-Up', description: 'Opens phone / navigates up.' },
      { key: 'DpadDown', label: 'D-Pad Down', pad: 'D-Down', description: 'Hold for Quick Navigation. Press Space while holding to cycle cameras.' },
      { key: 'DpadLeft', label: 'D-Pad Left', pad: 'D-Left', description: 'Left contextual action / radio.' },
      { key: 'DpadRight', label: 'Interact / D-Pad Right', pad: 'D-Right', description: 'Context interact, partner menu, and headlights fallback (E or Right).' },
    ],
  },
  {
    title: 'Minigame Right-Stick Controls',
    collapsible: true,
    actions: [
      { key: 'RightStickMouse', label: 'Hold for Mouse Right-Stick', pad: '360° RS', description: 'Hold Alt to steer the 360° Right Stick with mouse during hotwiring, lockpicking, or fishing (auto-activates in detected minigames).' },
      { key: 'LookUp', label: 'Right Stick Up', pad: 'RS Up', description: 'Keyboard Right Stick up fallback (I by default).' },
      { key: 'LookDown', label: 'Right Stick Down', pad: 'RS Down', description: 'Keyboard Right Stick down fallback (K by default).' },
      { key: 'LookLeft', label: 'Right Stick Left', pad: 'RS Left', description: 'Keyboard Right Stick left fallback (J by default).' },
      { key: 'LookRight', label: 'Right Stick Right', pad: 'RS Right', description: 'Keyboard Right Stick right fallback (L by default).' },
    ],
  },
]

/** Display settings, including the in-game overlay. */
export const graphicsTabFields: string[] = [
  'console',
  'display_mode',
  'hdr',
  'hdr_peak_brightness',
  'hdr_black_level',
  'hdr_brightness',
  'hdr_paper_white',
  'resolution',
  'ultrawide',
  'allowTearing',
  'vsync',
  'frame_rate',
  'gamma',
  'perfOverlay',
  'panel_scale',
  'perf_alerts',
  'hidePipelineBanner',
]

/** HDR picture sliders, used only while HDR10 is on. The first and last are in nits. */
export const hdrSliderFields: string[] = ['hdr_peak_brightness', 'hdr_black_level', 'hdr_brightness', 'hdr_paper_white']

/** Controller settings. */
export const dualsenseFields: string[] = ['dsInput', 'dsTriggers', 'dsTriggerStrength', 'dsLightbar', 'dsHaptics']

/** Screen effects and camera settings. */
export const postfxFields: string[] = [
  'motion_blur',
  'depth_of_field',
  'vignette',
  'aim_vignette',
  'dark_edges',
  'heat_haze',
  'first_person',
  'first_person_fov',
]

/** World detail & population: lower to cut CPU load in the city (applied live). */
export const worldFields: string[] = ['texture_detail', 'draw_scale', 'crowd_density', 'traffic_density']

/** Dedicated Upscaling & Frame Gen tab fields. */
export const upscalingTabFields: string[] = [
  'upscaler',
  'upscaler_mode',
  'ray_reconstruction',
  'neural_rendering',
  'neural_rendering_scale',
  'upscaler_sharpening',
  'frame_generation',
  'frame_generator',
  'useMfgUnlocker',
  'reflex',
  'frame_warp',
  'frame_warp_reach',
]

/** Game & everyday paths tab (launch preference + core user directories). */
/** FERNET: the first section of Settings, under the profiles. */
export const fernetTabFields: string[] = ['fpsGuard', 'lock30', 'fpsCounter', 'overlayGlass', 'discordPresence', 'tvMode']
export const clipsTabFields: string[] = ['clips', 'clipSeconds', 'clipQuality', 'clipsAudio']
export const gameTabLaunchFields: string[] = ['gameLanguage', 'autoMinimize', 'skipIntro', 'weatherFix', 'rainFix', 'rain_fix']
export const gameTabPathKeys: (keyof Paths)[] = ['gameDir', 'larpExe', 'dataDir', 'cacheDir', 'bindings']

/** Advanced tuning fields moved cleanly out of everyday tabs. */
export const advancedEngineFields: string[] = [
  'dlssPreset',
  'dlssInt8',
  'upscaler_sharpener',
  'asyncCompute',
  'prepareMode',
  'lazyPipelines',
  'gpuCrashDiagnostics',
  'subrenderWorkers',
  'mipBias',
  'streamBudget',
  'cardBudget',
  'keptMipsMb',
  'dstorageCacheGb',
  'scaling_mode',
  'taa',
  'motion_blur_limit',
  'motion_blur_scale',
  'sync_interval',
]

export const advancedOverrideFields: string[] = ['mfgUnlocker', 'ultimateEdition', 'viceCityPack']

/** Friendly player-facing description overrides for common settings.ini fields. */
export const friendlyDescriptions: Record<string, string> = {
  rain_fix: 'Auto follows the launcher toggle. On or Off overrides it and is saved by F10.',
  display_mode: 'Press Alt+Enter to switch between windowed and borderless.',
  hdr: 'Turn on HDR in your display settings first.',
  hdr_peak_brightness: 'Set this to the peak brightness of your display.',
  hdr_black_level: 'Lower gives deeper blacks. Raise it if shadows lose detail.',
  hdr_brightness: 'Overall brightness of the picture in HDR.',
  hdr_paper_white: 'Brightness of the HUD, menus and overlays in HDR.',
  resolution: '',
  frame_rate: '',
  upscaler: '',
  upscaler_mode: 'Auto selects Quality on Series S and Performance on Series X.',
  ray_reconstruction: 'Uses DLSS to reduce noise in reflections and lighting.',
  neural_rendering: 'Experimental DLSS 5 lighting and detail, off by default. Requires native Windows, a current driver and an active upscaler. Get Runtimes under System. RTX 50 uses NVIDIA-signed dlss/nvngx_dlssnr.dll. RTX 20/30/40 uses unsigned openNR dlss-nr-compat/nvngx_dlssnr.dll, verified by SHA-256. Reduces FPS and uses more VRAM.',
  neural_rendering_scale: 'At 25%, the model processes fewer pixels, but lighting and fine detail may look softer. Display resolution stays the same.',
  upscaler_sharpening: '',
  upscaler_sharpener: 'RCAS reduces halos. CAS brings out fine detail.',
  frame_generation: 'Adds extra frames for smoother motion.',
  frame_generator: 'DLSS needs an RTX card. FSR works on most GPUs.',
  reflex: 'Reduces the delay between input and what you see.',
  frame_warp: 'Experimental. Adjusts the camera just before display without moving the HUD. Requires an NVIDIA RTX GPU, nvngx_latewarp.dll (install via Get Runtimes under System) and an active upscaler. Works without Frame Generation or with DLSS Frame Generation. FSR and XeSS Frame Generation are unsupported. Off by default.',
  frame_warp_reach: 'Limits how far Frame Warp can rotate each frame. The default of 1.9° matches the NGX single-pass gather kernel. Higher values may cause artifacts at the edges of the screen.',
  texture_detail: 'Lower this if you run out of video memory.',
  motion_blur: '',
  depth_of_field: 'Blurs objects outside the focus area.',
  vignette: 'Darkens the corners of the screen.',
  aim_vignette: 'Darkens corners when aiming or driving fast.',
  dark_edges: 'Turn back on if you see blocky edges.',
  heat_haze: 'Adds a shimmer above hot surfaces.',
  draw_scale: 'Lower this to show fewer distant objects and improve FPS.',
  crowd_density: 'Fewer pedestrians can improve FPS in busy areas.',
  traffic_density: 'Fewer vehicles can improve FPS in busy areas.',
  panel_scale: 'Size of the F9 performance overlay. Smaller covers less of the HUD.',
  gamma: '',
  scaling_mode: 'Sets the render resolution when upscaling is off.',
  taa: 'Smooths jagged edges over several frames.',
  motion_blur_limit: '',
  motion_blur_scale: '',
  sync_interval: 'How many screen refreshes each frame stays visible.',
}

export interface SegmentedOption {
  value: string
  label: string
  matches?: string[]
  disabled?: boolean
  title?: string
}

// These settings present "default" and "off" as one position.
// Keep their distinct write values. Other off/on definitions also expose Auto.
export const titleSwitchOff: Partial<Record<string, string>> = {
  hdr: 'default',
  first_person: 'off',
  ray_reconstruction: 'off',
  neural_rendering: 'off',
  frame_warp: 'off',
}

export const automaticSwitchOptions: SegmentedOption[] = [
  { value: 'default', label: 'Auto' },
  { value: 'off', label: 'Off' },
  { value: 'on', label: 'On' },
]

export const segmentedTitleControls: Record<string, SegmentedOption[]> = {
  display_mode: [
    { value: 'default', label: 'Borderless', matches: ['default', 'borderless'] },
    { value: 'windowed', label: 'Windowed' },
  ],
  frame_rate: [
    { value: 'default', label: 'Auto' },
    { value: '20', label: '20' },
    { value: '30', label: '30' },
    { value: '40', label: '40' },
    { value: '60', label: '60' },
  ],
  perf_alerts: [
    { value: 'auto', label: 'Auto', matches: ['default', 'auto'] },
    { value: 'always', label: 'Always' },
    { value: 'off', label: 'Off' },
  ],
  upscaler: [
    { value: 'default', label: 'Auto' },
    { value: 'off', label: 'Game Default (TAAU)' },
    { value: 'dlss', label: 'DLSS' },
    { value: 'fsr', label: 'FSR' },
    { value: 'xess', label: 'XeSS' },
  ],
  neural_rendering_scale: [
    { value: 'default', label: '100%', matches: ['default', '100%'] },
    { value: '75%', label: '75%' },
    { value: '50%', label: '50%' },
    { value: '25%', label: '25%' },
  ],
  upscaler_sharpener: [
    { value: 'default', label: 'RCAS', matches: ['default', 'rcas'] },
    { value: 'cas', label: 'CAS' },
  ],
  frame_generation: [
    { value: 'default', label: 'Off', matches: ['default', 'off'] },
    { value: '2x', label: '2×' },
    { value: '3x', label: '3×' },
    { value: '4x', label: '4×' },
  ],
  frame_generator: [
    { value: 'default', label: 'Auto' },
    { value: 'dlss', label: 'DLSS' },
    { value: 'fsr', label: 'FSR' },
    { value: 'xess', label: 'XeSS' },
  ],
  reflex: [
    { value: 'default', label: 'Auto' },
    { value: 'off', label: 'Off' },
    { value: 'on', label: 'On' },
    { value: 'boost', label: 'Boost' },
  ],
  texture_detail: [
    { value: 'default', label: 'Full', matches: ['default', 'full'] },
    { value: '1 level down', label: '−1 Level' },
    { value: '2 levels down', label: '−2 Levels' },
  ],
  taa: [
    { value: 'default', label: 'Auto' },
    { value: '0', label: 'Off (0)' },
    { value: '1', label: '1' },
    { value: '2', label: '2' },
  ],
  motion_blur: automaticSwitchOptions,
}

export function isBinarySwitchDef(def: Definition): boolean {
  return def.choices.length === 2 && def.choices[0] === 'off' && def.choices[1] === 'on'
}

export function advancedGroup({ key }: Definition): string {
  if (key.includes('shadow') || key.startsWith('rt_') || key === 'bvh_quality') return 'Shadows & Ray Tracing'
  if (
    /(lighting|illumination|transmission|subsurface|volumetrics|lens_flares|timecycle)/.test(key) &&
    !key.startsWith('water_')
  ) {
    return 'Lighting & Global Illumination'
  }
  if (/(water|mirror|reflection|ssro)/.test(key)) return 'Water & Reflections'
  if (key.startsWith('vehicle_') || key.startsWith('ped_')) return 'World, Vehicles & Peds'
  if (/(lod|texture|tex_|mip|cull|imposter)/.test(key) && !key.startsWith('weapon_')) return 'LOD & Streaming'
  return 'World, Vehicles & Peds'
}

export const advancedGroups = [
  'Shadows & Ray Tracing',
  'Lighting & Global Illumination',
  'Water & Reflections',
  'LOD & Streaming',
  'World, Vehicles & Peds',
]

export const runtimeHighlights: Record<string, string> = {
  agility: 'Core D3D12',
  sdl: 'Window & Input',
  dlss: 'RTX Upscaling',
  'dlss-rr': 'RTX Ray Reconstruction',
  'dlss-latewarp': 'RTX Reflex 2 Frame Warp',
  'dlss-int8': 'RTX 20/30 INT8 Acceleration',
  fsr: 'Universal FSR',
  xess: 'Intel XeSS SR + FG',
  streamline: 'DLSS Frame Gen + Reflex',
  mfg: 'RTX 20/30/40 DLSS FG Unlocker',
}

/* Crisp 1.5px stroke monochrome SVG icons (100% inline, CSP 'self' compliant) */
export const icons = {
  mods: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 5.5h2.2a1.4 1.4 0 1 1 2.6 0H10v2.3a1.4 1.4 0 1 1 0 2.6V13H3V5.5Z"/></svg>`,
  setup: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 1.8 13.2 4v3.6c0 3.1-2.2 5.6-5.2 6.6-3-1-5.2-3.5-5.2-6.6V4L8 1.8Z"/><path d="m5.6 8 1.7 1.7 3.2-3.4"/></svg>`,
  brand: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" aria-hidden="true"><rect x="3" y="3" width="18" height="18" rx="3"/><path d="M7.5 7.5 12 16.5l4.5-9" stroke-linecap="round" stroke-linejoin="round"/></svg>`,
  play: `<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d="M4.2 2.8a.6.6 0 0 1 .9-.52l8.1 4.8a.6.6 0 0 1 0 1.04l-8.1 4.8a.6.6 0 0 1-.9-.52V2.8Z"/></svg>`,
  stop: `<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><rect x="3.5" y="3.5" width="9" height="9" rx="1.2"/></svg>`,
  shaders: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 2.2 13.5 5.4v5.2L8 13.8 2.5 10.6V5.4L8 2.2Z"/><path d="M2.5 5.4 8 8.6l5.5-3.2M8 8.6v5.2"/></svg>`,
  settings: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" aria-hidden="true"><path d="M2.5 4.2h11M2.5 8h11M2.5 11.8h11"/><circle cx="5.5" cy="4.2" r="1.5" fill="var(--bg-elevated)"/><circle cx="10.5" cy="8" r="1.5" fill="var(--bg-elevated)"/><circle cx="6.8" cy="11.8" r="1.5" fill="var(--bg-elevated)"/></svg>`,
  runtimes: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 2 13.5 5 8 8 2.5 5 8 2Z"/><path d="M2.5 8 8 11l5.5-3"/><path d="M2.5 11 8 14l5.5-3"/></svg>`,
  console: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2" y="2.5" width="12" height="11" rx="1.8"/><path d="M4.8 6.4 7 8.4l-2.2 2M8.4 10.4h2.8"/></svg>`,
  palette: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" aria-hidden="true"><circle cx="8" cy="8" r="5.8"/><path d="M8 2.2a5.8 5.8 0 0 1 0 11.6V2.2Z" fill="currentColor"/></svg>`,
  search: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" aria-hidden="true"><circle cx="7.2" cy="7.2" r="4.5"/><path d="m10.8 10.8 2.8 2.8"/></svg>`,
  revert: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 5.5H10a3.5 3.5 0 1 1 0 7H6.5"/><path d="M6.2 3.2 3.8 5.5l2.4 2.3"/></svg>`,
  folder: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M2 4.2A1.2 1.2 0 0 1 3.2 3h3l1.3 1.5h5.3A1.2 1.2 0 0 1 14 5.7v6.1a1.2 1.2 0 0 1-1.2 1.2H3.2A1.2 1.2 0 0 1 2 11.8V4.2Z"/></svg>`,
  copy: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="5.5" y="5.5" width="8" height="8" rx="1.2"/><path d="M10.5 5.5V3.7A1.2 1.2 0 0 0 9.3 2.5H3.7a1.2 1.2 0 0 0-1.2 1.2v5.6a1.2 1.2 0 0 0 1.2 1.2h1.8"/></svg>`,
  check: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m3.5 8.4 3 3 6-6.4"/></svg>`,
  shieldCheck: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 2 13 4v4c0 3.1-2.1 5.1-5 6-2.9-.9-5-2.9-5-6V4l5-2Z"/><path d="m5.8 8.1 1.5 1.5 3.1-3.3"/></svg>`,
  chevron: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m4.5 6.2 3.5 3.6 3.5-3.6"/></svg>`,
  close: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" aria-hidden="true"><path d="m4.2 4.2 7.6 7.6M11.8 4.2l-7.6 7.6"/></svg>`,
  spark: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 2.2v11.6M2.2 8h11.6M4.2 4.2l7.6 7.6M11.8 4.2l-7.6 7.6"/></svg>`,
  refresh: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M13 8a5 5 0 1 1-1.3-3.4L13 6"/><path d="M13 2.8V6H9.8"/></svg>`,
  download: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 2.5v7.8M5 7.5 8 10.6l3-3.1M3 13h10"/></svg>`,
  upload: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 10.5V2.7M5 5.6 8 2.5l3 3.1M3 13h10"/></svg>`,
  info: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" aria-hidden="true"><circle cx="8" cy="8" r="5.8"/><path d="M8 7.3v3.5"/><circle cx="8" cy="5.1" r=".6" fill="currentColor" stroke="none"/></svg>`,
  arrowRight: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3.5 8h9M8.8 4.2 12.5 8l-3.7 3.8"/></svg>`,
  chat: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M1.8 3.6A1.4 1.4 0 0 1 3.2 2.2h6.2a1.4 1.4 0 0 1 1.4 1.4v3.8a1.4 1.4 0 0 1-1.4 1.4H5.6L3.2 10.6V8.8A1.4 1.4 0 0 1 1.8 7.4V3.6Z"/><path d="M12.6 5.6h.2a1.4 1.4 0 0 1 1.4 1.4v3.6a1.4 1.4 0 0 1-1.4 1.4v1.8l-2.4-1.8H7.8a1.4 1.4 0 0 1-1.3-.9"/></svg>`,
  bottle: `<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="M10 2.5h4v3.2c0 .9.5 1.5 1.2 2.3 1 1.1 1.8 2.2 1.8 4V20a1.5 1.5 0 0 1-1.5 1.5h-7A1.5 1.5 0 0 1 7 20v-8c0-1.8.8-2.9 1.8-4 .7-.8 1.2-1.4 1.2-2.3z" fill="currentColor" fill-opacity=".16" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"/><rect x="9.6" y="1.5" width="4.8" height="2.2" rx=".6" fill="currentColor"/><rect x="8.6" y="12.4" width="6.8" height="5" rx="1" fill="currentColor"/></svg>`,
  eagle: `<svg xmlns="http://www.w3.org/2000/svg" aria-hidden="true" viewBox="120 310 1808 1428" fill="currentColor"><g transform="translate(0,2048) scale(0.1,-0.1)"><path d="M17442 17118 c-21 -29 -90 -132 -152 -228 -442 -682 -913 -1224 -1465 -1686 -228 -190 -761 -592 -772 -581 -2 2 6 25 17 50 38 85 60 195 60 294 0 52 -4 93 -9 91 -5 -1 -85 -84 -177 -183 -332 -354 -535 -540 -959 -877 -178 -142 -309 -269 -415 -403 -34 -44 -163 -230 -285 -415 -233 -351 -311 -460 -641 -892 -505 -661 -647 -890 -794 -1288 -83 -224 -138 -333 -214 -421 -58 -69 -149 -154 -204 -191 -22 -15 -16 -19 203 -128 125 -61 225 -114 222 -116 -10 -11 -528 131 -645 176 -162 62 -370 232 -631 513 -603 651 -1113 1374 -1519 2155 -279 535 -388 654 -1117 1218 -71 55 -220 170 -330 255 -401 311 -589 449 -611 449 -21 0 -26 -79 -10 -161 17 -90 51 -175 106 -271 22 -38 40 -72 40 -74 0 -10 -458 249 -715 404 -696 420 -1278 923 -2132 1844 -297 321 -366 388 -381 374 -12 -13 -14 -204 -3 -271 39 -222 183 -498 407 -780 115 -145 435 -463 657 -653 98 -84 174 -152 171 -152 -14 0 -277 141 -486 261 -651 372 -1180 736 -1863 1279 -283 225 -356 280 -374 280 -20 0 -14 -176 10 -260 46 -168 166 -373 331 -565 298 -347 663 -626 1350 -1035 125 -74 223 -136 219 -138 -14 -5 -355 115 -580 205 -515 205 -944 400 -1541 700 -473 239 -559 278 -573 264 -18 -18 10 -130 57 -226 131 -270 439 -556 880 -817 205 -122 401 -218 771 -376 334 -143 497 -220 470 -221 -39 -2 -433 70 -715 129 -351 74 -690 159 -1140 285 -538 151 -550 153 -550 113 0 -60 89 -198 193 -300 257 -253 685 -458 1407 -673 244 -73 490 -156 490 -166 0 -14 -823 -3 -1181 16 -301 15 -660 18 -674 3 -8 -8 29 -81 64 -127 34 -46 156 -141 234 -185 199 -111 430 -189 832 -281 287 -65 416 -97 412 -102 -2 -2 -53 -12 -113 -22 -445 -77 -684 -145 -684 -195 0 -24 57 -102 110 -149 103 -93 246 -162 472 -231 92 -27 346 -86 374 -86 4 0 -31 -23 -77 -50 -105 -64 -179 -137 -179 -178 0 -92 192 -233 430 -316 83 -28 265 -76 293 -76 23 0 22 -6 -8 -38 -33 -35 -65 -101 -65 -133 1 -138 226 -259 590 -315 63 -10 116 -18 118 -19 1 -1 -7 -22 -18 -46 -45 -101 -17 -183 81 -232 89 -45 198 -60 379 -53 85 4 168 9 183 13 l29 6 -25 -40 c-146 -231 -168 -420 -58 -501 48 -35 108 -53 202 -59 l85 -6 -18 -71 c-42 -166 -11 -281 90 -342 56 -34 137 -54 215 -54 42 0 48 -3 43 -16 -17 -45 -37 -204 -32 -249 20 -152 126 -242 301 -252 l81 -6 -1 -121 c0 -144 16 -196 75 -250 62 -56 182 -81 268 -57 l32 10 0 -73 c0 -208 77 -344 212 -376 49 -12 155 -9 190 5 16 6 18 1 18 -46 1 -173 76 -319 189 -366 41 -17 167 -20 219 -4 38 11 38 12 46 -71 13 -128 83 -240 171 -274 32 -12 65 -15 122 -12 72 4 104 13 220 64 9 4 12 -18 12 -83 1 -182 61 -277 193 -305 71 -15 171 2 257 42 56 27 62 28 67 12 18 -54 58 -123 91 -156 56 -57 104 -76 196 -76 112 0 227 41 439 156 94 52 173 93 174 91 5 -5 -192 -294 -245 -360 -71 -89 -138 -150 -286 -262 -71 -54 -177 -137 -235 -184 l-105 -86 45 -5 45 -5 -95 -47 c-139 -69 -694 -275 -963 -358 -56 -17 -165 -51 -242 -75 -161 -51 -476 -137 -820 -225 -494 -127 -640 -174 -672 -217 -50 -65 62 -165 237 -212 85 -23 217 -41 300 -41 l55 0 -142 -80 c-78 -43 -184 -107 -235 -141 -105 -70 -222 -182 -232 -223 -16 -63 55 -120 191 -152 82 -19 277 -14 363 10 30 9 59 16 64 16 5 0 -27 -36 -72 -79 -154 -152 -231 -275 -239 -386 -7 -79 15 -108 95 -131 102 -30 348 -4 475 51 15 6 13 -2 -11 -46 -68 -120 -99 -270 -70 -334 6 -14 28 -36 47 -48 31 -19 50 -22 141 -22 146 0 303 46 432 125 26 17 50 30 52 30 2 0 -4 -27 -15 -60 -39 -127 -34 -256 13 -281 29 -16 170 -6 233 15 74 26 180 81 261 136 l72 48 4 -77 c8 -128 57 -191 150 -191 140 0 321 97 498 266 l76 73 11 -64 c33 -194 167 -227 369 -93 79 53 204 179 278 280 l49 67 27 -43 c83 -131 206 -135 338 -12 138 129 205 291 367 887 37 134 73 258 80 275 11 27 24 35 87 56 l74 25 0 -211 c-1 -199 1 -217 26 -313 32 -118 83 -237 97 -228 6 3 32 41 58 85 26 43 49 78 51 76 1 -2 14 -50 26 -107 45 -199 105 -345 173 -419 30 -34 38 -38 51 -28 26 22 82 117 106 180 l23 60 47 -118 c25 -66 53 -128 61 -138 14 -19 16 -18 55 8 48 32 103 104 126 166 10 25 20 48 24 52 3 5 23 -15 44 -43 l37 -50 33 43 c17 24 45 64 61 90 17 27 34 48 38 48 19 0 146 -91 198 -141 138 -134 150 -258 44 -463 -61 -118 -75 -176 -55 -241 6 -22 18 -77 25 -122 22 -140 78 -225 186 -283 91 -48 182 -53 268 -15 33 15 61 32 61 36 0 5 -24 9 -52 9 -126 1 -241 86 -255 188 -5 39 -5 39 31 46 22 4 52 22 75 44 50 48 58 91 35 189 -16 71 -16 77 1 131 21 69 79 132 119 132 34 0 87 -22 128 -53 18 -14 69 -44 113 -67 105 -56 131 -82 150 -145 19 -68 46 -100 100 -120 42 -16 48 -16 96 -1 38 13 54 14 64 6 23 -19 54 -92 60 -145 7 -54 -13 -164 -40 -215 -20 -38 -10 -38 48 1 152 100 183 352 63 519 -18 25 -38 67 -45 94 -22 89 -64 128 -192 179 -90 36 -179 88 -179 105 0 11 15 13 73 10 60 -3 80 -9 121 -36 37 -24 61 -32 94 -32 52 0 114 31 133 66 15 28 29 30 75 8 86 -41 144 -152 144 -274 0 -33 4 -60 9 -60 5 0 22 26 38 58 25 52 28 67 28 162 0 98 -2 109 -32 165 -48 93 -141 171 -232 195 -24 6 -60 25 -80 41 -38 30 -111 50 -158 42 -16 -3 -64 -16 -107 -30 -74 -24 -88 -25 -225 -20 -182 6 -222 18 -354 106 -103 69 -237 184 -237 203 0 6 11 8 25 6 14 -3 28 -2 31 3 2 5 -20 49 -50 99 -30 51 -65 117 -76 148 -48 126 -51 157 -74 617 l-5 100 83 43 c45 23 90 42 98 42 23 0 78 -49 90 -79 5 -14 25 -93 44 -175 18 -82 36 -151 39 -154 3 -3 20 12 39 34 l34 39 7 -40 c26 -153 90 -339 124 -359 7 -5 24 20 47 69 l37 76 32 -80 c42 -105 89 -182 148 -242 48 -49 128 -109 145 -109 10 0 15 21 28 112 l6 46 45 -56 c63 -79 131 -148 176 -179 l39 -27 17 23 c15 19 37 75 57 138 2 9 28 -1 79 -28 41 -22 80 -39 87 -37 6 2 24 33 39 69 24 57 31 64 58 67 77 8 234 -53 305 -118 64 -59 75 -102 50 -193 -3 -9 -36 -54 -74 -99 -57 -66 -71 -91 -80 -134 -6 -30 -8 -59 -5 -65 4 -6 8 -54 9 -107 2 -74 7 -108 23 -144 32 -70 103 -141 175 -173 54 -24 70 -27 137 -23 42 3 94 13 116 23 l40 18 -55 7 c-130 16 -239 115 -240 218 0 31 1 32 41 32 91 0 144 70 142 187 -1 63 2 77 25 112 51 76 146 136 234 149 46 6 62 4 123 -21 39 -16 104 -37 145 -48 112 -29 126 -37 161 -90 60 -95 118 -123 185 -93 22 10 42 20 46 22 11 5 45 -69 53 -115 8 -49 -15 -150 -46 -200 -25 -41 -14 -42 37 -4 100 74 138 146 139 267 0 73 -3 87 -37 155 -67 133 -118 176 -271 226 -91 29 -90 39 6 56 62 10 68 9 127 -17 97 -44 164 -27 219 56 22 35 24 36 54 23 94 -39 147 -128 156 -263 l6 -86 34 64 c30 56 36 77 39 150 3 70 0 96 -18 145 -39 106 -173 215 -262 215 -10 0 -31 9 -47 21 -16 12 -50 22 -84 26 -39 4 -57 10 -57 20 0 20 -35 86 -66 122 -32 38 -107 78 -163 87 -27 4 -70 -1 -131 -16 -90 -22 -92 -23 -181 -106 -124 -113 -158 -129 -279 -128 -75 0 -113 6 -180 28 -91 30 -252 103 -285 130 -20 16 -20 16 3 33 l22 18 -75 68 c-140 127 -196 237 -245 483 -71 356 -151 587 -288 834 l-52 92 116 122 c225 235 373 443 536 751 104 197 164 301 177 309 5 3 12 -26 15 -64 8 -73 17 -85 37 -47 26 50 156 236 209 302 263 322 628 506 1005 507 193 0 259 -23 490 -172 182 -118 260 -157 279 -140 18 14 14 49 -17 134 -29 83 -99 184 -212 306 -113 121 -143 175 -123 217 22 46 69 65 174 71 92 5 97 4 276 -52 165 -52 187 -61 220 -96 48 -50 62 -103 54 -207 -4 -55 -3 -83 4 -83 24 0 104 96 136 163 109 229 72 463 -99 624 -29 27 -74 64 -100 82 -50 34 -244 131 -263 131 -7 0 -15 12 -19 28 -53 215 -504 450 -1021 532 -71 11 -139 23 -151 25 -21 5 -15 13 55 83 89 88 132 163 157 275 16 71 17 73 63 99 121 68 195 172 208 293 7 62 15 75 49 75 36 0 159 67 197 106 57 60 89 141 96 240 l5 83 41 5 c146 16 208 27 256 45 108 40 169 117 170 211 l0 46 88 12 c216 29 405 111 464 200 21 32 23 97 3 132 -8 14 -14 28 -15 31 0 3 42 14 93 24 193 37 369 112 461 195 112 103 121 156 40 237 -25 25 -44 46 -42 48 2 2 49 15 106 29 315 79 549 207 629 343 24 41 24 45 9 62 -23 25 -117 70 -214 101 -46 15 -83 31 -83 36 1 5 51 24 113 42 427 125 621 201 793 312 118 77 263 225 241 247 -15 15 -287 23 -638 18 -238 -4 -398 -2 -398 3 0 10 135 64 460 182 124 45 279 105 345 132 339 141 608 312 747 475 43 50 108 158 108 179 0 19 -110 -4 -665 -140 -377 -93 -878 -196 -949 -196 -38 0 81 70 369 218 485 249 778 439 1010 656 182 169 320 362 375 522 22 62 26 114 10 114 -17 0 -95 -42 -377 -204 -500 -286 -770 -426 -1183 -613 -222 -101 -471 -206 -475 -201 -3 2 78 62 178 134 324 230 553 417 756 617 345 341 555 660 631 961 22 86 28 250 9 261 -5 4 -157 -139 -337 -317 -460 -455 -693 -661 -1057 -936 -171 -129 -462 -327 -570 -388 -44 -25 -30 -7 120 147 235 240 368 407 495 619 164 271 254 535 267 776 6 110 -8 214 -28 214 -4 0 -26 -24 -47 -52z m-3052 -11880 c24 -13 43 -27 42 -33 0 -12 -125 -54 -161 -54 -16 -1 -21 3 -18 13 3 8 11 32 18 55 11 37 15 41 43 41 18 0 51 -10 76 -22z"/></g></svg>`,
  shortcut: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2" y="2" width="12" height="12" rx="3"/><path d="M6.5 9.5 10 6M7 6h3v3"/></svg>`,
  winMin: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" aria-hidden="true"><path d="M3.5 8.5h9"/></svg>`,
  winMax: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" aria-hidden="true"><rect x="3.5" y="3.5" width="9" height="9" rx="1"/></svg>`,
  winRestore: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" aria-hidden="true"><rect x="3.2" y="5" width="7.8" height="7.8" rx="1"/><path d="M5.5 5V3.8a1 1 0 0 1 1-1h5.8a1 1 0 0 1 1 1v5.8a1 1 0 0 1-1 1H11"/></svg>`,
  winClose: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" aria-hidden="true"><path d="m4 4 8 8M12 4l-8 8"/></svg>`,
}

// Mirror the title presets. Runtime eligibility also requires working DLSS and
// verified memory budgets for the output that the game actually creates.
const seriesSNative = new Set(['1280x720', '1280x800', '1664x936', '1680x1050', '1920x1080', '1920x1200', '2560x1440'])

export function outputSize(profile: string, resolution: string): string {
  if (resolution !== 'default') return resolution
  return profile === 'series-s' ? '1920x1080' : '3840x2160'
}

export function fitBadges(key: string, launch: LaunchOptions): string[] {
  switch (key) {
    case 'ray_reconstruction':
    case 'neural_rendering': return ['Experimental', 'Heavy VRAM']
    case 'frame_warp': return ['Experimental']
    case 'dlssPreset': return ['M', 'L'].includes(launch.dlssPreset) ? ['Experimental'] : []
    case 'frame_generation': return ['Heavy VRAM']
    case 'console': return launch.console === 'series-x' ? ['Heavy VRAM'] : []
    case 'resolution': {
      const [w, h] = outputSize(launch.console, launch.resolution).split('x').map(Number)
      return h >= 1440 || w * h >= 2560 * 1440 ? ['Heavy VRAM'] : []
    }
    default: return []
  }
}

export function allowsNative(profile: string, resolution: string, upscaler: string, nvidia: boolean): boolean {
  if (profile !== 'series-s') return true
  return nvidia && (upscaler === 'dlss' || upscaler === 'default')
    && seriesSNative.has(outputSize(profile, resolution))
}

const renderScales = new Map([
  ['native', 1], ['ultra quality', 0.77], ['quality', 2 / 3],
  ['balanced', 0.58], ['performance', 0.5], ['ultra performance', 1 / 3],
])

export function defaultUpscalerMode(profile: string): string {
  return profile === 'series-s' ? 'quality' : 'performance'
}

// Preview the requested size. F9 reports the actual dispatch after any backend fallback.
export function renderDimensions(profile: string, resolution: string, mode: string, upscaler: string, nvidia: boolean): string {
  const output = outputSize(profile, resolution)
  const backend = upscaler === 'default' ? (nvidia ? 'dlss' : 'fsr') : upscaler
  const effective = mode === 'default' || mode === 'auto' ? defaultUpscalerMode(profile)
    : mode === 'native' && !allowsNative(profile, resolution, upscaler, nvidia) ? 'quality' : mode
  const scale = renderScales.get(effective)
  if (!scale || !/^\d+x\d+$/.test(output) || !['dlss', 'fsr', 'xess'].includes(backend)) return ''
  const unit = backend === 'dlss' && scale === 1 ? 1 : 16
  return output.split('x').map(Number).map(side =>
    Math.max(1, Math.min(Math.floor(side / unit), Math.round(side * Math.fround(scale) / unit))) * unit
  ).join('×')
}

// Use the backend's discrete choices. Population steps are intentionally uneven.
export const percentageKeys = new Set(['draw_scale', 'crowd_density', 'traffic_density', 'panel_scale'])

export function percentageSlider(choices: string[], value: string, fallback = '100%') {
  const isDefault = value === 'default'
  const index = Math.max(0, choices.indexOf(isDefault ? fallback : value))
  const max = Math.max(0, choices.length - 1)
  return { index, min: 0, max, isDefault, text: choices[index] ?? fallback, pct: max ? 100 * index / max : 0 }
}

// Position zero restores the game camera (or the game's own HDR value). Every
// other position selects one choice from the runtime's settings table,
// including the lowest.
export function fovSlider(
  choices: string[],
  value: string,
  defaultLabel: string,
  format = (choice: string) => `${choice}°`,
) {
  const index = choices.indexOf(value) + 1
  const max = choices.length
  return {
    index, min: 0, max, isDefault: index === 0,
    text: index ? format(choices[index - 1]) : defaultLabel,
    pct: max ? 100 * index / max : 0,
  }
}

export function fovSetting(choices: string[], position: number): string {
  return choices[position - 1] ?? 'default'
}
