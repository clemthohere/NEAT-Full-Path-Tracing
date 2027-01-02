/* The Mods page: which mods and virtual overlays (LCP1 / RPF9) the game loads and in what order, on and off,
 * adding (files, a folder, a .zip, a .patch, or dropped on the window) and removing.
 * The work is done in `src-tauri/src/mods.rs`.
 *
 * From Tequila 0.7.2 & v1.1.0 (`recompdev/tequila` `156812b6`, `launcher/src/mods/mods.ts`, recompdev, albiiced, and contributors),
 * whose dropping, report and problem line are modelled on larp-more-better 0.8.1. Both GPL-3.0-or-later. */
import { invoke } from '@tauri-apps/api/core'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { open } from '@tauri-apps/plugin-dialog'
import './mods.css'

type Problem = { code: 'broken' | 'not64Bit' | 'notDll' | 'unreadable' | 'duplicate' } | { code: 'missingDlls'; names: string[] }

interface ModRow {
  name: string
  path: string
  kind: string
  size: number
  /** Its place in the order from 1 on; null: it is off. */
  position: number | null
  /** The mod that loads this one in the game's place. */
  host: string | null
  isHost: boolean
  problem: Problem | null
}

interface OverlayRow {
  id: string
  path: string
  enabled: boolean
  files: number
  ranges: number
  size: number
  targets: string[]
  problem: string | null
}

interface ModList {
  dir: string
  mods: ModRow[]
  overlays: OverlayRow[]
}

/** With `conflicts` nothing was installed: the player has to agree first. */
interface InstallReport {
  list: ModList
  installed: string[]
  conflicts: string[]
  notes: string[]
}

/** What the page has of the launcher. */
export interface ModsHost {
  config(): unknown
  /** Whether the game loads mods at all: the launch option. */
  loads(): boolean
  setLoads(on: boolean): void
  /** This page is the one that is seen. */
  visible(): boolean
  redraw(): void
  notice(text: unknown, error?: boolean): void
  esc(value: unknown): string
  formatBytes(bytes: number): string
  icons: Record<string, string>
}

const MOD_FILES = ['dll', 'asi', 'patch', 'zip']
const SETTINGS_FILES = ['ini', 'json', 'toml', 'cfg', 'txt', 'lua', 'luau']
const NEXT_START = 'It counts from the next start of the game.'
const STILL_BUSY = 'Another change to the mods is still running.'

function problemText(problem: Problem): string {
  switch (problem.code) {
    case 'broken':
      return 'Will not load: the file is damaged or not a mod.'
    case 'not64Bit':
      return 'Will not load: this is not a 64-bit mod.'
    case 'notDll':
      return 'Will not load: this is a program, not a mod.'
    case 'unreadable':
      return 'This file could not be read. Another program may be using it.'
    case 'duplicate':
      return 'Another copy of this mod is there, turned off. Remove one of them.'
    case 'missingDlls': {
      const { names } = problem
      if (names.some(name => /^vise_core\.dll$/i.test(name))) return 'May not load: needs VISE Runner (vise_core.dll) beside neat.exe or in native/.'
      if (names.every(name => /^(msvcp|vcruntime|concrt)140/i.test(name))) return 'May not load: install the Microsoft Visual C++ Redistributable (x64).'
      return `May not load: needs ${names.join(', ')}.`
    }
  }
}

export class ModsPage {
  private list?: ModList
  private failed?: string
  private busy = false
  private dropping = false
  /** The newest look at the folder: what an older one says comes too late. */
  private look = 0
  /** What waits for an answer about the files it would replace. */
  private pending?: { sources: string[]; conflicts: string[] }
  private notes: string[] = []

  constructor(private host: ModsHost) {
    // The window says what is dragged over it, with full paths. Other pages take no notice.
    void getCurrentWebview()
      .onDragDropEvent(({ payload }) => {
        if (payload.type === 'enter') this.setDropping(host.visible() && payload.paths.length > 0 && !!this.list && !this.busy)
        else if (payload.type === 'leave') this.setDropping(false)
        else if (payload.type === 'drop') {
          this.setDropping(false)
          if (host.visible()) void this.install(payload.paths)
        }
      })
      .catch(error => console.warn('Files cannot be dropped here', error))
  }

