export type Values = Record<string, string>
export type Language =
  | 'auto'
  | 'ar'
  | 'en'
  | 'zh-CN'
  | 'zh-TW'
  | 'es'
  | 'pt-BR'
  | 'fr'
  | 'de'
  | 'ru'
  | 'it'
  | 'pl'
  | 'tr'
  | 'ja'
  | 'ko'
  | 'vi'
export type Tab = 'Play' | 'Settings' | 'Benchmark' | 'Saves' | 'Mods' | 'System' | 'Logs'
export type ProcessKind = 'play' | 'shaders' | 'profile'
export type SettingsTab = 'graphics' | 'display' | 'controls' | 'game' | 'launcher' | 'advanced' | 'experimental' | 'keybinds' | 'buttons' | 'version'
export type SprintMode = 'click' | 'hold' | 'tap' | 'holda'
export type PromptStyle = 'auto' | 'keys' | 'xbox' | 'playstation'
export type AutoCenterMode = 'auto' | 'off' | 'on'
export type LogFilter = 'all' | 'game' | 'shaders' | 'launcher' | 'problems'
export type BackendPresetId = 'blackwall' | 'ember' | 'obsidian' | 'paper' | 'vice' | 'ocean' | 'leonida' | 'zinc' | 'chalk'
export type PresetId = BackendPresetId | 'ink'

export interface Paths {
  gameDir: string
  larpExe: string
  dataDir: string
  cacheDir: string
  bindings: string
  shaderReplace: string
  modsDir: string
}

export interface LaunchOptions {
  console: string
  resolution: string
  skipIntro: boolean
  streamBudget: number | null
  cardBudget: number | null
  keptMipsMb: number | null
  ultimateEdition: boolean
  viceCityPack: boolean
  dlssPreset: string
  rrPreset: string
  dlssInt8: string
  rt: string
  mipBias: number | null
  subrenderWorkers: number
  lazyPipelines: boolean
  prepareMode: 'full' | 'balanced' | 'fast'
  hidePipelineBanner: boolean
  autoMinimize: boolean
  autoRuntimes: boolean
  discordRpc: boolean
  gameLanguage: string
  ultrawide: boolean
  disableNativeMods: boolean
  noLetterbox: boolean
  allowTearing: boolean
  vsync: boolean
  asyncCompute: boolean
  deferLists: string
  preludeUploads: string
  steadierSound: boolean
  weatherFix: boolean
  rainFix: boolean
  gpuCrashDiagnostics: boolean
  gpuCrashAuto: boolean
  dsInput: 'auto' | 'native' | 'sdl'
  dsTriggers: boolean
  dsTriggerStrength: string
  dsLightbar: string
  controllerLed: string
  dsHaptics: boolean
  dstorageCacheGb: number | null
  useMfgUnlocker: boolean
  mfgUnlocker: string
  rrForceOn: boolean
  fgAhead: boolean
  vramRefusalPark: boolean
  xeMfg: boolean
  prepareRamGuard: boolean
  preloadNoDepthMode?: 'auto' | 'drawn'
  backgroundPreWarm?: boolean
  backgroundCleaner?: boolean
  backgroundCleanerMode?: 'confirm' | 'auto'
  backgroundCleanerGuard?: boolean
  backgroundCleanerRestore?: boolean
  backgroundCleanerExclusions?: string[]
  /** 'last', 'primary' or the id of a display. */
  gameDisplay: string
  gameDisplayName: string
}

export interface Theme {
  preset: string
  colors: Values
}

export interface LinuxOptions {
  runner: 'proton' | 'wine'
  proton: string
  wine: string
  protonPrefix: string
  winePrefix: string
  fsr: string
  gameFile: string
  automatic?: Partial<Record<'gameDir' | 'dataDir' | 'cacheDir', string>>
  pins: Partial<Record<'frame_rate' | 'display_mode' | 'upscaler' | 'upscaler_mode' | 'frame_generation', string>>
}

export interface PlatformFacts {
  updateMode: 'automatic' | 'manual'
  archive: string
  profile: boolean
  agility: boolean
  shortcut: boolean
  requiredChecks: string[]
  actions: string[]
  runtimeDir: string | null
  core: string
  shaderDir: string | null
  dataDir: string
  cacheDir: string
  logs: string
  runnerChoices: LinuxOptions['runner'][]
  defaultPins: LinuxOptions['pins']
  pickers: [string, 'directory' | 'fileOrDirectory' | 'file' | 'exe'][]
  prefixes: [string, string] | null
  importPath: string | null
  keyHints: [string, string][]
  messages: [string, string][]
}

