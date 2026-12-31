import './assistant.css'
import { isTauri } from '@tauri-apps/api/core'
import { getLanguage } from '../i18n'
import { saveConfig } from '../persistence'
import { state } from '../state'
import type { AssistantGoal, PlanProposal } from '../types'
import {
  applyPlan,
  clearAllAssistantData,
  clearFavorite,
  clearSessions,
  compareProfiles,
  dismissRecommendation,
  downloadModel,
  downloadSidecar,
  fetchAssistantOverview,
  importModel,
  listenAssistantEvents,
  pickLocalGgufFile,
  pinFavorite,
  proposePlan,
  restoreFavorite,
  sendAssistantChat,
  switchActiveProfile,
  undoLastApply,
  unloadLlm,
} from './api'
import { renderCompareModal } from './compare'
import { aiStr } from './copy'
import { closeSettingExplain, openSettingExplain, positionExplainPopover, renderExplainPopover } from './explain'
import { applyFabPosition, renderFab, wireFabDragging } from './fab'
import { renderAssistantDrawer } from './panel'
import { renderRecommendModal } from './recommend'
import { aiStore, ensureAssistantConfig, type AssistantTab } from './store'
import { refreshV15Telemetry, runManualCleanerModal, type V15LaunchKey, updateV15LaunchOption } from '../v15-boost'

let rootEl: HTMLDivElement | null = null
let mounted = false

function ensureRoot(): HTMLDivElement {
  if (rootEl && document.body.contains(rootEl)) return rootEl
  const existing = document.getElementById('bw-ai-root') as HTMLDivElement | null
  if (existing) {
    rootEl = existing
    return rootEl
  }
  const div = document.createElement('div')
  div.id = 'bw-ai-root'
  document.body.append(div)
  rootEl = div
  return div
}

export function refreshAssistantUi(): void {
  if (!state.config) return
  const host = ensureRoot()
  const input = document.getElementById('bw-ai-chat-input') as HTMLInputElement | null
  const hadChatFocus = input !== null && document.activeElement === input
  const drawerBody = document.getElementById('bw-ai-drawer-body')
  const prevScrollTop = drawerBody?.scrollTop ?? 0
  if (input) aiStore.chatDraft = input.value

  host.innerHTML = renderFab() + renderAssistantDrawer() + renderRecommendModal() + renderCompareModal() + renderExplainPopover()
  applyFabPosition()
  positionExplainPopover()

  const nextBody = document.getElementById('bw-ai-drawer-body')
  if (nextBody && prevScrollTop > 0) nextBody.scrollTop = prevScrollTop

  if (hadChatFocus) {
    const nextInput = document.getElementById('bw-ai-chat-input') as HTMLInputElement | null
    if (nextInput) {
      nextInput.focus()
      nextInput.setSelectionRange(nextInput.value.length, nextInput.value.length)
    }
  }
}

export async function refreshOverview(autoAnalyze = false): Promise<void> {
  if (!isTauri() || !state.config) return
  aiStore.loadingOverview = true
  try {
    const ov = await fetchAssistantOverview(state.config)
    aiStore.overview = ov
    void refreshV15Telemetry().then(refreshAssistantUi)
    if (!aiStore.proposal) {
      const cfg = ensureAssistantConfig(state.config)
      aiStore.goal = cfg.goalOverridden ? cfg.defaultGoal : ov.profile.recommendedGoal
    }
    if (autoAnalyze && !aiStore.proposal) {
      const plan = await proposePlan(state.config, aiStore.goal, false)
      aiStore.setProposal(plan)
    }
  } catch (err) {
    aiStore.banner = { text: String(err), kind: 'error' }
  } finally {
    aiStore.loadingOverview = false
    refreshAssistantUi()
  }
}

export function openAssistantDrawer(tab?: AssistantTab): void {
  if (tab) aiStore.activeTab = tab
  aiStore.drawerOpen = true
  aiStore.banner = null
  refreshAssistantUi()
  void refreshOverview(!aiStore.proposal)
}

