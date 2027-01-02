import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { open } from '@tauri-apps/plugin-dialog'
import {
  advancedGroup,
  advancedGroups,
  aspectRatios,
  autoCenterOptions,
  autoResolution,
  friendlyDescriptions,
  gameTabPathKeys,
  icons,
  isBinarySwitchDef,
  isSliderDef,
  keybindGroups,
  launchFields,
  offeredChoice,
  offeredChoices,
  onlyConsole,
  pathTracingLevels,
  pathFields,
  programKeys,
  promptStyleOptions,
  qualityGroupShortLabels,
  qualityPresets,
  resolutionAspect,
  runtimeHighlights,
  sections,
  sectionsOf,
  segmentedTitleControls,
  settingsTabs,
  sprintModeOptions,
  type FieldSection,
  type LaunchFieldMeta,
  type QualityPreset,
  type QualityPresetId,
  type SegmentedOption,
} from './controls'
import { CUSTOM_RES_BOUNDS, parseCustomResolution } from './custom-resolution'
import {
  MAX_PERCENT,
  MIN_PERCENT,
  RENDER_SCALE_PRESETS,
  customScale,
  drawnSize,
  modeOfPercent,
  percentOfMode,
  scaleOfMode,
} from './render-scale'
import {
  applyThemeToDocument,
  buildThemeForPreset,
  contrastInkForHex,
  CORE_TOKEN_KEYS,
  detectActivePreset,
  formatCssTokensSnippet,
  getPreset,
  hasCustomTokenOverrides,
  isValidHex,
  normalizeHex,
  PALETTE_PRESETS,
  resolveEffectiveTokens,
  THEME_TOKENS,
} from './palette'
import type {
  AutoCenterMode,
  Bindings,
  BindingsPayload,
  Bootstrap,
  CacheStorageStats,
  ClearCacheResult,
  Config,
  Definition,
  Hardware,
  LaunchOptions,
  LiveTelemetry,
  LogFilter,
  LogLine,
  Package,
  PathCheckState,
  PresetId,
  ProblemReport,
  ProcessKind,
  ProcessStatus,
  PromptStyle,
  ReleaseEntry,
  RuntimeProgress,
  SaveSource,
  Session,
  Setup,
  SetupCheck,
  SettingsTab,
  ShaderStats,
  SlowStart,
  ShownPath,
  SprintMode,
  StoredLogLine,
  Tab,
  UpdateInfo,
  UpdateProgress,
  Values,
} from './types'
import { allowCouch, couchAllowed, couchHints, startCouch, wakeCouch } from './couch'
import { advise, differences, hoverCurve, renderJournal, renderLastSession, type JournalHost } from './journal'
import { ModsPage } from './mods'
import { TrophiesPage } from './trophies'
import { drawPreview } from './preview'
import { fromCode, OWN, toCode } from './setups'
import { rankSettingsMatch } from './settings-search'
import { mountScene, readScene, SCENES, setScene, setSceneStill, type SceneId } from './scene'
import './theme.css'
import './style.css'
import './shell.css'

const TABS: { id: Tab; label: string; icon: string }[] = [
  { id: 'Play', label: 'Home', icon: icons.home },
  { id: 'Setup', label: 'PC Setup', icon: icons.setup },
  { id: 'Settings', label: 'Settings', icon: icons.settings },
  { id: 'Journal', label: 'Journal', icon: icons.spark },
  { id: 'Trophies', label: 'Trophies', icon: icons.trophies },
  { id: 'Mods', label: 'Mods', icon: icons.mods },
  { id: 'Runtimes', label: 'Runtimes', icon: icons.runtimes },
  { id: 'Console', label: 'Console', icon: icons.console },
]

const TITLE_CASE: Values = {
  default: 'Default',
  borderless: 'Borderless',
  windowed: 'Windowed',
  dlss: 'DLSS',
  xess: 'XeSS',
  rcas: 'RCAS',
  cas: 'CAS',
  off: 'Off',
  on: 'On',
  boost: 'Boost',
  hardware: 'Hardware',
  native: 'Native / DLAA (Experimental)',
  quality: 'Quality',
  balanced: 'Balanced',
  performance: 'Perf',
  'ultra quality': 'Ultra Quality (Experimental)',
  'ultra performance': 'Ultra Perf',
  '2x': '2×',
  '3x': '3×',
  '4x': '4×',
  '5x': '5×',
  '6x': '6×',
  auto: 'Auto',
  low: 'Low',
  medium: 'Medium',
  high: 'High',
  ultra: 'Ultra',
  full: 'Full',
  display: 'Display',
  game: 'Game',
  vanilla: 'Vanilla',
  vanilla_plus: 'Vanilla+',
  photopic_drt: 'PhotopicDRT',
  psychov: 'PsychoV-37',
  sdr: 'SDR',
  dci_p3: 'DCI-P3',
  bt2020: 'BT.2020',
  cutscenes: 'Cutscenes only',
}

type CacheScope = 'pipelines' | 'textures' | 'old' | 'all'

const MAX_LOG_LINES = 8000
const SMT_TIP_KEY = 'neat.smtTipDismissed'
const app = document.querySelector<HTMLDivElement>('#app')!

/* Application State */
let boot: Bootstrap
let config: Config
let tab: Tab = 'Play'
let hardware: Hardware | undefined
let gameResolution: string | null = null
let smtTipDismissed = false
try {
  smtTipDismissed = localStorage.getItem(SMT_TIP_KEY) === '1'
} catch {
  // No storage: dismissal lasts for this session only.
}
let values: Values = {}
let consoleDefaults: Values = {}
let definitions = new Map<string, Definition>()
let process: ProcessStatus | undefined
let starting = false
let stopping = false
let runtimeBusy = false
let runtimeLoading = false
let runtimeProgress: RuntimeProgress | undefined
let updateInfo: UpdateInfo | undefined
let updateChecking = false
let updateInstalling = false
let updateProgress: UpdateProgress | undefined
let updateDismissed = false
let packages: Package[] = []
let runtimesChecked = false
let runtimeRequest = 0
let settingsRequest = 0
/** Whether settings.ini could be read, and why not the last time that it could not. */
let settingsRead = false
let settingsTrouble = ''
let configQueue: Promise<void> = Promise.resolve()
let settingsQueue: Promise<void> = Promise.resolve()
let pendingSettingWrites: Values = {}
let settingFlushTimer: number | undefined
let savingCount = 0
let saveFlashText = ''
let saveFlashTimer: number | undefined
let ready = false
let pathStates: Record<ShownPath, PathCheckState> = {
  gameDir: { state: 'missing', detail: 'Checking…' },
  larpExe: { state: 'missing', detail: 'Checking…' },
  dataDir: { state: 'missing', detail: 'Checking…' },
  cacheDir: { state: 'missing', detail: 'Checking…' },
  bindings: { state: 'optional', detail: 'Optional' },
}
type NoticeAction = { label: string; action: string; primary?: boolean }
let notice: { text: string; error: boolean; actions?: NoticeAction[] } | undefined
let logLines: StoredLogLine[] = []
let logFilter: LogFilter = 'all'
let logSearch = ''
let autoScroll = true
let search = ''
let onlyModified = false
let settingsTab: SettingsTab = 'graphics'
let qualityGroupFilter = 'all'
let paletteOpen = false
let tokensOpen = false
let colorSaveTimer: number | undefined
let copyFeedbackTimer: number | undefined
let bindingsState: Bindings | undefined
/** What bindings.ini said when it was last read or written here: what differs from it is not saved yet. */
let bindingsRead: Bindings | undefined
let bindingsWrong: string[] = []
let bindingsPath = ''
let bindingsExists = false
let bindingsLoading = false
let bindingsRequest = 0
let bindingsError: string | undefined
let bindingsSaveTimer: number | undefined
let bindingsQueue: Promise<void> = Promise.resolve()
let capturingBind: { action: string; index: number | null } | null = null
/** The folded groups of settings that the player opened. */
const openFolds = new Set<string>()
// What makes the next start of the game slow, or nothing.
let slowStart: SlowStart | null = null
let cacheStats: CacheStorageStats | null = null
let cacheStatsDir = ''
let cacheStatsLoading = false
let cacheStatsError: string | null = null
let cacheClearingScope: CacheScope | null = null
let rebarBannerDismissed = false
let reportCreating = false
let lastReport: ProblemReport | null = null
let releasesList: ReleaseEntry[] | null = null
let releasesLoading = false
let releasesError: string | null = null
let switchingReleaseTag: string | null = null

let telemetry: LiveTelemetry = { startedAt: null, fps: null, frameMs: null }
let shaderStats: ShaderStats = {
  phase: 'shaders',
  translated: null,
  total: null,
  cached: null,
  pipelines: null,
  pipelineTotal: null,
}
let shaderPipelineSum = 0

let sessions: Session[] = []
/** The session that the journal shows, by when it began (none: the last). */
let chosenSession: number | null = null
let setups: Setup[] = []
/** What is open under the setups: a name to give, a code to paste, or nothing. */
let setupForm: 'save' | 'code' | null = null
let pastedSetup: { setup: Setup; left: number } | undefined
/** What was set before a setup or a suggestion, for Undo. */
let beforeApply: Setup | undefined
let deletedSetup: Setup | undefined
let previewSplit = 0.5

/* ============================================================================
 * Utilities
 * ============================================================================ */

function el<T extends HTMLElement = HTMLElement>(id: string): T | null {
  return document.getElementById(id) as T | null
}

function esc(value: unknown): string {
  return String(value ?? '').replace(/[&<>"']/g, ch => ({
    '&': '&amp;',
    '<': '&lt;',
    '>': '&gt;',
    '"': '&quot;',
    "'": '&#39;',
  })[ch]!)
}

function displayToken(value: string): string {
  return TITLE_CASE[value] ?? value
}

function baseName(path: string): string {
  const clean = path.replace(/[\\/]+$/, '')
  return clean.split(/[\\/]/).pop() || clean
}

function formatBytes(bytes: number): string {
  if (bytes >= 1024 ** 3) return (bytes / 1024 ** 3).toFixed(1).replace(/\.0$/, '') + ' GiB'
  if (bytes >= 1024 ** 2) return (bytes / 1024 ** 2).toFixed(1).replace(/\.0$/, '') + ' MiB'
  if (bytes >= 1024) return Math.round(bytes / 1024) + ' KiB'
  return bytes + ' B'
}

function formatDuration(ms: number): string {
  const totalSec = Math.max(0, Math.floor(ms / 1000))
  const hours = Math.floor(totalSec / 3600)
  const mins = Math.floor((totalSec % 3600) / 60)
  const secs = totalSec % 60
  const pad = (n: number) => String(n).padStart(2, '0')
  return hours > 0 ? `${pad(hours)}:${pad(mins)}:${pad(secs)}` : `${pad(mins)}:${pad(secs)}`
}