export interface Config {
  linux?: LinuxOptions
  rainFixDefaultV090: boolean
  rememberWindowState: boolean
  paths: Paths
  launch: LaunchOptions
  activeProfile: string
  profiles: Record<string, { launch: LaunchOptions; settings: Values }>
  theme: Theme
  language: Language
  seenReleaseNotesVersion?: string
  assistant?: AssistantSettings
}

export type AssistantGoal = 'max-smoothness' | 'balanced' | 'visual-quality' | 'handheld'
export type AssistantTarget = 'settings-ini' | 'launch-option'
export type AssistantRisk = 'safe' | 'caution' | 'experimental'
export type AssistantSeverity = 'info' | 'warn' | 'error'

export interface AssistantSettings {
  enabled: boolean
  liveMonitoring: boolean
  inGameNotices: boolean
  postSessionPopup: boolean
  analysisMode: 'live_and_post' | 'post_only'
  defaultGoal: AssistantGoal
  goalOverridden?: boolean
  fabX?: number | null
  fabY?: number | null
  llmModel: string
  llmModelPath: string
  maxSessions: number
}

export interface EffectVector {
  fps: number
  vram: number
  cpu: number
  quality: number
  latency: number
}

export interface EffectCard {
  key: string
  target: AssistantTarget
  page: string
  label: string
  choices: string[]
  defaultValue: string
  requiresRestart: boolean
  tunableByAssistant: boolean
  risk: AssistantRisk
  requiresVendor: 'any' | 'nvidia' | 'amd' | 'intel'
  effects: EffectVector
  summaryEn: string
  summaryAr: string
  whenToChangeEn: string
  whenToChangeAr: string
}

export interface EvidenceItem {
  timestamp: number
  metric: string
  value: string
  limit?: string
}

export interface AssistantFinding {
  id: string
  severity: AssistantSeverity
  confidence: number
  titleEn: string
  titleAr: string
  detailEn: string
  detailAr: string
  evidence: EvidenceItem[]
  relatedSettings: string[]
  modName?: string
  sessionId?: string
}

export interface SettingChange {
  key: string
  label: string
  target: AssistantTarget
  from: string
  to: string
  reasonId: string
  reasonEn: string
  reasonAr: string
  effect: EffectVector
  requiresRestart: boolean
  risk: AssistantRisk
}

export interface FitSummary {
  beforeVerdict: string
  afterVerdict: string
  beforeGb: number
  afterGb: number
  budgetGb: number
  observedPeakGb?: number
}

export interface PlanAlternative {
  kind: string
  goal: AssistantGoal
  labelEn: string
  labelAr: string
  estimatedVramGb: number
  changeCount: number
  verdict: string
}

export interface PlanAdvisory {
  id: string
  severity: AssistantSeverity
  textEn: string
  textAr: string
  modName?: string
}

export interface TrialComparison {
  verdict: 'experimental' | 'worse_than_favorite' | 'better_than_favorite' | 'matches_favorite' | string
  favoriteLabel: string
  favoritePinnedAt: number
  favoriteAvgFps?: number | null
  favoriteP50Fps?: number | null
  favoriteP1LowFps?: number | null
  trialAvgFps?: number | null
  trialP50Fps?: number | null
  trialP1LowFps?: number | null
  headlineEn: string
  headlineAr: string
  detailEn: string
  detailAr: string
  suggestRestoreFavorite: boolean
  suggestPromoteFavorite: boolean
}

export interface PlanProposal {
  schema: number
  planId: string
  goal: AssistantGoal
  goalLabelEn: string
  goalLabelAr: string
  deviceLabel: string
  formFactor: string
  changes: SettingChange[]
  fit: FitSummary
  confidence: number
  risk: AssistantRisk
  alternatives: PlanAlternative[]
  advisories: PlanAdvisory[]
  findingsUsed: string[]
  planHash: string
  createdAt: number
  isExperimentalTrial?: boolean
  trialComparison?: TrialComparison | null
}

export interface DeviceProfile {
  formFactor: 'desktop' | 'laptop' | 'handheld'
  formFactorEn: string
  formFactorAr: string
  vendor: 'nvidia' | 'amd' | 'intel' | 'unknown'
  arch: string
  gpuName: string
  gpuTier: number
  vramGb: number
  effectiveVramBudgetGb: number
  systemRamGb: number
  isUmaApu: boolean
  logicalCores: number
  displayWidth: number
  displayHeight: number
  driverLabel: string
  recommendedGoal: AssistantGoal
  recommendedLlmModel: string
  supportsDlss: boolean
  supportsRr: boolean
  supportsDlssFg: boolean
  supportsDlssMfg: boolean
  supportsFsrFg: boolean
  supportsReflex: boolean
  supportsInt8Rr: boolean
}