export function closeAssistantOverlays(): boolean {
  if (aiStore.explainKey) {
    closeSettingExplain(refreshAssistantUi)
    return true
  }
  if (aiStore.compareOpen) {
    aiStore.compareOpen = false
    refreshAssistantUi()
    return true
  }
  if (aiStore.recommendOpen) {
    aiStore.recommendOpen = false
    refreshAssistantUi()
    return true
  }
  if (aiStore.drawerOpen) {
    aiStore.drawerOpen = false
    refreshAssistantUi()
    return true
  }
  return false
}

export function triggerExplainForKey(key: string, anchor: HTMLElement): void {
  void openSettingExplain(key, anchor, refreshAssistantUi)
}

async function runAnalyze(goal: AssistantGoal, explicit = false): Promise<void> {
  if (!state.config) return
  aiStore.goal = goal
  aiStore.busyAction = 'analyze'
  aiStore.banner = null
  refreshAssistantUi()
  try {
    const plan = await proposePlan(state.config, goal, explicit)
    aiStore.setProposal(plan)
  } catch (err) {
    aiStore.banner = { text: String(err), kind: 'error' }
  } finally {
    aiStore.busyAction = null
    refreshAssistantUi()
  }
}

async function runApply(plan: PlanProposal, selected: Set<string>, asNewProfile: boolean, selectAll = false): Promise<void> {
  if (!state.config) return
  const keys = selectAll ? plan.changes.map(c => c.key) : plan.changes.map(c => c.key).filter(k => selected.has(k))
  if (!keys.length) return
  aiStore.busyAction = 'apply'
  aiStore.banner = null
  refreshAssistantUi()
  try {
    const outcome = await applyPlan(state.config, {
      planId: plan.planId,
      planHash: plan.planHash,
      goal: plan.goal,
      selectedKeys: keys,
      changes: plan.changes,
      asNewProfile,
      profileName: asNewProfile ? 'AI Tuned' : undefined,
    })
    aiStore.syncAfterApplyOrUndo(outcome)
    aiStore.banner = {
      text: aiStr('appliedToast', outcome.appliedCount, outcome.activeProfile),
      kind: 'ok',
    }
    const ov = await fetchAssistantOverview(state.config).catch(() => null)
    if (ov) aiStore.overview = ov
    // Refresh proposed diff / comparison against the newly applied settings
    if (aiStore.drawerOpen && aiStore.activeTab === 'optimize') {
      const updated = await proposePlan(state.config, aiStore.goal, false).catch(() => null)
      if (updated) aiStore.setProposal(updated)
    }
    if (aiStore.compareOpen) {
      const prevLeft = aiStore.compareData?.leftProfile
      const prevRight = aiStore.compareData?.rightProfile
      const updatedCmp = await compareProfiles(state.config, prevLeft, prevRight).catch(() => null)
      if (updatedCmp) aiStore.setComparison(updatedCmp)
    }
  } catch (err) {
    aiStore.banner = { text: String(err), kind: 'error' }
  } finally {
    aiStore.busyAction = null
    refreshAssistantUi()
  }
}

async function runCompare(leftProfile?: string, rightProfile?: string): Promise<void> {
  if (!state.config) return
  aiStore.compareOpen = true
  aiStore.compareLoading = true
  aiStore.banner = null
  refreshAssistantUi()
  try {
    const cmp = await compareProfiles(state.config, leftProfile, rightProfile)
    aiStore.setComparison(cmp)
  } catch (err) {
    aiStore.banner = { text: String(err), kind: 'error' }
  } finally {
    aiStore.compareLoading = false
    refreshAssistantUi()
  }
}