function formatTimestamp(): string {
  const d = new Date()
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`
}

function compactGpuName(gpu: string | null | undefined): string {
  if (!gpu) return hardware ? 'No GPU reported' : 'Detecting…'
  return gpu
    .replace(/\bNVIDIA\s+GeForce\s+/i, '')
    .replace(/\bAMD\s+Radeon\s+/i, 'Radeon ')
    .replace(/\bIntel\(R\)\s+/i, 'Intel ')
    .replace(/\(TM\)|\(R\)/g, '')
    .replace(/\s+/g, ' ')
    .trim()
}

function isNvidiaGpu(): boolean {
  return !hardware?.gpu || /nvidia|geforce|rtx|gtx/i.test(hardware.gpu)
}

function isIntelGpu(): boolean {
  return Boolean(hardware?.gpu && /\bintel\b|\barc\b/i.test(hardware.gpu))
}

/** DLSS makes frames on RTX 40 and 50 cards; the others get them from XeSS. */
function hasDlssFrameGeneration(): boolean {
  return !hardware?.gpu || /^(?!.*quadro).*\brtx\s*[45]0\d0\b/i.test(hardware.gpu)
}

/** More than one generated frame for each drawn one needs an RTX 50 card. */
function hasMultiFrameGeneration(): boolean {
  return !hardware?.gpu || /\brtx\s*50\d0\b/i.test(hardware.gpu)
}

function frameGenerationOptions(): SegmentedOption[] {
  const all = segmentedTitleControls.frame_generation
  const only2x = (title: string) =>
    all.map(opt => (['off', '2x'].includes(opt.value) ? opt : { ...opt, disabled: true, title }))
  if (settingValue('frame_generator') === 'xess') {
    return isIntelGpu() ? all : only2x('Intel XeSS Frame Generation runs at 2× on NVIDIA GPUs.')
  }
  return hasMultiFrameGeneration() ? all : only2x('DLSS 3× and more need an RTX 50 card.')
}

function larpRootDir(): string {
  return config.paths.larpExe.replace(/[\\/][^\\/]+$/, '')
}

function isBusyProcess(): boolean {
  return starting || !!process?.active
}

const CONCRETE_TITLE_DEFAULTS: Record<string, string> = {
  display_mode: 'borderless',
  hdr: 'off',
  frame_rate: '30',
  path_tracing: 'normal',
  upscaler: 'dlss',
  upscaler_mode: 'quality',
  upscaler_sharpening: '0.2',
  ray_reconstruction: 'on',
  rr_raw: 'on',
  reflection_rays: 'full',
  frame_generation: 'off',
  frame_generator: 'dlss',
  reflex: 'on',
  texture_detail: 'full',
  taa: '1',
  motion_blur: 'on',
  motion_blur_limit: '16',
  motion_blur_scale: '1',
  gamma: '15',
}

/** The choice that stands for the default, if one does. (The program's own defaults are written shorter than its choices: 1 for 1.00.) */
function defaultChoice(key: string): string | undefined {
  const def = definitions.get(key)
  const own = CONCRETE_TITLE_DEFAULTS[key] ?? def?.defaultDetail
  if (!own) return undefined
  return def?.choices.find(c => c === own) ?? def?.choices.find(c => Number(c) === Number(own))
}

function effectiveTitleValue(key: string, val: string): string {
  return val === 'default' ? (defaultChoice(key) ?? 'default') : val
}

function settingValue(key: string): string {
  return pendingSettingWrites[key] ?? values[key] ?? 'default'
}

function defaultTitleValue(key: string): string {
  return boot.defaultSettings[key] ?? 'default'
}

function isTitleModified(key: string): boolean {
  return effectiveTitleValue(key, settingValue(key)) !== effectiveTitleValue(key, defaultTitleValue(key))
}

function isLaunchModified(key: keyof LaunchOptions): boolean {
  return config.launch[key] !== boot.defaultLaunch[key]
}

function isFieldModified(key: string): boolean {
  if (key === 'resolution') return config.launch.resolution !== boot.defaultLaunch.resolution
  const def = definitions.get(key)
  if (def && !def.launchOnly) return isTitleModified(key)
  return isLaunchModified(key as keyof LaunchOptions)
}

function isPathTraced(): boolean {
  return effectiveTitleValue('path_tracing', settingValue('path_tracing')) !== 'off'
}

/** What a row of the RenoDX.4 HDR grading needs from the tone mapper, where that is not chosen. */
function hdrRowNeeds(key: string): string | undefined {
  if (['dolby_vision', 'hdr_tonemap', 'hdr_peak_nits', 'hdr_game_nits', 'hdr_ui_nits', 'hdr_paper_white'].includes(key)) {
    return undefined
  }
  const mapper = effectiveTitleValue('hdr_tonemap', settingValue('hdr_tonemap'))
  if (['hdr_gamut_target', 'hdr_blowout', 'hdr_black_floor'].includes(key)) {
    return mapper === 'photopic_drt' ? undefined : 'Only with PhotopicDRT.'
  }
  if (['hdr_highlights', 'hdr_shadows', 'hdr_contrast', 'hdr_saturation'].includes(key)) {
    return ['photopic_drt', 'psychov'].includes(mapper) ? undefined : 'Only with PhotopicDRT or PsychoV-37.'
  }
  if (key === 'hdr_vignette' && settingValue('vignette') === 'off') {
    return 'Requires Vignette on.'
  }
  return undefined
}

/** Contextual dimming rules inspired by Downhill Revived (`when` + `offHint`). */
function getFieldDimState(key: string): { disabled: boolean; offHint?: string } {
  const up = settingValue('upscaler')
  const fg = settingValue('frame_generation')
  const fgOff = fg === 'default' || fg === 'off'

  if (key === 'upscaler_mode' || key === 'upscaler_sharpening' || key === 'fineHair') {
    if (up === 'off') return { disabled: true, offHint: 'Only when Upscaler is enabled.' }
  }
  if (key === 'renderScale' && up !== 'off') return { disabled: true, offHint: 'Only when Upscaler is Off.' }
  const noDlss = up === 'off'
  if (key === 'path_tracing' && !isNvidiaGpu()) {
    return { disabled: true, offHint: "Needs an NVIDIA RTX card. The game keeps its own light." }
  }
  if ((key === 'ray_reconstruction' || key === 'path_tracing') && noDlss) {
    return { disabled: true, offHint: 'Only when Upscaler is set to DLSS.' }
  }
  const pathTraced = !noDlss && isPathTraced()
  if (key === 'ray_reconstruction' && pathTraced) {
    return { disabled: true, offHint: 'Path tracing keeps it on.' }
  }
  if (['rr_raw', 'reflection_rays', 'nearMirrors', 'rrModel', 'rawShadows', 'leafShadows', 'steadyLight', 'hairNoise', 'hazeGuides'].includes(key)) {
    if (pathTraced && ['rr_raw', 'reflection_rays', 'nearMirrors'].includes(key)) {
      return { disabled: true, offHint: 'Path tracing makes the reflections.' }
    }
    if (pathTraced && key === 'steadyLight') return { disabled: true, offHint: 'Path tracing makes this light.' }
    if (noDlss || (settingValue('ray_reconstruction') === 'off' && !pathTraced)) {
      return { disabled: true, offHint: 'Only with DLSS Ray Reconstruction.' }
    }
    if (['reflection_rays', 'nearMirrors'].includes(key) && settingValue('rr_raw') === 'off') {
      return { disabled: true, offHint: 'Only with raw reflections.' }
    }
    if (key === 'leafShadows' && config.launch.rawShadows === 'off') {
      return { disabled: true, offHint: 'Only with raw shadows.' }
    }
  }
  if (key === 'lampShadows' && settingValue('rt_dynamic_shadows') === 'off') {
    return { disabled: true, offHint: 'Only with Ray-traced moving shadows, under Quality.' }
  }
  if (key === 'hdrAuto' || key === 'dolby_vision' || (key.startsWith('hdr_') && key !== 'hdr')) {
    if (settingValue('hdr') !== 'on') return { disabled: true, offHint: 'Turn on HDR10 above.' }
    const offHint = hdrRowNeeds(key)
    if (offHint) return { disabled: true, offHint }
  }
  if (key === 'frame_generator' && fgOff) {
    return { disabled: true, offHint: 'Turn on Frame Generation above to choose DLSS or XeSS.' }
  }
  if (key === 'allowTearing' && config.launch.vsync) return { disabled: true, offHint: 'VSync is on.' }
  if (key === 'anisotropyAll' && config.launch.anisotropy === 0) {
    return { disabled: true, offHint: 'Only with a filtering level above.' }
  }
  if (key.startsWith('motion_blur_') && settingValue('motion_blur') === 'off') {
    return { disabled: true, offHint: 'Motion blur is off.' }
  }
  if (key === 'perfOverlaySize' && !config.launch.perfOverlay) {
    return { disabled: true, offHint: 'Turn on the overlay above.' }
  }
  if ((key === 'dsTriggerStrength' || key === 'dsTriggerStyle' || key === 'dsCarFeel') && !config.launch.dsTriggers) {
    return { disabled: true, offHint: 'Adaptive triggers are off.' }
  }
  if ((key === 'dsHapticsStrength' || key === 'dsRoadFeel' || key === 'dsKnocks') && !config.launch.dsHaptics) {
    return { disabled: true, offHint: 'Haptics are off.' }
  }
  if ((key === 'lt_strength' || key === 'rt_strength') && !config.launch.mouseKeyboard) {
    return { disabled: true, offHint: 'Mouse and keyboard input is off.' }
  }
  return { disabled: false }
}

/* ============================================================================
 * Notices & Instant Auto-Save Persistence
 * ============================================================================ */

function setNotice(text?: unknown, error = false, actions?: NoticeAction[]): void {
  notice = text === undefined || text === '' ? undefined : { text: String(text), error, actions }
  renderNotice()
}

function refineFailureNotice(raw: string): { text: string; actions: NoticeAction[] } {
  const isPagefileOom = /os error 1455|virtual memory \/ pagefile|paging file is too small/i.test(raw)
  const isGpuReset = /0x887a000[1567]|0x887a0020|gpu driver reset|device removed|dxgi_error_device_|dxgi_error_driver_internal_error|dxgi_error_invalid_call/i.test(raw)
  const isVramOrOom = !isPagefileOom && /out of vram/i.test(raw)
  const missingFixes = setupChecks.filter(c => c.fix && c.id !== 'gpu' && c.id !== 'driver')
  const warnings = setupChecks.filter(c => (c.status === 'bad' || c.status === 'warn') && !c.fix)

  const actions: NoticeAction[] = []
  if (missingFixes.length > 0) {
    actions.push({ label: `Apply missing fixes (${missingFixes.length})`, action: 'setup-apply-all', primary: true })
    actions.push({ label: 'Open PC Setup', action: 'notice-open-setup' })
  }

  if (isPagefileOom) {
    const pf = setupChecks.find(c => c.id === 'pagefile')
    if (pf?.fix) {
      return {
        text: `Windows ran out of virtual memory / pagefile (os error 1455): ${pf.detail} Click below to set your pagefile to System Managed, then restart Windows.`,
        actions: [
          { label: 'Set Pagefile to System Managed', action: 'setup-apply-all', primary: true },
          { label: 'Open PC Setup', action: 'notice-open-setup' },
          { label: 'Open Logs Folder', action: 'open-logs' },
        ],
      }
    }
    const detail = pf?.status === 'warn' ? ` ${pf.detail}` : ' Free up 20+ GB on your Windows drive (or add a pagefile on another SSD) and close browsers/heavy apps.'
    return {
      text: `Windows ran out of virtual memory / pagefile (os error 1455): Commit limit was exhausted.${detail}`,
      actions: [
        { label: 'Open PC Setup', action: 'notice-open-setup' },
        { label: 'Open Logs Folder', action: 'open-logs' },
      ],
    }
  }

  if (isGpuReset || /0xc0000409/i.test(raw)) {
    // Never infer a removal HRESULT or replace a fail-fast abort with VRAM advice.
    return {
      text: raw,
      actions: [
        { label: 'Open Logs Folder', action: 'open-logs', primary: true },
        { label: 'Open Graphics Settings', action: 'notice-open-graphics' },
      ],
    }
  }
  if (isVramOrOom) {
    const prefix = 'Out of video memory'

    if (missingFixes.length > 0) {
      const names = missingFixes.map(c => c.title).join(', ')
      return {
        text: `${prefix}: ${missingFixes.length} PC Setup ${missingFixes.length === 1 ? 'fix is' : 'fixes are'} not applied yet (${names}). Apply them below and try again.`,
        actions: [...actions, { label: 'Open Logs Folder', action: 'open-logs' }],
      }
    }

    // All PC Setup fixes are already applied — only suggest settings not yet lowered.
    const tips: string[] = []
    const tex = String(settingValue('texture_detail') ?? 'default').toLowerCase()
    if (tex === 'default' || tex === 'full' || tex === '0') tips.push('lower Texture Detail (-1 or -2)')
    const fg = String(settingValue('frame_generation') ?? 'off').toLowerCase()
    if (fg !== 'off' && fg !== 'default' && fg !== '0') tips.push('try Frame Generation Off')
    // (Not chosen, it is Quality.)
    const mode = String(settingValue('upscaler_mode') ?? 'default').toLowerCase()
    if (settingValue('upscaler') !== 'off' && ['default', 'native', 'ultra quality', 'quality'].includes(mode)) {
      tips.push('lower Upscaler Mode to Balanced or Performance')
    }
    if (warnings.length > 0) {
      tips.push(`check ${warnings.map(w => w.title).join(', ')} in PC Setup`)
    }
    tips.push('close browsers and overlays (Discord, GeForce Experience, RivaTuner)')

    const nextStep = tips.length > 0 ? `To reduce GPU memory pressure: ${tips.join('; ')}.` : ''
    return {
      text: `${prefix}: your PC Setup checks already pass. ${nextStep} If it keeps happening, share your logs from Open Logs Folder.`,
      actions: [
        { label: 'Open Graphics Settings', action: 'notice-open-graphics', primary: true },
        { label: 'Open Logs Folder', action: 'open-logs' },
      ],
    }
  }

  actions.push({ label: 'Open Logs Folder', action: 'open-logs' })
  return { text: raw, actions }
}

function renderNotice(): void {
  const host = el('notice')
  if (!host) return
  if (!notice) {
    host.hidden = true
    return
  }
  host.hidden = false
  host.classList.toggle('error', notice.error)
  const actionsHtml = notice.actions?.length
    ? `<div class="notice-actions">${notice.actions
        .map(a => `<button type="button" class="btn sm${a.primary ? ' primary' : ''}" data-action="${esc(a.action)}"><span>${esc(a.label)}</span></button>`)
        .join('')}</div>`
    : ''
  host.innerHTML = `<div class="notice-body"><span>${esc(notice.text)}</span>${actionsHtml}</div>
    <button type="button" class="notice-close" data-action="dismiss-notice" aria-label="Dismiss notice">${icons.close}</button>`
}

function flashSaved(label: string): void {
  saveFlashText = label
  window.clearTimeout(saveFlashTimer)
  updateSyncPill()
  saveFlashTimer = window.setTimeout(() => {
    saveFlashText = ''
    updateSyncPill()
  }, 2400)
}

function updateSyncPill(): void {
  const pill = el('settings-sync-pill')
  if (!pill) return
  if (savingCount > 0) {
    pill.classList.add('is-busy')
    pill.innerHTML = `<span class="dot live"></span><span>Saving…</span>`
  } else if (saveFlashText) {
    pill.classList.remove('is-busy')
    pill.innerHTML = `<span class="dot ok"></span><span>${esc(saveFlashText)}</span>`
  } else {
    pill.classList.remove('is-busy')
    pill.innerHTML = `<span class="dot ok"></span><span>Auto-saved</span>`
  }
  pill.classList.toggle('is-flash', savingCount === 0 && !!saveFlashText)
  pill.title = 'Changes save automatically'
}

function saveConfig(flashLabel?: string): Promise<void> {
  const snapshot = structuredClone(config)
  savingCount++
  updateSyncPill()
  const write = configQueue.then(() => invoke<void>('save_config', { config: snapshot }))
  configQueue = write
    .then(() => {
      if (flashLabel) flashSaved(`Saved · ${flashLabel}`)
    })
    .catch(error => setNotice(error, true))
    .finally(() => {
      savingCount = Math.max(0, savingCount - 1)
      updateSyncPill()
    })
  return write
}

function flushSettingWrites(flashLabel?: string): Promise<void> {
  window.clearTimeout(settingFlushTimer)
  settingFlushTimer = undefined
  const batch = { ...pendingSettingWrites }
  const keys = Object.keys(batch)
  if (!keys.length) return settingsQueue
  pendingSettingWrites = {}

  if (!config.paths.dataDir) {
    setNotice('Choose the Data Directory in Settings → Game & Launcher to save settings.ini.', true)
    return Promise.resolve()
  }

  savingCount++
  settingsRequest++
  updateSyncPill()
  const dataDir = config.paths.dataDir
  const write = settingsQueue.then(() => invoke<Values>('save_settings', { dataDir, changes: batch }))
  settingsQueue = write
    .then(result => {
      values = result
      if (flashLabel) flashSaved(`Saved · ${flashLabel}`)
    })
    .catch(error => {
      setNotice(error, true)
      void refreshSettings()
    })
    .finally(() => {
      savingCount = Math.max(0, savingCount - 1)
      updateSyncPill()
    })
  return settingsQueue
}

function saveTitleSetting(key: string, nextValue: string, label?: string, debounceMs = 0): void {
  if (nextValue === 'default') delete values[key]
  else values[key] = nextValue
  pendingSettingWrites[key] = nextValue

  // Clamp the higher factors down to 2x when switching to a generator that caps this GPU at 2x.
  if (key === 'frame_generator') {
    const fg = frameGenerationOptions().find(opt => opt.value === settingValue('frame_generation'))
    if (fg?.disabled) {
      values.frame_generation = '2x'
      pendingSettingWrites.frame_generation = '2x'
    }
  }

  const readable = label ?? definitions.get(key)?.label ?? key
  const valLabel = nextValue === 'default' ? 'Default' : formatChoiceLabel(nextValue)
  const flashMsg = `${readable}: ${valLabel}`

  if (debounceMs > 0) {
    window.clearTimeout(settingFlushTimer)
    settingFlushTimer = window.setTimeout(() => {
      void flushSettingWrites(flashMsg)
    }, debounceMs)
  } else {
    void flushSettingWrites(flashMsg)
  }
}

function scheduleColorSave(): void {
  window.clearTimeout(colorSaveTimer)
  colorSaveTimer = window.setTimeout(() => {
    void saveConfig().catch(() => undefined)
  }, 220)
}

/* ============================================================================
 * Live Process Log Parsing (FPS & Shader Prep Counters)
 * ============================================================================ */

// Only show paths observed in the current game session. A queue can be
// available while the title submits no work to it.
const runtime = { workers: 0, async: 'waiting', direct: false, ahead: false, cpuDetile: false }
function observeRuntime(text: string): void {
  const workers = text.match(/(?:NEAT|Whiskey) runtime workers=([5-8])\b/)
  if (workers) runtime.workers = Number(workers[1])
  if (text.includes('NEAT runtime async_work=disabled') || text.includes('Whiskey runtime async_work=disabled')) runtime.async = 'off'
  if (text.includes('NEAT runtime async_work=observed') || text.includes('Whiskey runtime async_work=observed')) runtime.async = 'active'
  if (text.includes('title queue calls run in order on larp-submit-ahead')) runtime.ahead = true
  if (/LARP_REBAR_FAST_PATH:.*cpu_detile=true/.test(text)) runtime.cpuDetile = true
  if (/LARP_(HEAP|OBJECT)_DIRECT=1.*?\b(?!0+(?:\.0+)? %)[0-9.]+ % in place/.test(text)) runtime.direct = true
}

function resetLiveMetrics(kind: ProcessKind): void {
  Object.assign(runtime, { workers: 0, async: 'waiting', direct: false, ahead: false, cpuDetile: false })
  telemetry = { startedAt: Date.now(), fps: null, frameMs: null }
  if (kind === 'shaders' || kind === 'pipelines') {
    shaderStats = {
      phase: kind,
      translated: null,
      total: null,
      cached: null,
      pipelines: null,
      pipelineTotal: null,
    }
    shaderPipelineSum = 0
  }
}

function formatWorkersSummary(p: ProcessStatus | undefined, compact = false): string {
  if (!p || p.workers == null) return ''
  const w = p.workers
  const throttled = p.workersMax != null && w < p.workersMax
  if (compact) return `${w}w`
  const base = throttled
    ? `${w} / ${p.workersMax} workers`
    : `${w} ${w === 1 ? 'worker' : 'workers'}`
  return p.workersNote ? `${base} · ${p.workersNote}` : base
}

function ingestLogMetrics(line: LogLine): void {
  const text = line.text
  if (process?.active && process.kind === 'play') {
    observeRuntime(text)
    const fpsMatch = text.match(/\b(\d+(?:\.\d+)?)\s*fps(?:,\s*(\d+(?:\.\d+)?)\s*ms\/frame)?/i)
    if (fpsMatch) {
      const fps = Number.parseFloat(fpsMatch[1])
      if (Number.isFinite(fps)) telemetry.fps = fps
      if (fpsMatch[2]) {
        const ms = Number.parseFloat(fpsMatch[2])
        if (Number.isFinite(ms)) telemetry.frameMs = ms
      }
      updateHeroLiveReadout()
      updateTopbarLiveChip()
    }
  }

  if (process?.active && (process.kind === 'shaders' || process.kind === 'pipelines')) {
    let changed = false
    const pipeProg = text.match(/PROGRESS\s+(\d+)\/(\d+)\s+pipelines/i)
    if (pipeProg) {
      shaderStats.phase = 'pipelines'
      shaderStats.pipelines = Number.parseInt(pipeProg[1], 10)
      shaderStats.pipelineTotal = Number.parseInt(pipeProg[2], 10)
      changed = true
    } else {
      const prog = text.match(/PROGRESS\s+(\d+)\/(\d+)/i)
      if (prog) {
        shaderStats.phase = process.kind === 'pipelines' ? 'pipelines' : 'shaders'
        if (shaderStats.phase === 'pipelines') {
          shaderStats.pipelines = Number.parseInt(prog[1], 10)
          shaderStats.pipelineTotal = Number.parseInt(prog[2], 10)
        } else {
          shaderStats.translated = Number.parseInt(prog[1], 10)
          shaderStats.total = Number.parseInt(prog[2], 10)
        }
        changed = true
      }
    }
    const progs = text.match(/programs\s+(\d+)\s+translated\s+of\s+(\d+)/i)
    if (progs) {
      shaderStats.translated = Number.parseInt(progs[1], 10)
      shaderStats.total = Number.parseInt(progs[2], 10)
      changed = true
    }
    const cachedKv = text.match(/(?:cached|cache\s*hits?)[=:\s]+(\d+)/i)
    if (cachedKv) {
      shaderStats.cached = Number.parseInt(cachedKv[1], 10)
      changed = true
    } else {
      const dups = text.match(/containers\s+\d+\s+\((\d+)\s+duplicates?\s+skipped\)/i)
      if (dups) {
        shaderStats.cached = Number.parseInt(dups[1], 10)
        changed = true
      }
    }
    if (!pipeProg) {
      const pipeKv = text.match(/pipelines[=:\s]+(\d+)/i)
      if (pipeKv) {
        shaderStats.pipelines = Number.parseInt(pipeKv[1], 10)
        changed = true
      } else {
        const dxilPipe = text.match(/(\d+)\s+pipelines\b/i)
        if (dxilPipe && shaderStats.phase === 'shaders') {
          shaderPipelineSum += Number.parseInt(dxilPipe[1], 10)
          shaderStats.pipelines = shaderPipelineSum
          changed = true
        }
      }
    }
    if (changed) updateShaderDrawer()
  }
}

/* ============================================================================
 * Chrome, Navigation & Live Indicator Updates
 * ============================================================================ */

function getPageTitleHtml(): string {
  if (tab === 'Setup') return 'PC Setup'
  if (tab !== 'Play') return esc(tab)
  if (process?.active && process.kind === 'play') return 'Game running'
  if (process?.active && process.kind === 'shaders') return 'Preparing shaders'
  if (process?.active && process.kind === 'pipelines') return 'Compiling pipelines'
  if (!ready) return 'Set up NEAT'
  return 'Ready to play'
}

function getTopbarSubtitle(): string {
  switch (tab) {
    case 'Play':
      return ready && boot.nativeMissing
        ? 'Native renderer files are missing — Play will fall back to the legacy layer. Open PC Setup to restore them.'
        : ready
        ? 'Path tracing · global illumination, ambient occlusion & RT reflections on native Direct3D 12'
        : 'Point NEAT to your game folder and executable — everything else is configured automatically.'
    case 'Setup':
      return 'Verifies your NVIDIA card, driver, page file and Windows settings, with one-click fixes.'
    case 'Settings':
      return 'Changes auto-save for your next launch. Press F10 in-game for live path tracing and visual tuning.'
    case 'Runtimes': {
      const verified = packages.filter(p => p.status === 'Verified').length
      return runtimesChecked
        ? `${verified} / ${packages.length} verified · SHA-256`
        : 'Official vendor runtimes (Direct3D 12, DLSS, Streamline, XeSS)'
    }
    case 'Journal':
      return 'Session frame rate, 1% lows, VRAM usage, and before/after impact of setting changes.'
    case 'Trophies':
      return 'Track all 54 game trophies, unlock progress, and in-game notification alerts.'
    case 'Mods':
      return 'Install, reorder, and toggle game mods — changes apply on your next launch.'
    case 'Console':
      return `${logLines.length.toLocaleString()} lines captured`
  }
}

function updateTopbarLiveChip(): void {
  const chip = el('topbar-live-chip')
  if (!chip) return
  if (process?.active) {
    chip.hidden = false
    const label = el('topbar-live-label')
    if (label) {
      if (process.kind === 'play') {
        const elapsed = telemetry.startedAt ? formatDuration(Date.now() - telemetry.startedAt) : '00:00'
        const fpsPart = telemetry.fps != null ? ` · ${telemetry.fps.toFixed(0)} FPS` : ''
        label.textContent = `Running ${elapsed}${fpsPart}`
      } else if (process.kind === 'shaders' || process.kind === 'pipelines') {
        const pct =
          process.done != null && process.total != null && process.total > 0
            ? ` ${Math.round((Math.min(process.done, process.total) / process.total) * 100)}%`
            : ''
        const wk = formatWorkersSummary(process, true)
        const wkPart = wk ? ` · ${wk}` : ''
        label.textContent = `${process.kind === 'pipelines' ? 'Pipelines' : 'Shaders'}${pct}${wkPart}`
      } else {
        label.textContent = 'NV Profile…'
      }
    }
  } else if (runtimeBusy) {
    chip.hidden = false
    const label = el('topbar-live-label')
    if (label) label.textContent = runtimeProgress?.message ? `Installing · ${runtimeProgress.message}` : 'Installing runtimes…'
  } else {
    chip.hidden = true
  }
}

function updatePaletteTrigger(): void {
  const active = detectActivePreset(config.theme)
  const custom = hasCustomTokenOverrides(config.theme)
  const preset = getPreset(active)
  const resolved = resolveEffectiveTokens(config.theme)
  const nameEl = el('palette-trigger-name')
  const swatchesEl = el('palette-trigger-swatches')
  if (nameEl) nameEl.textContent = custom ? `${preset.name} (Custom)` : preset.name
  if (swatchesEl) {
    swatchesEl.innerHTML = [resolved.bg, resolved.surface, resolved.accent]
      .map(c => `<span class="swatch-dot" style="background:${c}"></span>`)
      .join('')
  }
  for (const btn of document.querySelectorAll<HTMLButtonElement>('.theme-chip[data-preset]')) {
    btn.setAttribute('aria-pressed', String(btn.dataset.preset === active && !custom))
  }
}

/** What Play starts with, in a few words: "Series X · DLSS Perf · 2× DLSS FG · 60 FPS". */
function loadoutSummary(): string {
  const parts = ['Series X']
  const up = settingValue('upscaler')
  if (up === 'off') {
    parts.push('Native res')
  } else if (up !== 'default') {
    const mode = settingValue('upscaler_mode')
    const modeLabel = mode === 'default' ? '' : ' ' + formatChoiceLabel(mode).replace(/\s*\(Experimental\)$/, '')
    parts.push(formatChoiceLabel(up) + modeLabel)
    if (up === 'dlss' && isPathTraced()) {
      parts.push('Path tracing')
    } else if (up === 'dlss' && settingValue('ray_reconstruction') !== 'off') {
      parts.push('RR')
    }
  }
  const fg = settingValue('frame_generation')
  if (fg !== 'default' && fg !== 'off') {
    const gen = settingValue('frame_generator')
    parts.push(`${formatChoiceLabel(fg)} ${gen === 'default' ? '' : formatChoiceLabel(gen) + ' '}FG`)
  }
  const cap = settingValue('frame_rate')
  if (cap !== 'default') parts.push(`${cap} FPS`)
  return parts.join(' · ')
}

/** Every Play / Stop button: the page header's and the big one on Home. */
function updateLaunchButtons(): void {
  const isRunning = !!process?.active
  const label = isRunning
    ? stopping
      ? process?.kind === 'play' ? 'Stopping…' : 'Canceling…'
      : process?.kind === 'play' ? 'Stop' : 'Cancel'
    : starting
      ? 'Starting…'
      : 'Play'
  let sub = loadoutSummary()
  if (isRunning && process?.kind === 'play') {
    const elapsed = telemetry.startedAt ? formatDuration(Date.now() - telemetry.startedAt) : '00:00'
    sub = `Running ${elapsed}${telemetry.fps != null ? ` · ${telemetry.fps.toFixed(0)} FPS` : ''}`
  } else if (isRunning) {
    sub =
      process?.kind === 'shaders'
        ? 'Preparing shaders'
        : process?.kind === 'pipelines'
          ? 'Compiling pipelines'
          : 'Applying NVIDIA profile'
  } else if (!ready) {
    sub = 'Finish setup first'
  }
  const icon = isRunning ? icons.stop : icons.play
  for (const btn of document.querySelectorAll<HTMLButtonElement>('[data-action="topbar-launch"]')) {
    if (btn.classList.contains('hero-play')) {
      btn.innerHTML = `<span class="hero-play-icon">${icon}</span><span class="hero-play-text"><span class="hero-play-label">${label}</span><span class="hero-play-sub">${esc(sub)}</span></span>`
    } else {
      btn.innerHTML = `${icon}<span>${label}</span>`
    }
    btn.classList.toggle('is-running', isRunning)
    btn.disabled = stopping || starting || runtimeBusy || updateInstalling || (!isRunning && !ready)
    btn.title = !isRunning && !ready ? 'Finish setup on the Home page first' : ''
  }
}

function isPlaying(): boolean {
  return !!process?.active && process.kind === 'play'
}

function updateChrome(): void {
  for (const btn of document.querySelectorAll<HTMLButtonElement>('[data-tab]')) {
    const selected = btn.dataset.tab === tab
    btn.setAttribute('aria-selected', String(selected))
    btn.tabIndex = selected ? 0 : -1
  }

  const runtimesBadge = el('nav-badge-runtimes')
  if (runtimesBadge) {
    const missing = packages.filter(p => p.status !== 'Verified').length
    if (!runtimesChecked || packages.length === 0 || missing === 0) {
      runtimesBadge.hidden = true
    } else {
      runtimesBadge.hidden = false
      runtimesBadge.textContent = String(missing)
    }
  }

  const consoleDot = el('nav-dot-console')
  if (consoleDot) consoleDot.hidden = !process?.active

  const statusDot = el('rail-status-dot')
  const statusText = el('rail-status-text')
  if (statusDot && statusText) {
    statusDot.className = 'dot'
    if (stopping) {
      statusDot.classList.add('warn')
      statusText.textContent = 'Stopping…'
    } else if (process?.active) {
      statusDot.classList.add('live')
      if (process.kind === 'play') {
        const elapsed = telemetry.startedAt ? formatDuration(Date.now() - telemetry.startedAt) : '00:00'
        statusText.textContent = `Running · ${elapsed}`
      } else if (process.kind === 'shaders' || process.kind === 'pipelines') {
        const pct =
          process.done != null && process.total != null && process.total > 0
            ? ` · ${Math.round((Math.min(process.done, process.total) / process.total) * 100)}%`
            : ''
        const wk = formatWorkersSummary(process, true)
        const wkPart = wk ? ` · ${wk}` : ''
        statusText.textContent = `${process.kind === 'pipelines' ? 'Pipelines' : 'Shaders'}${pct}${wkPart}`
      } else {
        statusText.textContent = 'NV Profile…'
      }
    } else if (starting) {
      statusDot.classList.add('live')
      statusText.textContent = 'Starting…'
    } else if (updateInstalling) {
      statusDot.classList.add('live')
      statusText.textContent = 'Updating…'
    } else if (runtimeBusy) {
      statusDot.classList.add('live')
      statusText.textContent = 'Installing…'
    } else if (process?.failed) {
      statusDot.classList.add('danger')
      statusText.textContent = 'Last run failed'
    } else if (ready) {
      statusDot.classList.add('ok')
      statusText.textContent = 'Ready to play'
    } else {
      statusDot.classList.add('warn')
      statusText.textContent = 'Setup required'
    }
  }

  const frame = el('app-frame')
  if (frame) frame.dataset.view = tab
  // The backdrop only moves on Home, and nothing does while the game runs.
  const playing = isPlaying()
  const played = document.documentElement.classList.contains('is-playing')
  document.documentElement.classList.toggle('is-playing', playing)
  setSceneStill(tab !== 'Play' || playing)
  if (played && !playing) wakeCouch()

  for (const id of ['topbar-title', 'hero-title']) {
    const titleEl = el(id)
    if (titleEl) titleEl.innerHTML = getPageTitleHtml()
  }
  for (const id of ['topbar-meta', 'hero-meta']) {
    const metaEl = el(id)
    if (metaEl) metaEl.textContent = getTopbarSubtitle()
  }
  updateTopbarLiveChip()
  updatePaletteTrigger()
  updateLaunchButtons()

  updateHeroButtons()
  updateShaderDrawer()
  updateSyncPill()
  drawUpdateUi()

  for (const btn of document.querySelectorAll<HTMLButtonElement>('[data-process]')) {
    btn.disabled = isBusyProcess() || runtimeBusy || updateInstalling || !config.paths.larpExe
  }
  for (const btn of document.querySelectorAll<HTMLButtonElement>('[data-runtime]')) {
    btn.disabled = isBusyProcess() || runtimeBusy || updateInstalling || btn.dataset.unavailable === 'true'
  }
  for (const btn of document.querySelectorAll<HTMLButtonElement>('[data-action="install-required-runtimes"]')) {
    btn.disabled = isBusyProcess() || runtimeBusy || updateInstalling || !config.paths.larpExe
  }
}

/* ============================================================================
 * Shared Control Renderers (Clean Flat Hairline Rows)
 * ============================================================================ */

function formatChoiceLabel(value: string): string {
  if (TITLE_CASE[value]) return TITLE_CASE[value]
  if (/^\d+x\d+$/.test(value)) return value.replace('x', '×')
  return value.charAt(0).toUpperCase() + value.slice(1)
}

function renderSegmentedHtml(
  kind: 'setting' | 'option',
  key: string,
  current: string,
  options: SegmentedOption[],
  disabled = false,
): string {
  return `<div class="segmented" role="radiogroup" aria-label="${esc(key)}">${options
    .map(opt => {
      const pressed = opt.matches ? opt.matches.includes(current) : current === opt.value
      const isDisabled = disabled || Boolean(opt.disabled)
      const titleAttr = opt.title ? ` title="${esc(opt.title)}"` : ''
      return `<button type="button" class="seg-btn" data-seg-kind="${kind}" data-seg-key="${esc(key)}" data-seg-value="${esc(opt.value)}" aria-pressed="${pressed}"${titleAttr}${isDisabled ? ' disabled' : ''}>${esc(opt.label)}</button>`
    })
    .join('')}</div>`
}

/** The steps of a slider. A setting whose default is none of its choices has that in front. */
function sliderSteps(key: string): string[] {
  const choices = definitions.get(key)?.choices ?? []
  return defaultChoice(key) ? choices : ['default', ...choices]
}

function sliderText(key: string, step: string): string {
  if (step === 'default') return "Game's own"
  const number = Number(step)
  if (!Number.isFinite(number)) return formatChoiceLabel(step)
  if (key === 'gamma') return `${step} · ${(number * 0.0533 + 1.6).toFixed(2)}γ`
  if (key === 'first_person_fov' || key === 'third_person_fov') return `${step}°`
  if (key.endsWith('_nits') || key === 'hdr_paper_white') return `${step} nits`
  return String(number)
}

function formatSliderReadout(
  key: string,
  val: string,
): { text: string; isDefault: boolean; index: number; max: number; pct: number } {
  const steps = sliderSteps(key)
  const step = effectiveTitleValue(key, val)
  const max = steps.length - 1
  const index = Math.max(0, steps.indexOf(step))
  return { text: sliderText(key, step), isDefault: !isTitleModified(key), index, max, pct: (index / max) * 100 }
}

function parseResolutionPair(text: string | null | undefined): { width: number; height: number } | null {
  const m = String(text ?? '').trim().match(/^(\d+)x(\d+)$/i)
  if (!m) return null
  const width = Number(m[1])
  const height = Number(m[2])
  return width > 0 && height > 0 ? { width, height } : null
}

/** Auto and the size it resolves to: the one chosen in-game, else the largest game size fitting the display. */
function autoResolutionLabel(): string {
  const size = autoResolution(config.launch, hardware, gameResolution)
  return size ? `Auto (${formatChoiceLabel(size)})` : 'Auto (4K)'
}

let customResOpen = false
let customResDraftW: string | null = null
let customResDraftH: string | null = null
let customResError = ''

function resetCustomResDraft(): void {
  customResOpen = false
  customResDraftW = null
  customResDraftH = null
  customResError = ''
}

function resolutionChoices(): readonly string[] {
  return definitions.get('resolution')?.choices ?? ['3840x2160', '2560x1440', '1920x1080', '1280x720']
}

function isPresetResolution(value: string): boolean {
  return value === 'default' || resolutionChoices().includes(value)
}

function currentCustomResInputs(current: string): [string, string] {
  const match = /^(\d+)x(\d+)$/.exec(current)
  const baseW = match ? match[1] : '2560'
  const baseH = match ? match[2] : '1440'
  return [customResDraftW ?? baseW, customResDraftH ?? baseH]
}

function renderCustomResolutionControlsHtml(current: string, disabled = false): string {
  const isCustomSaved = !isPresetResolution(current)
  if (!customResOpen && !isCustomSaved) return ''
  const [wVal, hVal] = currentCustomResInputs(current)
  const dis = disabled ? ' disabled' : ''
  return `
    <div class="custom-res-inline">
      <input type="text" inputmode="numeric" class="input custom-res-input" data-custom-res="w"
        value="${esc(wVal)}" placeholder="Width" aria-label="Custom resolution width"
        autocomplete="off" spellcheck="false"${dis}>
      <span class="custom-res-sep" aria-hidden="true">×</span>
      <input type="text" inputmode="numeric" class="input custom-res-input" data-custom-res="h"
        value="${esc(hVal)}" placeholder="Height" aria-label="Custom resolution height"
        autocomplete="off" spellcheck="false"${dis}>
      <button type="button" class="btn sm primary" data-action="apply-custom-res"${dis}>Apply</button>
      <span class="custom-res-hint">Even numbers, ${CUSTOM_RES_BOUNDS.minWidth}–${CUSTOM_RES_BOUNDS.maxWidth} × ${CUSTOM_RES_BOUNDS.minHeight}–${CUSTOM_RES_BOUNDS.maxHeight}</span>
      ${customResError ? `<span class="custom-res-error" role="alert">${esc(customResError)}</span>` : ''}
    </div>`
}

function applyCustomResolution(): void {
  const [wVal, hVal] = currentCustomResInputs(config.launch.resolution)
  const parsed = parseCustomResolution(wVal, hVal)
  if ('error' in parsed) {
    customResError = parsed.error
    refreshSettingsViewPreservingFocus()
    return
  }
  customResError = ''
  customResDraftW = null
  customResDraftH = null
  customResOpen = !isPresetResolution(parsed.value)
  setLaunchOptionValue('resolution', parsed.value)
}

function resolutionOptionsHtml(choices: readonly string[], current: string): string {
  const option = (size: string) => `<option value="${esc(size)}"${current === size ? ' selected' : ''}>${esc(formatChoiceLabel(size))}</option>`
  const chosen = resolutionAspect(current)
  const order = chosen ? [chosen, ...aspectRatios.filter(a => a !== chosen)] : aspectRatios
  return order
    .map(aspect => ({ aspect, sizes: choices.filter(size => resolutionAspect(size) === aspect) }))
    .filter(group => group.sizes.length)
    .map(group => `<optgroup label="${group.aspect}">${group.sizes.map(option).join('')}</optgroup>`)
    .join('')
}

function renderResolutionSelectHtml(id: string, disabled = false): string {
  const current = config.launch.resolution
  const isCustomSaved = !isPresetResolution(current)
  const showCustom = customResOpen || isCustomSaved
  const customLabel = isCustomSaved ? `Custom (${formatChoiceLabel(current)})…` : 'Custom…'
  return `
    <div class="resolution-control-stack">
      <div class="select-wrap">
        <select id="${id}" class="select-native" data-option="resolution"${disabled ? ' disabled' : ''}>
          <option value="default"${current === 'default' && !customResOpen ? ' selected' : ''}>${esc(autoResolutionLabel())}</option>
          ${resolutionOptionsHtml(resolutionChoices(), showCustom ? '' : current)}
          <option value="custom"${showCustom ? ' selected' : ''}>${esc(customLabel)}</option>
        </select>
        <span class="select-chevron">${icons.chevron}</span>
      </div>
      ${renderCustomResolutionControlsHtml(current, disabled)}
    </div>`
}

function customModeOption(mode: string): [string, string][] {
  return customScale(mode) === null ? [] : [[mode, `Custom (${percentOfMode(mode)}%)`]]
}

function renderScaleReadout(mode: string): { share: string; name: string; sizes: string; note: string } {
  const upscaler = settingValue('upscaler')
  if (upscaler === 'off') {
    return { share: '—', name: '', sizes: '', note: "Upscaler is off: the game's own scaler sets the internal size." }
  }
  const preset = RENDER_SCALE_PRESETS.find(p => p.mode === mode)
  const share = `${percentOfMode(mode)}%`
  const name = mode === 'default' ? 'Auto (Quality)' : preset ? formatChoiceLabel(mode) : 'Custom'
  const output =
    parseResolutionPair(config.launch.resolution) ??
    parseResolutionPair(autoResolution(config.launch, hardware, gameResolution)) ??
    { width: 3840, height: 2160 }
  const drawn = drawnSize(output, scaleOfMode(mode), {
    dlss: isNvidiaGpu() && (upscaler === 'dlss' || upscaler === 'default'),
  })
  const note = drawn.held ? 'Clamped to the widest internal size the engine can light (4096 px).' : ''
  return { share, name, sizes: `${drawn.width}×${drawn.height} → ${output.width}×${output.height}`, note }
}

/** Fine 33–100% upscaler render scale slider rendered directly below Upscaler quality. */
function renderRenderScaleRow(dim: { disabled: boolean }): string {
  const mode = settingValue('upscaler_mode')
  const off = settingValue('upscaler') === 'off'
  const disabled = off || dim.disabled ? ' disabled' : ''
  const percent = percentOfMode(mode)
  const at = (value: number) => (value - MIN_PERCENT) / (MAX_PERCENT - MIN_PERCENT)
  const view = renderScaleReadout(mode)
  const ticks = RENDER_SCALE_PRESETS.map(p => (
    `<button type="button" class="scale-tick" style="--at:${at(p.percent)}" data-seg-kind="setting" data-seg-key="upscaler_mode" data-seg-value="${esc(p.mode)}" aria-pressed="${mode === p.mode}" title="${esc(`${formatChoiceLabel(p.mode)} (${p.percent}%)`)}" aria-label="${esc(`${formatChoiceLabel(p.mode)} (${p.percent}%)`)}"${disabled}>${p.tick}</button>`
  )).join('')
  return `
    <div class="setting-row render-scale-row ${isTitleModified('upscaler_mode') ? 'is-modified' : ''} ${off || dim.disabled ? 'is-dimmed' : ''}" data-row-key="upscalerRenderScale">
      <div class="setting-info">
        <div class="setting-label-row">
          <label class="setting-label" for="setting-render-scale">Render scale (33–100%)</label>
          <span class="mod-dot" title="Modified from default"></span>
        </div>
        <p class="setting-desc">Share of the output width the upscaler draws from. Drag for any percentage from 33% to 100%, or click a mark for a preset.</p>
      </div>
      <div class="setting-control-cell wide">
        <button type="button" class="btn sm icon-only ghost revert-btn" data-revert-kind="setting" data-revert-key="upscaler_mode"
          title="Reset Render scale" aria-label="Reset Render scale"${disabled}>${icons.revert}</button>
        <div class="render-scale">
          <div class="render-scale-readout">
            <strong id="render-scale-share">${esc(view.share)}</strong>
            <span id="render-scale-name">${esc(view.name)}</span>
            <span class="render-scale-sizes" id="render-scale-sizes">${esc(view.sizes)}</span>
          </div>
          <input type="range" id="setting-render-scale" class="slider-input ${mode === 'default' ? 'is-default' : ''}" data-render-scale
            min="${MIN_PERCENT}" max="${MAX_PERCENT}" step="1" value="${percent}" style="--fill:${at(percent) * 100}%"
            aria-valuetext="${esc([view.share, view.name, view.sizes].filter(Boolean).join(', '))}"${disabled}>
          <div class="scale-ticks">${ticks}</div>
          <p class="render-scale-note" id="render-scale-note">${esc(view.note)}</p>
        </div>
      </div>
    </div>`
}

function previewRenderScale(slider: HTMLInputElement): void {
  const mode = modeOfPercent(Number(slider.value))
  const view = renderScaleReadout(mode)
  for (const part of ['share', 'name', 'sizes', 'note'] as const) {
    const node = el(`render-scale-${part}`)
    if (node) node.textContent = view[part]
  }
  slider.style.setProperty('--fill', `${((Number(slider.value) - MIN_PERCENT) / (MAX_PERCENT - MIN_PERCENT)) * 100}%`)
  slider.classList.remove('is-default')
  slider.setAttribute('aria-valuetext', [view.share, view.name, view.sizes].filter(Boolean).join(', '))
}

/** Non-blocking advisory banner for AMD Ryzen X3D CPUs reporting 1 logical thread per core (SMT disabled). */
function renderSmtTip(): void {
  const host = el('smt-tip')
  if (!host) return
  const threads = hardware?.smtTip
  host.hidden = smtTipDismissed || !threads || (tab !== 'Play' && tab !== 'Setup')
  if (host.hidden || !threads) return
  host.innerHTML = `<div class="notice-body"><strong>AMD X3D SMT may be disabled</strong><span>Windows reports ${threads.cores} cores and ${threads.logical} logical processors. If you experience stuttering, check SMT and motherboard gaming presets such as X3D Turbo Mode in your BIOS.</span><div class="notice-actions"><button type="button" class="btn sm" data-action="dismiss-smt-tip"><span>Dismiss</span></button></div></div>`
}

function dismissSmtTip(): void {
  smtTipDismissed = true
  try {
    localStorage.setItem(SMT_TIP_KEY, '1')
  } catch {
    // No storage: dismissal lasts for this session only.
  }
  renderSmtTip()
}

function renderUpscalerModeSelectHtml(id: string, disabled = false): string {
  const def = definitions.get('upscaler_mode')
  const choices = def?.choices ?? ['native', 'ultra quality', 'quality', 'balanced', 'performance', 'ultra performance']
  const raw = settingValue('upscaler_mode')
  // Unset/'default' is the engine's own scale: Quality (2/3).
  const current = raw === 'default' ? 'quality' : raw
  const opts: [string, string][] = [
    ...choices.map(c => [c, formatChoiceLabel(c)] as [string, string]),
    ...customModeOption(current),
  ]
  return `
    <div class="select-wrap">
      <select id="${id}" class="select-native" data-setting="upscaler_mode"${disabled ? ' disabled' : ''}>
        ${opts.map(([v, l]) => `<option value="${esc(v)}"${current === v ? ' selected' : ''}>${esc(l)}</option>`).join('')}
      </select>
      <span class="select-chevron">${icons.chevron}</span>
    </div>`
}

/* ============================================================================
 * PLAY VIEW (First-Run 2-Step Setup OR Ready Quick-Launch + Quick Graphics)
 * ============================================================================ */

// The persistent header holds Play and Stop. Home shows live stats during a session.
function updateHeroButtons(): void {
  updateHeroLiveReadout()
}

function updateHeroLiveReadout(): void {
  const box = el('hero-telemetry')
  if (!box) return
  const show = !!process?.active && process.kind === 'play'
  box.hidden = !show
  if (!show) return

  const effective = el('telemetry-runtime')
  if (effective) {
    const asyncState = runtime.workers > 5 ? 'off (worker limit)' : runtime.async
    effective.textContent = [
      'Workers ' + (runtime.workers || '…'),
      'Game async ' + asyncState,
      'ReBAR writes ' + (runtime.direct ? 'active' : 'not observed'),
      ...(runtime.ahead ? ['Submit ahead active'] : []),
      ...(runtime.cpuDetile ? ['CPU detiling requested'] : []),
    ].join(' · ')
  }
  const elapsedEl = el('telemetry-elapsed')
  const fpsEl = el('telemetry-fps')
  const msEl = el('telemetry-ms')
  if (elapsedEl) {
    elapsedEl.textContent = telemetry.startedAt ? formatDuration(Date.now() - telemetry.startedAt) : '00:00'
  }
  if (fpsEl) {
    fpsEl.innerHTML = telemetry.fps != null ? `${telemetry.fps.toFixed(1)}<small>fps</small>` : '—'
  }
  if (msEl) {
    msEl.innerHTML = telemetry.frameMs != null ? `${telemetry.frameMs.toFixed(1)}<small>ms</small>` : '—'
  }
}

function updateShaderDrawer(): void {
  const drawer = el('shader-drawer')
  if (!drawer) return
  const show = !!process?.active && (process.kind === 'shaders' || process.kind === 'pipelines')
  drawer.hidden = !show
  if (!show || !process) return

  const titleEl = el('shader-drawer-heading')
  const msgEl = el('shader-msg')
  const workersBadge = el('shader-workers')
  const pctEl = el('shader-pct')
  const track = el('shader-track')
  const fill = el('shader-fill')
  const cLabel1 = el('shader-c-label-1')
  const cLabel2 = el('shader-c-label-2')
  const cTrans = el('shader-c-translated')
  const cCached = el('shader-c-cached')
  const cWorkers = el('shader-c-workers')
  const cElapsed = el('shader-c-elapsed')
  const cancelBtn = el<HTMLButtonElement>('shader-cancel')

  const inPipelines = process.kind === 'pipelines'
  const done = inPipelines ? (process.done ?? shaderStats.pipelines) : (process.done ?? shaderStats.translated)
  const total = inPipelines ? (process.total ?? shaderStats.pipelineTotal) : (process.total ?? shaderStats.total)
  const hasDeterminate = done != null && total != null && total > 0
  const pct = hasDeterminate ? Math.min(100, Math.round((Math.min(done, total) / total) * 100)) : null

  if (titleEl) {
    titleEl.textContent = inPipelines ? 'Compiling Pipelines' : 'Preparing Shaders'
  }
  if (msgEl) {
    if (inPipelines) {
      msgEl.textContent = hasDeterminate
        ? `Offline pipeline compile · ${done.toLocaleString()} / ${total.toLocaleString()}`
        : 'Loading recorded pipelines (game closed)…'
    } else if (hasDeterminate) {
      msgEl.textContent = `Translating shaders · ${done.toLocaleString()} / ${total.toLocaleString()}`
    } else if (!process.message || /^preparing shaders$/i.test(process.message.trim()) || /^starting/i.test(process.message.trim())) {
      msgEl.textContent = 'Scanning game shader archives (~1–2 min on first pass)…'
    } else {
      msgEl.textContent = process.message
    }
  }
  if (cancelBtn) cancelBtn.disabled = stopping

  const workersText = formatWorkersSummary(process)
  if (workersBadge) {
    workersBadge.hidden = !workersText
    workersBadge.textContent = workersText
    workersBadge.classList.toggle('is-throttled', Boolean(process.workersNote))
  }

  if (pctEl) pctEl.textContent = pct != null ? `${pct}%` : '…'
  if (track && fill) {
    track.classList.toggle('indeterminate', !hasDeterminate)
    fill.style.width = pct != null ? `${pct}%` : '34%'
  }

  if (cLabel1) cLabel1.textContent = inPipelines ? 'Pipelines' : 'Translated'
  if (cLabel2) cLabel2.textContent = inPipelines ? 'Mode' : 'Cached'

  if (cTrans) {
    cTrans.textContent =
      done != null && total != null ? `${done.toLocaleString()} / ${total.toLocaleString()}` : done != null ? done.toLocaleString() : '—'
  }
  if (cCached) {
    cCached.textContent = inPipelines
      ? 'Offline (no game)'
      : shaderStats.cached != null
        ? shaderStats.cached.toLocaleString()
        : '—'
  }
  if (cWorkers) {
    cWorkers.textContent = workersText || '—'
  }
  if (cElapsed) {
    cElapsed.textContent = telemetry.startedAt ? formatDuration(Date.now() - telemetry.startedAt) : '00:00'
  }
}

function renderFirstRunSetup(): string {
  const step1Done = pathStates.gameDir.state === 'ok'
  const step2Done = pathStates.larpExe.state === 'ok'
  const extraIssue =
    pathStates.dataDir.state !== 'ok'
      ? `Data directory: ${pathStates.dataDir.detail}`
      : pathStates.cacheDir.state !== 'ok'
        ? `Cache directory: ${pathStates.cacheDir.detail}`
        : ''

  return `
    <section class="onboarding-card" aria-label="First-time setup">
      <ol class="setup-steps">
        <li class="setup-step ${step1Done ? 'done' : 'now'}">
          <span class="step-num">${step1Done ? icons.check : '1'}</span>
          <div class="step-copy">
            <strong>Choose your game folder</strong>
            <small class="${pathStates.gameDir.state === 'error' ? 'bad' : ''}">${esc(
              step1Done ? config.paths.gameDir : pathStates.gameDir.state === 'error' ? pathStates.gameDir.detail : 'Folder containing game_scarlett_master.exe',
            )}</small>
          </div>
          <button type="button" class="btn ${step1Done ? 'sm' : 'primary sm'}" data-pick="gameDir">
            ${icons.folder}<span>${step1Done ? 'Change' : 'Choose Folder'}</span>
          </button>
        </li>
        <li class="setup-step ${step2Done ? 'done' : step1Done ? 'now' : ''}">
          <span class="step-num">${step2Done ? icons.check : '2'}</span>
          <div class="step-copy">
            <strong>Locate neat.exe</strong>
            <small class="${pathStates.larpExe.state === 'error' ? 'bad' : ''}">${esc(
              step2Done ? config.paths.larpExe : pathStates.larpExe.state === 'error' ? pathStates.larpExe.detail : 'Found automatically when placed beside the launcher',
            )}</small>
          </div>
          <button type="button" class="btn ${step2Done ? 'sm' : step1Done ? 'primary sm' : 'sm'}" data-pick="larpExe">
            ${icons.folder}<span>${step2Done ? 'Change' : 'Browse'}</span>
          </button>
        </li>
      </ol>
      ${
        extraIssue
          ? `<div class="setup-extra-issue">
              <span class="dot warn"></span>
              <span>${esc(extraIssue)}</span>
              <button type="button" class="link-btn" data-jump-settings="game">Fix in Settings</button>
            </div>`
          : ''
      }
    </section>`
}

function requiredRuntimeIds(): string[] {
  const ids: string[] = ['agility', 'sdl']
  const up = settingValue('upscaler')
  const fg = settingValue('frame_generation')
  const fgActive = fg !== 'default' && fg !== 'off'
  const gen = settingValue('frame_generator')
  const usesDlss = up === 'dlss' || (up === 'default' && isNvidiaGpu())

  if (usesDlss) ids.push('dlss')
  if (usesDlss && (settingValue('ray_reconstruction') !== 'off' || isPathTraced())) ids.push('dlss-rr')
  if (fgActive && gen === 'xess') ids.push('xess')
  if (fgActive && gen !== 'xess') ids.push('streamline')
  return ids
}

function missingRequiredPackages(): Package[] {
  if (!runtimesChecked || packages.length === 0) return []
  const needed = new Set(requiredRuntimeIds())
  return packages.filter(pkg => needed.has(pkg.id) && pkg.status !== 'Verified')
}

function renderRequiredRuntimesBanner(): string {
  const missing = missingRequiredPackages()
  if (missing.length === 0) return ''
  const unavailable = !config.paths.larpExe
  const disabled = unavailable || runtimeBusy || isBusyProcess() || updateInstalling
  const names = missing.map(p => p.title).join(', ')
  const label = missing.length === 1 ? `Install ${missing[0].title.split(' ')[0]}` : `Install Missing (${missing.length})`
  return `
    <div class="mfg-inline-bar is-missing">
      <div class="mfg-inline-info">
        <span class="dot warn"></span>
        <span>
          <strong>${missing.length === 1 ? 'Runtime Required for Active Settings' : `${missing.length} Runtimes Required for Active Settings`}</strong>
          <span class="mfg-inline-sub">${esc(names)}</span>
        </span>
      </div>
      <div class="mfg-inline-actions">
        <button type="button" class="btn sm primary" data-action="install-required-runtimes" data-unavailable="${unavailable}"${disabled ? ' disabled' : ''}>
          ${icons.download}<span>${esc(label)}</span>
        </button>
      </div>
    </div>`
}

/** What the chosen level of path tracing does, in a line. */
function pathTracingHint(): string {
  const chosen = effectiveTitleValue('path_tracing', settingValue('path_tracing'))
  const level = pathTracingLevels.find(level => level.value === chosen)
  if (!level) return "The game's own light. Normal is the default."
  const does = `${level.hint}, up to ${level.bounces} bounces.`
  return chosen === 'normal' ? `${does} A quarter to a third more time a frame.` : does
}

/** What all of them do, under the setting. */
function renderPathTracingLevels(): string {
  const rows = pathTracingLevels.map(level => `
          <tr data-level="${level.value}"><th scope="row">${level.label}${level.value === defaultChoice('path_tracing') ? ' <small>default</small>' : ''}</th><td>${level.paths}</td><td>${level.bounces}</td></tr>`)
  return `
        <table class="level-table">
          <thead><tr><th scope="col">Level</th><th scope="col">Light paths per pixel, up to</th><th scope="col">Bounces, up to</th></tr></thead>
          <tbody>${rows.join('')}</tbody>
        </table>
        <p class="setting-desc">Higher levels also check more lamps and follow light farther: less noise and a steadier picture, but fewer fps. Normal takes a quarter to a third more time a frame than Off. Where path tracing cannot run, as with DLAA at 4K, the game keeps its own light.</p>`
}

function renderQuickGraphicsInner(): string {
  const up = settingValue('upscaler')
  const rr = settingValue('ray_reconstruction')
  const rrDim = getFieldDimState('ray_reconstruction')
  const ptDim = getFieldDimState('path_tracing')
  const fg = settingValue('frame_generation')
  const fgOff = fg === 'default' || fg === 'off'
  const gen = settingValue('frame_generator')

  const labelOf = (key: string, fallback: string): string => definitions.get(key)?.label ?? fallback

  const row = (label: string, hint: string, control: string): string => `
      <div class="quick-item" title="${esc(hint)}">
        <div class="quick-copy">
          <span class="quick-label">${label}</span>
          <small class="quick-hint">${hint}</small>
        </div>
        <div class="quick-pair">${control}</div>
      </div>`

  return `
    <div class="quick-grid">
      ${row(labelOf('resolution', 'Resolution'), 'Output resolution — higher than native increases GPU load.', renderResolutionSelectHtml('quick-resolution'))}
      ${row(
        labelOf('upscaler', 'Upscaler'),
        'DLSS Super Resolution internal render scale.',
        renderSegmentedHtml('setting', 'upscaler', up, segmentedTitleControls.upscaler) +
          renderUpscalerModeSelectHtml('quick-upscaler-mode', up === 'off'),
      )}
      ${row(
        labelOf('path_tracing', 'Path tracing'),
        ptDim.disabled && ptDim.offHint ? ptDim.offHint : pathTracingHint(),
        renderSegmentedHtml('setting', 'path_tracing', settingValue('path_tracing'), segmentedTitleControls.path_tracing, ptDim.disabled),
      )}
      ${row(
        labelOf('ray_reconstruction', 'Ray Reconstruction'),
        rrDim.disabled && rrDim.offHint ? rrDim.offHint : 'Neural denoiser for path tracing, shadows, and reflections.',
        renderSegmentedHtml('setting', 'ray_reconstruction', rr, segmentedTitleControls.ray_reconstruction, rrDim.disabled),
      )}
      ${row(
        labelOf('frame_generation', 'Frame generation'),
        !fgOff && gen === 'xess' && !isIntelGpu()
          ? 'Intel XeSS Frame Generation runs at 2× on NVIDIA RTX GPUs.'
          : 'Optional DLSS / XeSS generated frames for smoother motion.',
        renderSegmentedHtml('setting', 'frame_generation', fg, frameGenerationOptions()) +
          renderSegmentedHtml('setting', 'frame_generator', gen, segmentedTitleControls.frame_generator, fgOff),
      )}
      ${row(
        labelOf('frame_rate', 'Frame-rate cap'),
        'Maximum rendered FPS cap (generated frames stack on top).',
        renderSegmentedHtml('setting', 'frame_rate', settingValue('frame_rate'), segmentedTitleControls.frame_rate),
      )}
    </div>
    ${renderRequiredRuntimesBanner()}`
}

function updateQuickGraphics(): void {
  updateLastSession()
  const host = el('quick-graphics-body')
  if (host) host.innerHTML = renderQuickGraphicsInner()
  updateChrome()
}

function renderFactsBarInner(): string {
  const gpuShort = compactGpuName(hardware?.gpu)
  const vram = hardware?.vramBytes != null ? formatBytes(hardware.vramBytes) : ''
  const gpuLine = vram ? `${gpuShort} · ${vram}` : gpuShort
  const gameFolder = config.paths.gameDir ? 'Game folder' : 'Game folder not set'
  const verifiedCount = packages.filter(p => p.status === 'Verified').length
  const totalCount = packages.length || 6
  const rtOk = runtimesChecked && verifiedCount === totalCount
  const rtLabel = !runtimesChecked
    ? 'Checking runtimes…'
    : rtOk
      ? `${verifiedCount}/${totalCount} runtimes verified`
      : `${totalCount - verifiedCount} runtime${totalCount - verifiedCount === 1 ? '' : 's'} missing`

  const setupProblems = setupChecks.filter(c => c.status === 'bad' || c.status === 'warn').length
  const setupChip =
    setupProblems > 0
      ? `<button type="button" class="fact-item clickable" data-tab="Setup">
          <span class="dot warn"></span>
          <span>${setupProblems} PC Setup ${setupProblems === 1 ? 'check' : 'checks'}</span>
        </button>`
      : ''

  return `
    <span class="fact-item" title="${esc(hardware?.gpu ?? '')}">
      <span class="dot ok"></span>
      <span>${esc(gpuLine)}</span>
    </span>
    <button type="button" class="fact-item clickable" data-jump-settings="game" title="${esc(config.paths.gameDir)}">
      ${icons.folder}
      <span>${esc(gameFolder)}</span>
    </button>
    <button type="button" class="fact-item clickable" data-tab="Runtimes">
      <span class="dot ${!runtimesChecked ? 'hollow' : rtOk ? 'ok' : 'warn'}"></span>
      <span>${esc(rtLabel)}</span>
    </button>
    ${setupChip}`
}

function updateFactsBar(): void {
  const bar = el('play-facts')
  if (bar) bar.innerHTML = renderFactsBarInner()
}

function renderRebarBanner(): string {
  if (rebarBannerDismissed || hardware?.rebar !== false) return ''
  return `
    <div class="rebar-banner glass" id="rebar-banner" role="note">
      <div class="rebar-banner-copy">
        ${icons.alert}
        <span><strong>Resizable BAR is off.</strong> Enable <em>Resizable BAR</em> and <em>Above 4G Decoding</em> in your BIOS (with CSM off) for optimal Native GPU performance. You can still launch normally.</span>
      </div>
      <div class="rebar-banner-actions">
        <button type="button" class="btn sm" data-tab="Setup">PC Setup</button>
        <button type="button" class="btn sm ghost" data-action="dismiss-rebar-banner" aria-label="Dismiss Resizable BAR tip">Dismiss</button>
      </div>
    </div>`
}

function renderPlay(): string {
  const facts = `<div class="facts-bar" id="play-facts">${renderFactsBarInner()}</div>`
  if (!ready) {
    return `
      <div class="home is-setup">
        <section class="overview" aria-label="NEAT">
          <div class="overview-copy">
            <h1 class="hero-title" id="hero-title">${getPageTitleHtml()}</h1>
            <p class="hero-meta" id="hero-meta">${esc(getTopbarSubtitle())}</p>
            ${facts}
          </div>
        </section>
        <section class="loadout glass" aria-label="First-time setup">
          <div class="loadout-head">
            <h2 class="section-title">First start</h2>
          </div>
          ${renderFirstRunSetup()}
        </section>
      </div>`
  }

  return `
    <div class="home">
      <section class="overview" aria-label="Launch">
        <div class="overview-copy">
          <h1 class="hero-title" id="hero-title">${getPageTitleHtml()}</h1>
          <p class="hero-meta" id="hero-meta">${esc(getTopbarSubtitle())}</p>
          ${facts}
        </div>
        <div class="overview-actions">
          <button type="button" class="hero-play" data-action="topbar-launch" disabled></button>
          <div class="hero-prep-actions">
            <button type="button" class="btn sm" data-process="shaders" title="Translate and cache the game's shaders ahead of play">
              ${icons.shaders}<span>Prepare Shaders</span>
            </button>
            <button type="button" class="btn sm" data-process="pipelines" title="Compile recorded pipelines with the game closed to free RAM for compile workers">
              ${icons.runtimes}<span>Compile Pipelines</span>
            </button>
          </div>
        </div>
      </section>
      <p class="slow-start" id="slow-start" role="note" hidden></p>
      <div id="rebar-banner-host">${renderRebarBanner()}</div>
      <section class="live-panel glass" id="hero-telemetry" aria-label="Live game stats" hidden>
        <div class="live-stat">
          <span class="live-stat-label">Frame rate</span>
          <span class="live-stat-val" id="telemetry-fps">—</span>
        </div>
        <div class="live-stat">
          <span class="live-stat-label">Frame time</span>
          <span class="live-stat-val" id="telemetry-ms">—</span>
        </div>
        <div class="live-stat">
          <span class="live-stat-label">Session</span>
          <span class="live-stat-val" id="telemetry-elapsed">00:00</span>
        </div>
        <div class="live-runtime" id="telemetry-runtime"></div>
      </section>
      <div class="shader-drawer glass" id="shader-drawer" aria-label="Shader and pipeline preparation" hidden>
        <div class="shader-drawer-top">
          <div class="shader-drawer-title">
            <span class="dot live"></span>
            <span id="shader-drawer-heading">Preparing Shaders</span>
            <span class="shader-drawer-msg" id="shader-msg">Starting…</span>
          </div>
          <div class="shader-drawer-right">
            <span class="shader-workers-badge" id="shader-workers" hidden></span>
            <span class="shader-pct" id="shader-pct">…</span>
            <button type="button" class="btn sm" id="shader-cancel" data-action="stop-process">Cancel</button>
          </div>
        </div>
        <div class="progress-track indeterminate" id="shader-track" role="progressbar" aria-label="Preparation progress">
          <div class="progress-fill" id="shader-fill"></div>
        </div>
        <dl class="shader-counters">
          <div class="shader-counter"><dt id="shader-c-label-1">Translated</dt><dd id="shader-c-translated">—</dd></div>
          <div class="shader-counter"><dt id="shader-c-label-2">Cached</dt><dd id="shader-c-cached">—</dd></div>
          <div class="shader-counter"><dt>Workers</dt><dd id="shader-c-workers">—</dd></div>
          <div class="shader-counter"><dt>Elapsed</dt><dd id="shader-c-elapsed">00:00</dd></div>
        </dl>
      </div>
      <div id="last-session">${renderLastSession(sessions.at(-1), journalHost())}</div>
      <section class="loadout glass" aria-label="Launch settings">
        <div class="loadout-head">
          <div class="loadout-title-wrap">
            <h2 class="section-title">Launch settings</h2>
            <span class="platform-chip"><span class="dot ok"></span>Xbox Series X · Native D3D12</span>
          </div>
          <div class="loadout-links">
            <button type="button" class="link-btn quiet" data-jump-settings="quality">
              <span>Graphics quality</span>
            </button>
            <button type="button" class="link-btn" data-jump-settings="graphics">
              <span>All settings</span>${icons.arrowRight}
            </button>
          </div>
        </div>
        <div id="quick-graphics-body">${renderQuickGraphicsInner()}</div>
      </section>
    </div>`
}

/* ============================================================================
 * SETTINGS VIEW (Downhill Revived Style: Clean Tabs, Flat Rows, Auto-Save)
 * ============================================================================ */

function renderTitleSettingRow(def: Definition): string {
  const isRes = def.launchOnly && def.key === 'resolution'
  const current = isRes ? config.launch.resolution : settingValue(def.key)
  const modified = isRes ? isLaunchModified('resolution') : isTitleModified(def.key)
  const dim = getFieldDimState(def.key)
  const id = 'setting-' + def.key
  const desc = dim.disabled && dim.offHint ? dim.offHint : friendlyDescriptions[def.key] ?? def.description

  let controlHtml = ''
  let cellClass = 'setting-control-cell'

  if (!isRes && isSliderDef(def)) {
    const sl = formatSliderReadout(def.key, current)
    controlHtml = `
      <div class="slider-control">
        <input type="range" id="${id}" class="slider-input ${sl.isDefault ? 'is-default' : ''}"
          data-slider="${esc(def.key)}" min="0" max="${sl.max}" step="1" value="${sl.index}" aria-valuetext="${esc(sl.text)}"
          style="--fill:${sl.pct}%" aria-label="${esc(def.label)}"${dim.disabled ? ' disabled' : ''}>
        <span class="slider-readout ${sl.isDefault ? 'is-default' : ''}" id="slider-readout-${esc(def.key)}">${esc(sl.text)}</span>
      </div>`
  } else if (!isRes && segmentedTitleControls[def.key]) {
    const segOptions = def.key === 'frame_generation' ? frameGenerationOptions() : segmentedTitleControls[def.key]
    controlHtml = renderSegmentedHtml('setting', def.key, current, segOptions, dim.disabled)
    if (def.key === 'frame_rate') {
      const presetValues = new Set(segOptions.flatMap(o => o.matches ?? [o.value]))
      const customVal = presetValues.has(current) ? '' : current
      controlHtml = `
        <div class="fps-cap-stack">
          ${controlHtml}
          <input id="${id}-custom" class="input fps-custom-input" type="number" data-custom-fps
            min="10" max="1000" step="1" placeholder="10–1000" value="${esc(customVal)}"
            title="Custom FPS cap (10–1000)" aria-label="Custom FPS cap (10–1000)"${dim.disabled ? ' disabled' : ''}>
        </div>`
    }
  } else if (!isRes && isBinarySwitchDef(def)) {
    const effectiveDefault = defaultChoice(def.key) ?? consoleDefaults[def.key]
    const offMatches = effectiveDefault === 'off' ? ['default', 'off'] : undefined
    const onMatches = effectiveDefault === 'on' ? ['default', 'on'] : undefined
    controlHtml = renderSegmentedHtml(
      'setting',
      def.key,
      current,
      [
        { value: 'off', label: 'Off', matches: offMatches },
        { value: 'on', label: 'On', matches: onMatches },
      ],
      dim.disabled,
    )
  } else if (isRes) {
    cellClass += ' wide'
    controlHtml = renderResolutionSelectHtml(id, dim.disabled)
  } else {
    cellClass += ' wide'
    const choices = def.choices
    const concrete = defaultChoice(def.key)
    const selectedVal = concrete && current === 'default' ? concrete : current
    const consoleVal = consoleDefaults[def.key]
    const opts: [string, string][] = concrete
      ? [
          ...choices.map(choice => [choice, formatChoiceLabel(choice)] as [string, string]),
          ...(def.key === 'upscaler_mode' ? customModeOption(selectedVal) : []),
        ]
      : [
          [
            'default',
            def.defaultDetail
              ? formatChoiceLabel(def.defaultDetail)
              : consoleVal
                ? `Console default (${formatChoiceLabel(consoleVal)})`
                : 'Console default',
          ],
          ...choices.map(choice => [choice, formatChoiceLabel(choice)] as [string, string]),
          ...(def.key === 'upscaler_mode' ? customModeOption(selectedVal) : []),
        ]
    controlHtml = `
      <div class="select-wrap">
        <select id="${id}" class="select-native" data-setting="${esc(def.key)}"${dim.disabled ? ' disabled' : ''}>
          ${opts.map(([v, l]) => `<option value="${esc(v)}"${selectedVal === v ? ' selected' : ''}>${esc(l)}</option>`).join('')}
        </select>
        <span class="select-chevron">${icons.chevron}</span>
      </div>`
  }

  return `
    <div class="setting-row ${modified ? 'is-modified' : ''} ${dim.disabled ? 'is-dimmed' : ''}" data-row-key="${esc(def.key)}">
      <div class="setting-info">
        <div class="setting-label-row">
          <label class="setting-label" for="${id}">${esc(def.label)}</label>
          <span class="mod-dot" title="Modified from default"></span>
        </div>
        <p class="setting-desc">${esc(desc)}</p>${def.key === 'path_tracing' ? renderPathTracingLevels() : ''}
      </div>
      <div class="${cellClass}">
        <button type="button" class="btn sm icon-only ghost revert-btn"
          data-revert-kind="${isRes ? 'option' : 'setting'}" data-revert-key="${esc(def.key)}"
          title="Reset ${esc(def.label)}" aria-label="Reset ${esc(def.label)}"${dim.disabled ? ' disabled' : ''}>${icons.revert}</button>
        ${controlHtml}
      </div>
    </div>${def.key === 'upscaler_mode' ? renderRenderScaleRow(dim) : ''}`
}

function renderLaunchFieldRow(field: LaunchFieldMeta): string {
  const id = 'option-' + field.key
  const val = config.launch[field.key]
  const modified = isLaunchModified(field.key)
  const dim = getFieldDimState(field.key)

  const desc = dim.disabled && dim.offHint ? dim.offHint : field.description
  let controlHtml = ''
  let cellClass = 'setting-control-cell'

  if (field.control === 'segmented' && field.choices) {
    controlHtml = renderSegmentedHtml(
      'option',
      field.key,
      String(val),
      field.choices.map(([v, l]) => ({ value: v, label: l })),
      dim.disabled,
    )
  } else if (field.control === 'select' && field.choices) {
    cellClass += ' wide'
    const strVal = String(val ?? '')
    let baseChoices: [string, string][] = field.choices
    if (field.key === 'display') {
      baseChoices = [
        ['default', 'Primary display'],
        ...(hardware?.monitors ?? []).map(
          (m): [string, string] => [
            String(m.index),
            `Display ${m.index}: ${m.name} (${m.width}×${m.height})${m.primary ? ' · Primary' : ''}`,
          ],
        ),
      ]
    }
    const hasChoice = baseChoices.some(([v]) => v === strVal)
    const missingLabel = field.key === 'display' ? `Display ${strVal} (disconnected)` : `Custom (${strVal})`
    const options = hasChoice || !strVal ? baseChoices : [[strVal, missingLabel] as [string, string], ...baseChoices]
    controlHtml = `
      <div class="select-wrap">
        <select id="${id}" class="select-native" data-option="${esc(field.key)}"${dim.disabled ? ' disabled' : ''}>
          ${options.map(([v, l]) => `<option value="${esc(v)}"${strVal === v ? ' selected' : ''}>${esc(l)}</option>`).join('')}
        </select>
        <span class="select-chevron">${icons.chevron}</span>
      </div>`
  } else if (field.control === 'toggle') {
    controlHtml = `
      <label class="switch">
        <input id="${id}" type="checkbox" data-option="${esc(field.key)}"${val ? ' checked' : ''}${dim.disabled ? ' disabled' : ''}>
        <span class="switch-track"></span>
      </label>`
  } else {
    cellClass += ' num-cell'
    controlHtml = `
      <div class="num-wrap ${field.unit ? 'has-unit' : ''}">
        <input id="${id}" class="input" type="number" data-option="${esc(field.key)}"
          value="${val == null ? '' : esc(val)}"
          ${field.min != null ? `min="${field.min}"` : ''}
          ${field.max != null ? `max="${field.max}"` : ''}
          step="${field.control === 'integer' ? '1' : 'any'}"
          placeholder="${esc(field.placeholder ?? '')}"${dim.disabled ? ' disabled' : ''}>
        ${field.unit ? `<span class="num-unit">${esc(field.unit)}</span>` : ''}
      </div>`
  }

  return `
    <div class="setting-row ${modified ? 'is-modified' : ''} ${dim.disabled ? 'is-dimmed' : ''}" data-row-key="${esc(field.key)}">
      <div class="setting-info">
        <div class="setting-label-row">
          <label class="setting-label" for="${id}">${esc(field.label)}</label>
          <span class="mod-dot" title="Modified from default"></span>
        </div>
        <p class="setting-desc">${esc(desc)}</p>
      </div>
      <div class="${cellClass}">
        <button type="button" class="btn sm icon-only ghost revert-btn"
          data-revert-kind="option" data-revert-key="${esc(field.key)}"
          title="Reset ${esc(field.label)}" aria-label="Reset ${esc(field.label)}"${dim.disabled ? ' disabled' : ''}>${icons.revert}</button>
        ${controlHtml}
      </div>
    </div>`
}

function renderPathSettingRow(key: ShownPath): string {
  const field = pathFields.find(f => f.key === key)!
  const val = config.paths[key]
  const st = pathStates[key]
  const dotCls = st.state === 'ok' ? 'ok' : st.state === 'optional' ? 'hollow' : 'warn'
  const stateCls = st.state === 'ok' ? 'ok' : st.state === 'optional' ? '' : 'warn'
  const clearBtn =
    field.optional && val
      ? `<button type="button" class="btn sm icon-only ghost" data-clear-path="${field.key}" title="Clear ${esc(field.label)}" aria-label="Clear ${esc(field.label)}">${icons.close}</button>`
      : ''

  return `
    <div class="setting-row is-path-row" data-path-row="${field.key}">
      <div class="setting-path-head">
        <div class="setting-info">
          <div class="setting-label-row">
            <span class="dot ${dotCls}" id="path-dot-${field.key}"></span>
            <label class="setting-label" for="path-${field.key}">${esc(field.label)}</label>
            <span class="path-state-inline ${stateCls}" id="path-state-${field.key}">${esc(st.detail)}</span>
          </div>
          <p class="setting-desc">${esc(field.help)}</p>
        </div>
      </div>
      <div class="path-input-group">
        <input class="input" id="path-${field.key}" data-path="${field.key}" spellcheck="false"
          value="${esc(val)}" placeholder="${esc(field.help)}" title="${esc(val)}">
        ${clearBtn}
        ${val ? `<button type="button" class="btn sm ghost" data-open-path="${field.key}" title="Open in File Explorer"><span>Open</span></button>` : ''}
        <button type="button" class="btn sm" data-pick="${field.key}">${icons.folder}<span>Browse</span></button>
      </div>
    </div>`
}

/** What stands where a choice would be: there is one console, and it is this. */
function onlyConsoleHtml(): string {
  return `<div class="only-choice">${icons.check}<span>${onlyConsole.name}</span></div>`
}

function renderOnlyConsoleRow(): string {
  return `
    <div class="setting-row" data-row-key="${onlyConsole.key}">
      <div class="setting-info">
        <div class="setting-label-row"><span class="setting-label">${onlyConsole.label}</span></div>
        <p class="setting-desc">${onlyConsole.description}</p>
      </div>
      <div class="setting-control-cell">${onlyConsoleHtml()}</div>
    </div>`
}

function renderFieldByKey(key: string): string {
  if (key === onlyConsole.key) return renderOnlyConsoleRow()
  const def = definitions.get(key)
  if (def) return renderTitleSettingRow(def)
  const lf = launchFields.find(f => f.key === key)
  if (lf) return renderLaunchFieldRow(lf)
  return ''
}

function renderFold(id: string, title: string, line: string, rows: string): string {
  return `
    <details class="card adv-disclosure" data-fold="${esc(id)}"${openFolds.has(id) ? ' open' : ''}>
      <summary>
        <span class="card-head-left">
          <span class="card-title">${esc(title)}</span>
          <span class="card-subtitle">${esc(line)}</span>
        </span>
        <span class="chevron">${icons.chevron}</span>
      </summary>
      <div class="flat-rows inset">${rows}</div>
    </details>`
}

/** Shows what texture filtering and sharpness do, above their rows. */
const PREVIEW_HTML = `
  <div class="af-preview" id="af-preview" role="img" aria-label="A street filtered as on the console, beside one filtered as chosen">
    <span class="af-tag">Console</span><span class="af-tag is-yours">Yours</span>
  </div>
  <p class="af-words">Your filtering and sharpness, live, on a street that the launcher draws itself. Move over it to compare.</p>`

function updatePreview(split = previewSplit): void {
  const host = el('af-preview')
  if (!host) return
  previewSplit = split
  const bias = { 'auto-soft': 0.5 }[config.launch.mipBias] ?? (Number(config.launch.mipBias) || 0)
  const chosen = { anisotropy: Number(config.launch.anisotropy) || 1, bias }
  if (!drawPreview(host, chosen, split)) {
    host.nextElementSibling?.remove()
    host.remove()
  }
}

function renderSection(section: FieldSection): string {
  const rows = section.keys.map(renderFieldByKey).join('')
  const title = section.title ?? ''
  if (section.folded) return renderFold(title, title, section.folded, rows)
  return `
    <div class="adv-section">
      <h3 class="adv-section-title">${esc(title)}</h3>
      ${section.keys.includes('anisotropy') ? PREVIEW_HTML : ''}
      <div class="flat-rows">${rows}</div>
    </div>`
}

function renderUpscalingCallout(): string {
  const nvidia = isNvidiaGpu()

  if (!nvidia) {
    return `
      <div class="callout" role="note">
        <div class="callout-body">
          <span class="callout-icon">${icons.info}</span>
          <p class="callout-text">
            <strong>NVIDIA only:</strong> NEAT supports NVIDIA GeForce RTX GPUs, and DLSS needs one.
          </p>
        </div>
      </div>`
  }

  const missingReq = missingRequiredPackages().filter(p => ['dlss', 'dlss-rr', 'xess', 'streamline'].includes(p.id))
  const needsInstall = missingReq.length > 0
  return `
    <div class="callout" role="note">
      <div class="callout-body">
        <span class="callout-icon">${icons.spark}</span>
        <p class="callout-text">
          <strong>NEAT RTX Default:</strong> DLSS Performance, path tracing on Normal, Ray Reconstruction, ${hasDlssFrameGeneration() ? 'DLSS' : 'XeSS'} Frame Generation 2× and Reflex.${hasMultiFrameGeneration() ? ' Your card can go up to 6× below.' : ''}
        </p>
      </div>
      <div class="callout-actions">
        ${
          needsInstall
            ? `<button type="button" class="btn sm primary" data-action="install-required-runtimes">${icons.download}<span>Install Missing (${missingReq.length})</span></button>`
            : ''
        }
        <button type="button" class="btn sm ${needsInstall ? '' : 'primary'}" data-action="apply-best-preset">Apply NEAT RTX Default</button>
      </div>
    </div>`
}

function renderDlssRuntimeCallouts(): string {
  if (!runtimesChecked) return ''
  const dlssAvailable = settingValue('upscaler') !== 'off'
  const fg = settingValue('frame_generation')
  const fgActive = fg !== 'default' && fg !== 'off'
  const wantsXess = fgActive && settingValue('frame_generator') === 'xess'
  const features = [
    { enabled: wantsXess, id: 'xess', label: 'Intel XeSS 3.0.2' },
    { enabled: dlssAvailable && (settingValue('ray_reconstruction') !== 'off' || isPathTraced()), id: 'dlss-rr', label: 'DLSS Ray Reconstruction' },
  ]
  const unavailable = !config.paths.larpExe
  const disabled = unavailable || runtimeBusy || isBusyProcess() || updateInstalling
  return features
    .filter(({ enabled, id }) => enabled && packages.some(pkg => pkg.id === id && pkg.status === 'Missing'))
    .map(({ id, label }) => `
      <div class="callout" role="note">
        <div class="callout-body">
          <span class="callout-icon">${icons.info}</span>
          <p class="callout-text">Install the <strong>${esc(label)}</strong> runtime to use this setting.</p>
        </div>
        <div class="callout-actions">
          <button type="button" class="btn sm primary" data-runtime="${esc(id)}" data-unavailable="${unavailable}"${disabled ? ' disabled' : ''}>
            ${icons.download}<span>Install ${esc(label)}</span>
          </button>
        </div>
      </div>`)
    .join('')
}

function formatKeyLabel(token: string): string {
  const map: Record<string, string> = {
    Mouse1: 'LMB',
    Mouse2: 'RMB',
    Mouse3: 'MMB',
    Mouse4: 'MB4',
    Mouse5: 'MB5',
    WheelUp: 'Wheel ↑',
    WheelDown: 'Wheel ↓',
    CapsLock: 'Caps',
    Backspace: 'Bksp',
    Left: '←',
    Up: '↑',
    Right: '→',
    Down: '↓',
    Semicolon: ';',
    Equals: '=',
    Comma: ',',
    Minus: '-',
    Period: '.',
    Slash: '/',
    Grave: '`',
    LBracket: '[',
    Backslash: '\\',
    RBracket: ']',
    Quote: "'",
  }
  if (map[token]) return map[token]
  if (/^0x[0-9a-f]{2}$/i.test(token)) {
    const code = Number.parseInt(token.slice(2), 16)
    if (code >= 0x70 && code <= 0x7b) return `F${code - 0x6f}`
    if (code >= 0x60 && code <= 0x69) return `Num${code - 0x60}`
    const vkNames: Record<number, string> = {
      0x14: 'Caps',
      0x21: 'PgUp',
      0x22: 'PgDn',
      0x23: 'End',
      0x24: 'Home',
      0x2d: 'Ins',
      0x2e: 'Del',
      0xa0: 'LShift',
      0xa1: 'RShift',
      0xa2: 'LCtrl',
      0xa3: 'RCtrl',
      0xa4: 'LAlt',
      0xa5: 'RAlt',
      0xba: ';',
      0xbb: '=',
      0xbc: ',',
      0xbd: '-',
      0xbe: '.',
      0xbf: '/',
      0xc0: '`',
      0xdb: '[',
      0xdc: '\\',
      0xdd: ']',
      0xde: "'",
    }
    if (vkNames[code]) return vkNames[code]
  }
  return token
}