export interface SessionMetrics {
  durationSecs: number
  avgFps: number | null
  p50Fps: number | null
  p1LowFps: number | null
  avgFrameMs: number | null
  p99FrameMs: number | null
  vramPeakMb: number | null
  vramBudgetMb: number | null
  maxVramPressure: number
  stutterSpikes: number
  crashed: boolean
  crashSummary: string | null
  gameplayWindows?: number
  avgDraws?: number | null
  avgPrepMs?: number | null
  avgPresentMs?: number | null
  hitchCount?: number
  pipelineStalls?: number
  ramPressureHits?: number
  minFreeRamMb?: number | null
  bottleneck?: string | null
}

export interface SessionRecord {
  id: string
  startedAt: number
  endedAt: number
  durationSecs: number
  liveMonitored: boolean
  analysisMode: string
  metrics: SessionMetrics
  findings: AssistantFinding[]
  recommendedPlan?: PlanProposal
  dismissed: boolean
  activeProfile?: string
}

export interface ProfileDiffItem {
  key: string
  label: string
  target: AssistantTarget
  isTunable: boolean
  leftValue: string
  rightValue: string
  advantage: 'left_lighter' | 'right_lighter' | 'neutral'
  noteEn: string
  noteAr: string
}

export interface ProfileVramSummary {
  estimatedGb: number
  budgetGb: number
  verdict: string
}

export interface ProfileTelemetrySummary {
  sessionCount: number
  durationSecs: number
  avgFps: number | null
  p50Fps: number | null
  p1LowFps: number | null
  p99FrameMs: number | null
  vramPeakGb: number | null
  vramBudgetGb: number | null
  ramPressureHits: number
  findingsCount: number
  source: 'recorded' | 'inferred'
}

export interface ProfileComparison {
  availableProfiles: string[]
  activeProfile: string
  leftProfile: string
  rightProfile: string
  identicalCount: number
  diffs: ProfileDiffItem[]
  leftVram: ProfileVramSummary
  rightVram: ProfileVramSummary
  leftTelemetry?: ProfileTelemetrySummary
  rightTelemetry?: ProfileTelemetrySummary
  hybridPlan?: PlanProposal
  verdictEn: string
  verdictAr: string
}

export interface ModelCatalogState {
  id: string
  name: string
  license: string
  sizeGb: number
  minRamGb: number
  installed: boolean
  path: string | null
  summaryEn: string
  summaryAr: string
}

export interface ModelStatus {
  activeModelId: string
  recommendedModelId: string
  installedPath: string | null
  installedSizeMb: number | null
  sidecarBinaryFound: boolean
  sidecarPath?: string | null
  sidecarRunning: boolean
  mode: 'sidecar_llm' | 'deterministic_offline'
  catalog: ModelCatalogState[]
}

export interface ModelDownloadProgress {
  modelId: string
  downloadedBytes: number
  totalBytes: number | null
  stage: 'downloading' | 'verifying' | 'done' | 'error'
}

export interface ChatMessage {
  role: 'user' | 'assistant'
  text: string
  source: 'local_llm' | 'grounded_engine'
  proposal?: PlanProposal
  citedKeys: string[]
  verified: boolean
  timestamp: number
}

export interface FavoriteMetrics {
  sessionId?: string | null
  avgFps?: number | null
  p50Fps?: number | null
  p1LowFps?: number | null
  vramPeakMb?: number | null
  vramBudgetMb?: number | null
  pipelineStalls?: number | null
}

export interface FavoriteDiffRow {
  key: string
  label: string
  favoriteValue: string
  currentValue: string
}

export interface FavoriteSummary {
  id: string
  label: string
  pinnedAt: number
  profileName: string
  metrics: FavoriteMetrics
  highlights: string[]
  matchesCurrent: boolean
  diffCountFromCurrent: number
  diffsFromCurrent?: FavoriteDiffRow[]
}

export interface AssistantOverview {
  profile: DeviceProfile
  modelStatus: ModelStatus
  sessions: SessionRecord[]
  canUndo: boolean
  auditCount: number
  kbCount: number
  favorite?: FavoriteSummary | null
  bestSessionId?: string | null
}

export interface ApplyRequest {
  planId: string
  planHash: string
  goal: AssistantGoal
  selectedKeys: string[]
  changes: SettingChange[]
  asNewProfile: boolean
  profileName?: string
}

export interface ApplyOutcome {
  snapshotId: string
  activeProfile: string
  appliedCount: number
  config: Config
  values: Values
  canUndo: boolean
}

export interface UndoOutcome {
  restoredSnapshotId: string
  activeProfile: string
  config: Config
  values: Values
  canUndo: boolean
}