async function runSwitchProfile(name: string): Promise<void> {
  if (!state.config || !name) return
  aiStore.busyAction = 'switch'
  aiStore.banner = null
  refreshAssistantUi()
  try {
    const [nextConfig, nextValues] = await switchActiveProfile(state.config, name)
    aiStore.syncSwitchedProfile(nextConfig, nextValues)
    aiStore.banner = { text: aiStr('compareSwitchedToast', name), kind: 'ok' }
    if (aiStore.compareOpen) {
      const prevLeft = aiStore.compareData?.leftProfile
      const prevRight = aiStore.compareData?.rightProfile
      const updatedCmp = await compareProfiles(state.config, prevLeft, prevRight).catch(() => null)
      if (updatedCmp) aiStore.setComparison(updatedCmp)
    }
    if (aiStore.drawerOpen && aiStore.activeTab === 'optimize') {
      const updated = await proposePlan(state.config, aiStore.goal, false).catch(() => null)
      if (updated) aiStore.setProposal(updated)
    }
  } catch (err) {
    aiStore.banner = { text: String(err), kind: 'error' }
  } finally {
    aiStore.busyAction = null
    refreshAssistantUi()
  }
}

async function runUndo(): Promise<void> {
  if (!state.config) return
  aiStore.busyAction = 'undo'
  aiStore.banner = null
  refreshAssistantUi()
  try {
    const outcome = await undoLastApply(state.config)
    aiStore.syncAfterApplyOrUndo(outcome)
    aiStore.banner = { text: aiStr('undoneToast', outcome.activeProfile), kind: 'ok' }
    const ov = await fetchAssistantOverview(state.config).catch(() => null)
    if (ov) aiStore.overview = ov
    if (aiStore.drawerOpen && aiStore.activeTab === 'optimize') {
      const updated = await proposePlan(state.config, aiStore.goal, false).catch(() => null)
      if (updated) aiStore.setProposal(updated)
    }
    if (aiStore.compareOpen) {
      const prevLeft = aiStore.compareData?.leftProfile
      const prevRight = aiStore.compareData?.rightProfile
      const updatedCmp = await compareProfiles(state.config, prevLeft, prevRight).catch(() => null)
      if (updatedCmp) aiStore.setComparison(updatedCmp)
    }
  } catch (err) {
    aiStore.banner = { text: String(err), kind: 'error' }
  } finally {
    aiStore.busyAction = null
    refreshAssistantUi()
  }
}

async function runPinFavorite(sessionId?: string): Promise<void> {
  if (!state.config) return
  aiStore.busyAction = 'pin-fav'
  aiStore.banner = null
  refreshAssistantUi()
  try {
    const fav = await pinFavorite(state.config, undefined, sessionId)
    if (aiStore.overview) aiStore.overview.favorite = fav
    aiStore.banner = { text: aiStr('pinnedFavoriteToast', fav.label), kind: 'ok' }
    const updated = await proposePlan(state.config, aiStore.goal, false).catch(() => null)
    if (updated) aiStore.setProposal(updated)
  } catch (err) {
    aiStore.banner = { text: String(err), kind: 'error' }
  } finally {
    aiStore.busyAction = null
    refreshAssistantUi()
  }
}

async function runRestoreFavorite(): Promise<void> {
  if (!state.config) return
  aiStore.busyAction = 'restore-fav'
  aiStore.banner = null
  refreshAssistantUi()
  try {
    const outcome = await restoreFavorite(state.config)
    aiStore.syncAfterApplyOrUndo(outcome)
    aiStore.banner = { text: aiStr('restoredFavoriteToast'), kind: 'ok' }
    const ov = await fetchAssistantOverview(state.config).catch(() => null)
    if (ov) aiStore.overview = ov
    const updated = await proposePlan(state.config, aiStore.goal, false).catch(() => null)
    if (updated) aiStore.setProposal(updated)
  } catch (err) {
    aiStore.banner = { text: String(err), kind: 'error' }
  } finally {
    aiStore.busyAction = null
    refreshAssistantUi()
  }
}

