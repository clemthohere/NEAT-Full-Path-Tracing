export type Values = Record<string, string>
export type Tab = 'Play' | 'Setup' | 'Settings' | 'Journal' | 'Mods' | 'Trophies' | 'Runtimes' | 'Console'
export type ProcessKind = 'play' | 'shaders' | 'pipelines' | 'profile'
export type SettingsTab = 'graphics' | 'quality' | 'upscaling' | 'keybinds' | 'game' | 'advanced'
export type SprintMode = 'click' | 'hold' | 'tap' | 'holda'
export type PromptStyle = 'auto' | 'keys' | 'xbox' | 'playstation'
export type AutoCenterMode = 'auto' | 'off' | 'on'
export type LogFilter = 'all' | 'game' | 'shaders' | 'errors'
export type PresetId = 'ember' | 'obsidian' | 'paper' | 'zinc' | 'chalk' | 'ink'
export type BackendPresetId = 'ember' | 'obsidian' | 'paper' | 'zinc' | 'chalk'

export interface Paths {
  gameDir: string
  larpExe: string
  dataDir: string
  cacheDir: string
  bindings: string
  shaderReplace: string
}

/** The folders and files that have a row. (`shaderReplace` is the older layer's and only kept.) */
export type ShownPath = Exclude<keyof Paths, 'shaderReplace'>

export interface LaunchOptions {
  resolution: string
  display: string
  skipIntro: boolean
  closeOnLaunch: boolean
  streamBudget: number | null
  cardBudget: number | null
  ultimateEdition: boolean
  viceCityPack: boolean
  dlssPreset: string
  dlssInt8: string
  rt: string
  giUltraRange: string
  mipBias: string
  prepareMode: string
  texturePolicy: string
  quadPrewarm: string
  subrenderWorkers: number
  lazyPipelines: boolean
  perfOverlay: boolean
  ultrawide: boolean
  allowTearing: boolean
  vsync: boolean
  asyncCompute: boolean
  weatherFix: boolean
  rainFix: boolean
  districtLogos: boolean
  dsTriggers: boolean
  dsTriggerStyle: string
  dsTriggerStrength: string
  dsCarFeel: boolean
  dsLightbar: string
  dsHaptics: boolean
  dsHapticsStrength: string
  dsRoadFeel: string
  dsKnocks: boolean
  triggerFullLeft: string
  triggerFullRight: string
  dsTouchpad: string
  xboxImpulseTriggers: boolean
  mouseKeyboard: boolean
  anisotropy: number
  anisotropyAll: boolean
  mirrorTrees: number
  rawShadows: string
  leafShadows: boolean
  lampShadows: string
  steadyLight: boolean
  hairNoise: boolean
  hazeGuides: boolean
  nearMirrors: boolean
  rrModel: string
  renderScale: string
  hdrAuto: boolean
  perfOverlaySize: string
  shaderToast: boolean
  gameLanguage: string
  highPriority: boolean
  mods: boolean
  trophyNotice: boolean
  trophySound: string
  parachuteGuard: boolean
  dstorageCacheGb: number | null
  cacheMaxGb: number | null
  disableD3dImplicitCache: boolean
  fineHair: boolean
  consoleDetail: boolean
  useMfgUnlocker: boolean
  mfgUnlocker: string
}

export interface Theme {
  preset: string
  colors: Values
}

export interface Config {
  paths: Paths
  launch: LaunchOptions
  theme: Theme
}

export interface Definition {
  key: string
  label: string
  description: string
  choices: string[]
  defaultDetail: string | null
  advanced: boolean
  launchOnly: boolean
}

export interface Bootstrap {
  appVersion: string
  /** This installation lacks its native program: Play starts the older layer. */
  nativeMissing: boolean
  updatesEnabled: boolean
  config: Config
  configPath: string
  defaultLaunch: LaunchOptions
  defaultSettings: Values
  definitions: Definition[]
  notice: string | null
}

/** One session of play, as `journal.rs` reads it from the log. */
export interface Session {
  /** In milliseconds since 1970: also what a session is known by. */
  began: number
  seconds: number
  /** How much of it was in the world (seconds). */
  played: number
  fps: number
  low: number
  longest: number
  /** Those over 1.5 times the usual, where the log says it. */
  longFrames: number | null
  /** The part of the time in which the card had work. */
  card: number | null
  /** The most in use, how much there is, the most beside it in the PC's memory (MB). */
  memory: [number, number, number] | null
  curve: number[]
  end: 'ended' | 'card' | 'crash'
  settings: Values
  /** Unknown in the logs of older versions. */
  launch: Record<string, unknown> | null
  /** Played with the native program of before Hustler: its figures do not compare with today's. */
  older: boolean
}