  render(): string {
    const { esc, icons } = this.host
    const lock = this.busy || !this.list ? ' disabled' : ''
    const mods = this.list?.mods ?? []
    const overlays = this.list?.overlays ?? []
    const onMods = mods.filter(mod => mod.position != null).length
    const onOverlays = overlays.filter(ov => ov.enabled).length
    const total = mods.length + overlays.length
    const onTotal = onMods + onOverlays
    const loads = this.host.loads()
    const summary = this.failed
      ? 'Mods unavailable'
      : !this.list
        ? 'Reading the folder…'
        : !loads
          ? 'All mods are off'
          : total
            ? `${onTotal} of ${total} on`
            : 'No mods yet'
    const rows = mods.length
      ? mods.map(mod => this.renderRow(mod, onMods)).join('')
      : overlays.length
        ? ''
        : this.list
          ? `<div class="empty-state mods-empty">${icons.upload}<strong>No mods yet</strong>
              <span>Drop one here: a .zip mod pack, a folder, a .dll/.asi mod, or an LCP1 .patch overlay. Or use Add files.</span></div>`
          : `<div class="empty-state">${esc(this.failed ?? 'Reading the mods folder…')}</div>`
    const modsCard = rows ? `<section class="card" aria-label="Installed mods">${rows}</section>` : ''
    const overlaysCard = overlays.length
      ? `<section class="card" aria-label="Virtual overlays">
          <div class="mods-section-head"><span>Virtual Overlays (LCP1 / RPF9)</span><span>Game files stay untouched</span></div>
          ${overlays.map(ov => this.renderOverlayRow(ov)).join('')}
        </section>`
      : ''
    return `
      <div class="runtimes-stack mods-page">
        <section class="runtimes-header-bar">
          <div class="runtimes-summary">
            <div class="runtimes-summary-top">
              <span class="card-title">Mods</span>
              <span class="readiness-pill"><span class="dot ${this.list && loads ? 'ok' : 'warn'}"></span><span>${summary}</span></span>
            </div>
            <div class="runtimes-dir"><span class="runtimes-dir-text" title="${esc(this.list?.dir)}">${esc(this.list?.dir)}</span></div>
          </div>
          <div class="runtimes-top-actions">
            <button type="button" class="btn sm" data-action="mods-toggle-all">${loads ? 'Turn all off' : 'Turn mods back on'}</button>
            <button type="button" class="btn sm" data-action="mods-folder"${this.list ? '' : ' disabled'}>${icons.folder}<span>Open folder</span></button>
            <button type="button" class="btn sm" data-action="mods-add-folder"${lock}>${icons.folder}<span>Add folder</span></button>
            <button type="button" class="btn primary" data-action="mods-add"${lock}>${icons.upload}<span>Add files</span></button>
          </div>
        </section>
        ${this.renderCallouts()}
        ${modsCard}
        ${overlaysCard}
        ${this.dropping ? '<div class="mods-drop" aria-hidden="true">Drop to install</div>' : ''}
      </div>`
  }

  private renderRow(mod: ModRow, on: number): string {
    const { esc, icons } = this.host
    const [name, at] = [esc(mod.name), mod.position]
    const lock = this.busy ? ' disabled' : ''
    const says = at == null ? 'Off' : mod.host ? `Loaded by ${mod.host}` : `Loads ${at} of ${on}${mod.isHost ? ', then loads your .asi mods' : ''}`
    const move = (to: number, word: string, end: boolean) => `
      <button type="button" class="btn sm icon-only ghost${to < at! ? ' mods-up' : ''}" data-mod-move="${name}" data-mod-position="${to}"
        title="Load ${word}" aria-label="Load ${name} ${word}"${end ? ' disabled' : lock}>${icons.chevron}</button>`
    // (Those that another mod loads are in its order.)
    const order = at != null && !mod.host ? move(at - 1, 'earlier', at <= 1) + move(at + 1, 'later', at >= on) : ''
    return `
      <article class="runtime-row">
        <div class="runtime-info">
          <div class="runtime-title-line">
            <span class="dot ${at == null ? 'hollow' : mod.problem ? 'warn' : 'ok'}"></span>
            <h2 class="runtime-title" title="${esc(mod.path)}">${name}</h2>
            <span class="runtime-folder-tag">${esc(mod.kind.toUpperCase())}</span>
          </div>
          <p class="runtime-detail">${esc(says)} · ${this.host.formatBytes(mod.size)}</p>
          ${mod.problem ? `<p class="mods-problem">${esc(problemText(mod.problem))}</p>` : ''}
        </div>
        <div class="runtime-actions">
          ${order}
          <button type="button" class="btn sm ghost" data-mod-remove="${name}" aria-label="Remove ${name}"${lock}>Remove</button>
          <label class="switch">
            <input type="checkbox" data-mod-toggle="${name}" aria-label="Load ${name}"${at == null ? '' : ' checked'}${lock}>
            <span class="switch-track"></span>
          </label>
        </div>
      </article>`
  }