async function runDismissKeepFavorite(scope: 'drawer' | 'modal', closeModal = false): Promise<void> {
  if (!state.config) return
  const session = scope === 'modal' ? aiStore.recommendSession : null
  const plan = scope === 'modal' ? session?.recommendedPlan ?? null : aiStore.proposal
  if (closeModal) {
    aiStore.recommendOpen = false
  }
  aiStore.favCompareOpen = false
  if (plan && plan.changes.length > 0) {
    await dismissRecommendation(state.config, session?.id ?? null, plan).catch(() => undefined)
    if (!closeModal) {
      aiStore.banner = { text: aiStr('keptFavoriteToast'), kind: 'ok' }
      const updated = await proposePlan(state.config, aiStore.goal, false).catch(() => null)
      if (updated) aiStore.setProposal(updated)
    }
  }
  refreshAssistantUi()
}

async function runClearFavorite(): Promise<void> {
  if (!state.config) return
  aiStore.busyAction = 'clear-fav'
  aiStore.banner = null
  refreshAssistantUi()
  try {
    await clearFavorite()
    if (aiStore.overview) aiStore.overview.favorite = null
    aiStore.banner = { text: aiStr('clearedFavoriteToast'), kind: 'ok' }
    const updated = await proposePlan(state.config, aiStore.goal, false).catch(() => null)
    if (updated) aiStore.setProposal(updated)
  } catch (err) {
    aiStore.banner = { text: String(err), kind: 'error' }
  } finally {
    aiStore.busyAction = null
    refreshAssistantUi()
  }
}

async function submitChat(promptText: string): Promise<void> {
  const text = promptText.trim()
  if (!text || !state.config || aiStore.chatBusy) return
  aiStore.messages.push({
    role: 'user',
    text,
    source: 'grounded_engine',
    citedKeys: [],
    verified: true,
    timestamp: Math.floor(Date.now() / 1000),
  })
  aiStore.chatDraft = ''
  aiStore.chatBusy = true
  refreshAssistantUi()
  try {
    const reply = await sendAssistantChat(state.config, text, getLanguage())
    aiStore.messages.push(reply)
  } catch (err) {
    aiStore.banner = { text: String(err), kind: 'error' }
  } finally {
    aiStore.chatBusy = false
    refreshAssistantUi()
    const feed = document.getElementById('bw-ai-chat-feed')
    if (feed) feed.scrollTop = feed.scrollHeight
  }
}