export interface Setup {
  name: string
  launch: Record<string, string | number | boolean | null>
  settings: Values
}

export interface UpdateInfo {
  currentVersion: string
  latestVersion: string
  updateAvailable: boolean
  /** The version that is installed, offered again: its native program is missing. */
  repair: boolean
  releaseName: string
  releaseUrl: string
  notes: string
  assetUrl: string | null
  assetSize: number | null
  checksumsUrl: string | null
  source?: string
}

export interface UpdateProgress {
  stage: string
  message: string
  bytes: number
  total: number | null
}

export interface ReleaseEntry {
  tag: string
  version: string
  name: string
  publishedAt: string
  prerelease: boolean
  assetUrl: string
  assetSize: number
  checksumsUrl: string
  isCurrent: boolean
}

export interface MonitorInfo {
  index: number
  name: string
  width: number
  height: number
  primary: boolean
}

export interface ProblemReportEntry {
  name: string
  size: number
}

export interface ProblemReport {
  name: string
  path: string
  size: number
  files: ProblemReportEntry[]
  summary: string
}

export interface Hardware {
  gpu: string | null
  displayWidth?: number | null
  displayHeight?: number | null
  vramBytes: number | null
  logicalCores: number
  os: string
  monitors: MonitorInfo[]
  rebar: boolean | null
  smtTip?: { cores: number; logical: number } | null
}

export interface ProcessStatus {
  kind: ProcessKind
  active: boolean
  message: string
  done: number | null
  total: number | null
  workers: number | null
  workersMax: number | null
  workersNote: string | null
  failed: boolean
}

export interface LogLine {
  source: string
  text: string
}

export interface StoredLogLine extends LogLine {
  category: 'game' | 'shaders'
  timestamp: string
}

export interface Package {
  id: string
  title: string
  detail: string
  folder: string
  status: 'Verified' | 'Installed' | 'Missing'
  missing: string[]
  mismatched: string[]
}

export interface RuntimeProgress {
  id: string
  message: string
  bytes: number
  total: number | null
}

/** What makes the next start slow: `native.rs` has what each means. */
export type SlowStart = 'first' | 'compiles' | 'version'

export interface CacheStorageStats {
  packBytes: number
  pipelinesBytes: number
  pipelinesFiles: number
  texturesBytes: number
  texturesFiles: number
  oldBytes: number
  oldFiles: number
  totalBytes: number
  driveFreeBytes: number | null
  d3dsCacheBytes: number
  nvDxcacheBytes: number
}

export interface ClearCacheResult {
  removedFiles: number
  reclaimedBytes: number
  stats: CacheStorageStats
}

export interface PathCheckState {
  state: 'ok' | 'missing' | 'optional' | 'error'
  detail: string
}

export interface ShaderStats {
  phase: 'shaders' | 'pipelines'
  translated: number | null
  total: number | null
  cached: number | null
  pipelines: number | null
  pipelineTotal: number | null
}

export interface LiveTelemetry {
  startedAt: number | null
  fps: number | null
  frameMs: number | null
}

export interface Bindings {
  sensitivity: number
  nativeAim: boolean
  aimSensitivity: number
  invertY: boolean
  menuMouse: boolean
  prompts: PromptStyle
  keyboardDriving: boolean
  vehicleAutoCenter: AutoCenterMode
  nativeActions: boolean
  wheelWeaponSwitch: boolean
  sprintMode: SprintMode
  keys: Record<string, string[]>
}

export interface BindingsPayload {
  path: string
  exists: boolean
  bindings: Bindings
  /** The lines that the game does not understand and leaves out. */
  wrong: string[]
  /** After a reset: the file that has what was there before. */
  kept: string | null
}

export interface SetupCheck {
  id: string
  title: string
  status: 'ok' | 'warn' | 'bad' | 'info'
  detail: string
  fix?: string | null
  admin: boolean
  reboot: boolean
}

export interface SaveSource {
  dataDir: string
  label: string
  slots: number
  newest: number
}