/**
 * The key as Windows names it on the player's keyboard, for that is what the game asks for: `keyCode` goes by the letter on the key, `code` by its place on
 * an American keyboard. By its place only what `keyCode` does not tell apart: Shift, the number pad.
 */
function domKeyToToken(event: KeyboardEvent): string | null {
  const { code, keyCode } = event
  const named: Record<string, string> = {
    Backspace: 'Backspace',
    Tab: 'Tab',
    Enter: 'Enter',
    NumpadEnter: 'Enter',
    ShiftLeft: 'Shift',
    ShiftRight: 'Shift',
    ControlLeft: 'Ctrl',
    ControlRight: 'Ctrl',
    AltLeft: 'Alt',
    AltRight: 'Alt',
    CapsLock: 'CapsLock',
    Space: 'Space',
    ArrowLeft: 'Left',
    ArrowUp: 'Up',
    ArrowRight: 'Right',
    ArrowDown: 'Down',
    PageUp: 'PageUp',
    PageDown: 'PageDown',
    End: 'End',
    Home: 'Home',
    Insert: 'Insert',
    Delete: 'Delete',
  }
  if (named[code]) return named[code]
  if (/^F([1-9]|1[0-2])$/.test(code)) {
    return code
  }
  if (/^Numpad([0-9])$/.test(code)) {
    return 'Num' + code.slice(6)
  }
  if ((keyCode >= 0x30 && keyCode <= 0x39) || (keyCode >= 0x41 && keyCode <= 0x5a)) return String.fromCharCode(keyCode)
  // (The keys that are other ones in each country, the one beside the left Shift among them.)
  if ((keyCode >= 0xba && keyCode <= 0xc0) || (keyCode >= 0xdb && keyCode <= 0xdf) || keyCode === 0xe2) {
    return '0x' + keyCode.toString(16).toUpperCase()
  }
  // (229: an input method has taken the key. Its place is all there is to go by.)
  if (keyCode === 229 && /^(Key[A-Z]|Digit[0-9])$/.test(code)) return code.slice(-1)
  return null
}