function wireAssistantDomEvents(host: HTMLDivElement): void {
  host.addEventListener('click', async event => {
    const target = event.target as HTMLElement
    const tabBtn = target.closest<HTMLButtonElement>('[data-ai-tab]')
    if (tabBtn?.dataset.aiTab) {
      aiStore.activeTab = tabBtn.dataset.aiTab as AssistantTab
      aiStore.banner = null
      refreshAssistantUi()
      if (aiStore.activeTab === 'monitor' || aiStore.activeTab === 'model') void refreshOverview(false)
      return
    }

    const actionEl = target.closest<HTMLElement>('[data-ai-action]')
    if (!actionEl) return
    const action = actionEl.dataset.aiAction

    switch (action) {
      case 'close-drawer':
        aiStore.drawerOpen = false
        refreshAssistantUi()
        break
      case 'close-recommend':
        aiStore.recommendOpen = false
        aiStore.favCompareOpen = false
        refreshAssistantUi()
        break
      case 'dismiss-recommend':
        await runDismissKeepFavorite('modal', true)
        break
      case 'toggle-fav-compare':
        aiStore.favCompareOpen = !aiStore.favCompareOpen
        refreshAssistantUi()
        break
      case 'keep-favorite': {
        const scope = actionEl.dataset.aiScope === 'modal' ? 'modal' : 'drawer'
        await runDismissKeepFavorite(scope, scope === 'modal')
        break
      }
      case 'open-compare':
        await runCompare()
        break
      case 'close-compare':
        aiStore.compareOpen = false
        refreshAssistantUi()
        break
      case 'apply-compare-selected':
        if (aiStore.compareData?.hybridPlan) {
          await runApply(aiStore.compareData.hybridPlan, aiStore.compareSelectedKeys, aiStore.compareAsNewProfile, false)
        }
        break
      case 'apply-compare-all':
        if (aiStore.compareData?.hybridPlan) {
          await runApply(aiStore.compareData.hybridPlan, aiStore.compareSelectedKeys, aiStore.compareAsNewProfile, true)
        }
        break
      case 'switch-to-profile': {
        const profileName = actionEl.dataset.aiProfile
        if (profileName) await runSwitchProfile(profileName)
        break
      }
      case 'close-explain':
        closeSettingExplain(refreshAssistantUi)
        break
      case 'ask-setting': {
        const key = actionEl.dataset.aiKey
        closeSettingExplain(refreshAssistantUi)
        openAssistantDrawer('chat')
        if (key) {
          const prompt = getLanguage() === 'ar' ? `اشرح لي إعداد ${key}` : `Explain ${key}`
          void submitChat(prompt)
        }
        break
      }
      case 'pick-goal': {
        const goal = actionEl.dataset.aiGoal as AssistantGoal | undefined
        if (goal) {
          const cfg = ensureAssistantConfig(state.config)
          cfg.defaultGoal = goal
          cfg.goalOverridden = true
          void saveConfig().catch(() => undefined)
          await runAnalyze(goal, true)
        }
        break
      }
      case 'analyze-now':
        await runAnalyze(aiStore.goal, false)
        break
      case 'select-all':
      case 'select-none': {
        const scope = actionEl.dataset.aiScope
        const plan = scope === 'modal'
          ? aiStore.recommendSession?.recommendedPlan
          : scope === 'compare'
            ? aiStore.compareData?.hybridPlan
            : aiStore.proposal
        const set = scope === 'modal'
          ? aiStore.recommendSelectedKeys
          : scope === 'compare'
            ? aiStore.compareSelectedKeys
            : aiStore.selectedKeys
        set.clear()
        if (action === 'select-all' && plan) {
          for (const c of plan.changes) set.add(c.key)
        }
        refreshAssistantUi()
        break
      }
      case 'apply-drawer-selected':
        if (aiStore.proposal) await runApply(aiStore.proposal, aiStore.selectedKeys, aiStore.asNewProfile, false)
        break
      case 'apply-drawer-all':
        if (aiStore.proposal) await runApply(aiStore.proposal, aiStore.selectedKeys, aiStore.asNewProfile, true)
        break
      case 'apply-modal-selected':
        if (aiStore.recommendSession?.recommendedPlan) {
          await runApply(aiStore.recommendSession.recommendedPlan, aiStore.recommendSelectedKeys, aiStore.recommendAsNewProfile, false)
        }
        break
      case 'apply-modal-all':
        if (aiStore.recommendSession?.recommendedPlan) {
          await runApply(aiStore.recommendSession.recommendedPlan, aiStore.recommendSelectedKeys, aiStore.recommendAsNewProfile, true)
        }
        break
      case 'undo-last':
        await runUndo()
        break
      case 'pin-favorite':
        await runPinFavorite(actionEl.dataset.aiSession)
        break
      case 'restore-favorite':
        await runRestoreFavorite()
        break
      case 'clear-favorite':
        await runClearFavorite()
        break
      case 'open-session-rec': {
        const id = actionEl.dataset.aiSession
        const session = aiStore.overview?.sessions.find(s => s.id === id)
        if (session) {
          aiStore.drawerOpen = false
          aiStore.openRecommendation(session)
          refreshAssistantUi()
        }
        break
      }
      case 'clear-sessions':
        await clearSessions().catch(err => { aiStore.banner = { text: String(err), kind: 'error' } })
        aiStore.banner = { text: aiStr('clearedSessionsToast'), kind: 'ok' }
        await refreshOverview(false)
        break
      case 'quick-chat': {
        const prompt = actionEl.dataset.aiPrompt
        if (prompt) void submitChat(prompt)
        break
      }
      case 'load-chat-plan': {
        const idx = Number(actionEl.dataset.aiMsg)
        const plan = aiStore.messages[idx]?.proposal
        if (plan) {
          aiStore.goal = plan.goal
          aiStore.setProposal(plan)
          aiStore.activeTab = 'optimize'
          refreshAssistantUi()
        }
        break
      }
      case 'download-sidecar': {
        if (aiStore.downloadingModelId) return
        aiStore.downloadingModelId = 'llama-server'
        aiStore.modelProgress = { modelId: 'llama-server', downloadedBytes: 0, totalBytes: null, stage: 'downloading' }
        aiStore.banner = null
        refreshAssistantUi()
        try {
          await downloadSidecar()
          aiStore.banner = { text: aiStr('sidecarDownloadedToast'), kind: 'ok' }
        } catch (err) {
          aiStore.banner = { text: String(err), kind: 'error' }
        } finally {
          aiStore.downloadingModelId = null
          aiStore.modelProgress = null
          await refreshOverview(false)
        }
        break
      }
      case 'download-model': {
        const modelId = actionEl.dataset.aiModel
        if (!modelId || aiStore.downloadingModelId) return
        aiStore.downloadingModelId = modelId
        aiStore.modelProgress = { modelId, downloadedBytes: 0, totalBytes: null, stage: 'downloading' }
        aiStore.banner = null
        refreshAssistantUi()
        try {
          await downloadModel(modelId)
          aiStore.banner = { text: aiStr('modelDownloadedToast'), kind: 'ok' }
        } catch (err) {
          aiStore.banner = { text: String(err), kind: 'error' }
        } finally {
          aiStore.downloadingModelId = null
          aiStore.modelProgress = null
          await refreshOverview(false)
        }
        break
      }
      case 'import-model': {
        const picked = await pickLocalGgufFile().catch(() => null)
        if (!picked || !state.config) return
        try {
          const updated = await importModel(state.config, picked)
          state.config = updated
          ensureAssistantConfig(state.config)
          aiStore.banner = { text: aiStr('modelImportedToast'), kind: 'ok' }
          await refreshOverview(false)
        } catch (err) {
          aiStore.banner = { text: String(err), kind: 'error' }
          refreshAssistantUi()
        }
        break
      }
      case 'unload-llm':
        await unloadLlm().catch(() => undefined)
        await refreshOverview(false)
        break
      case 'delete-all-data':
        await clearAllAssistantData().catch(err => { aiStore.banner = { text: String(err), kind: 'error' } })
        aiStore.messages = []
        aiStore.setProposal(null)
        aiStore.banner = { text: aiStr('deleteAllConfirm'), kind: 'ok' }
        await refreshOverview(false)
        break
      case 'v15-clean-now':
        await runManualCleanerModal()
        await refreshV15Telemetry()
        refreshAssistantUi()
        break
      case 'v15-open-defender':
        aiStore.drawerOpen = false
        refreshAssistantUi()
        document.getElementById('tab-System')?.click()
        break
    }
  })

  host.addEventListener('change', event => {
    const el = event.target as HTMLInputElement | HTMLSelectElement
    if (el instanceof HTMLInputElement && el.dataset.aiCheck) {
      const key = el.dataset.aiCheck
      const set = el.dataset.aiScope === 'modal'
        ? aiStore.recommendSelectedKeys
        : el.dataset.aiScope === 'compare'
          ? aiStore.compareSelectedKeys
          : aiStore.selectedKeys
      if (el.checked) set.add(key)
      else set.delete(key)
      refreshAssistantUi()
      return
    }
    if (el instanceof HTMLInputElement && el.dataset.aiProfileToggle) {
      if (el.dataset.aiProfileToggle === 'modal') aiStore.recommendAsNewProfile = el.checked
      else if (el.dataset.aiProfileToggle === 'compare') aiStore.compareAsNewProfile = el.checked
      else aiStore.asNewProfile = el.checked
      return
    }
    if (el instanceof HTMLSelectElement && el.dataset.aiCompareSelect) {
      const side = el.dataset.aiCompareSelect
      const nextLeft = side === 'left' ? el.value : aiStore.compareData?.leftProfile
      const nextRight = side === 'right' ? el.value : aiStore.compareData?.rightProfile
      void runCompare(nextLeft, nextRight)
      return
    }
    if (el instanceof HTMLInputElement && el.dataset.aiPref) {
      const cfg = ensureAssistantConfig(state.config)
      const pref = el.dataset.aiPref as 'liveMonitoring' | 'postSessionPopup' | 'inGameNotices'
      cfg[pref] = el.checked
      refreshAssistantUi()
      void saveConfig().catch(() => undefined)
      return
    }
    if (el instanceof HTMLSelectElement && el.dataset.aiSelect === 'analysisMode') {
      const cfg = ensureAssistantConfig(state.config)
      cfg.analysisMode = el.value === 'post_only' ? 'post_only' : 'live_and_post'
      refreshAssistantUi()
      void saveConfig().catch(() => undefined)
      return
    }
    if (el instanceof HTMLInputElement && el.dataset.aiV15Bool) {
      const key = el.dataset.aiV15Bool as V15LaunchKey
      void updateV15LaunchOption(key, el.checked, refreshAssistantUi)
      return
    }
    if (el instanceof HTMLSelectElement && el.dataset.aiV15Select) {
      const key = el.dataset.aiV15Select
      if (key === 'prepareMode' && state.config?.launch) {
        state.config.launch.prepareMode = el.value as 'full' | 'balanced' | 'fast'
        refreshAssistantUi()
        void saveConfig('Prepare Mode').catch(() => undefined)
      } else {
        void updateV15LaunchOption(key as V15LaunchKey, el.value, refreshAssistantUi)
      }
    }
  })

  host.addEventListener('submit', event => {
    const form = event.target as HTMLFormElement
    if (form.id !== 'bw-ai-chat-form') return
    event.preventDefault()
    const input = document.getElementById('bw-ai-chat-input') as HTMLInputElement | null
    if (input) void submitChat(input.value)
  })
}

