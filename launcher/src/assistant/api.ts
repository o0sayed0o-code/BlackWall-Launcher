import { invoke, isTauri } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { open } from '@tauri-apps/plugin-dialog'
import type {
  ApplyOutcome,
  ApplyRequest,
  AssistantGoal,
  AssistantOverview,
  AuditEntry,
  ChatMessage,
  Config,
  EffectCard,
  FavoriteSummary,
  ModelDownloadProgress,
  PlanProposal,
  ProfileComparison,
  SessionRecord,
  UndoOutcome,
  Values,
} from '../types'

export async function fetchAssistantOverview(config: Config): Promise<AssistantOverview> {
  return invoke<AssistantOverview>('assistant_overview', { config })
}

export async function proposePlan(config: Config, goal: AssistantGoal, explicit?: boolean): Promise<PlanProposal> {
  return invoke<PlanProposal>('assistant_propose_plan', { config, goal, explicit })
}

export async function compareProfiles(
  config: Config,
  leftProfile?: string,
  rightProfile?: string,
): Promise<ProfileComparison> {
  return invoke<ProfileComparison>('assistant_compare_profiles', {
    config,
    leftProfile: leftProfile ?? null,
    rightProfile: rightProfile ?? null,
  })
}

export async function switchActiveProfile(config: Config, name: string): Promise<[Config, Values]> {
  return invoke<[Config, Values]>('edit_profile', {
    config,
    action: { kind: 'select', name },
  })
}

export async function applyPlan(config: Config, request: ApplyRequest): Promise<ApplyOutcome> {
  return invoke<ApplyOutcome>('assistant_apply_plan', { config, request })
}

export async function undoLastApply(config: Config): Promise<UndoOutcome> {
  return invoke<UndoOutcome>('assistant_undo_last', { config })
}

export async function pinFavorite(
  config: Config,
  label?: string,
  sessionId?: string,
): Promise<FavoriteSummary> {
  return invoke<FavoriteSummary>('assistant_pin_favorite', {
    config,
    label: label ?? null,
    sessionId: sessionId ?? null,
  })
}

export async function restoreFavorite(config: Config): Promise<UndoOutcome> {
  return invoke<UndoOutcome>('assistant_restore_favorite', { config })
}

export async function clearFavorite(): Promise<void> {
  return invoke<void>('assistant_clear_favorite')
}

export async function dismissRecommendation(
  config: Config,
  sessionId?: string | null,
  plan?: PlanProposal | null,
): Promise<void> {
  return invoke<void>('assistant_dismiss_recommendation', {
    config,
    sessionId: sessionId ?? null,
    plan: plan ?? null,
  })
}

export async function explainSetting(key: string): Promise<EffectCard | null> {
  return invoke<EffectCard | null>('assistant_explain_setting', { key })
}

export async function sendAssistantChat(config: Config, message: string, lang: string): Promise<ChatMessage> {
  return invoke<ChatMessage>('assistant_chat', { config, message, lang })
}

export async function downloadModel(modelId: string): Promise<string> {
  return invoke<string>('assistant_download_model', { modelId })
}

export async function downloadSidecar(): Promise<string> {
  return invoke<string>('assistant_download_sidecar')
}

export async function importModel(config: Config, path: string): Promise<Config> {
  return invoke<Config>('assistant_import_model', { config, path })
}

export async function clearSessions(): Promise<void> {
  return invoke<void>('assistant_clear_sessions')
}

export async function clearAllAssistantData(): Promise<void> {
  return invoke<void>('assistant_clear_all_data')
}

export async function unloadLlm(): Promise<void> {
  return invoke<void>('assistant_unload_llm')
}

export async function fetchAuditLog(): Promise<AuditEntry[]> {
  return invoke<AuditEntry[]>('assistant_audit_log')
}

export async function pickLocalGgufFile(): Promise<string | null> {
  const picked = await open({
    multiple: false,
    directory: false,
    filters: [{ name: 'GGUF Model', extensions: ['gguf'] }],
  })
  return typeof picked === 'string' && picked.trim() ? picked : null
}

export async function listenAssistantEvents(handlers: {
  onSessionComplete: (record: SessionRecord) => void
  onModelProgress: (progress: ModelDownloadProgress) => void
}): Promise<UnlistenFn[]> {
  if (!isTauri()) return []
  const [u1, u2] = await Promise.all([
    listen<SessionRecord>('assistant-session-complete', ({ payload }) => handlers.onSessionComplete(payload)),
    listen<ModelDownloadProgress>('assistant-model-progress', ({ payload }) => handlers.onModelProgress(payload)),
  ])
  return [u1, u2]
}