function mouseButtonToToken(button: number): string | null {
  switch (button) {
    case 0:
      return 'Mouse1'
    case 2:
      return 'Mouse2'
    case 1:
      return 'Mouse3'
    case 3:
      return 'Mouse4'
    case 4:
      return 'Mouse5'
    default:
      return null
  }
}

function same(a: unknown, b: unknown): boolean {
  return JSON.stringify(a) === JSON.stringify(b)
}

function takeBindings(payload: BindingsPayload): void {
  bindingsState = payload.bindings
  bindingsRead = structuredClone(payload.bindings)
  bindingsWrong = payload.wrong
  bindingsPath = payload.path
  bindingsExists = payload.exists
  bindingsError = undefined
}

/** The game writes bindings.ini as well (F10, and [ and ]): the page shows what it says now. */
async function refreshBindings(notify = false): Promise<void> {
  // (Not while something here is still to be saved, or a key is being asked for.)
  const waits = () => !notify && !!bindingsState && (savingCount > 0 || capturingBind !== null || !same(bindingsState, bindingsRead))
  if (waits()) return
  const request = ++bindingsRequest
  const shown = () => JSON.stringify([bindingsState, bindingsWrong, bindingsPath, bindingsExists, bindingsError])
  const before = shown()
  bindingsLoading = true
  try {
    const payload = await invoke<BindingsPayload>('load_bindings', {
      bindingsPath: config.paths.bindings,
      gameDir: config.paths.gameDir,
    })
    if (request !== bindingsRequest || waits()) return
    takeBindings(payload)
    if (notify) setNotice('Reloaded bindings.ini from disk.')
  } catch (error) {
    if (request !== bindingsRequest) return
    bindingsError = error instanceof Error ? error.message : String(error)
    if (notify) setNotice(error, true)
  } finally {
    bindingsLoading = false
    if (tab === 'Settings' && settingsTab === 'keybinds' && (notify || shown() !== before)) drawSettingsTabContent()
  }
}

/** Saves what the player changed since bindings.ini was read, one save after the other. */
function persistBindings(label = 'Saved'): Promise<void> {
  bindingsQueue = bindingsQueue.then(() => writeBindings(label))
  return bindingsQueue
}

async function writeBindings(label: string): Promise<void> {
  if (!bindingsState || same(bindingsState, bindingsRead)) return
  const after = structuredClone(bindingsState)
  bindingsRequest++
  savingCount++
  updateSyncPill()
  try {
    const payload = await invoke<BindingsPayload>('save_bindings', {
      bindingsPath: config.paths.bindings,
      gameDir: config.paths.gameDir,
      before: bindingsRead,
      after,
    })
    if (same(bindingsState, after)) {
      takeBindings(payload)
      if (tab === 'Settings' && settingsTab === 'keybinds' && !same(payload.bindings, after)) drawSettingsTabContent()
    } else {
      // (Changed again meanwhile: only that is left to save.)
      bindingsRead = after
    }
    // (Else no path is stored: it is the one of the game's folder, wherever that is.)
    if (!config.paths.bindings && !config.paths.gameDir) {
      config.paths.bindings = payload.path
      await invoke<void>('save_config', { config })
    }
    flashSaved(label)
  } catch (error) {
    setNotice(error, true)
  } finally {
    savingCount = Math.max(0, savingCount - 1)
    updateSyncPill()
  }
}

function scheduleBindingsSave(label = 'Saved', delay = 180): void {
  window.clearTimeout(bindingsSaveTimer)
  bindingsSaveTimer = window.setTimeout(() => {
    void persistBindings(label)
  }, delay)
}

const OWN_HOTKEYS = new Set(['ToggleOnFoot', 'ToggleCursorLock', 'ToggleFirstPerson', 'CycleAutoCenter'])
const OWN_FORBIDDEN = new Set(['Mouse1', 'Mouse2', 'Mouse3', 'Mouse4', 'Mouse5', 'WheelUp', 'WheelDown', 'Alt', 'LAlt', 'RAlt'])

function commitCapturedKey(token: string): void {
  if (!capturingBind || !bindingsState) return
  if (programKeys[token]) {
    setNotice(`${token} ${programKeys[token]} in the game, so no action can have it. Press another key.`, true)
    return
  }
  const { action, index } = capturingBind
  if (OWN_HOTKEYS.has(action) && OWN_FORBIDDEN.has(token)) {
    setNotice(`${token} cannot be used for a NEAT hotkey (mouse, wheel and Alt are reserved). Press a keyboard key.`, true)
    return
  }
  capturingBind = null
  const current = [...(bindingsState.keys[action] ?? [])]
  const existingIdx = current.findIndex(k => k.toLowerCase() === token.toLowerCase())
  if (index === null) {
    if (existingIdx === -1) current.push(token)
  } else {
    if (existingIdx !== -1 && existingIdx !== index) {
      current.splice(existingIdx, 1)
    }
    const targetIdx = Math.min(index, current.length)
    if (targetIdx < current.length) current[targetIdx] = token
    else current.push(token)
  }
  bindingsState.keys[action] = current
  drawSettingsTabContent()
  void persistBindings('Keybind saved')
}

function renderAppearanceSection(): string {
  const active = detectActivePreset(config.theme)
  const custom = hasCustomTokenOverrides(config.theme)
  const preset = getPreset(active)
  const resolved = resolveEffectiveTokens(config.theme)
  const chips = PALETTE_PRESETS.map(p => {
    const pressed = p.id === active && !custom
    return `<button type="button" class="theme-chip" data-preset="${p.id}" aria-pressed="${pressed}" title="${esc(p.tagline)}">
      <span class="theme-chip-dots" aria-hidden="true">
        <span style="background:${p.tokens.bg}"></span>
        <span style="background:${p.tokens.surface}"></span>
        <span style="background:${p.tokens.accent}"></span>
      </span>
      <span>${esc(p.name)}</span>
    </button>`
  }).join('')

  return `
    <div class="adv-section">
      <h3 class="adv-section-title">Launcher</h3>
      <div class="flat-rows">
        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row">
              <label for="auto-update" class="setting-label">Automatic updates</label>
            </div>
            <p class="setting-desc">${boot.updatesEnabled
              ? 'Install verified updates and restart NEAT on startup. Leave off to review updates first.'
              : 'Updates are unavailable in this local build.'}</p>
          </div>
          <div class="setting-control-cell">
            <label class="switch">
              <input id="auto-update" type="checkbox"${boot.updatesEnabled ? (autoUpdateEnabled() ? ' checked' : '') : ' disabled'}>
              <span class="switch-track"></span>
            </label>
          </div>
        </div>
        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row">
              <span class="setting-label">Interface size</span>
            </div>
            <p class="setting-desc">Auto grows the launcher with its window, so a maximized window on a big screen gets bigger text and controls.</p>
          </div>
          <div class="setting-control-cell">${renderUiScaleControl()}</div>
        </div>
        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row">
              <span class="setting-label">Backdrop</span>
            </div>
            <p class="setting-desc">The art behind Home, drawn by the launcher. Coast has the sky of this very hour. It holds still while the game runs.</p>
          </div>
          <div class="setting-control-cell">${renderSceneControl()}</div>
        </div>
        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row">
              <label for="couch-mode" class="setting-label">Controller in the launcher</label>
            </div>
            <p class="setting-desc">Use the launcher from the couch: press any button of your controller, and hold Options or Menu to play.</p>
          </div>
          <div class="setting-control-cell">
            <label class="switch">
              <input id="couch-mode" type="checkbox"${couchAllowed() ? ' checked' : ''}>
              <span class="switch-track"></span>
            </label>
          </div>
        </div>
        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row">
              <span class="setting-label">Color Theme</span>
            </div>
            <p class="setting-desc">The launcher's colors. The panels in the game keep their own. Graphite with lens-coating emerald is the default.</p>
          </div>
          <div class="setting-control-cell">
            <div class="theme-presets-inline">${chips}</div>
          </div>
        </div>
        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row">
              <span class="setting-label">Palette Studio</span>
            </div>
            <p class="setting-desc">Change the background, surface, text and accent colors one by one.</p>
          </div>
          <div class="setting-control-cell">
            <button type="button" class="palette-trigger" id="palette-trigger"
              data-action="open-palette" aria-haspopup="dialog" aria-expanded="${paletteOpen}" aria-controls="palette-drawer">
              <span class="swatch-trio" id="palette-trigger-swatches" aria-hidden="true">
                ${[resolved.bg, resolved.surface, resolved.accent].map(c => `<span class="swatch-dot" style="background:${c}"></span>`).join('')}
              </span>
              <span id="palette-trigger-name">${esc(custom ? `${preset.name} (Custom)` : preset.name)}</span>
            </button>
          </div>
        </div>
      </div>
    </div>`
}

function renderKeybindsTab(): string {
  const [dualSense, mouse] = sectionsOf('keybinds')
  if (!bindingsState) {
    // (What is no key, the controller above all, is there without the file.)
    const others = [dualSense, mouse].map(renderSection).join('')
    if (!bindingsError) return `<div class="empty-state">Loading bindings.ini…</div>${others}`
    return `<div class="empty-state">${esc(bindingsError)}
      <div style="margin-top:10px"><button type="button" class="btn sm" data-action="reload-bindings">${icons.refresh}<span>Retry</span></button></div>
    </div>${others}`
  }
  const b = bindingsState
  const aimSliderPct = Math.max(0, Math.min(100, ((b.aimSensitivity - 0.0001) / (0.01 - 0.0001)) * 100))
  const stickSliderPct = Math.max(0, Math.min(100, ((b.sensitivity - 0.01) / (0.5 - 0.01)) * 100))

  const groupsHtml = keybindGroups
    .map(group => {
      const rowsHtml = group.actions
        .map(action => {
          const bound = b.keys[action.key] ?? []
          const isCapturingHere = capturingBind?.action === action.key
          const pillsHtml = bound
            .map((token, idx) => {
              if (isCapturingHere && capturingBind?.index === idx) {
                return `<span class="kb-capture-box">
                  <span class="kb-capture-prompt">Press key / mouse…</span>
                  <button type="button" class="btn sm ghost" data-kb-bind-esc="1" title="Bind Escape key">Esc</button>
                  <button type="button" class="btn sm ghost" data-kb-cancel="1">Cancel</button>
                </span>`
              }
              return `<span class="kb-pill">
                <button type="button" class="kb-pill-key" data-kb-capture="${esc(action.key)}" data-kb-index="${idx}" title="Click to rebind (${esc(token)})">${esc(formatKeyLabel(token))}</button>
                <button type="button" class="kb-pill-remove" data-kb-remove="${esc(action.key)}" data-kb-index="${idx}" aria-label="Remove ${esc(token)} from ${esc(action.label)}">${icons.close}</button>
              </span>`
            })
            .join('')

          const addCaptureHtml =
            isCapturingHere && capturingBind?.index === null
              ? `<span class="kb-capture-box">
                  <span class="kb-capture-prompt">Press key / mouse…</span>
                  <button type="button" class="btn sm ghost" data-kb-bind-esc="1" title="Bind Escape key">Esc</button>
                  <button type="button" class="btn sm ghost" data-kb-cancel="1">Cancel</button>
                </span>`
              : action.oneKey && bound.length
                ? ''
                : `<button type="button" class="kb-add-btn" data-kb-capture="${esc(action.key)}">${bound.length ? '+ Add' : '+ Bind'}</button>`

          return `
            <div class="setting-row">
              <div class="setting-info">
                <div class="setting-label-row">
                  <span class="setting-label">${esc(action.label)}</span>
                  <span class="kb-pad-tag">${esc(action.pad)}</span>
                </div>
                <p class="setting-desc">${esc(action.description)}</p>
              </div>
              <div class="setting-control-cell">
                <div class="kb-pills">${pillsHtml}${addCaptureHtml}</div>
              </div>
            </div>`
        })
        .join('')

      if (group.collapsible) {
        return renderFold(
          group.title,
          group.title,
          'Hold Alt + mouse or use I/J/K/L for 360° minigames (hotwiring, lockpicking, fishing)',
          rowsHtml,
        )
      }

      return `
        <div class="adv-section">
          <h3 class="adv-section-title">${esc(group.title)}</h3>
          <div class="flat-rows">${rowsHtml}</div>
        </div>`
    })
    .join('')

  return `
    <div class="kb-toolbar">
      <div class="kb-toolbar-meta">
        <span class="kb-toolbar-path" title="${esc(bindingsPath)}">${esc(bindingsPath || 'bindings.ini')}${bindingsExists ? '' : ' (will be created on edit)'}</span>
        <span class="kb-toolbar-hint">Click any binding to rebind with keyboard, mouse buttons (LMB–MB5), or scroll wheel. Esc cancels capture.</span>
      </div>
      <button type="button" class="btn sm ghost" data-action="reload-bindings" title="Reload bindings.ini from disk">
        ${icons.refresh}<span>Reload</span>
      </button>
    </div>

    ${bindingsWrong.length ? `<div class="callout">
      <div class="callout-body">
        <span class="callout-icon">${icons.info}</span>
        <span class="callout-text"><strong>Not understood in bindings.ini, and left out:</strong> ${bindingsWrong.map(esc).join('; ')}</span>
      </div>
    </div>` : ''}

    <div class="callout">
      <div class="callout-body">
        <span class="callout-icon">${icons.info}</span>
        <span class="callout-text"><strong>In-game preset: Classic.</strong> Make sure the game's in-game controller scheme (<strong>Pause → Settings → Controls</strong>) is set to <strong>Classic</strong> so <strong>Shift</strong> sprints, <strong>Ctrl</strong> crouches, <strong>Space</strong> jumps, and PC key prompts match your bindings.</span>
      </div>
    </div>

    ${renderSection(dualSense)}

    <div class="adv-section">
      <h3 class="adv-section-title">Mouse, Aim &amp; Sprint</h3>
      <div class="flat-rows">
        ${mouse.keys.map(renderFieldByKey).join('')}
        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row"><span class="setting-label">Native 1:1 Mouse Aim</span></div>
            <p class="setting-desc">Hooks the game camera for raw 1:1 mouse input without stick acceleration.</p>
          </div>
          <div class="setting-control-cell">
            <label class="switch">
              <input type="checkbox" data-kb-bool="nativeAim"${b.nativeAim ? ' checked' : ''}>
              <span class="switch-track"></span>
            </label>
          </div>
        </div>

        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row"><span class="setting-label">1:1 Aim Sensitivity</span></div>
            <p class="setting-desc">Radians per mouse count when Native 1:1 Aim is enabled (default 0.0015).</p>
          </div>
          <div class="setting-control-cell">
            <div class="kb-sens-control">
              <input type="range" class="slider-input" data-kb-range="aimSensitivity" min="0.0001" max="0.01" step="0.0001"
                value="${Math.min(0.01, Math.max(0.0001, b.aimSensitivity))}" style="--fill:${aimSliderPct}%">
              <input type="number" class="input num" data-kb-num="aimSensitivity" min="0.00005" max="0.05" step="0.0001"
                value="${b.aimSensitivity}">
            </div>
          </div>
        </div>

        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row"><span class="setting-label">Stick Look Sensitivity</span></div>
            <p class="setting-desc">Fallback right-stick deflection per pixel when Native Aim is off or in weapon wheel (default 0.135).</p>
          </div>
          <div class="setting-control-cell">
            <div class="kb-sens-control">
              <input type="range" class="slider-input" data-kb-range="sensitivity" min="0.01" max="0.5" step="0.005"
                value="${Math.min(0.5, Math.max(0.01, b.sensitivity))}" style="--fill:${stickSliderPct}%">
              <input type="number" class="input num" data-kb-num="sensitivity" min="0.005" max="5" step="0.005"
                value="${b.sensitivity}">
            </div>
          </div>
        </div>

        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row"><span class="setting-label">Invert Y-Axis</span></div>
            <p class="setting-desc">Swaps vertical up and down look direction for 1:1 mouse aim.</p>
          </div>
          <div class="setting-control-cell">
            <label class="switch">
              <input type="checkbox" data-kb-bool="invertY"${b.invertY ? ' checked' : ''}>
              <span class="switch-track"></span>
            </label>
          </div>
        </div>

        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row"><span class="setting-label">Menu &amp; Map Mouse Cursor</span></div>
            <p class="setting-desc">Enables hover selection, left/right click, wheel scroll, and map dragging with the mouse.</p>
          </div>
          <div class="setting-control-cell">
            <label class="switch">
              <input type="checkbox" data-kb-bool="menuMouse"${b.menuMouse ? ' checked' : ''}>
              <span class="switch-track"></span>
            </label>
          </div>
        </div>

        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row"><span class="setting-label">On-Screen Button Prompts</span></div>
            <p class="setting-desc">Shows PC keyboard key caps matching your bindings.ini, PlayStation symbols, or Xbox icons (applies on next launch).</p>
          </div>
          <div class="setting-control-cell">
            <div class="segmented" role="radiogroup" aria-label="Button Prompts">${promptStyleOptions
              .map(
                opt =>
                  `<button type="button" class="seg-btn" data-kb-prompts="${esc(opt.value)}" aria-pressed="${b.prompts === opt.value}">${esc(opt.label)}</button>`,
              )
              .join('')}</div>
          </div>
        </div>

        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row"><span class="setting-label">Native PC Actions</span></div>
            <p class="setting-desc">Hooks the game's native control system for H headlights, G quick-throw, X shoulder swap, Ctrl dive, RMB drive-by aim, and 0 ms minigame detection.</p>
          </div>
          <div class="setting-control-cell">
            <label class="switch">
              <input type="checkbox" data-kb-bool="nativeActions"${b.nativeActions ? ' checked' : ''}>
              <span class="switch-track"></span>
            </label>
          </div>
        </div>

        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row"><span class="setting-label">Scroll-Wheel Weapon Switch</span></div>
            <p class="setting-desc">Scroll wheel cycles weapons on foot and items inside the Weapon Wheel (Map zoom and Menus unaffected).</p>
          </div>
          <div class="setting-control-cell">
            <label class="switch">
              <input type="checkbox" data-kb-bool="wheelWeaponSwitch"${b.wheelWeaponSwitch ? ' checked' : ''}>
              <span class="switch-track"></span>
            </label>
          </div>
        </div>

        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row"><span class="setting-label">Per-Seat Keyboard Driving &amp; Aircraft</span></div>
            <p class="setting-desc">W/S gas &amp; brake, Space handbrake (cars) / boat jump (boats) / Auto Drive (Cinematic), Q/E aircraft yaw. F5 toggles off live.</p>
          </div>
          <div class="setting-control-cell">
            <label class="switch">
              <input type="checkbox" data-kb-bool="keyboardDriving"${b.keyboardDriving ? ' checked' : ''}>
              <span class="switch-track"></span>
            </label>
          </div>
        </div>

        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row"><span class="setting-label">Vehicle Camera Auto-Center</span></div>
            <p class="setting-desc">Auto holds the camera free for 1.5s after mouse motion (classic PC feel). F8 cycles live in-game.</p>
          </div>
          <div class="setting-control-cell">
            <div class="segmented" role="radiogroup" aria-label="Vehicle Camera Auto-Center">${autoCenterOptions
              .map(
                opt =>
                  `<button type="button" class="seg-btn" data-kb-autocenter="${esc(opt.value)}" aria-pressed="${b.vehicleAutoCenter === opt.value}">${esc(opt.label)}</button>`,
              )
              .join('')}</div>
          </div>
        </div>

        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row"><span class="setting-label">Sprint Mode</span></div>
            <p class="setting-desc">Only used if you bind an extra Auto-Sprint key (Shift already sprints on Classic via A).</p>
          </div>
          <div class="setting-control-cell">
            <div class="segmented" role="radiogroup" aria-label="Sprint Mode">${sprintModeOptions
              .map(
                opt =>
                  `<button type="button" class="seg-btn" data-kb-sprint="${esc(opt.value)}" aria-pressed="${b.sprintMode === opt.value}">${esc(opt.label)}</button>`,
              )
              .join('')}</div>
          </div>
        </div>
      </div>
    </div>

    ${groupsHtml}`
}

function countModifiedKeys(keys: string[]): number {
  let count = 0
  for (const key of keys) {
    if (isFieldModified(key)) count++
  }
  return count
}

function settingsModifiedCounts(): Record<SettingsTab | 'total', number> {
  const of = (id: SettingsTab) => countModifiedKeys(sectionsOf(id).flatMap(section => section.keys))
  const graphics = of('graphics')
  const quality = countModifiedKeys([...definitions.values()].filter(d => d.advanced).map(d => d.key))
  const upscaling = of('upscaling')
  const keybinds = of('keybinds')
  const game = of('game')
  const advanced = of('advanced')
  return {
    graphics,
    quality,
    upscaling,
    keybinds,
    game,
    advanced,
    total: graphics + quality + upscaling + keybinds + game + advanced,
  }
}

function updateSettingsHeaderMeta(): void {
  const counts = settingsModifiedCounts()
  for (const btn of document.querySelectorAll<HTMLButtonElement>('[data-settings-tab]')) {
    const id = btn.dataset.settingsTab as SettingsTab
    const active = !search.trim() && !onlyModified && id === settingsTab
    btn.setAttribute('aria-selected', String(active))
    const badge = btn.querySelector<HTMLElement>('.tab-mod-count')
    if (badge) {
      const n = counts[id] ?? 0
      badge.hidden = n === 0
      badge.textContent = String(n)
    }
  }
  const modBtn = el<HTMLButtonElement>('filter-modified-btn')
  if (modBtn) {
    modBtn.setAttribute('aria-pressed', String(onlyModified))
    const cnt = el('settings-modified-count')
    if (cnt) cnt.textContent = String(counts.total)
  }
  const clearBtn = el<HTMLButtonElement>('search-clear')
  if (clearBtn) clearBtn.hidden = !search
  const resetBtn = el<HTMLButtonElement>('reset-tab-btn')
  if (resetBtn) {
    resetBtn.hidden = settingsTab === 'game' || Boolean(search.trim()) || onlyModified
  }
}

function renderFilteredSettingsView(): string {
  const query = search.trim()
  const score = (key: string, name: string, about: string, ...rest: string[]): number => {
    if (onlyModified && !isFieldModified(key)) return 0
    if (!query) return 1
    return rankSettingsMatch(query, name, about, rest.join(' '))
  }

  const filterKeys = (keys: string[], groupLabel: string): { html: string; best: number } => {
    const scored: { html: string; rank: number }[] = []
    for (const key of keys) {
      const def = definitions.get(key)
      if (def) {
        const about = friendlyDescriptions[key] ?? def.description
        const r = score(key, def.label, about, groupLabel, key, ...def.choices)
        if (r > 0) scored.push({ html: renderTitleSettingRow(def), rank: r })
        continue
      }
      const lf = launchFields.find(f => f.key === key)
      if (lf) {
        const r = score(key, lf.label, lf.description, groupLabel, key, ...(lf.choices?.map(c => c[1]) ?? []))
        if (r > 0) scored.push({ html: renderLaunchFieldRow(lf), rank: r })
        continue
      }
      if (key === onlyConsole.key) {
        const r = score(key, onlyConsole.label, onlyConsole.description, groupLabel, key, 'Series S')
        if (r > 0) scored.push({ html: renderOnlyConsoleRow(), rank: r })
      }
    }
    scored.sort((a, b) => b.rank - a.rank)
    return { html: scored.map(s => s.html).join(''), best: scored[0]?.rank ?? 0 }
  }

  const groups = sections
    .map(section => {
      const res = filterKeys(section.keys, section.words)
      return {
        title: section.title ?? 'Graphics',
        tab: section.tab,
        html: res.html,
        best: res.best,
      }
    })
    .filter(g => g.html)
    .sort((a, b) => b.best - a.best)

  let found = groups
    .map(
      g => `
        <div class="adv-section">
          <div class="search-section-head">
            <h3 class="adv-section-title">${esc(g.title)}</h3>
            <button type="button" class="link-btn quiet" data-jump-settings-tab="${g.tab}">Open tab</button>
          </div>
          <div class="flat-rows">${g.html}</div>
        </div>`,
    )
    .join('')

  const qualityDefs = [...definitions.values()].filter(def => def.advanced)
  for (const group of advancedGroups) {
    const defs = qualityDefs
      .map(def => ({
        def,
        rank:
          advancedGroup(def) === group
            ? score(def.key, def.label, def.description, 'quality engine graphics', group, def.key, ...def.choices)
            : 0,
      }))
      .filter(entry => entry.rank > 0)
      .sort((a, b) => b.rank - a.rank)
      .map(entry => entry.def)
    if (!defs.length) continue
    found += `
      <div class="adv-section">
        <div class="search-section-head">
          <h3 class="adv-section-title">${esc(group)} · ${defs.length}</h3>
          <button type="button" class="link-btn quiet" data-jump-settings-tab="quality">Open tab</button>
        </div>
        <div class="flat-rows">${defs.map(renderTitleSettingRow).join('')}</div>
      </div>`
  }

  if (!found) {
    if (onlyModified && !query) {
      return `<div class="empty-state">All settings match NEAT defaults.</div>`
    }
    return `<div class="empty-state">No${onlyModified ? ' modified' : ''} settings match “${esc(query)}”.</div>`
  }
  return found
}

/** What a preset sets, with the frame generator that this card has where it makes frames. */
function presetSettings(preset: QualityPreset): Record<string, string> {
  if (!preset.settings.frame_generation) return preset.settings
  return { frame_generator: hasDlssFrameGeneration() ? 'dlss' : 'xess', ...preset.settings }
}

function activeQualityPreset(): QualityPreset | undefined {
  return qualityPresets.find(preset => {
    for (const [key, target] of Object.entries(presetSettings(preset))) {
      if (effectiveTitleValue(key, settingValue(key)) !== effectiveTitleValue(key, target)) {
        return false
      }
    }
    return true
  })
}

function renderPresetRow(): string {
  const active = activeQualityPreset()
  const desc = active
    ? active.summary
    : 'Your own mix. A preset sets the quality rows and leaves screen effects, HDR, field of view and the frame-rate cap as they are.'
  const buttons = qualityPresets
    .map(
      preset =>
        `<button type="button" class="seg-btn" data-quality-preset="${preset.id}" aria-pressed="${active?.id === preset.id}"${preset.id === 'high' ? ' title="Recommended baseline"' : ''}>${esc(preset.label)}</button>`,
    )
    .join('')
  const badge = !active
    ? '<span class="preset-custom-tag">Custom</span>'
    : active.id === 'high'
      ? '<span class="preset-custom-tag">Recommended</span>'
      : ''
  return `
    <div class="setting-row preset-row">
      <div class="setting-info">
        <div class="setting-label-row">
          <span class="setting-label">Preset</span>
          ${badge}
        </div>
        <p class="setting-desc">${esc(desc)}</p>
      </div>
      <div class="setting-control-cell">
        <div class="segmented" role="group" aria-label="Graphics preset">${buttons}</div>
      </div>
    </div>`
}