export function mountAssistant(): void {
  ensureAssistantConfig(state.config)
  const host = ensureRoot()
  if (!mounted) {
    mounted = true
    wireAssistantDomEvents(host)
    wireFabDragging(() => {
      if (aiStore.drawerOpen) {
        aiStore.drawerOpen = false
        refreshAssistantUi()
      } else {
        openAssistantDrawer()
      }
    })
    document.addEventListener('keydown', event => {
      if (event.altKey && !event.ctrlKey && !event.metaKey && event.key.toLowerCase() === 'a') {
        const cfg = ensureAssistantConfig(state.config)
        if (!cfg.enabled) return
        event.preventDefault()
        if (aiStore.drawerOpen) {
          aiStore.drawerOpen = false
          refreshAssistantUi()
        } else {
          openAssistantDrawer()
        }
        return
      }
      if (event.key === 'Escape') {
        if (closeAssistantOverlays()) {
          event.preventDefault()
        }
      }
    })
    document.addEventListener('click', event => {
      const target = event.target as HTMLElement | null
      if (!aiStore.explainKey || !target) return
      if (!target.closest('#bw-ai-explain-popover') && !target.closest('[data-ai-explain]')) {
        closeSettingExplain(refreshAssistantUi)
      }
    })
    void listenAssistantEvents({
      onSessionComplete: record => {
        const cfg = ensureAssistantConfig(state.config)
        if (!cfg.enabled) return
        if (aiStore.overview) {
          aiStore.overview.sessions = [...aiStore.overview.sessions, record].slice(-cfg.maxSessions)
        }
        const hasUseful = record.findings.length > 0 || (record.recommendedPlan?.changes.length ?? 0) > 0
        if (cfg.postSessionPopup && hasUseful) {
          aiStore.openRecommendation(record)
          refreshAssistantUi()
        } else if (hasUseful) {
          aiStore.unreadRecommendCount += 1
          refreshAssistantUi()
        }
      },
      onModelProgress: progress => {
        aiStore.modelProgress = progress
        refreshAssistantUi()
      },
    })
  }
  refreshAssistantUi()
}