  private renderOverlayRow(ov: OverlayRow): string {
    const { esc } = this.host
    const id = esc(ov.id)
    const lock = this.busy ? ' disabled' : ''
    const targetText = ov.targets.length ? ov.targets.join(', ') : 'virtual patch'
    const rangeWord = ov.ranges === 1 ? 'range' : 'ranges'
    const says = ov.enabled ? `Virtual overlay on ${targetText} (${ov.ranges} ${rangeWord})` : `Off · ${targetText}`
    return `
      <article class="runtime-row">
        <div class="runtime-info">
          <div class="runtime-title-line">
            <span class="dot ${!ov.enabled ? 'hollow' : ov.problem ? 'warn' : 'ok'}"></span>
            <h2 class="runtime-title" title="${esc(ov.path)}">${id}</h2>
            <span class="runtime-folder-tag mods-overlay-tag">LCP1</span>
          </div>
          <p class="runtime-detail">${esc(says)} · ${this.host.formatBytes(ov.size)}</p>
          ${ov.problem ? `<p class="mods-problem">Patch damaged or unreadable: ${esc(ov.problem)}</p>` : ''}
        </div>
        <div class="runtime-actions">
          <button type="button" class="btn sm ghost" data-overlay-remove="${id}" aria-label="Remove overlay ${id}"${lock}>Remove</button>
          <label class="switch">
            <input type="checkbox" data-overlay-toggle="${id}" aria-label="Enable overlay ${id}"${ov.enabled ? ' checked' : ''}${lock}>
            <span class="switch-track"></span>
          </label>
        </div>
      </article>`
  }

  private renderCallouts(): string {
    const { esc, icons } = this.host
    const callout = (html: string, actions = '') => `
      <div class="callout" role="note">
        <div class="callout-body"><span class="callout-icon">${icons.info}</span><div class="callout-text">${html}</div></div>
        ${actions && `<div class="callout-actions">${actions}</div>`}
      </div>`
    let html = callout(`<strong>A mod is a program with full access to your PC.</strong> Only add mods from people you trust. LCP1 &amp; RPF9 overlays are applied virtually in memory without modifying game files. Changes count from the next start.`)
    if (this.pending) {
      const { conflicts } = this.pending
      html += callout(
        `<strong>${esc(conflicts.join(', '))} ${conflicts.length === 1 ? 'is' : 'are'} there already.</strong> Replace? What is there now goes to the folder "removed".`,
        `<button type="button" class="btn sm primary" data-action="mods-replace">Replace</button>
         <button type="button" class="btn sm ghost" data-action="mods-replace-cancel">Cancel</button>`,
      )
    }
    if (this.notes.length) {
      const notes = this.notes.map(note => `<li>${esc(note)}</li>`).join('')
      html += callout(`<strong>Good to know:</strong><ul class="mods-notes">${notes}</ul>`, `<button type="button" class="btn sm ghost" data-action="mods-notes-dismiss">Dismiss</button>`)
    }
    return html
  }

  private redraw(): void {
    if (this.host.visible()) this.host.redraw()
  }

  private setDropping(on: boolean): void {
    if (this.dropping === on) return
    this.dropping = on
    this.redraw()
  }

  /** The page is seen, or another neat.exe was chosen. */
  async opened(): Promise<void> {
    this.pending = undefined
    this.notes = []
    this.dropping = false
    await this.refresh()
  }