/* ============================================================================
 * Setups & Journal
 * ============================================================================ */

/** What a setup holds: all that the picture and its speed depend on. */
function setupKeys(): { launch: (keyof LaunchOptions)[]; settings: string[] } {
  const keys = [...sectionsOf('graphics'), ...sectionsOf('upscaling')].flatMap(section => section.keys)
  const inGame = (key: string) => definitions.has(key) && !definitions.get(key)!.launchOnly
  const quality = [...definitions.values()].filter(def => def.advanced && !def.launchOnly).map(def => def.key)
  return {
    launch: keys.filter(key => !inGame(key) && key in boot.defaultLaunch) as (keyof LaunchOptions)[],
    settings: [...new Set([...keys.filter(inGame), ...quality])],
  }
}

/** All of that as it is now. */
function presentSetup(name = ''): Setup {
  const keys = setupKeys()
  return {
    name,
    launch: Object.fromEntries(keys.launch.map(key => [key, config.launch[key]])),
    settings: Object.fromEntries(keys.settings.map(key => [key, settingValue(key)]).filter(([, value]) => value !== 'default')),
  }
}

function setupChanges(setup: Setup): ReturnType<typeof differences> {
  const now = presentSetup()
  return differences(now, { settings: setup.settings, launch: { ...now.launch, ...setup.launch } }, journalHost())
}

/** Sets all that a setup says; what it leaves out of the game's settings becomes the default. `only`: what a code may not touch stays. */
async function applySetup(setup: Setup, said: string, keep: string[] = []): Promise<void> {
  beforeApply = presentSetup()
  Object.assign(config.launch, setup.launch)
  for (const key of setupKeys().settings) {
    const value = setup.settings[key] ?? 'default'
    if (keep.includes(key) || settingValue(key) === value) continue
    if (value === 'default') delete values[key]
    else values[key] = value
    pendingSettingWrites[key] = value
  }
  await saveAfterApply(said)
}

/** A setup may come from another card: one that cannot make frames with DLSS, or only one between two. */
function fitFrameGeneration(): void {
  const set = (key: string, value: string) => {
    values[key] = value
    pendingSettingWrites[key] = value
  }
  if (['off', 'default'].includes(settingValue('frame_generation'))) return
  if (!hasDlssFrameGeneration() && effectiveTitleValue('frame_generator', settingValue('frame_generator')) === 'dlss') set('frame_generator', 'xess')
  if (frameGenerationOptions().find(opt => opt.value === settingValue('frame_generation'))?.disabled) set('frame_generation', '2x')
}

async function saveAfterApply(said: string, undo = true): Promise<void> {
  fitFrameGeneration()
  await saveConfig()
  await flushSettingWrites(said)
  renderPane()
  setNotice(said, false, undo ? [{ label: 'Undo', action: 'undo-apply' }] : undefined)
}

async function storeSetups(next: Setup[]): Promise<void> {
  await invoke<void>('save_setups', { setups: next })
  setups = next
  if (tab === 'Settings') drawSettingsTabContent()
}

function renderSetupsRow(): string {
  const chips = setups
    .map(
      (setup, n) => `
      <span class="setup-chip${setupChanges(setup).length ? '' : ' is-active'}">
        <button type="button" class="setup-name" data-setup="${n}" title="Switch to this setup">${esc(setup.name)}</button>
        <button type="button" data-setup-copy="${n}" title="Copy as a code to share" aria-label="Copy ${esc(setup.name)} as a code">${icons.copy}</button>
        <button type="button" data-setup-delete="${n}" title="Delete" aria-label="Delete ${esc(setup.name)}">${icons.close}</button>
      </span>`,
    )
    .join('')
  const form =
    setupForm === 'save'
      ? `<div class="setup-form">
          <input type="text" class="input" id="setup-name" maxlength="40" placeholder="Name, such as Night drive" autocomplete="off" aria-label="Name of the setup">
          <button type="button" class="btn sm primary" data-action="setup-save"><span>Save</span></button>
          <button type="button" class="btn sm ghost" data-action="setup-close"><span>Cancel</span></button>
        </div>`
      : setupForm === 'code'
        ? `<div class="setup-form">
            <input type="text" class="input" id="setup-code" placeholder="Paste a code that begins with NEAT1." autocomplete="off" spellcheck="false" aria-label="Code of a setup">
            <button type="button" class="btn sm primary" data-action="setup-apply-code"${pastedSetup ? '' : ' disabled'}><span>Apply</span></button>
            <button type="button" class="btn sm ghost" data-action="setup-close"><span>Cancel</span></button>
            <p class="setup-said" id="setup-said">${renderPastedSetup()}</p>
          </div>`
        : ''
  return `
    <div class="setting-row setups-row">
      <div class="setting-info">
        <div class="setting-label-row"><span class="setting-label">Your setups</span></div>
        <p class="setting-desc">Keeps all of Graphics, Quality and Upscaling under a name. A code shares it; your screen, HDR and overlay stay your own.</p>
      </div>
      <div class="setting-control-cell setups-cell">
        ${chips}
        <button type="button" class="btn sm" data-action="setup-name"><span>Save this one</span></button>
        <button type="button" class="btn sm ghost" data-action="setup-code"><span>Paste a code</span></button>
      </div>
      ${form}
    </div>`
}

function renderPastedSetup(): string {
  if (!pastedSetup) return ''
  const { setup, left } = pastedSetup
  const changes = codeChanges(setup)
  const names = changes.slice(0, 4).map(one => `${settingLabel(one.key)} ${one.to}`).join(', ')
  const more = changes.length > 4 ? ` and ${changes.length - 4} more` : ''
  const lost = left ? ` ${left} ${left === 1 ? 'option is' : 'options are'} not in this version and left out.` : ''
  return esc((changes.length ? `${setup.name ? `“${setup.name}” changes` : 'Changes'} ${changes.length}: ${names}${more}.` : 'You have all of that already.') + lost)
}

/** What a code would change: what belongs to this screen is not its business. */
function codeChanges(setup: Setup): ReturnType<typeof differences> {
  return setupChanges({ ...setup, settings: { ...ownSettings(), ...setup.settings } })
}

function ownSettings(): Values {
  return Object.fromEntries(OWN.map(key => [key, settingValue(key)]).filter(([, value]) => value !== 'default'))
}

async function readPastedCode(code: string): Promise<void> {
  pastedSetup = undefined
  let said = ''
  if (code.trim()) {
    try {
      const keys = setupKeys()
      pastedSetup = await fromCode(code, {
        launch: (key, value) => {
          const field = launchFields.find(field => field.key === key)
          if (!keys.launch.includes(key as keyof LaunchOptions)) return false
          if (!field) return false
          return field.control === 'toggle' ? typeof value === 'boolean' : field.choices?.some(([choice]) => choice === String(value)) === true && typeof value === typeof boot.defaultLaunch[key as keyof LaunchOptions]
        },
        setting: (key, value) => keys.settings.includes(key) && definitions.get(key)!.choices.includes(offeredChoice(key, value)),
      })
      pastedSetup.setup.settings = offeredChoices(pastedSetup.setup.settings)
      said = renderPastedSetup()
    } catch (error) {
      said = esc(error instanceof Error ? error.message : error)
    }
  }
  const line = el('setup-said')
  if (line) line.innerHTML = said
  const button = document.querySelector<HTMLButtonElement>('[data-action="setup-apply-code"]')
  if (button) button.disabled = !pastedSetup || !codeChanges(pastedSetup.setup).length
}

function settingLabel(key: string): string {
  if (key === onlyConsole.key) return onlyConsole.label
  if (key === 'resolution') return 'Resolution'
  return launchFields.find(field => field.key === key)?.label ?? definitions.get(key)?.label ?? key
}

function journalHost(): JournalHost {
  return {
    esc,
    icons,
    label: settingLabel,
    choice: (key, value) => {
      const text = String(value ?? 'default')
      const field = launchFields.find(field => field.key === key)
      const choice = field?.choices?.find(([v]) => v === text)
      if (choice) return choice[1]
      if (typeof value === 'boolean') return value ? 'On' : 'Off'
      // (A session from when there was a choice may have been one of Series S.)
      if (key === onlyConsole.key) return text === 'series-s' ? 'Series S' : 'Series X'
      return formatChoiceLabel(text)
    },
    value: key => effectiveTitleValue(key, settingValue(key)),
    effective: effectiveTitleValue,
    choices: key => definitions.get(key)?.choices ?? [],
    now: () => ({ settings: values, launch: config.launch as unknown as Record<string, unknown> }),
    defaultLaunch: key => (key === onlyConsole.key ? 'series-x' : boot.defaultLaunch[key as keyof LaunchOptions]),
    dlssFrames: hasDlssFrameGeneration(),
  }
}

async function refreshSessions(): Promise<void> {
  try {
    const next = await invoke<Session[]>('sessions')
    // (Before path tracing was on by default, a session that says nothing of it had none.)
    for (const one of next) one.settings.path_tracing ??= 'off'
    if (JSON.stringify(next) === JSON.stringify(sessions)) return
    sessions = next
    if (tab === 'Journal') renderPane()
    else updateLastSession()
  } catch (error) {
    if (tab === 'Journal') setNotice(error, true)
  }
}

function updateLastSession(): void {
  const host = el('last-session')
  if (host) host.innerHTML = renderLastSession(sessions.at(-1), journalHost())
}

async function applyAdvice(n: number): Promise<void> {
  const last = sessions.at(-1)
  const advice = last && advise(last, journalHost())[n]
  if (!advice?.set) return
  beforeApply = presentSetup()
  for (const [key, value] of Object.entries(advice.set)) {
    values[key] = value
    pendingSettingWrites[key] = value
  }
  await saveAfterApply(advice.title)
}

async function applyQualityPreset(id: QualityPresetId): Promise<void> {
  const preset = qualityPresets.find(entry => entry.id === id)
  if (!preset) return

  for (const [key, target] of Object.entries(presetSettings(preset))) {
    const writeVal =
      defaultTitleValue(key) === 'default' && target === defaultChoice(key) ? 'default' : target
    if (writeVal === 'default') delete values[key]
    else values[key] = writeVal
    pendingSettingWrites[key] = writeVal
  }

  drawSettingsTabContent()
  if (tab === 'Play') updateQuickGraphics()
  await flushSettingWrites(`${preset.label} preset applied`)
}

function drawSettingsTabContent(): void {
  const host = el('settings-content')
  if (!host) return

  updateSettingsHeaderMeta()

  if (search.trim() || onlyModified) {
    host.innerHTML = renderFilteredSettingsView()
    return
  }

  if (settingsTab === 'graphics') {
    const [head, ...rest] = sectionsOf('graphics')
    host.innerHTML = `
      <div class="flat-rows">${renderPresetRow()}${renderSetupsRow()}${head.keys.map(renderFieldByKey).join('')}</div>
      ${rest.map(renderSection).join('')}`
    updatePreview()
    return
  }

  if (settingsTab === 'quality') {
    const qualityDefs = [...definitions.values()].filter(def => def.advanced)
    const grouped = advancedGroups
      .map(group => ({
        group,
        short: qualityGroupShortLabels[group] ?? group,
        defs: qualityDefs.filter(def => advancedGroup(def) === group),
      }))
      .filter(entry => entry.defs.length > 0)

    const pillsHtml = [
      `<button type="button" class="filter-pill" data-quality-group="all" aria-pressed="${qualityGroupFilter === 'all'}">
        <span>All</span><span class="filter-pill-count">${qualityDefs.length}</span>
      </button>`,
      ...grouped.map(
        ({ group, short, defs }) =>
          `<button type="button" class="filter-pill" data-quality-group="${esc(group)}" aria-pressed="${qualityGroupFilter === group}">
            <span>${esc(short)}</span><span class="filter-pill-count">${defs.length}</span>
          </button>`,
      ),
    ].join('')

    const visibleGroups =
      qualityGroupFilter === 'all' ? grouped : grouped.filter(entry => entry.group === qualityGroupFilter)

    const sectionsHtml = visibleGroups
      .map(
        ({ group, defs }) => `
          <div class="adv-section">
            <h3 class="adv-section-title">${esc(group)} · ${defs.length}</h3>
            <div class="flat-rows">${defs.map(renderTitleSettingRow).join('')}</div>
          </div>`,
      )
      .join('')

    host.innerHTML = `
      <div class="flat-rows preset-only-rows">${renderPresetRow()}</div>
      <div class="pill-bar quality-pills" role="group" aria-label="Quality categories">${pillsHtml}</div>
      ${sectionsHtml}`
    return
  }

  if (settingsTab === 'upscaling') {
    host.innerHTML = `
      ${renderUpscalingCallout()}
      ${renderDlssRuntimeCallouts()}
      ${sectionsOf('upscaling').map(renderSection).join('')}`
    return
  }

  if (settingsTab === 'keybinds') {
    if (!bindingsState && !bindingsLoading && !bindingsError) {
      void refreshBindings()
    }
    host.innerHTML = renderKeybindsTab()
    return
  }

  if (settingsTab === 'game') {
    if (config.paths.cacheDir && !cacheStatsLoading && cacheStatsError === null && (cacheStats === null || cacheStatsDir !== config.paths.cacheDir)) {
      void refreshCacheStats(false)
    }
    host.innerHTML = `
      ${sectionsOf('game').map(renderSection).join('')}
      ${renderAppearanceSection()}
      <div class="adv-section">
        <h3 class="adv-section-title">Folders &amp; Driver Profile</h3>
        <div class="flat-rows">
          ${gameTabPathKeys.map(renderPathSettingRow).join('')}
          <div class="setting-row">
            <div class="setting-info">
              <div class="setting-label-row">
                <span class="setting-label">NVIDIA Driver Shader Profile</span>
              </div>
              <p class="setting-desc">Has the NVIDIA driver keep enough room for the game's shaders. Play checks it too (may ask for admin rights).</p>
            </div>
            <div class="setting-control-cell">
              <button type="button" class="btn sm" data-process="profile">${icons.spark}<span>Apply NV Profile</span></button>
            </div>
          </div>
          <div class="setting-row">
            <div class="setting-info">
              <div class="setting-label-row">
                <span class="setting-label">Direct Play Desktop Shortcut</span>
              </div>
              <p class="setting-desc">Creates a Desktop shortcut (<code>NEAT (Direct Play).lnk</code>) that starts the game directly using <code>--play</code> with your saved settings.</p>
            </div>
            <div class="setting-control-cell">
              <button type="button" class="btn sm" data-action="create-direct-shortcut">${icons.play}<span>Create Shortcut</span></button>
            </div>
          </div>
        </div>
      </div>
      ${renderCacheStorageSection()}
      ${renderVersionRollbackSection()}
      ${renderAbout()}`
    updateChrome()
    return
  }

  host.innerHTML = sectionsOf('advanced').map(renderSection).join('')
}

function renderVersionRollbackSection(): string {
  if (!boot.updatesEnabled) return ''
  const busy = !!process?.active || updateInstalling || switchingReleaseTag !== null
  let body = `<p class="setting-desc">Install any previous verified NEAT release from GitHub. Your saves, settings, and mods are preserved, and NEAT's rollback journal restores the previous build automatically if an install is interrupted.</p>`
  if (releasesError) {
    body += `<p class="setting-desc" style="color:var(--danger)">${esc(releasesError)}</p>`
  } else if (releasesList) {
    if (!releasesList.length) {
      body += `<p class="setting-desc">No downloadable NEAT releases found on GitHub yet.</p>`
    } else {
      body += `<div class="rollback-list">${releasesList
        .slice(0, 10)
        .map(rel => {
          const date = rel.publishedAt ? rel.publishedAt.slice(0, 10) : ''
          const size = rel.assetSize ? formatBytes(rel.assetSize) : ''
          const meta = [date, size, rel.prerelease ? 'Pre-release' : ''].filter(Boolean).join(' · ')
          const switching = switchingReleaseTag === rel.tag
          return `
            <div class="rollback-row${rel.isCurrent ? ' is-current' : ''}">
              <div class="rollback-info">
                <span class="rollback-tag"><strong>${esc(rel.name)}</strong>${rel.isCurrent ? ' <span class="rollback-badge">Installed</span>' : ''}</span>
                <span class="setting-desc">${esc(meta || rel.tag)}</span>
              </div>
              <button type="button" class="btn sm${rel.isCurrent ? ' ghost' : ''}" data-action="install-release" data-release-tag="${esc(rel.tag)}"${busy ? ' disabled' : ''}>
                ${switching ? 'Switching…' : rel.isCurrent ? 'Reinstall' : 'Switch to ' + esc(rel.tag)}
              </button>
            </div>`
        })
        .join('')}</div>`
    }
  }
  return `
    <div class="adv-section" id="version-rollback-section">
      <div class="cache-head-row">
        <h3 class="adv-section-title">Version &amp; Rollback</h3>
        <button type="button" class="btn sm ghost" data-action="load-releases"${releasesLoading || busy ? ' disabled' : ''}>
          ${icons.refresh}<span>${releasesLoading ? 'Loading…' : releasesList ? 'Refresh Releases' : 'Browse Versions'}</span>
        </button>
      </div>
      <div class="cache-storage-card">
        ${body}
      </div>
    </div>`
}

function renderCacheStorageSection(): string {
  const busy = !!process?.active || cacheClearingScope !== null
  const dir = config.paths.cacheDir
  const stats = cacheStats && cacheStatsDir === dir ? cacheStats : null
  const fmtCount = (n: number) => `${n.toLocaleString()} ${n === 1 ? 'file' : 'files'}`
  const stat = (label: string, bytes: number, sub: string) => `
            <div class="cache-stat">
              <span class="cache-stat-label">${esc(label)}</span>
              <strong class="cache-stat-value">${esc(formatBytes(bytes))}</strong>
              <span class="cache-stat-sub">${esc(sub)}</span>
            </div>`

  const body = !dir
    ? `<p class="setting-desc">Set a Cache Directory above to see how much space the caches take.</p>`
    : cacheStatsError
      ? `<p class="setting-desc" style="color:var(--danger)">${esc(cacheStatsError)}</p>`
      : !stats
        ? `<p class="setting-desc">Scanning cache folder…</p>`
        : `
          <div class="cache-stats-grid">
            ${stat('Prepared Shaders', stats.packBytes, 'Made by Prepare Shaders')}
            ${stat('Compiled Pipelines', stats.pipelinesBytes, 'Made by Compile Pipelines')}
            ${stat('Unpacked Textures', stats.texturesBytes, fmtCount(stats.texturesFiles))}
            ${stats.oldBytes > 0 ? stat('Older Versions', stats.oldBytes, 'Not used any more') : ''}
            ${stat('Total', stats.totalBytes, stats.driveFreeBytes != null ? `${formatBytes(stats.driveFreeBytes)} free on this drive` : 'Free space unknown')}
          </div>
          ${
            stats.d3dsCacheBytes > 0 || stats.nvDxcacheBytes > 0
              ? `<p class="cache-os-note">Windows and the NVIDIA driver keep shaders of all games too: <strong>D3DSCache ${esc(formatBytes(stats.d3dsCacheBytes))}</strong> · <strong>DXCache ${esc(formatBytes(stats.nvDxcacheBytes))}</strong>. NEAT leaves these alone.</p>`
              : ''
          }`

  const clear = (scope: CacheScope, label: string) => `
            <button type="button" class="btn sm" data-clear-cache="${scope}"${busy || !dir ? ' disabled' : ''}>
              <span>${cacheClearingScope === scope ? 'Clearing…' : label}</span>
            </button>`
  return `
    <div class="adv-section" id="cache-storage-section">
      <div class="cache-head-row">
        <h3 class="adv-section-title">Cache Storage</h3>
        <button type="button" class="btn sm ghost" data-action="refresh-cache-stats"${cacheStatsLoading || !dir ? ' disabled' : ''}>
          ${icons.refresh}<span>${cacheStatsLoading ? 'Scanning…' : 'Refresh'}</span>
        </button>
      </div>
      <div class="cache-storage-card">
        ${body}
        <div class="cache-actions-row">
          <div class="cache-actions-copy">
            <span class="setting-desc">What you clear is made again when the game needs it. The list of pipelines stays, so Compile Pipelines can make them all at once. Prepared shaders stay too.</span>
          </div>
          <div class="cache-actions-btns">
            ${stats && stats.oldBytes > 0 ? clear('old', 'Clear Older Versions') : ''}
            ${clear('textures', 'Clear Textures')}
            ${clear('pipelines', 'Clear Pipelines')}
            ${clear('all', 'Clear All')}
          </div>
        </div>
      </div>
    </div>`
}

/** The legal notice of the GPL, with the credit that NOTICE.md asks for. Its lines stay in English in every language. */
function renderAbout(): string {
  return `
    <div class="adv-section" id="about">
      <h3 class="adv-section-title">About NEAT</h3>
      <div class="about-card" lang="en">
        <p><button type="button" class="link-btn" data-link="fork-github">NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer</button></p>
        <p>Copyright (C) 2026 clemthohere and the authors of the projects NEAT builds on.</p>
        <p>NEAT comes with ABSOLUTELY NO WARRANTY. It is free software: you may share and change it under the GNU General Public License, version 3 or later. The license is in the file LICENSE in NEAT's folder, the notices are in the folder licenses.</p>
        <p>Built on: Hustler by CoinTosser, skodar and SavageCore; VODKA by skuza and contributors; larp and its contributors; VIPT by noasden; Tequila by recompdev; Whiskey by @frizzynero. Everybody else is named in licenses\\LAYER.md.</p>
        <div class="about-actions">
          <span class="about-version">Version ${esc(boot.appVersion)}</span>
          <button type="button" class="btn sm" data-action="open-license">Open license</button>
          <button type="button" class="btn sm" data-action="open-notices">${icons.folder}<span>Open notices</span></button>
          <button type="button" class="btn sm" data-action="create-problem-report"${reportCreating ? ' disabled' : ''}>${icons.download}<span>${reportCreating ? 'Building report…' : 'Report a problem (.zip)'}</span></button>
          <button type="button" class="btn sm" data-link="releases">What's new ↗</button>
          <button type="button" class="btn sm" data-link="report">GitHub Issues ↗</button>
        </div>
      </div>
    </div>`
}

const SLOW_START: Record<SlowStart, [string, string]> = {
  first: [
    'The first start takes about four minutes.',
    'NEAT prepares its lighting programs, on a black screen. The loading circle may stand still for minutes: that is normal. It takes longer on a processor with fewer than 16 cores. The start after it compiles the rest once, in a window that shows how far it is.',
  ],
  compiles: [
    'The next start compiles everything once.',
    'That takes 10 to 15 minutes on a processor with 16 cores and longer on one with fewer. A window shows how far it is. Later starts are quick.',
  ],
  version: [
    'First start of this version.',
    'NEAT compiles what changed before the game begins. That can take several minutes, and a window shows how far it is. Later starts are quick.',
  ],
}

function drawSlowStart(): void {
  const note = el('slow-start')
  if (!note) return
  note.hidden = !slowStart
  if (!slowStart) return
  const [title, text] = SLOW_START[slowStart]
  note.innerHTML = `${icons.info}<span><strong>${title}</strong> ${text}</span>`
}

async function refreshSlowStart(): Promise<void> {
  const { cacheDir, larpExe } = config.paths
  slowStart = cacheDir && larpExe ? await invoke<SlowStart | null>('slow_start', { cacheDir, larpExe }).catch(() => null) : null
  drawSlowStart()
}

async function refreshCacheStats(showNotice = false): Promise<void> {
  const dir = config.paths.cacheDir
  if (!dir) return
  cacheStatsLoading = true
  cacheStatsError = null
  if (tab === 'Settings' && settingsTab === 'game') drawSettingsTabContent()
  try {
    const result = await invoke<CacheStorageStats>('cache_storage_stats', { cacheDir: dir, larpExe: config.paths.larpExe })
    cacheStats = result
    cacheStatsDir = dir
    if (showNotice) setNotice(`NEAT's caches take ${formatBytes(result.totalBytes)}.`)
  } catch (err) {
    cacheStatsError = String(err)
  } finally {
    cacheStatsLoading = false
    if (tab === 'Settings' && settingsTab === 'game') drawSettingsTabContent()
  }
}

async function clearCacheScope(scope: CacheScope): Promise<void> {
  const dir = config.paths.cacheDir
  if (!dir || process?.active || cacheClearingScope !== null) return
  cacheClearingScope = scope
  if (tab === 'Settings' && settingsTab === 'game') drawSettingsTabContent()
  try {
    const result = await invoke<ClearCacheResult>('clear_cache', { cacheDir: dir, larpExe: config.paths.larpExe, dataDir: config.paths.dataDir, scope })
    cacheStats = result.stats
    void refreshSlowStart()
    cacheStatsDir = dir
    const label = { pipelines: 'the compiled pipelines', textures: 'the unpacked textures', old: 'the files of older versions', all: 'the caches' }[scope]
    setNotice(
      result.removedFiles > 0
        ? `Cleared ${label}: removed ${result.removedFiles.toLocaleString()} files (${formatBytes(result.reclaimedBytes)} freed).`
        : `Cleared ${label}: already empty.`,
    )
  } catch (err) {
    setNotice(`Could not clear cache: ${String(err)}`, true)
  } finally {
    cacheClearingScope = null
    if (tab === 'Settings' && settingsTab === 'game') drawSettingsTabContent()
  }
}

function renderSettings(): string {
  const counts = settingsModifiedCounts()
  return `
    <div class="settings-shell">
      <div class="tabs-row">
        <div class="underline-tabs" role="tablist" aria-label="Settings categories">
          ${settingsTabs
            .map(
              t => `<button type="button" class="underline-tab" role="tab" data-settings-tab="${t.id}" aria-selected="${!search.trim() && !onlyModified && settingsTab === t.id}">
                <span>${esc(t.label)}</span>
                <span class="tab-mod-count"${counts[t.id] ? '' : ' hidden'}>${counts[t.id]}</span>
              </button>`,
            )
            .join('')}
        </div>
        <div class="settings-header-right">
          <span class="sync-pill" id="settings-sync-pill"><span class="dot ok"></span><span>Auto-saved</span></span>
          <button type="button" class="link-btn quiet" id="reset-tab-btn" data-action="reset-tab">
            ${icons.revert}<span>Reset tab</span>
          </button>
        </div>
      </div>
      <div class="adv-search-row settings-tools">
        <div class="search-wrap">
          <span class="search-icon">${icons.search}</span>
          <input type="text" class="input" id="setting-search" value="${esc(search)}"
            placeholder="Search all settings…" autocomplete="off" spellcheck="false" aria-label="Search all settings" aria-keyshortcuts="Control+K">
          <kbd class="search-key" aria-hidden="true"${search ? ' hidden' : ''}>Ctrl K</kbd>
          <button type="button" class="search-clear" id="search-clear" data-action="clear-search" aria-label="Clear search"${search ? '' : ' hidden'}>${icons.close}</button>
        </div>
        <button type="button" class="filter-pill" id="filter-modified-btn" data-action="toggle-modified-filter" aria-pressed="${onlyModified}" title="Show only settings changed from NEAT defaults">
          <span>Modified</span><span class="filter-pill-count" id="settings-modified-count">${counts.total}</span>
        </button>
        <button type="button" class="btn sm ghost" data-action="reload-settings" title="Reload settings.ini from disk">
          ${icons.refresh}<span>Reload INI</span>
        </button>
      </div>
      <div class="settings-content" id="settings-content"></div>
    </div>`
}

function syncSliderInPlace(key: string): void {
  const current = settingValue(key)
  const slider = document.querySelector<HTMLInputElement>(`input[data-slider="${CSS.escape(key)}"]`)
  if (!slider) return
  const sl = formatSliderReadout(key, current)
  slider.value = String(sl.index)
  slider.style.setProperty('--fill', `${sl.pct}%`)
  slider.classList.toggle('is-default', sl.isDefault)
  slider.setAttribute('aria-valuetext', sl.text)
  const readout = el('slider-readout-' + key)
  if (readout) {
    readout.textContent = sl.text
    readout.classList.toggle('is-default', sl.isDefault)
  }
  const row = slider.closest<HTMLElement>('.setting-row')
  if (row) row.classList.toggle('is-modified', isTitleModified(key))
  updateSettingsHeaderMeta()
}

function refreshSettingsViewPreservingFocus(): void {
  const activeEl = document.activeElement
  const activeCustomRes = activeEl instanceof HTMLElement ? activeEl.dataset.customRes : undefined
  if (tab === 'Play') {
    updateQuickGraphics()
    if (activeCustomRes) {
      document
        .querySelector<HTMLElement>(`input[data-custom-res="${CSS.escape(activeCustomRes)}"]`)
        ?.focus({ preventScroll: true })
    }
    return
  }
  if (tab !== 'Settings') return
  const activeKey =
    activeEl instanceof HTMLElement
      ? activeEl.id || activeEl.dataset.segKey || activeEl.dataset.option || activeEl.dataset.setting
      : undefined
  const activeSegVal = activeEl instanceof HTMLElement ? activeEl.dataset.segValue : undefined
  drawSettingsTabContent()
  if (activeCustomRes) {
    document
      .querySelector<HTMLElement>(`input[data-custom-res="${CSS.escape(activeCustomRes)}"]`)
      ?.focus({ preventScroll: true })
  } else if (activeKey) {
    const nextFocus = activeSegVal
      ? document.querySelector<HTMLElement>(
          `button[data-seg-key="${CSS.escape(activeKey)}"][data-seg-value="${CSS.escape(activeSegVal)}"]`,
        )
      : el(activeKey)
    nextFocus?.focus({ preventScroll: true })
  }
}

/* ============================================================================
 * RUNTIMES VIEW
 * ============================================================================ */

function runtimeFolderFor(pkg: Package): string {
  const root = larpRootDir()
  if (!root) return ''
  return pkg.folder ? `${root}\\${pkg.folder}` : root
}

function renderRuntimeBadgeHtml(status: string): string {
  if (status === 'Verified') return `${icons.shieldCheck}<span>SHA-256 Verified</span>`
  if (status === 'Downloading') return `<span class="dot live"></span><span>Downloading</span>`
  if (status === 'Installed') return `<span class="dot warn"></span><span>Hash Mismatch</span>`
  return `<span class="dot hollow"></span><span>Missing</span>`
}

