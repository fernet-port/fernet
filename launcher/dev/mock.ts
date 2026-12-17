// Solo para previsualizar la interfaz en un navegador (no se incluye en FERNET.exe).
import data from './bootdata.json'
const w = window as any
let cbId = 1
const callbacks = new Map<number, Function>()
const hw = { arch: 'turing', gpu: 'NVIDIA GeForce RTX 2060', vendorId: 0x10de, vramBytes: 12 * 2 ** 30, logicalCores: 16, os: 'Windows 11 Pro 25H2' }
const answers: Record<string, unknown> = {
  bootstrap: data.boot,
  load_settings: data.values,
  hardware_info: hw,
  check_path: null,
  inspect_game_dir: '1.0.2.1',
  pc_checks: [
    { id: 'cpu', title: 'CPU', status: 'ok', detail: 'AMD Ryzen 7 5800X 8-Core Processor', admin: false, reboot: false },
    { id: 'gamefiles', title: 'Game files', status: 'ok', detail: 'Series X 1.0.2.1', admin: false, reboot: false },
    { id: 'shaders', title: 'Shaders', status: 'ok', detail: '25758 prepared', admin: false, reboot: false },
    { id: 'ram', title: 'RAM', status: 'ok', detail: '32 GB RAM.', admin: false, reboot: false },
  ],
  runtime_status: [],
  load_bindings: { source: { path: 'D:\\GTA\\GTA VI\\bindings.ini', digest: null }, bindings: null, error: null },
  list_mods: { mods: [], dir: null },
  check_setup: 'ok',
  current_saves: { slots: 3, newest: Date.now() / 1000 },
  list_save_backups: [],
  find_saves: [],
  find_game_icon: 'D:\\GTA\\512x512.ico',
  play_stats: { totalSeconds: 3 * 3600 + 25 * 60, sessions: 14, lastStart: Math.floor(Date.now() / 1000) - 3600, lastSeconds: 1500, lastAvgFps: 25.4, bestAvgFps: 28.1, lastAvgRamMb: 11500, lastAvgVramMb: 7050 },
  get_cover: null,
  get_logo: null,
}
w.__TAURI_INTERNALS__ = {
  metadata: { currentWindow: { label: 'main' }, currentWebview: { windowLabel: 'main', label: 'main' } },
  transformCallback(cb: Function) { const id = cbId++; callbacks.set(id, cb); return id },
  unregisterCallback(id: number) { callbacks.delete(id) },
  convertFileSrc: (p: string) => p,
  async invoke(cmd: string, args: unknown) {
    if (cmd.startsWith('plugin:')) return cmd.endsWith('|listen') ? cbId++ : null
    if (!(cmd in answers)) console.warn('mock: sin respuesta para', cmd, args)
    return answers[cmd] ?? null
  },
}
w.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} }
await import('../src/main.ts')
