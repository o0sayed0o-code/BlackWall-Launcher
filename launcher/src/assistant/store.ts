import { state } from '../state'
import type {
  ApplyOutcome,
  AssistantGoal,
  AssistantOverview,
  AssistantSettings,
  ChatMessage,
  Config,
  EffectCard,
  ModelDownloadProgress,
  PlanProposal,
  ProfileComparison,
  SessionRecord,
  UndoOutcome,
} from '../types'
import { views } from '../views'

export type AssistantTab = 'optimize' | 'monitor' | 'chat' | 'model'

export function defaultAssistantSettings(): AssistantSettings {
  return {
    enabled: true,
    liveMonitoring: true,
    inGameNotices: true,
    postSessionPopup: true,
    analysisMode: 'live_and_post',
    defaultGoal: 'balanced',
    goalOverridden: false,
    fabX: null,
    fabY: null,
    llmModel: 'qwen3-4b',
    llmModelPath: '',
    maxSessions: 20,
  }
}

export function ensureAssistantConfig(config: Config | undefined): AssistantSettings {
  const base = defaultAssistantSettings()
  if (!config) return base
  if (!config.assistant) {
    config.assistant = base
    return config.assistant
  }
  config.assistant = { ...base, ...config.assistant }
  return config.assistant
}

class AssistantStore {
  drawerOpen = false
  activeTab: AssistantTab = 'optimize'
  overview: AssistantOverview | null = null
  loadingOverview = false
  goal: AssistantGoal = 'balanced'
  proposal: PlanProposal | null = null
  selectedKeys = new Set<string>()
  asNewProfile = true
  busyAction: string | null = null
  banner: { text: string; kind: 'ok' | 'error' } | null = null

  // Post-session recommendation modal
  recommendOpen = false
  recommendSession: SessionRecord | null = null
  recommendSelectedKeys = new Set<string>()
  recommendAsNewProfile = true
  unreadRecommendCount = 0

  // Chat
  messages: ChatMessage[] = []
  chatDraft = ''
  chatBusy = false

  // Local Model download
  modelProgress: ModelDownloadProgress | null = null
  downloadingModelId: string | null = null

  // Instant Setting Explainer popover
  explainKey: string | null = null
  explainCard: EffectCard | null = null
  explainAnchorRect: DOMRect | null = null

  // Profile Comparison & Smart Hybrid modal
  compareOpen = false
  compareLoading = false
  compareData: ProfileComparison | null = null
  compareSelectedKeys = new Set<string>()
  compareAsNewProfile = true

  // Inline ★ Favorite vs AI Proposal comparison toggle (zero clutter!)
  favCompareOpen = false

  setProposal(proposal: PlanProposal | null): void {
    this.proposal = proposal
    this.selectedKeys = new Set(proposal ? proposal.changes.map(c => c.key) : [])
  }

  setComparison(data: ProfileComparison | null): void {
    this.compareData = data
    this.compareSelectedKeys = new Set(
      data?.hybridPlan ? data.hybridPlan.changes.map(c => c.key) : [],
    )
  }

  openRecommendation(session: SessionRecord): void {
    this.recommendSession = session
    this.recommendSelectedKeys = new Set(
      session.recommendedPlan ? session.recommendedPlan.changes.map(c => c.key) : [],
    )
    this.recommendAsNewProfile = true
    this.recommendOpen = true
    this.unreadRecommendCount = 0
  }

  syncAfterApplyOrUndo(outcome: ApplyOutcome | UndoOutcome): void {
    state.config = outcome.config
    state.values = outcome.values
    ensureAssistantConfig(state.config)
    if (this.overview) {
      this.overview.canUndo = outcome.canUndo
    }
    views.refreshProfileControls()
    views.refreshSettingsViewPreservingFocus()
    views.updateChrome()
  }

  syncSwitchedProfile(config: Config, values: typeof state.values): void {
    state.config = config
    state.values = values
    ensureAssistantConfig(state.config)
    views.refreshProfileControls()
    views.refreshSettingsViewPreservingFocus()
    views.updateChrome()
  }
}

export const aiStore = new AssistantStore()