export interface AuditEntry {
  id: string
  timestamp: number
  action: string
  planId: string
  goal: AssistantGoal
  profileName: string
  changeCount: number
  summary: string[]
}

export interface Definition {
  key: string
  label: string
  description: string
  choices: string[]
  defaultDetail: string | null
  advanced: boolean
  launchOnly: boolean
  /** Whether profiles carry it; the controller's settings stay on this PC. */
  inProfiles: boolean
}

export interface CoreMismatch {
  launcherBuild: string
  selectedBuild: string
  selected: string
  bundled: string | null
}

export interface RuntimeStatus {
  packages: Package[]
  mismatch: CoreMismatch | null
}

export interface Bootstrap {
  platform: PlatformFacts
  startupStatus: import('./api/diagnostics').DiagnosticStatus | null
  firstRun: boolean
  appVersion: string
  systemLanguage: string | null
  config: Config
  configPath: string
  defaultLaunch: LaunchOptions
  singleKeyActions: string[]
  definitions: Definition[]
  notice: string | null
}

export interface UpdateInfo {
  currentVersion: string
  latestVersion: string
  updateAvailable: boolean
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

export interface GameDisplay {
  id: string
  device: string
  name: string
  width: number
  height: number
  primary: boolean
  number: number
}

export interface Hardware {
  /** Of the display the game opens on. */
  displayWidth?: number
  displayHeight?: number
  arch: 'turing' | 'ampere' | 'ada' | 'blackwell' | 'rdna2' | 'rdna3' | 'rdna4' | 'arc' | 'unknown'
  gpu: string | null
  vendorId: number | null
  vramBytes: number | null
  driverVersion?: string
  additionalAdapters?: { gpu: string, vramBytes: number, driverVersion?: string }[]
  logicalCores: number
  os: string
}

export interface ProcessStatus {
  kind: ProcessKind
  active: boolean
  message: string
  done: number | null
  total: number | null
  failed: boolean
  cancelled: boolean
  startupError: 'agility' | 'gameBuild' | 'enhancedBarriers' | { d3d12: number } | null
}

export interface LogLine {
  source: string
  text: string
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

export interface PathCheckState {
  version?: string
  state: 'ok' | 'missing' | 'optional' | 'error'
  detail: string
}

export interface LiveTelemetry {
  startedAt: number | null
  fps: number | null
  frameMs: number | null
  hasIntervalTotal?: boolean
}

export interface Bindings {
  /** bindings.ini `Enabled`; false when the user turned Black Wall's mouse & keyboard off (e.g. for TrueKeys). Not editable in the UI, only round-tripped. */
  enabled: boolean
  sensitivity: number
  nativeAim: boolean
  aimSensitivity: number
  invertY: boolean
  menuMouse: boolean
  prompts: PromptStyle
  keyboardDriving: boolean
  vehicleAutoCenter: AutoCenterMode
  /** bindings.ini `GasRiseMs`: milliseconds for held keyboard gas to reach full throttle; 0 is off. */
  gasRiseMs: number
  nativeActions: boolean
  aircraftBumperYaw: boolean
  aircraftTenkeyless: boolean
  autoPadLayout: boolean
  wheelWeaponSwitch: boolean
  sprintMode: SprintMode
  keys: Record<string, string[]>
}

export interface BindingsPayload {
  source: { path: string; digest: string | null }
  bindings: Bindings | null
  error: string | null
}

export interface SetupCheck {
  id: string
  title: string
  status: 'ok' | 'warn' | 'bad' | 'info'
  detail: string
  fix?: string | null
  admin: boolean
  reboot: boolean
  /** Label of a button that opens the exact preview of a reversible change. */
  review?: string | null
  /** Black Wall's earlier change is still in place and can be undone. */
  restore?: boolean
  /** A change waits for a restart of Windows. */
  pendingRestart?: boolean
  /** Key of the manual steps for this row. */
  guide?: string | null
}

export interface PagefilePreview {
  token: string
  kind: 'append' | 'convert' | 'restore'
  target: string
  targetFreeGb: string | null
  /** `null`: the registry value does not exist. */
  before: string[] | null
  after: string[] | null
  changed: number[]
  notes: string[]
}

export interface DxrPreview {
  token: string
  kind: 'apply' | 'restore'
  app: string
  exe: string
  profile: string
  prior: 'localOff' | 'inherited'
}

export type SetupPreview = PagefilePreview | DxrPreview

export interface SetupOutcome {
  outcome: string
  code: number | null
}

export interface SaveSource {
  dataDir: string
  label: string
  /** Only those the game shows. */
  slots: number
  otherProfiles: number
  newest: number
  /** The folder in use has no saves that an import would replace. */
  importable: boolean
  /** False for a folder used before on a network or removable drive. */
  checked: boolean
}