function renderRuntimes(): string {
  const root = larpRootDir()
  const missingCount = packages.filter(p => p.status === 'Missing').length
  const verifiedCount = packages.filter(p => p.status === 'Verified').length
  const canInstallAll = missingCount > 0 && !!config.paths.larpExe

  const listHtml = packages.length
    ? packages
        .map(pkg => {
          const isDownloading = runtimeBusy && runtimeProgress?.id === pkg.id
          const status = isDownloading ? 'Downloading' : pkg.status
          const installLabel = pkg.status === 'Installed' ? 'Repair' : 'Install'
          const highlight = runtimeHighlights[pkg.id]
          const folderDisp = pkg.folder ? `${pkg.folder}\\` : '.\\'
          const dotCls =
            status === 'Verified'
              ? 'ok'
              : status === 'Downloading'
                ? 'live'
                : status === 'Installed'
                  ? 'warn'
                  : 'hollow'
          const missingNote = pkg.missing.length ? `Missing: ${pkg.missing.join(', ')}` : ''
          const mismatchNote = pkg.mismatched.length ? `SHA-256 differs: ${pkg.mismatched.join(', ')}` : ''

          return `
            <article class="runtime-row">
              <div class="runtime-info">
                <div class="runtime-title-line">
                  <span class="dot ${dotCls}" id="rt-dot-${esc(pkg.id)}"></span>
                  <h2 class="runtime-title">${esc(pkg.title)}</h2>
                  ${highlight ? `<span class="runtime-tag">${esc(highlight)}</span>` : ''}
                  <span class="runtime-folder-tag">${esc(folderDisp)}</span>
                </div>
                <p class="runtime-detail">${esc(pkg.detail)}</p>
                ${missingNote ? `<p class="runtime-files-note">${esc(missingNote)}</p>` : ''}
                ${mismatchNote ? `<p class="runtime-files-note">${esc(mismatchNote)}</p>` : ''}
              </div>
              <div class="runtime-actions">
                <span class="verify-badge" id="badge-${esc(pkg.id)}" data-status="${esc(status)}">${renderRuntimeBadgeHtml(status)}</span>
                ${
                  pkg.status !== 'Verified'
                    ? `<button type="button" class="btn sm primary" data-runtime="${esc(pkg.id)}" data-unavailable="${!config.paths.larpExe}">${icons.download}<span>${installLabel}</span></button>`
                    : ''
                }
                <button type="button" class="btn sm" data-runtime="import" data-package="${esc(pkg.id)}" data-unavailable="${!config.paths.larpExe}" title="Import local verified files">
                  ${icons.upload}<span>Import</span>
                </button>
                <button type="button" class="btn sm ghost" data-open-runtime-folder="${esc(pkg.id)}" ${!root ? 'disabled' : ''} title="Open ${esc(runtimeFolderFor(pkg) || 'runtime folder')}">
                  ${icons.folder}<span>Folder</span>
                </button>
              </div>
              <div class="runtime-progress-slot" id="progress-${esc(pkg.id)}" hidden>
                <div class="runtime-progress-meta">
                  <span id="progress-label-${esc(pkg.id)}"></span>
                  <span id="progress-pct-${esc(pkg.id)}"></span>
                </div>
                <div class="progress-track indeterminate" id="progress-track-${esc(pkg.id)}">
                  <div class="progress-fill" id="progress-fill-${esc(pkg.id)}"></div>
                </div>
              </div>
            </article>`
        })
        .join('')
    : `<div class="empty-state">${runtimeLoading ? 'Verifying local runtime SHA-256 digests…' : 'Configure neat.exe first to inspect runtimes.'}</div>`

  return `
    <div class="runtimes-stack">
      <section class="runtimes-header-bar">
        <div class="runtimes-summary">
          <div class="runtimes-summary-top">
            <span class="card-title">Verified Runtimes</span>
            <span class="readiness-pill">
              <span class="dot ${verifiedCount === packages.length && packages.length > 0 ? 'ok' : 'warn'}"></span>
              <span>${verifiedCount}/${packages.length || 6} Verified</span>
            </span>
          </div>
          <div class="runtimes-dir">
            <span class="runtimes-dir-text" title="${esc(root || 'Not configured')}">${esc(root || 'Configure neat.exe to set runtime directory')}</span>
            ${root ? `<button type="button" class="btn sm icon-only ghost" data-action="copy-runtime-dir" title="Copy runtime folder path" aria-label="Copy runtime folder path">${icons.copy}</button>` : ''}
          </div>
        </div>
        <div class="runtimes-top-actions">
          <button type="button" class="btn sm" data-action="refresh-runtimes"${runtimeLoading ? ' disabled' : ''}>
            ${icons.refresh}<span>Recheck</span>
          </button>
          <button type="button" class="btn sm" data-open-runtime-folder="" ${!root ? 'disabled' : ''}>
            ${icons.folder}<span>Open Folder</span>
          </button>
          <button type="button" class="btn primary" data-runtime="all" data-unavailable="${!canInstallAll}">
            ${icons.download}<span>${missingCount > 0 ? `Install All Missing (${missingCount})` : 'All Runtimes Verified'}</span>
          </button>
        </div>
      </section>

      <section class="card" id="runtime-list" aria-label="Runtime packages">
        ${listHtml}
      </section>
    </div>`
}

function drawRuntimeProgress(): void {
  for (const pkg of packages) {
    const slot = el('progress-' + pkg.id)
    const badge = el('badge-' + pkg.id)
    const dot = el('rt-dot-' + pkg.id)
    if (!slot || !badge) continue

    const update = runtimeProgress
    if (runtimeBusy && update?.id === pkg.id) {
      slot.hidden = false
      badge.dataset.status = 'Downloading'
      badge.innerHTML = renderRuntimeBadgeHtml('Downloading')
      if (dot) dot.className = 'dot live'

      const labelEl = el('progress-label-' + pkg.id)
      const pctEl = el('progress-pct-' + pkg.id)
      const track = el('progress-track-' + pkg.id)
      const fill = el('progress-fill-' + pkg.id)

      const sizeText = update.total
        ? `${formatBytes(update.bytes)} / ${formatBytes(update.total)}`
        : update.bytes > 0
          ? formatBytes(update.bytes)
          : ''
      if (labelEl) labelEl.textContent = sizeText ? `${update.message} · ${sizeText}` : update.message

      const hasTotal = update.total != null && update.total > 0
      const pct = hasTotal ? Math.min(100, Math.round((Math.min(update.bytes, update.total!) / update.total!) * 100)) : null
      if (pctEl) pctEl.textContent = pct != null ? `${pct}%` : '…'
      if (track && fill) {
        track.classList.toggle('indeterminate', !hasTotal)
        fill.style.width = pct != null ? `${pct}%` : '34%'
      }
    } else {
      slot.hidden = true
      badge.dataset.status = pkg.status
      badge.innerHTML = renderRuntimeBadgeHtml(pkg.status)
      if (dot) {
        dot.className = 'dot ' + (pkg.status === 'Verified' ? 'ok' : pkg.status === 'Installed' ? 'warn' : 'hollow')
      }
    }
  }
}

/* ============================================================================
 * CONSOLE VIEW
 * ============================================================================ */

function isErrorOrWarnLog(line: StoredLogLine): boolean {
  return (
    line.source === 'stderr' ||
    /\b(?:error|warn(?:ing)?|panic|exception|failed|fatal|crash|0x[8ce][0-9a-f]{7})\b/i.test(line.text)
  )
}

function matchesLogLine(line: StoredLogLine): boolean {
  if (logFilter === 'errors') {
    if (!isErrorOrWarnLog(line)) return false
  } else if (logFilter !== 'all' && line.category !== logFilter) {
    return false
  }
  const q = logSearch.trim().toLowerCase()
  if (q && !line.text.toLowerCase().includes(q)) return false
  return true
}

function filteredLogs(): StoredLogLine[] {
  return logLines.filter(matchesLogLine)
}

function logFilterCounts(): { all: number; game: number; shaders: number; errors: number } {
  let game = 0
  let shaders = 0
  let errors = 0
  for (const line of logLines) {
    if (line.category === 'shaders') shaders++
    else game++
    if (isErrorOrWarnLog(line)) errors++
  }
  return { all: logLines.length, game, shaders, errors }
}

function formatPlainLog(line: StoredLogLine): string {
  return `[${line.timestamp}] [${line.source}] ${line.text}\n`
}

function createLogRowElement(line: StoredLogLine): HTMLDivElement {
  const row = document.createElement('div')
  row.className = 'log-row'
  row.dataset.source = line.source

  const time = document.createElement('span')
  time.className = 'log-time'
  time.textContent = line.timestamp

  const src = document.createElement('span')
  src.className = 'log-src'
  src.textContent = line.source === 'stdout' ? 'OUT' : line.source === 'stderr' ? 'ERR' : 'SYS'

  const msg = document.createElement('span')
  msg.className = 'log-msg'
  msg.textContent = line.text

  row.append(time, src, msg)
  return row
}

function updateConsoleFilterCounts(): void {
  const counts = logFilterCounts()
  const cAll = el('log-count-all')
  const cGame = el('log-count-game')
  const cShaders = el('log-count-shaders')
  const cErrors = el('log-count-errors')
  if (cAll) cAll.textContent = String(counts.all)
  if (cGame) cGame.textContent = String(counts.game)
  if (cShaders) cShaders.textContent = String(counts.shaders)
  if (cErrors) cErrors.textContent = String(counts.errors)
  if (tab === 'Console') {
    const meta = el('topbar-meta')
    if (meta) meta.textContent = getTopbarSubtitle()
  }
}

function renderConsole(): string {
  const counts = logFilterCounts()
  return `
    <div class="console-shell">
      <div class="console-toolbar">
        <div class="pill-bar" role="group" aria-label="Console output filter">
          <button type="button" class="filter-pill" data-log-filter="all" aria-pressed="${logFilter === 'all'}">
            <span>All</span><span class="filter-pill-count" id="log-count-all">${counts.all}</span>
          </button>
          <button type="button" class="filter-pill" data-log-filter="game" aria-pressed="${logFilter === 'game'}">
            <span>Game</span><span class="filter-pill-count" id="log-count-game">${counts.game}</span>
          </button>
          <button type="button" class="filter-pill" data-log-filter="shaders" aria-pressed="${logFilter === 'shaders'}">
            <span>Shaders</span><span class="filter-pill-count" id="log-count-shaders">${counts.shaders}</span>
          </button>
          <button type="button" class="filter-pill" data-log-filter="errors" aria-pressed="${logFilter === 'errors'}">
            <span>Errors</span><span class="filter-pill-count" id="log-count-errors">${counts.errors}</span>
          </button>
        </div>
        <div class="console-actions">
          <div class="search-wrap console-search">
            <span class="search-icon">${icons.search}</span>
            <input type="text" class="input" id="console-search" value="${esc(logSearch)}"
              placeholder="Filter logs…" autocomplete="off" spellcheck="false" aria-label="Filter console logs">
            <button type="button" class="search-clear" id="console-search-clear" data-action="clear-console-search" aria-label="Clear log filter"${logSearch ? '' : ' hidden'}>${icons.close}</button>
          </div>
          <button type="button" class="filter-pill" id="toggle-autoscroll" data-action="toggle-autoscroll" aria-pressed="${autoScroll}">
            <span>Auto-scroll</span>
          </button>
          <button type="button" class="btn sm" id="copy-logs-btn" data-action="copy-logs">${icons.copy}<span>Copy</span></button>
          <button type="button" class="btn sm" data-action="clear-logs">Clear</button>
          <button type="button" class="btn sm" data-action="open-logs">${icons.folder}<span>Open Logs Folder</span></button>
          <button type="button" class="btn sm" id="report-problem-btn" data-action="create-problem-report"${reportCreating ? ' disabled' : ''}>${icons.download}<span>${reportCreating ? 'Building report…' : 'Report a problem (.zip)'}</span></button>
        </div>
      </div>
      <div class="console-surface">
        <div class="console-output" id="log-console" role="log" aria-label="Process output" tabindex="0"></div>
        <button type="button" class="btn sm primary jump-latest" id="jump-latest" data-action="jump-latest" hidden>Jump to latest</button>
      </div>
    </div>`
}

function appendConsoleLines(lines: StoredLogLine[], reset = false): void {
  const output = el('log-console')
  if (!output) return

  const matching = lines.filter(matchesLogLine)

  if (reset) {
    output.replaceChildren()
    if (!matching.length) {
      const msg = logSearch.trim()
        ? `No log lines match “${esc(logSearch.trim())}”.`
        : `No ${logFilter === 'all' ? '' : logFilter + ' '}output yet. Launch the game, prepare shaders, or compile pipelines to stream live logs.`
      output.innerHTML = `<div class="console-empty">${msg}</div>`
      return
    }
  } else {
    if (!matching.length) return
    const empty = output.querySelector('.console-empty')
    if (empty) empty.remove()
  }

  const fragment = document.createDocumentFragment()
  for (const line of matching) fragment.append(createLogRowElement(line))
  output.append(fragment)

  while (output.childElementCount > MAX_LOG_LINES) {
    output.firstElementChild?.remove()
  }

  if (autoScroll) {
    output.scrollTop = output.scrollHeight
    const jump = el('jump-latest')
    if (jump) jump.hidden = true
  }
}

/* ============================================================================
 * PALETTE STUDIO (Slide-over Drawer)
 * ============================================================================ */

function setPaletteOpen(next: boolean): void {
  paletteOpen = next
  const drawer = el('palette-drawer')
  const backdrop = el('drawer-backdrop')
  const trigger = el('palette-trigger')
  if (drawer) {
    drawer.classList.toggle('open', next)
    drawer.setAttribute('aria-hidden', String(!next))
  }
  if (backdrop) backdrop.classList.toggle('open', next)
  if (trigger) trigger.setAttribute('aria-expanded', String(next))

  if (next) {
    drawPaletteDrawer()
    window.setTimeout(() => {
      drawer?.querySelector<HTMLElement>('button, input')?.focus()
    }, 50)
  } else {
    trigger?.focus()
  }
}

function drawPaletteDrawer(): void {
  const body = el('palette-drawer-body')
  const resetBtn = el<HTMLButtonElement>('palette-reset-btn')
  if (!body) return

  const activePreset = detectActivePreset(config.theme)
  const custom = hasCustomTokenOverrides(config.theme)
  const resolved = resolveEffectiveTokens(config.theme)

  const presetsHtml = PALETTE_PRESETS.map(preset => {
    const isPressed = preset.id === activePreset && !custom
    return `
      <button type="button" class="preset-card" data-preset="${preset.id}" aria-pressed="${isPressed}">
        <span class="preset-card-left">
          <span class="preset-chip" aria-hidden="true">
            <span style="background:${preset.tokens.bg}"></span>
            <span style="background:${preset.tokens.surface}"></span>
            <span style="background:${preset.tokens.accent}"></span>
          </span>
          <span>
            <span class="preset-name">${esc(preset.name)}</span><br>
            <span class="preset-tagline">${esc(preset.tagline)}</span>
          </span>
        </span>
        <span class="preset-check">${icons.check}</span>
      </button>`
  }).join('')

  const coreHtml = CORE_TOKEN_KEYS.map(key => {
    const meta = THEME_TOKENS.find(t => t.key === key)!
    const val = resolved[key]
    return `
      <div class="swatch-field">
        <span class="swatch-field-label">${esc(meta.label)}</span>
        <div class="swatch-input-row">
          <input type="color" class="swatch-picker" data-swatch-picker="${key}" value="${val}" aria-label="${esc(meta.label)} color picker">
          <input type="text" class="swatch-hex" data-swatch-hex="${key}" value="${val}" maxlength="7" spellcheck="false" aria-label="${esc(meta.label)} hex">
        </div>
      </div>`
  }).join('')

  const allTokensHtml = THEME_TOKENS.map(meta => {
    const val = resolved[meta.key]
    return `
      <div class="token-row">
        <span class="token-row-label" title="--${meta.key}">${esc(meta.label)}</span>
        <input type="color" class="swatch-picker" data-swatch-picker="${meta.key}" value="${val}" aria-label="${esc(meta.label)} picker">
        <input type="text" class="swatch-hex" data-swatch-hex="${meta.key}" value="${val}" maxlength="7" spellcheck="false" aria-label="${esc(meta.label)} hex">
      </div>`
  }).join('')

  body.innerHTML = `
    <div>
      <div class="drawer-section-label">Color Presets</div>
      <div class="preset-list">${presetsHtml}</div>
    </div>
    <div>
      <div class="drawer-section-label">Quick Swatches</div>
      <div class="swatch-grid">${coreHtml}</div>
    </div>
    <details class="tokens-disclosure" id="palette-tokens-disclosure"${tokensOpen ? ' open' : ''}>
      <summary>
        <span>All 14 CSS Tokens</span>
        <span class="chevron">${icons.chevron}</span>
      </summary>
      <div class="token-list">${allTokensHtml}</div>
    </details>`

  if (resetBtn) {
    resetBtn.textContent = custom ? 'Reset Overrides' : 'Reset Default'
    resetBtn.disabled = !custom && activePreset === 'ember'
  }
}

function applyTokenColorChange(tokenKey: string, hexValue: string, fromCoreAccent = false): void {
  const normalized = normalizeHex(hexValue)
  if (!isValidHex(normalized)) return

  if (detectActivePreset(config.theme) === 'ink') {
    const inkTokens = getPreset('ink').tokens
    config.theme.colors = { ...inkTokens, ...config.theme.colors }
  }

  config.theme.colors[tokenKey] = normalized

  if (fromCoreAccent && tokenKey === 'accent') {
    const autoInk = contrastInkForHex(normalized)
    config.theme.colors['accent-fg'] = autoInk
    for (const input of document.querySelectorAll<HTMLInputElement>(
      `[data-swatch-picker="accent-fg"], [data-swatch-hex="accent-fg"]`,
    )) {
      input.value = autoInk
      input.removeAttribute('aria-invalid')
    }
  }

  for (const input of document.querySelectorAll<HTMLInputElement>(
    `[data-swatch-picker="${CSS.escape(tokenKey)}"], [data-swatch-hex="${CSS.escape(tokenKey)}"]`,
  )) {
    if (document.activeElement !== input) input.value = normalized
    input.removeAttribute('aria-invalid')
  }

  applyThemeToDocument(config.theme)
  updatePaletteTrigger()

  const activePreset = detectActivePreset(config.theme)
  const custom = hasCustomTokenOverrides(config.theme)
  for (const btn of document.querySelectorAll<HTMLButtonElement>('.preset-card[data-preset]')) {
    btn.setAttribute('aria-pressed', String(btn.dataset.preset === activePreset && !custom))
  }
  const resetBtn = el<HTMLButtonElement>('palette-reset-btn')
  if (resetBtn) {
    resetBtn.textContent = custom ? 'Reset Overrides' : 'Reset Default'
    resetBtn.disabled = !custom && activePreset === 'ember'
  }

  scheduleColorSave()
}

/* ============================================================================
 * Main View Renderer
 * ============================================================================ */

function renderPane(): void {
  const canvas = el('canvas')
  const pane = el('pane')
  if (!canvas || !pane) return

  canvas.classList.toggle('is-console', tab === 'Console')
  pane.setAttribute('aria-labelledby', 'tab-' + tab)

  switch (tab) {
    case 'Play':
      pane.innerHTML = renderPlay()
      drawSlowStart()
      break
    case 'Setup':
      pane.innerHTML = renderSetup()
      break
    case 'Settings':
      pane.innerHTML = renderSettings()
      drawSettingsTabContent()
      break
    case 'Journal':
      pane.innerHTML = `<div class="journal">${renderJournal(sessions, chosenSession, journalHost())}</div>`
      break
    case 'Trophies':
      pane.innerHTML = trophiesPage.render()
      break
    case 'Mods':
      pane.innerHTML = modsPage.render()
      break
    case 'Runtimes':
      pane.innerHTML = renderRuntimes()
      drawRuntimeProgress()
      break
    case 'Console':
      pane.innerHTML = renderConsole()
      appendConsoleLines(logLines, true)
      wireConsoleScroll()
      break
  }

  updateChrome()
}

/** Draws the page anew; who uses the keys or a controller stays where they are. */
function redrawPane(): void {
  const at = el('pane')?.querySelector<HTMLElement>(':focus')
  const name = ['aria-label', 'data-action'].find(name => at?.hasAttribute(name))
  renderPane()
  if (at && name) el('pane')?.querySelector<HTMLElement>(`[${name}="${CSS.escape(at.getAttribute(name)!)}"]`)?.focus()
}

const modsPage = new ModsPage({
  config: () => config,
  loads: () => config.launch.mods,
  setLoads: on => setLaunchOptionValue('mods', on),
  visible: () => tab === 'Mods',
  redraw: redrawPane,
  notice: setNotice,
  esc,
  formatBytes,
  icons,
})

const trophiesPage = new TrophiesPage({
  config: () => config,
  visible: () => tab === 'Trophies',
  redraw: redrawPane,
  esc,
  row: renderFieldByKey,
  icons,
})

function wireConsoleScroll(): void {
  const output = el('log-console')
  if (!output) return
  output.addEventListener('scroll', () => {
    const atBottom = output.scrollHeight - output.scrollTop - output.clientHeight < 36
    const jump = el('jump-latest')
    if (!atBottom && autoScroll) {
      autoScroll = false
      const btn = el('toggle-autoscroll')
      if (btn) btn.setAttribute('aria-pressed', 'false')
      if (jump) jump.hidden = false
    } else if (atBottom && !autoScroll) {
      if (jump) jump.hidden = true
    }
  })
}

/* ============================================================================
 * Backend Data Sync & IPC Actions
 * ============================================================================ */

async function refreshReady(): Promise<void> {
  const allKeys: ShownPath[] = ['gameDir', 'larpExe', 'dataDir', 'cacheDir', 'bindings']
  const requiredKeys: ShownPath[] = ['gameDir', 'larpExe', 'dataDir', 'cacheDir']
  const snapshot = allKeys.map(k => config.paths[k])

  const results = await Promise.allSettled(
    allKeys.map((key, i) => invoke<void>('check_path', { key, path: snapshot[i] })),
  )

  if (allKeys.some((k, i) => config.paths[k] !== snapshot[i])) return

  const wasReady = ready
  allKeys.forEach((key, i) => {
    const field = pathFields.find(f => f.key === key)!
    const raw = snapshot[i]
    const res = results[i]
    if (res.status === 'fulfilled') {
      if (field.optional && !raw) {
        pathStates[key] = { state: 'optional', detail: 'Optional' }
      } else {
        pathStates[key] = { state: 'ok', detail: field.optional ? 'Active' : 'Ready' }
      }
    } else {
      const reason = String(res.reason ?? 'Invalid path')
      pathStates[key] = {
        state: raw ? 'error' : 'missing',
        detail: raw ? reason : 'Not set',
      }
    }
  })

  ready = requiredKeys.every(k => pathStates[k].state === 'ok')
  void refreshSlowStart()
  if (tab === 'Play' && (wasReady !== ready || !ready)) {
    renderPane()
  } else if (tab === 'Play') {
    updateFactsBar()
    updateChrome()
  } else if (tab === 'Settings' && (settingsTab === 'game' || settingsTab === 'advanced')) {
    drawSettingsTabContent()
    updateChrome()
  } else {
    updateChrome()
  }
}

/** What is saved but no longer offered moves to DLSS, so every saved choice stays visible, and is what the game does. */
function migrateRemovedChoices(): void {
  const moved: string[] = []
  for (const [key, label] of [['upscaler', 'Upscaler'], ['frame_generator', 'Frame generator']] as const) {
    const choice = values[key] && offeredChoice(key, values[key])
    if (choice !== values[key]) {
      values[key] = choice
      pendingSettingWrites[key] = choice
      moved.push(label)
    }
  }
  if (moved.length) void flushSettingWrites(`${moved.join(' and ')}: DLSS`)
}

async function refreshSettings(report = false): Promise<void> {
  if (savingCount > 0 || Object.keys(pendingSettingWrites).length > 0 || !config.paths.dataDir) return
  const request = ++settingsRequest
  try {
    const [snapshot, defaultsSnap, chosenRes] = await Promise.all([
      invoke<Values>('load_settings', { dataDir: config.paths.dataDir }),
      invoke<Values>('load_console_defaults', { dataDir: config.paths.dataDir }).catch(() => ({} as Values)),
      invoke<string | null>('chosen_resolution', { dataDir: config.paths.dataDir }).catch(() => null),
    ])
    if (request !== settingsRequest) return
    const changed =
      JSON.stringify(snapshot) !== JSON.stringify(values) ||
      JSON.stringify(defaultsSnap) !== JSON.stringify(consoleDefaults) ||
      chosenRes !== gameResolution
    values = snapshot
    consoleDefaults = defaultsSnap
    gameResolution = chosenRes
    migrateRemovedChoices()
    if (changed) {
      if (tab === 'Play') updateQuickGraphics()
      else if (tab === 'Settings') refreshSettingsViewPreservingFocus()
      else if (tab === 'Journal') renderPane()
    }
    settingsRead = true
    if (report) setNotice('Reloaded settings.ini from disk.')
  } catch (error) {
    if (request !== settingsRequest) return
    // (It is read again every few seconds: what is wrong is said once, and not that a file that was read is in use for a moment.)
    if (report || (!settingsRead && settingsTrouble !== String(error))) setNotice(error, true)
    settingsTrouble = String(error)
  }
}

async function changePath(key: ShownPath, value: string): Promise<void> {
  const previous = config.paths[key]
  if (value === previous) return
  const input = el<HTMLInputElement>('path-' + key)
  try {
    await invoke<void>('check_path', { key, path: value })
    if (key === 'dataDir') await flushSettingWrites()
    config.paths[key] = value
    if (input) input.value = input.title = value
    setNotice()
    await saveConfig(pathFields.find(f => f.key === key)?.label)

    if (key === 'dataDir') {
      void trophiesPage.refresh()
      settingsRequest++
      settingsRead = false
      settingsTrouble = ''
      values = {}
      await refreshSettings()
      if (previous) {
        setNotice(`Data folder changed. Existing saves in "${previous}" were not moved — use PC Setup → Import Saves if you want to copy them here.`)
      }
    }
    if (key === 'bindings' || key === 'gameDir') {
      bindingsState = bindingsRead = undefined
      await refreshBindings()
    }
    if (key === 'larpExe') {
      packages = []
      runtimesChecked = false
      runtimeRequest++
      void refreshRuntimes(tab === 'Runtimes')
      void modsPage.opened()
    }
    if (tab === 'Settings') drawSettingsTabContent()
    await refreshReady()
  } catch (error) {
    if (input && config.paths[key] === previous) {
      input.value = previous
    }
    setNotice(error, true)
  }
}

async function pickPath(key: ShownPath): Promise<void> {
  const field = pathFields.find(f => f.key === key)
  const ext = field?.ext
  const current = config.paths[key]
  const chosen = await open({
    title: 'Select ' + (field?.label ?? 'file'),
    directory: !ext,
    multiple: false,
    defaultPath: current || undefined,
    filters: ext ? [{ name: ext.toUpperCase() + ' files', extensions: [ext] }] : undefined,
  })
  if (typeof chosen === 'string') await changePath(key, chosen)
}

async function launchProcess(kind: ProcessKind): Promise<void> {
  if (isBusyProcess() || runtimeBusy) return
  if (kind === 'play' && !ready) return
  starting = true
  resetLiveMetrics(kind)
  if ((kind === 'shaders' || kind === 'pipelines') && tab !== 'Play' && tab !== 'Console') {
    selectTab('Play')
  }
  updateChrome()
  setNotice()

  try {
    await flushSettingWrites()
    await Promise.all([configQueue, settingsQueue])
    await invoke<void>('start_process', { config, kind, changes: {} })
  } catch (error) {
    telemetry.startedAt = null
    setNotice(error, true)
  } finally {
    starting = false
    updateChrome()
  }
}

async function stopProcess(): Promise<void> {
  if (stopping || !process?.active) return
  stopping = true
  updateChrome()
  try {
    await invoke<void>('stop_process')
  } catch (error) {
    stopping = false
    setNotice(error, true)
    updateChrome()
  }
}

async function refreshRuntimes(rerender = true): Promise<void> {
  const request = ++runtimeRequest
  runtimeLoading = true
  if (rerender && tab === 'Runtimes') renderPane()
  try {
    const next = await invoke<Package[]>('runtime_status', { larpExe: config.paths.larpExe })
    if (request === runtimeRequest) {
      packages = next
      runtimesChecked = true
    }
  } catch (error) {
    if (request === runtimeRequest && rerender) setNotice(error, true)
  } finally {
    if (request === runtimeRequest) {
      runtimeLoading = false
      if (tab === 'Runtimes') renderPane()
      else if (tab === 'Play') {
        updateQuickGraphics()
        updateFactsBar()
      } else if (tab === 'Settings' && settingsTab === 'upscaling') {
        drawSettingsTabContent()
        updateChrome()
      } else {
        updateChrome()
      }
    }
  }
}

async function installRuntimeIds(ids: string[]): Promise<void> {
  if (runtimeBusy || isBusyProcess() || !config.paths.larpExe || !ids.length) return
  runtimeBusy = true
  runtimeRequest++
  runtimeLoading = false
  setNotice()
  updateChrome()

  try {
    const larpExe = config.paths.larpExe
    for (const id of ids) {
      runtimeProgress = { id, message: `Installing ${id}…`, bytes: 0, total: null }
      updateChrome()
      drawRuntimeProgress()
      packages = await invoke<Package[]>('install_runtimes', { larpExe, id })
    }
    runtimesChecked = true
    setNotice(`Installed and verified ${ids.length} runtime${ids.length === 1 ? '' : 's'}.`)
  } catch (error) {
    setNotice(error, true)
    await refreshRuntimes(false)
  } finally {
    runtimeBusy = false
    runtimeProgress = undefined
    if (tab === 'Runtimes') renderPane()
    else if (tab === 'Play') {
      updateQuickGraphics()
      updateFactsBar()
    } else if (tab === 'Settings') {
      drawSettingsTabContent()
      updateChrome()
    } else {
      updateChrome()
    }
  }
}

async function runRuntimeAction(act: string, id?: string): Promise<void> {
  if (runtimeBusy || isBusyProcess() || !config.paths.larpExe) return
  let files: string[] = []
  if (act === 'import') {
    const selection = await open({
      title: 'Import runtime files',
      multiple: true,
      filters: [{ name: 'Runtime files', extensions: ['dll', 'zip', 'nupkg', 'txt'] }],
    })
    files = Array.isArray(selection) ? selection : selection ? [selection] : []
    if (!files.length || runtimeBusy || isBusyProcess()) return
  }

  runtimeBusy = true
  runtimeRequest++
  runtimeLoading = false
  runtimeProgress = {
    id: id ?? (act === 'all' ? '' : act),
    message: 'Preparing…',
    bytes: 0,
    total: null,
  }
  updateChrome()
  drawRuntimeProgress()
  setNotice()

  try {
    const larpExe = config.paths.larpExe
    packages =
      act === 'import'
        ? await invoke<Package[]>('import_runtime', { larpExe, id, files })
        : await invoke<Package[]>('install_runtimes', { larpExe, id: act === 'all' ? null : act })
    runtimesChecked = true
    setNotice(act === 'import' ? 'Verified and imported runtime files.' : 'Runtime installation complete.')
  } catch (error) {
    setNotice(error, true)
    await refreshRuntimes(false)
  } finally {
    runtimeBusy = false
    runtimeProgress = undefined
    if (tab === 'Runtimes') renderPane()
    else if (tab === 'Play') {
      updateQuickGraphics()
      updateFactsBar()
    } else if (tab === 'Settings') {
      drawSettingsTabContent()
      updateChrome()
    } else {
      updateChrome()
    }
  }
}

async function openRuntimeFolder(pkgId: string): Promise<void> {
  const root = larpRootDir()
  if (!root) return
  const pkg = packages.find(p => p.id === pkgId)
  const targetDir = pkg && pkg.status !== 'Missing' && pkg.folder ? `${root}\\${pkg.folder}` : root
  try {
    await invoke<void>('open_folder', { path: targetDir })
  } catch (error) {
    setNotice(error, true)
  }
}

async function openConfiguredPath(key: ShownPath): Promise<void> {
  const target = config.paths[key]
  if (!target) return
  try {
    await invoke<void>('open_folder', { path: target })
  } catch (error) {
    setNotice(error, true)
  }
}

/* ============================================================================
 * Settings Mutation & Presets
 * ============================================================================ */

function setLaunchOptionValue(key: keyof LaunchOptions, value: string | boolean | number | null): void {
  // A button or a list gives its value as text, also where it is a number.
  if (typeof value === 'string' && typeof boot.defaultLaunch[key] === 'number') value = Number(value)
  Object.assign(config.launch, { [key]: value })
  const field = launchFields.find(f => f.key === key)
  const label = key === 'resolution' ? 'Resolution' : field?.label ?? key
  const choice = field?.choices?.find(([v]) => v === String(value))
  const valStr = choice ? choice[1] : typeof value === 'boolean' ? (value ? 'On' : 'Off') : value == null ? 'Default' : formatChoiceLabel(String(value))
  void saveConfig(`${label}: ${valStr}`).catch(() => undefined)
  refreshSettingsViewPreservingFocus()
}