  private async refresh(): Promise<void> {
    const mine = ++this.look
    let [list, failed]: [ModList?, string?] = []
    try {
      list = await invoke<ModList>('list_mods', { config: this.host.config() })
    } catch (error) {
      failed = String(error)
    }
    if (mine !== this.look) return
    // (Read again whenever the window is turned to: where nothing changed, nothing is drawn anew.)
    if (failed === this.failed && JSON.stringify(list) === JSON.stringify(this.list)) return
    ;[this.list, this.failed] = [list, failed]
    this.redraw()
  }

  /** The window is turned to again: the player may have been in the folder. */
  async focused(): Promise<void> {
    if (this.host.visible() && !this.busy) await this.refresh()
  }

  /** Has something changed in the folder. Undefined if it went wrong, which has been said then. */
  private async run<T>(command: string, args: Record<string, unknown>, listOf: (result: T) => ModList): Promise<T | undefined> {
    if (this.busy) {
      this.host.notice(STILL_BUSY, true)
      return
    }
    this.busy = true
    this.redraw()
    let result: T | undefined
    try {
      result = await invoke<T>(command, { config: this.host.config(), ...args })
      this.look++
      this.list = listOf(result)
      this.failed = undefined
    } catch (error) {
      this.host.notice(error, true)
    }
    this.busy = false
    if (!result) await this.refresh()
    this.redraw()
    return result
  }

  private change(command: string, args: Record<string, unknown>): Promise<ModList | undefined> {
    return this.run<ModList>(command, args, list => list)
  }

  private async install(sources: string[], overwrite = false): Promise<void> {
    if (!sources.length) return
    this.pending = undefined
    this.notes = []
    const report = await this.run<InstallReport>('install_mods', { sources, overwrite }, report => report.list)
    if (!report) return
    this.notes = report.notes
    if (report.conflicts.length) this.pending = { sources, conflicts: report.conflicts }
    else this.host.notice(report.installed.length ? `Added ${report.installed.join(', ')}. ${NEXT_START}` : 'Nothing to change: these files are there already.')
    this.redraw()
  }

  private async pick(directory: boolean): Promise<void> {
    const filters = [
      { name: 'Mods & Overlays', extensions: MOD_FILES },
      { name: 'Mods, scripts & settings', extensions: [...MOD_FILES, ...SETTINGS_FILES] },
    ]
    const chosen = await open(directory ? { title: 'Choose the folder of a mod', directory } : { title: 'Add mods or overlays', multiple: true, filters })
    if (chosen) await this.install([chosen].flat())
  }

  /** Each of these is false where it is not about this page. */
  async action(name: string): Promise<boolean> {
    switch (name) {
      case 'mods-add':
      case 'mods-add-folder':
        await this.pick(name === 'mods-add-folder')
        return true
      case 'mods-replace':
        if (this.pending) await this.install(this.pending.sources, true)
        return true
      case 'mods-replace-cancel':
        this.pending = undefined
        this.redraw()
        return true
      case 'mods-notes-dismiss':
        this.notes = []
        this.redraw()
        return true
      case 'mods-folder':
        await invoke('open_folder', { path: await invoke<string>('make_mods_folder', { config: this.host.config() }) })
        return true
      case 'mods-toggle-all':
        this.host.setLoads(!this.host.loads())
        this.redraw()
        return true
      default:
        return false
    }
  }

  async click(button: HTMLElement): Promise<boolean> {
    const { modMove, modPosition, modRemove, overlayRemove } = button.dataset
    if (modMove) await this.change('move_mod', { name: modMove, position: Number(modPosition) })
    else if (overlayRemove) {
      if (await this.change('remove_overlay', { id: overlayRemove })) {
        this.host.notice(`Removed virtual overlay ${overlayRemove}. Its files are in the folder "removed".`)
      }
    } else if (!modRemove) return false
    else if (await this.change('remove_mod', { name: modRemove })) this.host.notice(`Removed ${modRemove}. Its files are in the folder "removed".`)
    return true
  }

  changed(input: HTMLInputElement): boolean {
    const { modToggle, overlayToggle } = input.dataset
    if (modToggle) {
      void this.change('set_mod_enabled', { name: modToggle, enabled: input.checked })
      return true
    }
    if (overlayToggle) {
      void this.change('set_overlay_enabled', { id: overlayToggle, enabled: input.checked })
      return true
    }
    return false
  }
}