function handleLaunchInput(target: HTMLInputElement | HTMLSelectElement, key: keyof LaunchOptions): void {
  if (!target.reportValidity()) return
  if (key === 'resolution') {
    if (target.value === 'custom') {
      customResOpen = true
      customResError = ''
      const [w, h] = currentCustomResInputs(config.launch.resolution)
      customResDraftW = w
      customResDraftH = h
      refreshSettingsViewPreservingFocus()
      document.querySelector<HTMLInputElement>('input[data-custom-res="w"]')?.focus()
      return
    }
    resetCustomResDraft()
  }
  const field = launchFields.find(f => f.key === key)
  let value: string | boolean | number | null = target.value
  if (target instanceof HTMLInputElement) {
    if (target.type === 'checkbox') value = target.checked
    else if (target.type === 'number') value = target.value === '' ? null : target.valueAsNumber
  }
  if (
    typeof value === 'number' &&
    (!Number.isFinite(value) || (field?.control === 'integer' && !Number.isSafeInteger(value)))
  ) {
    setNotice(`Enter a valid number for ${field?.label ?? key}.`, true)
    return
  }
  setLaunchOptionValue(key, value)
}

function applyBestPreset(): void {
  if (isNvidiaGpu()) {
    const preset: Values = {
      upscaler: 'dlss',
      upscaler_mode: 'performance',
      path_tracing: 'normal',
      ray_reconstruction: 'on',
      frame_generation: '2x',
      rr_raw: 'on',
      reflection_rays: 'full',
      frame_generator: hasDlssFrameGeneration() ? 'dlss' : 'xess',
      reflex: 'on',
    }
    for (const [k, v] of Object.entries(preset)) {
      pendingSettingWrites[k] = v
      values[k] = v
    }
    void flushSettingWrites('DLSS Perf + Path tracing + RR + FG 2× + Reflex')
  }
  refreshSettingsViewPreservingFocus()
}

async function resetActiveSettingsTab(): Promise<void> {
  const resetKeys = (keys: string[]) => {
    let launchChanged = false
    for (const key of keys) {
      if (key === 'resolution') {
        resetCustomResDraft()
        config.launch.resolution = boot.defaultLaunch.resolution
        launchChanged = true
        continue
      }
      const def = definitions.get(key)
      if (def && !def.launchOnly) {
        const defVal = defaultTitleValue(key)
        if (defVal === 'default') delete values[key]
        else values[key] = defVal
        pendingSettingWrites[key] = defVal
      } else if (key in boot.defaultLaunch) {
        Object.assign(config.launch, { [key]: boot.defaultLaunch[key as keyof LaunchOptions] })
        launchChanged = true
      }
    }
    return launchChanged
  }

  if (settingsTab === 'keybinds') {
    capturingBind = null
    if (resetKeys(sectionsOf('keybinds').flatMap(section => section.keys))) await saveConfig()
    window.clearTimeout(bindingsSaveTimer)
    await bindingsQueue
    bindingsRequest++
    savingCount++
    updateSyncPill()
    try {
      const payload = await invoke<BindingsPayload>('reset_bindings', {
        bindingsPath: config.paths.bindings,
        gameDir: config.paths.gameDir,
      })
      takeBindings(payload)
      if (!config.paths.bindings && !config.paths.gameDir) {
        config.paths.bindings = payload.path
        await invoke<void>('save_config', { config })
      }
      drawSettingsTabContent()
      flashSaved('Controls reset')
      if (payload.kept) setNotice(`Controls reset. The keys as they were are kept in ${payload.kept}.`)
    } catch (error) {
      setNotice(error, true)
    } finally {
      savingCount = Math.max(0, savingCount - 1)
      updateSyncPill()
    }
    return
  }

  const shown = sectionsOf(settingsTab).flatMap(section => section.keys)
  let launchChanged = false
  let tabLabel = ''
  if (settingsTab === 'graphics') {
    tabLabel = 'Graphics'
    launchChanged = resetKeys(shown)
  } else if (settingsTab === 'quality') {
    tabLabel = 'Quality'
    launchChanged = resetKeys([...definitions.values()].filter(d => d.advanced).map(d => d.key))
  } else if (settingsTab === 'upscaling') {
    tabLabel = 'Upscaling & Frame Gen'
    // the sharpener choice is no longer shown, but a reset still puts it back to its default
    launchChanged = resetKeys([...shown, 'upscaler_sharpener'])
  } else if (settingsTab === 'advanced') {
    tabLabel = 'Advanced'
    launchChanged = resetKeys(shown)
  }

  drawSettingsTabContent()
  if (launchChanged) await saveConfig(`${tabLabel} reset`)
  await flushSettingWrites(`${tabLabel} reset`)
}

/* ============================================================================
 * PC Setup
 * ============================================================================ */

let setupChecks: SetupCheck[] = []
let setupLoading = false
let setupBusy: string | null = null
let setupResults: Record<string, string> = {}
let saveSources: SaveSource[] | null = null
let savesExtra: string | null = null

/** Mirrors `pcsetup::recommended_texture` (Rust): texture detail by VRAM. */
function recommendedTexture(): string | null {
  const gb = (hardware?.vramBytes ?? 0) / 2 ** 30
  if (gb <= 0) return null
  if (gb < 7) return '2 levels down'
  if (gb < 11) return '1 level down'
  return null
}

async function refreshSetup(): Promise<void> {
  if (setupLoading) return
  setupLoading = true
  if (tab === 'Setup') renderPane()
  try {
    const [checks, saves] = await Promise.all([
      invoke<SetupCheck[]>('pc_checks', {
        config,
        texture: settingValue('texture_detail'),
      }),
      config.paths.dataDir
        ? invoke<SaveSource[]>('find_saves', { dataDir: config.paths.dataDir, extra: savesExtra })
        : Promise.resolve([] as SaveSource[]),
    ])
    setupChecks = checks
    saveSources = saves
  } catch (error) {
    setNotice(error, true)
  } finally {
    setupLoading = false
    if (tab === 'Setup') renderPane()
    updateSetupBadge()
  }
}

function updateSetupBadge(): void {
  const badge = el('nav-badge-setup')
  const problems = setupChecks.filter(c => c.status === 'bad' || c.status === 'warn').length
  if (badge) {
    badge.hidden = problems === 0
    badge.textContent = String(problems)
  }
  if (tab === 'Play') updateFactsBar()
}

async function applySetupFix(id: string): Promise<boolean> {
  setupBusy = id
  if (tab === 'Setup') renderPane()
  try {
    if (id === 'preset') {
      const texture = recommendedTexture()
      if (texture && settingValue('texture_detail') !== texture) {
        saveTitleSetting('texture_detail', texture, 'Texture Detail')
        await flushSettingWrites('Recommended settings')
      }
      setupResults[id] = 'Recommended settings applied.'
    } else if (id === 'driver') {
      await invoke<void>('open_link', { name: 'nvidia-driver' })
    } else {
      setupResults[id] = await invoke<string>('pc_fix', { config, id })
    }
    return true
  } catch (error) {
    setupResults[id] = String(error)
    return false
  } finally {
    setupBusy = null
  }
}

async function applyAllSetupFixes(): Promise<void> {
  // The driver link is not a fix: leave it to its button.
  const fixable = setupChecks.filter(c => c.fix && c.id !== 'gpu' && c.id !== 'driver')
  const made: SetupCheck[] = []
  for (const check of fixable) if (await applySetupFix(check.id)) made.push(check)
  await refreshSetup()
  const failed = fixable.filter(c => !made.includes(c))
  const reboot = made.some(c => c.reboot) ? ' Restart Windows so the pagefile / GPU scheduling changes take effect.' : ''
  if (failed.length) {
    const others = made.length ? ' The others are.' : ''
    setNotice(`Not applied: ${failed.map(c => c.title).join(', ')}. PC Setup says why.${others}${reboot}`, true)
  } else setNotice(`Recommended fixes applied.${reboot}`)
}

function renderSetupRow(check: SetupCheck): string {
  const dot = check.status === 'ok' ? 'ok' : check.status === 'info' ? 'hollow' : 'warn'
  const label = check.status === 'ok' ? 'OK' : check.status === 'bad' ? 'Fix needed' : check.status === 'warn' ? 'Recommended' : 'Info'
  const busy = setupBusy === check.id
  const result = setupResults[check.id]
  const flags = [check.admin ? 'asks for admin' : '', check.reboot ? 'needs a restart' : ''].filter(Boolean).join(' · ')
  return `
    <article class="runtime-row setup-row" data-status="${esc(check.status)}">
      <div class="runtime-info">
        <div class="runtime-title-line">
          <span class="dot ${dot}"></span>
          <h2 class="runtime-title">${esc(check.title)}</h2>
          <span class="runtime-tag setup-tag-${esc(check.status)}">${label}</span>
        </div>
        <p class="runtime-detail">${esc(check.detail)}</p>
        ${result ? `<p class="runtime-files-note">${esc(result)}</p>` : ''}
      </div>
      <div class="runtime-actions">
        ${
          check.fix
            ? `<button type="button" class="btn sm ${check.status === 'bad' ? 'primary' : ''}" data-action="setup-fix" data-fix="${esc(check.id)}"${busy || setupBusy ? ' disabled' : ''} title="${esc(flags)}">
                ${busy ? icons.refresh : icons.check}<span>${esc(busy ? 'Applying…' : check.fix)}</span>
              </button>`
            : ''
        }
        ${flags && check.fix ? `<span class="setup-flags">${esc(flags)}</span>` : ''}
      </div>
    </article>`
}

function renderSaves(): string {
  if (!config.paths.dataDir) return ''
  const list = saveSources ?? []
  const rows = list.length
    ? list
        .map(src => {
          const when = src.newest ? new Date(src.newest * 1000).toLocaleString() : 'unknown date'
          return `
            <article class="runtime-row">
              <div class="runtime-info">
                <div class="runtime-title-line">
                  <span class="dot ok"></span>
                  <h2 class="runtime-title">${esc(src.label)}</h2>
                  <span class="runtime-tag">${src.slots} save${src.slots === 1 ? '' : 's'}</span>
                </div>
                <p class="runtime-detail">${esc(src.dataDir)} · newest ${esc(when)}</p>
                ${setupResults['saves:' + src.dataDir] ? `<p class="runtime-files-note">${esc(setupResults['saves:' + src.dataDir])}</p>` : ''}
              </div>
              <div class="runtime-actions">
                <button type="button" class="btn sm primary" data-action="saves-import" data-source="${esc(src.dataDir)}"${setupBusy ? ' disabled' : ''}>
                  ${icons.download}<span>Import saves</span>
                </button>
              </div>
            </article>`
        })
        .join('')
    : `<div class="empty-state">${saveSources === null ? 'Looking for LarpCity saves…' : 'No LarpCity saves found automatically. Pick the LarpCity folder (the one with larp.exe or its data folder).'}</div>`
  return `
    <section class="runtimes-header-bar">
      <div class="runtimes-summary">
        <div class="runtimes-summary-top">
          <span class="card-title">Coming from LarpCity?</span>
        </div>
        <div class="runtimes-dir is-text"><span class="runtimes-dir-text">Bring your story saves over. Your current NEAT saves are backed up first, never deleted.</span></div>
      </div>
      <div class="runtimes-top-actions">
        <button type="button" class="btn sm" data-action="saves-browse">${icons.folder}<span>Pick folder</span></button>
      </div>
    </section>
    <section class="card" aria-label="LarpCity saves">${rows}</section>`
}

function renderSetup(): string {
  const problems = setupChecks.filter(c => c.status === 'bad' || c.status === 'warn')
  const fixable = setupChecks.filter(c => c.fix && c.id !== 'gpu' && c.id !== 'driver')
  const needsAdmin = fixable.some(c => c.admin)
  const list = setupChecks.length
    ? setupChecks.map(renderSetupRow).join('')
    : `<div class="empty-state">${setupLoading ? 'Checking your PC…' : 'Press Recheck to check your PC.'}</div>`
  return `
    <div class="runtimes-stack">
      <section class="runtimes-header-bar">
        <div class="runtimes-summary">
          <div class="runtimes-summary-top">
            <span class="card-title">PC Setup</span>
            <span class="readiness-pill">
              <span class="dot ${problems.length ? 'warn' : setupChecks.length ? 'ok' : 'hollow'}"></span>
              <span>${setupLoading ? 'Checking…' : problems.length ? `${problems.length} to look at` : setupChecks.length ? 'All good' : 'Not checked'}</span>
            </span>
          </div>
          <div class="runtimes-dir is-text"><span class="runtimes-dir-text">${needsAdmin ? 'Some fixes ask for administrator approval once. ' : ''}Nothing changes until you press a button.</span></div>
        </div>
        <div class="runtimes-top-actions">
          <button type="button" class="btn sm" data-action="setup-recheck"${setupLoading ? ' disabled' : ''}>${icons.refresh}<span>Recheck</span></button>
          <button type="button" class="btn primary" data-action="setup-apply-all"${!fixable.length || setupBusy || setupLoading ? ' disabled' : ''}>
            ${icons.check}<span>${fixable.length ? `Apply all recommended (${fixable.length})` : 'Nothing to fix'}</span>
          </button>
        </div>
      </section>
      <section class="card" aria-label="PC checks">${list}</section>
      ${renderSaves()}
    </div>`
}

function selectTab(next: Tab, focus = false): void {
  if (tab !== next) {
    tab = next
    if (notice && !notice.error) setNotice()
    renderSmtTip()
    renderPane()
    const canvas = el('canvas')
    if (canvas) canvas.scrollTop = 0
    if (tab === 'Settings' || tab === 'Play') void refreshSettings()
    if (tab === 'Runtimes' && !runtimeBusy) void refreshRuntimes()
    if (tab === 'Setup') void refreshSetup()
    if (tab === 'Journal') void refreshSessions()
    if (tab === 'Mods') void modsPage.opened()
    void trophiesPage.refresh()
  }
  if (focus) el('tab-' + next)?.focus()
}

/* ============================================================================
 * Named Actions
 * ============================================================================ */

async function runAction(name: string, triggerBtn?: HTMLButtonElement): Promise<void> {
  switch (name) {
    case 'dismiss-notice':
      setNotice()
      break
    case 'dismiss-smt-tip':
      dismissSmtTip()
      break
    case 'undo-apply':
      if (beforeApply) {
        const before = beforeApply
        await applySetup(before, 'As it was before')
        beforeApply = undefined
        setNotice('As it was before.')
      }
      break
    case 'undo-delete':
      if (deletedSetup) await storeSetups([...setups, deletedSetup])
      deletedSetup = undefined
      setNotice()
      break
    case 'setup-name':
    case 'setup-code':
      setupForm = name === 'setup-name' ? 'save' : 'code'
      pastedSetup = undefined
      drawSettingsTabContent()
      el(setupForm === 'save' ? 'setup-name' : 'setup-code')?.focus()
      break
    case 'setup-close':
      setupForm = null
      drawSettingsTabContent()
      break
    case 'setup-save': {
      const given = el<HTMLInputElement>('setup-name')?.value.trim() ?? ''
      if (!given) {
        el('setup-name')?.focus()
        break
      }
      setupForm = null
      await storeSetups([...setups.filter(setup => setup.name !== given), presentSetup(given)])
      flashSaved(`Saved · ${given}`)
      break
    }
    case 'setup-apply-code':
      if (pastedSetup) {
        const { setup } = pastedSetup
        setupForm = null
        pastedSetup = undefined
        await applySetup(setup, `Applied ${setup.name || 'the code'}.`, OWN)
      }
      break
    case 'notice-open-setup':
      selectTab('Setup')
      break
    case 'notice-open-graphics':
      settingsTab = 'graphics'
      selectTab('Settings')
      break
    case 'topbar-launch':
      if (process?.active) await stopProcess()
      else await launchProcess('play')
      break
    case 'stop-process':
      await stopProcess()
      break
    case 'rail-status':
      if (process?.active || process?.failed) selectTab('Console')
      else selectTab('Play')
      break
    case 'open-palette':
      setPaletteOpen(!paletteOpen)
      break
    case 'close-palette':
      setPaletteOpen(false)
      break
    case 'win-min':
      await getCurrentWindow().minimize()
      break
    case 'win-max':
      await getCurrentWindow().toggleMaximize()
      await syncWindowMaxState()
      break
    case 'win-close':
      await getCurrentWindow().close()
      break
    case 'palette-reset': {
      const activePreset = detectActivePreset(config.theme)
      const custom = hasCustomTokenOverrides(config.theme)
      config.theme = custom ? buildThemeForPreset(activePreset) : buildThemeForPreset('ember')
      applyThemeToDocument(config.theme)
      drawPaletteDrawer()
      updatePaletteTrigger()
      await saveConfig()
      break
    }
    case 'palette-copy': {
      const css = formatCssTokensSnippet(config.theme)
      await navigator.clipboard.writeText(css)
      if (triggerBtn) {
        const prev = triggerBtn.innerHTML
        triggerBtn.innerHTML = `${icons.check}<span>Copied</span>`
        window.clearTimeout(copyFeedbackTimer)
        copyFeedbackTimer = window.setTimeout(() => {
          triggerBtn.innerHTML = prev
        }, 1600)
      }
      break
    }
    case 'clear-search': {
      search = ''
      const inp = el<HTMLInputElement>('setting-search')
      if (inp) {
        inp.value = ''
        inp.focus()
      }
      drawSettingsTabContent()
      break
    }
    case 'toggle-modified-filter':
      onlyModified = !onlyModified
      drawSettingsTabContent()
      break
    case 'clear-console-search': {
      logSearch = ''
      const inp = el<HTMLInputElement>('console-search')
      if (inp) {
        inp.value = ''
        inp.focus()
      }
      const clr = el('console-search-clear')
      if (clr) clr.hidden = true
      appendConsoleLines(logLines, true)
      break
    }
    case 'apply-best-preset':
      applyBestPreset()
      break
    case 'apply-custom-res':
      applyCustomResolution()
      break
    case 'install-required-runtimes': {
      const ids = missingRequiredPackages().map(p => p.id)
      if (ids.length) await installRuntimeIds(ids)
      break
    }
    case 'reload-settings':
      await refreshSettings(true)
      break
    case 'reload-bindings':
      capturingBind = null
      await refreshBindings(true)
      break
    case 'reset-tab':
      await resetActiveSettingsTab()
      break
    case 'refresh-runtimes':
      await refreshRuntimes()
      break
    case 'refresh-cache-stats':
      await refreshCacheStats(true)
      break
    case 'copy-runtime-dir': {
      const dir = larpRootDir()
      if (!dir) break
      await navigator.clipboard.writeText(dir)
      setNotice('Copied runtime directory path.')
      break
    }
    case 'toggle-autoscroll': {
      autoScroll = !autoScroll
      if (triggerBtn) triggerBtn.setAttribute('aria-pressed', String(autoScroll))
      if (autoScroll) {
        const output = el('log-console')
        if (output) output.scrollTop = output.scrollHeight
        const jump = el('jump-latest')
        if (jump) jump.hidden = true
      }
      break
    }
    case 'jump-latest': {
      autoScroll = true
      const toggleBtn = el('toggle-autoscroll')
      if (toggleBtn) toggleBtn.setAttribute('aria-pressed', 'true')
      const output = el('log-console')
      if (output) output.scrollTop = output.scrollHeight
      const jump = el('jump-latest')
      if (jump) jump.hidden = true
      break
    }
    case 'copy-logs': {
      const visible = filteredLogs()
      if (!visible.length) break
      await navigator.clipboard.writeText(visible.map(formatPlainLog).join(''))
      if (triggerBtn) {
        const prev = triggerBtn.innerHTML
        triggerBtn.innerHTML = `${icons.check}<span>Copied</span>`
        window.setTimeout(() => {
          triggerBtn.innerHTML = prev
        }, 1400)
      }
      break
    }
    case 'clear-logs':
      logLines = []
      updateConsoleFilterCounts()
      appendConsoleLines([], true)
      setNotice()
      break
    case 'show-about':
      search = ''
      onlyModified = false
      settingsTab = 'game'
      if (tab === 'Settings') renderPane()
      else selectTab('Settings')
      el('about')?.scrollIntoView({ block: 'center' })
      break
    case 'open-license':
      await invoke<void>('open_license', { larpExe: config.paths.larpExe })
      break
    case 'open-notices':
      await invoke<void>('open_folder', { path: `${larpRootDir()}\\licenses` })
      break
    case 'open-logs':
      await invoke<void>('open_logs')
      break
    case 'create-problem-report': {
      if (reportCreating) break
      reportCreating = true
      if (tab === 'Console' || (tab === 'Settings' && settingsTab === 'game')) renderPane()
      try {
        const rep = await invoke<ProblemReport>('create_problem_report', {
          config,
          texture: settingValue('texture_detail'),
        })
        lastReport = rep
        setNotice(
          `Anonymized problem report created: ${rep.name} (${formatBytes(rep.size)}, ${rep.files.length} files — no saves, dumps, or private paths included).`,
          false,
          [
            { label: 'Open Reports Folder', action: 'open-reports-folder' },
            { label: 'Copy Summary', action: 'copy-report-summary' },
          ],
        )
      } catch (err) {
        setNotice(`Could not create problem report: ${String(err)}`, true)
      } finally {
        reportCreating = false
        if (tab === 'Console' || (tab === 'Settings' && settingsTab === 'game')) renderPane()
      }
      break
    }
    case 'open-reports-folder':
      await invoke<void>('open_reports_folder')
      break
    case 'copy-report-summary':
      if (lastReport?.summary) {
        await navigator.clipboard.writeText(lastReport.summary)
        setNotice('Anonymized report summary copied to clipboard.')
      }
      break
    case 'create-direct-shortcut': {
      const path = await invoke<string>('create_direct_shortcut')
      setNotice(`Desktop shortcut created: ${path}`)
      break
    }
    case 'dismiss-rebar-banner': {
      rebarBannerDismissed = true
      const host = el('rebar-banner-host')
      if (host) host.innerHTML = ''
      break
    }
    case 'load-releases': {
      if (releasesLoading) break
      releasesLoading = true
      releasesError = null
      if (tab === 'Settings' && settingsTab === 'game') drawSettingsTabContent()
      try {
        releasesList = await invoke<ReleaseEntry[]>('list_releases')
      } catch (err) {
        releasesError = String(err)
      } finally {
        releasesLoading = false
        if (tab === 'Settings' && settingsTab === 'game') drawSettingsTabContent()
      }
      break
    }
    case 'install-release': {
      const tag = triggerBtn?.dataset.releaseTag ?? ''
      const entry = releasesList?.find(r => r.tag === tag)
      if (!entry || switchingReleaseTag || updateInstalling) break
      if (
        !window.confirm(
          `Switch NEAT to ${entry.tag} (${entry.name})?\n\nYour saves, settings, and mods will be preserved, and NEAT will restart automatically once verified.`,
        )
      ) {
        break
      }
      switchingReleaseTag = entry.tag
      updateInstalling = true
      drawUpdateUi()
      if (tab === 'Settings' && settingsTab === 'game') drawSettingsTabContent()
      try {
        await invoke<UpdateInfo>('install_release', {
          larpExe: config.paths.larpExe,
          tag: entry.tag,
          assetUrl: entry.assetUrl,
          checksumsUrl: entry.checksumsUrl,
        })
      } catch (err) {
        setNotice(`Could not switch to ${entry.tag}: ${String(err)}`, true)
      } finally {
        switchingReleaseTag = null
        updateInstalling = false
        drawUpdateUi()
        if (tab === 'Settings' && settingsTab === 'game') drawSettingsTabContent()
      }
      break
    }
    case 'setup-recheck':
      setupResults = {}
      await refreshSetup()
      break
    case 'setup-fix': {
      const id = triggerBtn?.dataset.fix ?? ''
      if (id) {
        await applySetupFix(id)
        await refreshSetup()
      }
      break
    }
    case 'setup-apply-all':
      await applyAllSetupFixes()
      break
    case 'saves-browse': {
      const chosen = await open({ title: 'Select your LarpCity folder', directory: true, multiple: false })
      if (typeof chosen === 'string') {
        savesExtra = chosen
        await refreshSetup()
        if (!(saveSources ?? []).length) setNotice('No saves found in that folder (looked for data\\7952987A\\saves).', true)
      }
      break
    }
    case 'saves-import': {
      const source = triggerBtn?.dataset.source ?? ''
      if (source && config.paths.dataDir) {
        setupBusy = 'saves'
        renderPane()
        try {
          setupResults['saves:' + source] = await invoke<string>('import_saves', { source, dataDir: config.paths.dataDir })
        } catch (error) {
          setupResults['saves:' + source] = String(error)
        } finally {
          setupBusy = null
          renderPane()
        }
      }
      break
    }
    case 'check-update':
      await checkForUpdates(true)
      break
    case 'install-update':
      await installUpdate()
      break
    case 'dismiss-update':
      updateDismissed = true
      drawUpdateUi()
      break
    default:
      await modsPage.action(name)
  }
}

/* ============================================================================
 * Auto-Updater (GitHub Releases)
 * ============================================================================ */

const AUTO_UPDATE_KEY = 'whiskey.autoUpdate'

function autoUpdateEnabled(): boolean {
  try {
    return localStorage.getItem(AUTO_UPDATE_KEY) === '1'
  } catch {
    return false
  }
}

function drawUpdateUi(): void {
  const version = boot.appVersion
  const railBtn = el<HTMLButtonElement>('rail-update-btn')
  if (railBtn) {
    railBtn.disabled = !boot.updatesEnabled || updateChecking || updateInstalling
    railBtn.classList.toggle('has-update', Boolean(updateInfo?.updateAvailable))
    if (!boot.updatesEnabled) {
      railBtn.title = 'No release repository configured'
      railBtn.innerHTML = `<span class="rail-update-ver">v${esc(version)}</span><span class="rail-update-label">Local build</span>`
    } else if (updateInstalling) {
      railBtn.innerHTML = `<span class="dot live"></span><span class="rail-update-label">Updating…</span>`
    } else if (updateChecking) {
      railBtn.innerHTML = `<span class="rail-update-ver">v${esc(version)}</span><span class="rail-update-label">Checking…</span>`
    } else if (updateInfo?.updateAvailable) {
      railBtn.innerHTML = `<span class="dot live"></span><span class="rail-update-label">${updateInfo.repair ? 'Install again' : `Update v${esc(updateInfo.latestVersion)}`}</span>`
      railBtn.title = updateInfo.repair
        ? "NEAT's native program is missing — click to install this version again"
        : `NEAT v${updateInfo.latestVersion} is available — click to install`
    } else {
      railBtn.innerHTML = `<span class="rail-update-ver">v${esc(version)}</span><span class="rail-update-label">Check updates</span>`
      railBtn.title = `NEAT v${version} — check for updates (GitHub)`
    }
  }

  const banner = el('update-banner')
  if (!banner) return
  const show = updateInstalling || (Boolean(updateInfo?.updateAvailable) && !updateDismissed)
  banner.hidden = !show
  if (!show) return

  if (updateInstalling) {
    const p = updateProgress
    const msg = p?.message || 'Preparing update…'
    const hasTotal = p?.total != null && p.total > 0
    const pct = hasTotal ? Math.min(100, Math.round((p!.bytes / p!.total!) * 100)) : null
    const detail =
      p?.stage === 'downloading' && hasTotal
        ? `${formatBytes(p.bytes)} / ${formatBytes(p.total!)} (${pct}%)`
        : p?.stage === 'downloading' && p.bytes > 0
          ? formatBytes(p.bytes)
          : ''
    banner.innerHTML = `
      <div class="update-banner-head">
        <div class="update-banner-copy">
          <strong>${esc(msg)}</strong>
          ${detail ? `<small>${esc(detail)}</small>` : ''}
        </div>
      </div>
      <div class="update-banner-track${pct == null ? ' indeterminate' : ''}">
        <div class="update-banner-fill" style="width:${pct ?? 35}%"></div>
      </div>`
    return
  }

  if (updateInfo?.updateAvailable) {
    const sizeText = updateInfo.assetSize ? ` · ${formatBytes(updateInfo.assetSize)}` : ''
    const busy = isBusyProcess() || runtimeBusy
    banner.innerHTML = `
      <div class="update-banner-head">
        <div class="update-banner-copy">
          <strong>${updateInfo.repair ? "NEAT's native program is missing" : `NEAT v${esc(updateInfo.latestVersion)} is available`}</strong>
          <small>${updateInfo.repair ? 'Without it Play starts the older compatibility layer. Install this version again: ' : ''}Installed v${esc(updateInfo.currentVersion)}${esc(sizeText)} · Verified with SHA-256 from ${esc(updateInfo.source ?? 'GitHub')}</small>
        </div>
        <div class="update-banner-actions">
          <button type="button" class="btn sm ghost" data-action="dismiss-update">Later</button>
          <button type="button" class="btn sm primary" data-action="install-update"${busy ? ' disabled' : ''}>
            <span>${updateInfo.repair ? 'Install again' : 'Update'} &amp; Restart</span>
          </button>
        </div>
      </div>`
  }
}

async function checkForUpdates(manual: boolean): Promise<void> {
  if (!boot.updatesEnabled || updateChecking || updateInstalling) return
  if (manual && updateInfo?.updateAvailable && updateDismissed) {
    updateDismissed = false
    drawUpdateUi()
    return
  }
  updateChecking = true
  drawUpdateUi()
  try {
    const info = await invoke<UpdateInfo>('check_update')
    updateInfo = info
    if (info.updateAvailable) {
      updateDismissed = false
      if (!manual && !info.repair && autoUpdateEnabled() && !isBusyProcess() && !runtimeBusy &&
          !setupBusy && !savingCount && !Object.keys(pendingSettingWrites).length &&
          tab === 'Play' && !paletteOpen) {
        await installUpdate()
      }
    } else if (manual) {
      setNotice(`NEAT v${info.currentVersion} is up to date.`)
    }
  } catch (error) {
    if (manual) setNotice(error, true)
  } finally {
    updateChecking = false
    drawUpdateUi()
  }
}

async function installUpdate(): Promise<void> {
  if (updateInstalling) return
  if (isBusyProcess()) {
    setNotice('Stop the game before installing an update.', true)
    return
  }
  if (runtimeBusy) {
    setNotice('Wait for runtime installation to finish before updating.', true)
    return
  }
  updateInstalling = true
  updateDismissed = false
  updateProgress = { stage: 'checking', message: 'Starting update…', bytes: 0, total: null }
  updateChrome()
  try {
    await invoke<UpdateInfo>('install_update', { larpExe: config.paths.larpExe })
  } catch (error) {
    updateInstalling = false
    updateProgress = undefined
    setNotice(error, true)
    updateChrome()
  }
}

/* ============================================================================
 * Event Delegation & Keyboard Navigation
 * ============================================================================ */

function wireEvents(): void {
  app.addEventListener('click', async event => {
    const target = event.target as HTMLElement

    if (target.id === 'drawer-backdrop') {
      setPaletteOpen(false)
      return
    }

    const button = target.closest<HTMLButtonElement>('button')
    if (!button) return

    try {
      if (button.dataset.scene) {
        const id = button.dataset.scene as SceneId
        setScene(id)
        for (const b of document.querySelectorAll<HTMLButtonElement>('[data-scene]')) {
          b.setAttribute('aria-pressed', String(b.dataset.scene === id))
        }
        return
      } else if (button.dataset.uiScale) {
        writeUiScale(button.dataset.uiScale)
        for (const b of document.querySelectorAll<HTMLButtonElement>('[data-ui-scale]')) {
          b.setAttribute('aria-pressed', String(b.dataset.uiScale === button.dataset.uiScale))
        }
        await applyUiScale()
        return
      } else if (button.dataset.kbCancel) {
        capturingBind = null
        drawSettingsTabContent()
        return
      } else if (button.dataset.kbBindEsc) {
        commitCapturedKey('Esc')
        return
      } else if (button.dataset.kbCapture) {
        const action = button.dataset.kbCapture
        const index = button.dataset.kbIndex !== undefined ? Number.parseInt(button.dataset.kbIndex, 10) : null
        capturingBind = { action, index: Number.isNaN(index as number) ? null : index }
        drawSettingsTabContent()
        return
      } else if (button.dataset.kbRemove && button.dataset.kbIndex !== undefined && bindingsState) {
        const action = button.dataset.kbRemove
        const idx = Number.parseInt(button.dataset.kbIndex, 10)
        const list = [...(bindingsState.keys[action] ?? [])]
        if (idx >= 0 && idx < list.length) {
          list.splice(idx, 1)
          bindingsState.keys[action] = list
          drawSettingsTabContent()
          void persistBindings('Keybind removed')
        }
        return
      } else if (button.dataset.kbSprint && bindingsState) {
        bindingsState.sprintMode = button.dataset.kbSprint as SprintMode
        drawSettingsTabContent()
        void persistBindings('Sprint mode saved')
        return
      } else if (button.dataset.kbPrompts && bindingsState) {
        bindingsState.prompts = button.dataset.kbPrompts as PromptStyle
        drawSettingsTabContent()
        void persistBindings('Button prompts saved')
        return
      } else if (button.dataset.kbAutocenter && bindingsState) {
        bindingsState.vehicleAutoCenter = button.dataset.kbAutocenter as AutoCenterMode
        drawSettingsTabContent()
        void persistBindings('Vehicle auto-center saved')
        return
      } else if (button.dataset.jumpSettings) {
        capturingBind = null
        search = ''
        onlyModified = false
        settingsTab = button.dataset.jumpSettings as SettingsTab
        selectTab('Settings')
      } else if (button.dataset.jumpSettingsTab) {
        capturingBind = null
        search = ''
        onlyModified = false
        const inp = el<HTMLInputElement>('setting-search')
        if (inp) inp.value = ''
        settingsTab = button.dataset.jumpSettingsTab as SettingsTab
        drawSettingsTabContent()
        const canvas = el('canvas')
        if (canvas) canvas.scrollTop = 0
      } else if (button.dataset.tab) {
        capturingBind = null
        selectTab(button.dataset.tab as Tab)
      } else if (button.dataset.settingsTab) {
        capturingBind = null
        search = ''
        onlyModified = false
        const inp = el<HTMLInputElement>('setting-search')
        if (inp) inp.value = ''
        settingsTab = button.dataset.settingsTab as SettingsTab
        drawSettingsTabContent()
        const canvas = el('canvas')
        if (canvas) canvas.scrollTop = 0
      } else if (button.dataset.action) {
        await runAction(button.dataset.action, button)
      } else if (trophiesPage.click(button) || (await modsPage.click(button))) {
        return
      } else if (button.dataset.clearCache) {
        await clearCacheScope(button.dataset.clearCache as CacheScope)
      } else if (button.dataset.link) {
        await invoke<void>('open_link', { name: button.dataset.link })
      } else if (button.dataset.pick) {
        await pickPath(button.dataset.pick as ShownPath)
      } else if (button.dataset.clearPath) {
        await changePath(button.dataset.clearPath as ShownPath, '')
      } else if (button.dataset.process) {
        await launchProcess(button.dataset.process as ProcessKind)
      } else if (button.dataset.runtime) {
        await runRuntimeAction(button.dataset.runtime, button.dataset.package)
      } else if (button.dataset.openRuntimeFolder !== undefined) {
        await openRuntimeFolder(button.dataset.openRuntimeFolder)
      } else if (button.dataset.openPath) {
        await openConfiguredPath(button.dataset.openPath as ShownPath)
      } else if (button.dataset.segKind && button.dataset.segKey && button.dataset.segValue !== undefined) {
        const kind = button.dataset.segKind
        const key = button.dataset.segKey
        const val = button.dataset.segValue
        if (kind === 'setting') {
          saveTitleSetting(key, val)
          refreshSettingsViewPreservingFocus()
        } else {
          setLaunchOptionValue(key as keyof LaunchOptions, val)
        }
      } else if (button.dataset.revertKind && button.dataset.revertKey) {
        const kind = button.dataset.revertKind
        const key = button.dataset.revertKey
        if (kind === 'setting') {
          saveTitleSetting(key, defaultTitleValue(key))
          refreshSettingsViewPreservingFocus()
        } else {
          if (key === 'resolution') resetCustomResDraft()
          const defVal = boot.defaultLaunch[key as keyof LaunchOptions]
          setLaunchOptionValue(key as keyof LaunchOptions, defVal)
        }
      } else if (button.dataset.session) {
        chosenSession = Number(button.dataset.session)
        renderPane()
        el('canvas')?.scrollTo({ top: 0 })
      } else if (button.dataset.advice) {
        await applyAdvice(Number(button.dataset.advice))
      } else if (button.dataset.setup) {
        const setup = setups[Number(button.dataset.setup)]
        const count = setupChanges(setup).length
        if (count) await applySetup(setup, `${setup.name}: ${count} ${count === 1 ? 'setting' : 'settings'} changed.`)
      } else if (button.dataset.setupCopy) {
        const setup = setups[Number(button.dataset.setupCopy)]
        await navigator.clipboard.writeText(await toCode(setup))
        setNotice(`Copied ${setup.name} as a code. Whoever has NEAT can paste it under Your setups.`)
      } else if (button.dataset.setupDelete) {
        deletedSetup = setups[Number(button.dataset.setupDelete)]
        await storeSetups(setups.filter(setup => setup !== deletedSetup))
        setNotice(`Deleted ${deletedSetup.name}.`, false, [{ label: 'Undo', action: 'undo-delete' }])
      } else if (button.dataset.qualityPreset) {
        await applyQualityPreset(button.dataset.qualityPreset as QualityPresetId)
      } else if (button.dataset.qualityGroup) {
        qualityGroupFilter = button.dataset.qualityGroup
        drawSettingsTabContent()
        const canvas = el('canvas')
        if (canvas) canvas.scrollTop = 0
      } else if (button.dataset.logFilter) {
        logFilter = button.dataset.logFilter as LogFilter
        for (const b of document.querySelectorAll<HTMLButtonElement>('[data-log-filter]')) {
          b.setAttribute('aria-pressed', String(b.dataset.logFilter === logFilter))
        }
        appendConsoleLines(logLines, true)
      } else if (button.dataset.preset) {
        const nextPreset = button.dataset.preset as PresetId
        config.theme = buildThemeForPreset(nextPreset)
        applyThemeToDocument(config.theme)
        drawPaletteDrawer()
        updatePaletteTrigger()
        await saveConfig()
      }
    } catch (error) {
      setNotice(error, true)
    }
  })

  app.addEventListener('change', event => {
    const target = event.target as HTMLInputElement | HTMLSelectElement
    if (target instanceof HTMLInputElement && target.id === 'auto-update') {
      try {
        localStorage.setItem(AUTO_UPDATE_KEY, target.checked ? '1' : '0')
      } catch {
        target.checked = autoUpdateEnabled()
        setNotice('Could not save the automatic update preference.', true)
      }
    } else if (target instanceof HTMLInputElement && target.id === 'couch-mode') {
      allowCouch(target.checked)
    } else if (target instanceof HTMLInputElement && modsPage.changed(target)) {
      return
    } else if (target.dataset.path) {
      void changePath(target.dataset.path as ShownPath, target.value.trim())
    } else if (target.dataset.renderScale !== undefined) {
      saveTitleSetting('upscaler_mode', modeOfPercent(Number(target.value)))
      refreshSettingsViewPreservingFocus()
    } else if (target.dataset.customFps !== undefined) {
      const raw = target.value.trim()
      if (!raw) {
        saveTitleSetting('frame_rate', 'default')
        refreshSettingsViewPreservingFocus()
      } else {
        const n = Number.parseInt(raw, 10)
        if (Number.isFinite(n) && String(n) === raw && n >= 10 && n <= 1000) {
          saveTitleSetting('frame_rate', String(n))
          refreshSettingsViewPreservingFocus()
        } else {
          setNotice('FPS cap must be a whole number from 10 to 1000.', true)
          refreshSettingsViewPreservingFocus()
        }
      }
    } else if (target.dataset.setting) {
      saveTitleSetting(target.dataset.setting, target.value)
      refreshSettingsViewPreservingFocus()
    } else if (target.dataset.option) {
      handleLaunchInput(target, target.dataset.option as keyof LaunchOptions)
    } else if (target.dataset.kbBool && bindingsState) {
      const key = target.dataset.kbBool as
        | 'nativeAim'
        | 'invertY'
        | 'menuMouse'
        | 'keyboardDriving'
        | 'nativeActions'
        | 'wheelWeaponSwitch'
      bindingsState[key] = (target as HTMLInputElement).checked
      void persistBindings('Saved')
    } else if (target.dataset.kbNum && bindingsState) {
      const key = target.dataset.kbNum as 'aimSensitivity' | 'sensitivity'
      const parsed = Number.parseFloat(target.value)
      if (Number.isFinite(parsed) && parsed > 0) {
        bindingsState[key] =
          key === 'aimSensitivity'
            ? Math.min(0.05, Math.max(0.00005, parsed))
            : Math.min(5, Math.max(0.005, parsed))
        drawSettingsTabContent()
        void persistBindings('Sensitivity saved')
      } else {
        target.value = String(bindingsState[key])
      }
    } else if (target.dataset.swatchHex) {
      const token = target.dataset.swatchHex
      if (!isValidHex(target.value)) {
        const resolved = resolveEffectiveTokens(config.theme)
        target.value = resolved[token]
        target.removeAttribute('aria-invalid')
      }
    }
  })

  app.addEventListener('input', event => {
    const target = event.target as HTMLInputElement

    if (target.dataset.customRes === 'w' || target.dataset.customRes === 'h') {
      if (target.dataset.customRes === 'w') customResDraftW = target.value
      else customResDraftH = target.value
      if (customResError) {
        customResError = ''
        target.closest('.custom-res-inline')?.querySelector('.custom-res-error')?.remove()
      }
      return
    }
    if (target.id === 'setup-code') {
      void readPastedCode(target.value)
    } else if (target.id === 'setting-search') {
      search = target.value
      const kbd = target.parentElement?.querySelector<HTMLElement>('.search-key')
      if (kbd) kbd.hidden = Boolean(search)
      drawSettingsTabContent()
    } else if (target.id === 'console-search') {
      logSearch = target.value
      const clr = el('console-search-clear')
      if (clr) clr.hidden = !logSearch
      appendConsoleLines(logLines, true)
    } else if (target.dataset.renderScale !== undefined) {
      previewRenderScale(target)
    } else if (target.dataset.slider) {
      const key = target.dataset.slider
      const step = sliderSteps(key)[Number.parseInt(target.value, 10)] ?? 'default'
      // (Only where the program itself has the default: the game's own gamma may be another than the console's.)
      const isDefault = !!definitions.get(key)?.defaultDetail && step === defaultChoice(key)
      saveTitleSetting(key, isDefault ? 'default' : step, undefined, 180)
      syncSliderInPlace(key)
    } else if (target.dataset.kbRange && bindingsState) {
      const key = target.dataset.kbRange as 'aimSensitivity' | 'sensitivity'
      const parsed = Number.parseFloat(target.value)
      if (Number.isFinite(parsed) && parsed > 0) {
        bindingsState[key] = parsed
        const min = Number.parseFloat(target.min)
        const max = Number.parseFloat(target.max)
        const pct = Math.max(0, Math.min(100, ((parsed - min) / (max - min)) * 100))
        target.style.setProperty('--fill', `${pct}%`)
        const numInput = document.querySelector<HTMLInputElement>(`input[data-kb-num="${key}"]`)
        if (numInput) numInput.value = String(parsed)
        scheduleBindingsSave('Sensitivity saved')
      }
    } else if (target.dataset.swatchPicker) {
      const key = target.dataset.swatchPicker
      const isCore = CORE_TOKEN_KEYS.includes(key as (typeof CORE_TOKEN_KEYS)[number])
      applyTokenColorChange(key, target.value, isCore)
    } else if (target.dataset.swatchHex) {
      const key = target.dataset.swatchHex
      if (isValidHex(target.value)) {
        const isCore = CORE_TOKEN_KEYS.includes(key as (typeof CORE_TOKEN_KEYS)[number])
        applyTokenColorChange(key, target.value, isCore)
      } else {
        target.setAttribute('aria-invalid', 'true')
      }
    }
  })

  app.addEventListener(
    'pointermove',
    event => {
      const target = event.target as HTMLElement
      const curve = target.closest<HTMLElement>('.journal-curve')
      const shown = curve && sessions.find(one => String(one.began) === curve.dataset.curve)
      if (curve && shown) hoverCurve(curve, shown, event.clientX)
      const street = target.closest<HTMLElement>('.af-preview')
      if (street) {
        const box = street.getBoundingClientRect()
        updatePreview(Math.min(1, Math.max(0, (event.clientX - box.left) / box.width)))
      }
    },
    { passive: true },
  )
  app.addEventListener('pointerout', event => {
    const curve = (event.target as HTMLElement).closest<HTMLElement>('.journal-curve')
    const shown = curve && sessions.find(one => String(one.began) === curve.dataset.curve)
    if (curve && shown && !curve.contains(event.relatedTarget as Node | null)) hoverCurve(curve, shown, null)
  })

  app.addEventListener(
    'toggle',
    event => {
      const target = event.target as HTMLElement
      if (target.id === 'palette-tokens-disclosure') {
        tokensOpen = (target as HTMLDetailsElement).open
      } else if (target instanceof HTMLDetailsElement && target.dataset.fold) {
        if (target.open) openFolds.add(target.dataset.fold)
        else openFolds.delete(target.dataset.fold)
      }
    },
    true,
  )

  document.addEventListener(
    'keydown',
    event => {
      if (
        event.key === 'Enter' &&
        event.target instanceof HTMLInputElement &&
        (event.target.dataset.customRes === 'w' || event.target.dataset.customRes === 'h')
      ) {
        event.preventDefault()
        applyCustomResolution()
        return
      }
      if (capturingBind) {
        event.preventDefault()
        event.stopPropagation()
        if (event.key === 'Escape') {
          capturingBind = null
          drawSettingsTabContent()
          return
        }
        const token = domKeyToToken(event)
        if (token) commitCapturedKey(token)
        return
      }
      if (event.key === 'Escape' && paletteOpen) {
        event.preventDefault()
        setPaletteOpen(false)
        return
      }
      if (event.key === 'Escape' && document.activeElement instanceof HTMLInputElement) {
        if (document.activeElement.id === 'setting-search' && search) {
          event.preventDefault()
          search = ''
          document.activeElement.value = ''
          drawSettingsTabContent()
          return
        }
        if (document.activeElement.id === 'console-search' && logSearch) {
          event.preventDefault()
          logSearch = ''
          document.activeElement.value = ''
          const clr = el('console-search-clear')
          if (clr) clr.hidden = true
          appendConsoleLines(logLines, true)
          return
        }
      }

    if (event.key === 'Enter' && document.activeElement?.id === 'setup-name') {
      event.preventDefault()
      void runAction('setup-save').catch(error => setNotice(error, true))
      return
    }

    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k') {
      event.preventDefault()
      if (tab !== 'Settings') selectTab('Settings')
      const inp = el<HTMLInputElement>('setting-search')
      inp?.focus()
      inp?.select()
      return
    }

    if (!(event.target instanceof HTMLElement) || !event.target.closest('.rail-nav[role="tablist"]')) return
    const tabIds = TABS.map(t => t.id)
    const index = tabIds.indexOf(tab)
    switch (event.key) {
      case 'ArrowUp':
      case 'ArrowLeft':
        selectTab(tabIds[(index + tabIds.length - 1) % tabIds.length], true)
        break
      case 'ArrowDown':
      case 'ArrowRight':
        selectTab(tabIds[(index + 1) % tabIds.length], true)
        break
      case 'Home':
        selectTab(tabIds[0], true)
        break
      case 'End':
        selectTab(tabIds[tabIds.length - 1], true)
        break
      default:
        return
    }
    event.preventDefault()
  }, true)

  document.addEventListener(
    'mousedown',
    event => {
      if (!capturingBind) return
      const target = event.target as HTMLElement | null
      if (target?.closest('[data-kb-cancel], [data-kb-bind-esc]')) return
      event.preventDefault()
      event.stopPropagation()
      const token = mouseButtonToToken(event.button)
      if (token) commitCapturedKey(token)
    },
    true,
  )

  document.addEventListener(
    'contextmenu',
    event => {
      if (capturingBind) {
        event.preventDefault()
      }
    },
    true,
  )

  document.addEventListener(
    'wheel',
    event => {
      if (!capturingBind || event.deltaY === 0) return
      event.preventDefault()
      event.stopPropagation()
      commitCapturedKey(event.deltaY < 0 ? 'WheelUp' : 'WheelDown')
    },
    { capture: true, passive: false },
  )

  window.addEventListener('focus', () => {
    void refreshSettings()
    void refreshBindings()
    void modsPage.focused()
    void trophiesPage.refresh()
  })

  let turn = 0
  window.setInterval(() => {
    // (Behind another window every ten seconds will do, and it reads at once when it comes to the front.)
    turn = (turn + 1) % 4
    if (document.hidden || (turn && !document.hasFocus())) return
    if (tab === 'Settings' || tab === 'Play') void refreshSettings()
    if (tab === 'Settings' && settingsTab === 'keybinds') void refreshBindings()
    void trophiesPage.refresh()
  }, 2500)

  window.setInterval(() => {
    if (!process?.active || !telemetry.startedAt) return
    updateTopbarLiveChip()
    updateHeroLiveReadout()
    updateShaderDrawer()
    updateLaunchButtons()
    const statusText = el('rail-status-text')
    if (statusText && process.kind === 'play') {
      statusText.textContent = `Running · ${formatDuration(Date.now() - telemetry.startedAt)}`
    }
  }, 1000)
}

/* ============================================================================
 * Shell Bootstrap
 * ============================================================================ */

/* ============================================================================
 * UI Scale: the whole page zooms with the window (like a console launcher), so a
 * maximized window on a big screen gets bigger type and controls instead of empty
 * space. Design size 1040x700 = 100 %. A fixed scale can be picked in Appearance.
 * ============================================================================ */

const UI_SCALE_KEY = 'whiskey.uiScale'
const UI_SCALE_CHOICES: [string, string][] = [
  ['auto', 'Auto'],
  ['0.9', '90%'],
  ['1', '100%'],
  ['1.15', '115%'],
  ['1.3', '130%'],
]
let appliedZoom = 0

function readUiScale(): string {
  try {
    const value = localStorage.getItem(UI_SCALE_KEY)
    return value && UI_SCALE_CHOICES.some(([v]) => v === value) ? value : 'auto'
  } catch {
    return 'auto'
  }
}

function writeUiScale(value: string): void {
  try {
    localStorage.setItem(UI_SCALE_KEY, value)
  } catch {
    // storage unavailable: the choice lasts for this session only
  }
}

async function autoUiZoom(): Promise<number> {
  try {
    const win = getCurrentWindow()
    const [size, factor] = await Promise.all([win.innerSize(), win.scaleFactor()])
    const fit = Math.min(size.width / factor / 1040, size.height / factor / 700)
    return Math.min(1.5, Math.max(0.85, Math.round(fit * 20) / 20))
  } catch {
    return 1
  }
}

async function applyUiScale(): Promise<void> {
  const pref = readUiScale()
  const zoom = pref === 'auto' ? await autoUiZoom() : Number(pref)
  if (!Number.isFinite(zoom) || Math.abs(zoom - appliedZoom) < 0.001) return
  appliedZoom = zoom
  try {
    await getCurrentWebview().setZoom(zoom)
  } catch {
    // outside Tauri (vite dev in a browser): CSS zoom is close enough
    document.documentElement.style.zoom = String(zoom)
  }
}

function renderSceneControl(): string {
  const current = readScene()
  return `<div class="segmented" role="radiogroup" aria-label="Backdrop">${SCENES.map(
    ({ id, label }) =>
      `<button type="button" class="seg-btn" data-scene="${id}" aria-pressed="${id === current}">${label}</button>`,
  ).join('')}</div>`
}

function renderUiScaleControl(): string {
  const current = readUiScale()
  return `<div class="segmented" role="radiogroup" aria-label="Interface size">${UI_SCALE_CHOICES.map(
    ([value, label]) =>
      `<button type="button" class="seg-btn" data-ui-scale="${value}" aria-pressed="${value === current}">${label}</button>`,
  ).join('')}</div>`
}

async function syncWindowMaxState(): Promise<void> {
  try {
    const maximized = await getCurrentWindow().isMaximized()
    const frame = el('app-frame')
    if (frame) frame.classList.toggle('is-maximized', maximized)
    const btn = el<HTMLButtonElement>('win-max-btn')
    if (btn) {
      btn.innerHTML = maximized ? icons.winRestore : icons.winMax
      btn.setAttribute('aria-label', maximized ? 'Restore window' : 'Maximize window')
      btn.title = maximized ? 'Restore' : 'Maximize'
    }
  } catch {
    // Ignore when running outside Tauri window context
  }
}

function mountShell(): void {
  app.innerHTML = `
    <div class="app-frame" id="app-frame" data-view="${tab}">
      <div class="scene" id="scene" aria-hidden="true"></div>
      <div class="scene-shade" aria-hidden="true"></div>

      <header class="appbar" data-tauri-drag-region>
        <div class="brand" data-tauri-drag-region aria-label="NEAT">
          <span class="brand-squircle" aria-hidden="true">
            <svg class="brand-mark" viewBox="0 0 28 28" fill="none" aria-hidden="true">
              <path d="M14 3.25A10.75 10.75 0 1 0 24.75 14" stroke="currentColor" stroke-width="2" stroke-linecap="round" opacity="0.9"/>
              <path d="M24.2 3.8L14 14" stroke="var(--accent)" stroke-width="2.1" stroke-linecap="round"/>
              <path d="M19.4 3.4L14 14" stroke="var(--accent)" stroke-width="1.25" stroke-linecap="round" opacity="0.55"/>
              <path d="M24.6 8.6L14 14" stroke="var(--accent)" stroke-width="1.25" stroke-linecap="round" opacity="0.55"/>
              <circle cx="14" cy="14" r="2.8" fill="var(--accent)"/>
            </svg>
          </span>
          <span class="brand-name" data-tauri-drag-region>NEAT</span>
        </div>
        <nav class="rail-nav appnav" role="tablist" aria-orientation="horizontal" aria-label="Primary views">
          ${TABS.map(
            item => `
            <button type="button" class="nav-item" id="tab-${item.id}" role="tab"
              data-tab="${item.id}" aria-controls="pane" aria-selected="${item.id === tab}">
              <span class="nav-label">${item.label}</span>
              ${item.id === 'Runtimes' ? '<span class="nav-pill" id="nav-badge-runtimes" hidden>0</span>' : ''}
              ${item.id === 'Setup' ? '<span class="nav-pill" id="nav-badge-setup" hidden>0</span>' : ''}
              ${item.id === 'Console' ? '<span class="dot live" id="nav-dot-console" hidden></span>' : ''}
            </button>`,
          ).join('')}
        </nav>
        <div class="appbar-end" data-tauri-drag-region>
          <button type="button" class="rail-update-btn" id="rail-update-btn" data-action="check-update" title="Check for updates (GitHub)">
            <span class="rail-update-ver"></span>
            <span class="rail-update-label">Check updates</span>
          </button>
          <div class="win-controls" aria-label="Window controls">
            <button type="button" class="win-btn" data-action="win-min" title="Minimize" aria-label="Minimize window">${icons.winMin}</button>
            <button type="button" class="win-btn" id="win-max-btn" data-action="win-max" title="Maximize" aria-label="Maximize window">${icons.winMax}</button>
            <button type="button" class="win-btn close" data-action="win-close" title="Close" aria-label="Close window">${icons.winClose}</button>
          </div>
        </div>
      </header>

      <div class="workspace">
        <header class="page-head">
          <div>
            <h1 class="page-title" id="topbar-title">Home</h1>
            <p class="page-meta" id="topbar-meta"></p>
          </div>
          <button type="button" class="btn primary btn-launch" id="topbar-launch" data-action="topbar-launch" disabled>
            ${icons.play}<span>Play</span>
          </button>
        </header>
        <main class="canvas" id="canvas">
          <div class="canvas-inner">
            <div class="update-banner" id="update-banner" role="region" aria-label="NEAT update" hidden></div>
            <div class="notice" id="notice" role="status" hidden></div>
            <div class="notice" id="smt-tip" role="status" hidden></div>
            <div id="pane" role="tabpanel"></div>
          </div>
        </main>
        <footer class="actionbar">
          <button type="button" class="foot-status" data-action="rail-status" title="Show details">
            <span class="dot" id="rail-status-dot"></span>
            <span class="rail-status-text" id="rail-status-text" aria-live="polite">Initializing…</span>
            <span class="live-chip" id="topbar-live-chip" hidden>
              <span class="dot live"></span>
              <span class="live-chip-label" id="topbar-live-label"></span>
            </span>
          </button>
          <p class="foundation-credit" title="NEAT is based on Whiskey by frizzynero; credit goes to Skuza and Vodka for the foundation">
            <button type="button" class="creator-tag" data-link="fork-github" title="Open NEAT on GitHub">NEAT on GitHub ↗</button>
            <button type="button" class="creator-tag" data-action="show-about" title="Version, license and credits">About</button>
            <span>based on Whiskey by frizzynero; credit goes to Skuza and Vodka for the foundation</span>
          </p>
          ${couchHints()}
        </footer>
      </div>
    </div>

    <div class="drawer-backdrop" id="drawer-backdrop"></div>
    <aside class="palette-drawer" id="palette-drawer" role="dialog" aria-label="Palette Studio" aria-hidden="true">
      <div class="drawer-head">
        <span class="drawer-head-title">${icons.palette}<span>Palette Studio</span></span>
        <button type="button" class="btn sm icon-only ghost" data-action="close-palette" aria-label="Close Palette Studio">${icons.close}</button>
      </div>
      <div class="drawer-body" id="palette-drawer-body"></div>
      <div class="drawer-foot">
        <button type="button" class="btn sm" id="palette-reset-btn" data-action="palette-reset">Reset</button>
        <button type="button" class="btn sm primary" data-action="palette-copy">${icons.copy}<span>Copy CSS Tokens</span></button>
      </div>
    </aside>`
  const scene = el('scene')
  if (scene) mountScene(scene)
}

async function main(): Promise<void> {
  mountShell()
  boot = await invoke<Bootstrap>('bootstrap')
  config = boot.config
  definitions = new Map(boot.definitions.map(def => [def.key, def]))

  await Promise.all([
    listen<ProcessStatus>('process-status', ({ payload }) => {
      const wasActive = !!process?.active
      process = payload
      if (process.active && !wasActive) resetLiveMetrics(process.kind)
      if (!process.active) {
        stopping = false
        telemetry.startedAt = null
        if (process.failed && process.message) {
          const refined = refineFailureNotice(process.message)
          setNotice(refined.text, true, refined.actions)
        } else {
          setNotice(process.message, process.failed)
        }
        void refreshSlowStart()
        if (process.kind === 'play') {
          void refreshSettings()
          void refreshBindings()
          void refreshSessions()
        }
        if (process.kind === 'shaders' || process.kind === 'pipelines') {
          cacheStats = null
          if (tab === 'Settings' && settingsTab === 'game') void refreshCacheStats(false)
        }
      }
      updateChrome()
    }),
    listen<LogLine[]>('process-log', ({ payload }) => {
      const ts = formatTimestamp()
      const currentKind = process?.kind
      const stamped: StoredLogLine[] = payload.map(line => {
        ingestLogMetrics(line)
        const looksShader =
          currentKind === 'shaders' ||
          currentKind === 'pipelines' ||
          /^(?:PROGRESS |programs\s+\d+|containers\s+\d+|DXIL\s+|replaced\s+\d+|COMPILE_LIMIT )/i.test(line.text.trim())
        return {
          ...line,
          category: looksShader ? 'shaders' : 'game',
          timestamp: ts,
        }
      })
      logLines.push(...stamped)
      if (logLines.length > MAX_LOG_LINES) {
        logLines.splice(0, logLines.length - MAX_LOG_LINES)
      }
      updateConsoleFilterCounts()
      if (tab === 'Console') appendConsoleLines(stamped)
    }),
    listen<RuntimeProgress>('runtime-progress', ({ payload }) => {
      runtimeProgress = payload
      updateTopbarLiveChip()
      if (tab === 'Runtimes') drawRuntimeProgress()
    }),
    listen<UpdateProgress>('update-progress', ({ payload }) => {
      updateProgress = payload
      drawUpdateUi()
    }),
  ])

  applyThemeToDocument(config.theme)
  wireEvents()
  renderPane()
  void syncWindowMaxState()
  void applyUiScale()
  window.addEventListener('resize', () => {
    void syncWindowMaxState()
    void applyUiScale()
    updatePreview()
  })
  startCouch({
    page: by => {
      const ids = TABS.map(t => t.id)
      selectTab(ids[(ids.indexOf(tab) + by + ids.length) % ids.length])
    },
    section: by => {
      if (tab !== 'Settings') return
      const ids = settingsTabs.map(t => t.id)
      search = ''
      onlyModified = false
      settingsTab = ids[(ids.indexOf(settingsTab) + by + ids.length) % ids.length]
      renderPane()
      el('canvas')?.scrollTo({ top: 0 })
    },
    play: () => {
      if (!isBusyProcess() && ready) void launchProcess('play')
    },
    back: () => {
      if (paletteOpen) setPaletteOpen(false)
      else if (setupForm) void runAction('setup-close')
      else if (tab !== 'Play') selectTab('Play')
    },
    layer: () => (paletteOpen ? el('palette-drawer')! : app),
    busy: () => capturingBind !== null || starting,
    playing: isPlaying,
  })

  if (boot.notice) {
    setNotice(boot.notice + '\n' + boot.configPath, true)
  }

  void refreshReady()
  void refreshSettings()
  void refreshSessions()
  void invoke<Setup[]>('load_setups').then(all => {
    setups = (all ?? []).map(({ launch: { [onlyConsole.key]: _, ...launch }, ...setup }) => ({ ...setup, launch, settings: offeredChoices(setup.settings) }))
  }).catch(error => setNotice(error, true))
  void refreshBindings()
  if (config.paths.larpExe) {
    void refreshRuntimes(false)
  }
  drawUpdateUi()
  window.setTimeout(() => {
    if (boot.updatesEnabled) void checkForUpdates(false)
  }, 1200)

  // First start: open PC Setup once so new users see the recommended fixes.
  let setupSeen = true
  try {
    setupSeen = localStorage.getItem('whiskey.setupSeen') === '1'
    localStorage.setItem('whiskey.setupSeen', '1')
  } catch {
    // No storage: skip the first-run jump.
  }
  if (!setupSeen) selectTab('Setup')
  else void refreshSetup()

  void invoke<Hardware>('hardware_info')
    .then(result => {
      hardware = result
      renderSmtTip()
      if (tab === 'Play') {
        updateFactsBar()
        updateQuickGraphics()
        const rebarHost = el('rebar-banner-host')
        if (rebarHost) rebarHost.innerHTML = renderRebarBanner()
      } else if (tab === 'Settings' && (settingsTab === 'upscaling' || settingsTab === 'graphics')) {
        drawSettingsTabContent()
      }
      const meta = el('topbar-meta')
      if (meta && tab === 'Play') meta.textContent = getTopbarSubtitle()
    })
    .catch(error => setNotice(error, true))
}

void main().catch(error => setNotice(error, true))
