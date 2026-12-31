import { state } from '../state'
import type { AssistantGoal } from '../types'
import { esc } from '../ui'
import { renderNewBadge } from '../v14-stability-rows'
import { v15State } from '../v15-boost'
import { aiEsc, aiStr, formatSecs, isAr, riskText } from './copy'
import { renderDiffChecklist, renderSessionMetricsStrip, renderTrialComparisonBanner, renderVramBar } from './recommend'
import { aiStore, ensureAssistantConfig, type AssistantTab } from './store'

function renderSwitchInline(attr: string, checked: boolean, aria: string): string {
  return `<span class="switch">
    <input type="checkbox" role="switch" ${attr} aria-label="${esc(aria)}"${checked ? ' checked' : ''}>
    <span class="switch-track" aria-hidden="true"></span>
  </span>`
}

function renderOptimizeTab(): string {
  const ar = isAr()
  const ov = aiStore.overview
  const profile = ov?.profile
  const plan = aiStore.proposal
  const busy = aiStore.busyAction !== null
  const selectedCount = plan ? plan.changes.filter(c => aiStore.selectedKeys.has(c.key)).length : 0
  const latestSessionFindings = ov?.sessions?.length ? ov.sessions[ov.sessions.length - 1].findings.length : 0

  const goals: readonly [AssistantGoal, string, string][] = [
    ['handheld', aiStr('goalHandheld'), aiStr('goalHandheldNote')],
    ['balanced', aiStr('goalBalanced'), aiStr('goalBalancedNote')],
    ['max-smoothness', aiStr('goalSmooth'), aiStr('goalSmoothNote')],
    ['visual-quality', aiStr('goalQuality'), aiStr('goalQualityNote')],
  ]

  const deviceCard = profile ? `
    <div class="bw-ai-card">
      <div class="bw-ai-card-head">
        <h4 class="bw-ai-card-title">${aiEsc('yourHardware')}</h4>
        <span class="bw-ai-pill ok">${esc(ar ? profile.formFactorAr : profile.formFactorEn)}</span>
      </div>
      <div class="bw-ai-spec-grid">
        <div class="bw-ai-spec">
          <div class="bw-ai-spec-k">GPU</div>
          <div class="bw-ai-spec-v" title="${esc(profile.gpuName)}">${esc(profile.gpuName)}</div>
        </div>
        <div class="bw-ai-spec">
          <div class="bw-ai-spec-k">${aiEsc('vramBudget')}</div>
          <div class="bw-ai-spec-v" dir="ltr">${profile.effectiveVramBudgetGb.toFixed(1)} GB (${profile.vramGb.toFixed(1)} GB)</div>
        </div>
        <div class="bw-ai-spec">
          <div class="bw-ai-spec-k">${aiEsc('ramLabel')} · ${aiEsc('coresLabel')}</div>
          <div class="bw-ai-spec-v" dir="ltr">${profile.systemRamGb.toFixed(1)} GB · ${profile.logicalCores}T</div>
        </div>
        <div class="bw-ai-spec">
          <div class="bw-ai-spec-k">${aiEsc('displayLabel')}</div>
          <div class="bw-ai-spec-v" dir="ltr">${profile.displayWidth}×${profile.displayHeight} · ${aiEsc('kbReady', ov.kbCount)}</div>
        </div>
      </div>
    </div>` : ''

  const fav = ov?.favorite
  const favWhen = fav?.pinnedAt
    ? new Date(fav.pinnedAt * 1000).toLocaleString(ar ? 'ar' : undefined, { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' })
    : ''
  const favMetricsText = fav?.metrics && (fav.metrics.avgFps != null || fav.metrics.p50Fps != null)
    ? `${(fav.metrics.avgFps ?? fav.metrics.p50Fps ?? 0).toFixed(1)} Avg · ${(fav.metrics.p50Fps ?? fav.metrics.avgFps ?? 0).toFixed(1)} P50${fav.metrics.p1LowFps != null ? ` · ${fav.metrics.p1LowFps.toFixed(1)} 1% Low` : ''}`
    : ''

  const favoriteCard = fav ? `
    <div class="bw-ai-card bw-ai-fav-card">
      <div class="bw-ai-card-head">
        <h4 class="bw-ai-card-title">★ ${esc(fav.label)}${favWhen ? ` <span class="bw-ai-diff-reason">(${esc(favWhen)})</span>` : ''}</h4>
        <span class="bw-ai-pill ${fav.matchesCurrent ? 'star' : 'trial'}">
          ${fav.matchesCurrent ? aiEsc('favoriteActiveBadge') : aiEsc('favoriteTrialBadge', fav.diffCountFromCurrent)}
        </span>
      </div>
      ${favMetricsText ? `<div class="bw-ai-diff-reason" dir="ltr">★ ${esc(favMetricsText)}</div>` : ''}
      ${fav.highlights.length ? `<div class="bw-ai-fav-chips">${fav.highlights.map(h => `<span class="bw-ai-pill" dir="ltr">${esc(h)}</span>`).join('')}</div>` : ''}
      <div class="bw-ai-actions-row">
        ${!fav.matchesCurrent ? `
          <button type="button" class="btn sm primary" data-ai-action="restore-favorite"${busy ? ' disabled' : ''}>
            ↩ ${busy && aiStore.busyAction === 'restore-fav' ? aiEsc('restoringFavorite') : aiEsc('restoreFavoriteBtn')}
          </button>` : ''}
        <button type="button" class="btn sm" data-ai-action="pin-favorite"${busy ? ' disabled' : ''}>
          ★ ${busy && aiStore.busyAction === 'pin-fav' ? aiEsc('pinningFavorite') : (fav.matchesCurrent ? aiEsc('pinFavoriteBtn') : aiEsc('updateFavoriteBtn'))}
        </button>
        <button type="button" class="btn sm ghost" data-ai-action="clear-favorite"${busy ? ' disabled' : ''}>
          ${aiEsc('clearFavoriteBtn')}
        </button>
      </div>
    </div>` : `
    <div class="bw-ai-card">
      <div class="bw-ai-card-head">
        <h4 class="bw-ai-card-title">★ ${aiEsc('favoriteHeading')}${renderNewBadge()}</h4>
        <button type="button" class="btn sm" data-ai-action="pin-favorite"${busy ? ' disabled' : ''}>
          ★ ${busy && aiStore.busyAction === 'pin-fav' ? aiEsc('pinningFavorite') : aiEsc('pinFavoriteBtn')}
        </button>
      </div>
      <p class="bw-ai-diff-reason">${aiEsc('favoriteEmptyNote')}</p>
    </div>`

  const planCard = plan ? `
    <div class="bw-ai-card">
      <div class="bw-ai-card-head">
        <div class="bw-ai-actions-row">
          <span class="bw-ai-pill accent">${esc(ar ? plan.goalLabelAr : plan.goalLabelEn)}</span>
          ${plan.isExperimentalTrial ? `<span class="bw-ai-pill trial">🧪 ${aiEsc('experimentalTrialPill')}</span>` : ''}
        </div>
        <span class="bw-ai-pill">${aiEsc('confidenceLabel', Math.round(plan.confidence * 100))} · ${esc(riskText(plan.risk))}</span>
      </div>
      ${renderTrialComparisonBanner(plan, busy, 'drawer')}
      ${renderVramBar(plan)}
      ${renderDiffChecklist(plan, aiStore.selectedKeys, 'drawer', latestSessionFindings > 0)}
      ${plan.changes.length > 0 ? `
        <label class="bw-ai-check-row">
          <input type="checkbox" data-ai-profile-toggle="drawer"${aiStore.asNewProfile ? ' checked' : ''}>
          <span>${aiEsc('saveAsProfile')}</span>
        </label>
        <div class="bw-ai-actions-row">
          <button type="button" class="btn sm primary" data-ai-action="apply-drawer-selected"${busy || selectedCount === 0 ? ' disabled' : ''}>
            ${busy && aiStore.busyAction === 'apply' ? aiEsc('applying') : aiEsc('applySelected', selectedCount)}
          </button>
          <button type="button" class="btn sm" data-ai-action="apply-drawer-all"${busy ? ' disabled' : ''}>
            ${aiEsc('applyAll', plan.changes.length)}
          </button>
        </div>` : ''}
      ${plan.alternatives.length ? `
        <div>
          <div class="bw-ai-spec-k" style="margin-bottom:6px">${aiEsc('alternativesHeading')}</div>
          <div class="bw-ai-alts">
            ${plan.alternatives.map(alt => `
              <button type="button" class="bw-ai-chip" data-ai-action="pick-goal" data-ai-goal="${esc(alt.goal)}">
                ${esc(ar ? alt.labelAr : alt.labelEn)} · ${alt.estimatedVramGb.toFixed(1)} GB (${alt.changeCount})
              </button>`).join('')}
          </div>
        </div>` : ''}
      ${plan.advisories.length ? `
        <div>
          <div class="bw-ai-spec-k" style="margin-bottom:6px">${aiEsc('advisoriesHeading')}</div>
          ${plan.advisories.map(adv => `<div class="bw-ai-finding ${esc(adv.severity)}"><p class="bw-ai-finding-detail">${esc(ar ? adv.textAr : adv.textEn)}</p></div>`).join('')}
        </div>` : ''}
    </div>` : ''

  const launch = state.config?.launch
  const scan = v15State.lastScan
  const ram = scan?.ram
  const cleanerOn = Boolean(launch?.backgroundCleaner)
  const cleanerMode = launch?.backgroundCleanerMode ?? 'confirm'
  const prepMode = launch?.prepareMode ?? 'balanced'
  const preloadMode = launch?.preloadNoDepthMode ?? 'auto'
  const preWarmOn = Boolean(launch?.backgroundPreWarm)
  const defenderOk = v15State.defenderExcluded

  const boostCard = `
    <div class="bw-ai-card bw-ai-boost-card">
      <div class="bw-ai-card-head">
        <h4 class="bw-ai-card-title">⚡ ${esc(ar ? 'تسريع الشيدرز وتنظيف الخلفية' : 'Shader Speedup & Background Boost')}${renderNewBadge()}</h4>
        ${ram ? `<span class="bw-ai-pill ${ram.lowHeadroom ? 'warn' : 'ok'}" dir="ltr">${ram.availPhysMb} MB ${esc(ar ? 'حر' : 'free')}</span>` : ''}
      </div>
      ${scan && scan.apps.length > 0 ? `
        <p class="bw-ai-diff-reason">${esc(ar
          ? `تم رصد ${scan.apps.length} تطبيق(ات) خلفية تستهلك ~${scan.totalRecoverableMb} MB RAM. يُنصح بتفعيل المنظّف على الأجهزة ذات 16 GB أو أقل لمنع تباطؤ بابينق الشيدرز والتجمّد.`
          : `Detected ${scan.apps.length} heavy background app(s) using ~${scan.totalRecoverableMb} MB RAM. Enabling Game Boost is recommended on ≤ 16 GB devices to prevent shader throttling & stutters.`)}</p>` : ''}
      <div class="bw-ai-boost-rows">
        <div class="bw-ai-card-head">
          <span class="bw-ai-boost-lbl">${esc(ar ? 'منظّف تطبيقات الخلفية قبل اللعب' : 'Background App Cleaner before Play')}</span>
          ${renderSwitchInline('data-ai-v15-bool="backgroundCleaner"', cleanerOn, 'Background App Cleaner')}
        </div>
        ${cleanerOn ? `
          <div class="bw-ai-card-head">
            <span class="bw-ai-boost-lbl">${esc(ar ? 'أسلوب التنظيف' : 'Cleaner Mode')}</span>
            <select class="select-native bw-ai-mini-sel" data-ai-v15-select="backgroundCleanerMode">
              <option value="confirm"${cleanerMode === 'confirm' ? ' selected' : ''}>${esc(ar ? 'تأكيد سريع' : 'Confirm Popup')}</option>
              <option value="auto"${cleanerMode === 'auto' ? ' selected' : ''}>${esc(ar ? 'تلقائي صامت' : 'Silent Auto')}</option>
            </select>
          </div>` : ''}
        <div class="bw-ai-card-head">
          <span class="bw-ai-boost-lbl">${esc(ar ? 'وضع تحضير الشيدرز (Prepare)' : 'Prepare Shaders Mode')}</span>
          <select class="select-native bw-ai-mini-sel" data-ai-v15-select="prepareMode">
            <option value="balanced"${prepMode === 'balanced' ? ' selected' : ''}>${esc(ar ? 'متوازن Balanced (موصى به)' : 'Balanced (Recommended)')}</option>
            <option value="fast"${prepMode === 'fast' ? ' selected' : ''}>${esc(ar ? 'سريع Fast' : 'Fast')}</option>
            <option value="full"${prepMode === 'full' ? ' selected' : ''}>${esc(ar ? 'كامل Full' : 'Full')}</option>
          </select>
        </div>
        <div class="bw-ai-card-head">
          <span class="bw-ai-boost-lbl">${aiEsc('quickLaunchLabel')}</span>
          <select class="select-native bw-ai-mini-sel" data-ai-v15-select="preloadNoDepthMode">
            <option value="auto"${preloadMode === 'auto' ? ' selected' : ''}>${aiEsc('quickLaunchAuto')}</option>
            <option value="drawn"${preloadMode === 'drawn' ? ' selected' : ''}>${aiEsc('quickLaunchDrawn')}</option>
          </select>
        </div>
        <div class="bw-ai-card-head">
          <span class="bw-ai-boost-lbl">${esc(ar ? 'التسخين الخلفي الصامت للشيدرز' : 'Silent Background Pre-Warm')}</span>
          ${renderSwitchInline('data-ai-v15-bool="backgroundPreWarm"', preWarmOn, 'Silent Background Pre-Warm')}
        </div>
      </div>
      <div class="bw-ai-actions-row">
        <button type="button" class="btn sm primary" data-ai-action="v15-clean-now">🧹 ${esc(ar ? 'فحص وتنظيف الآن' : 'Scan & Clean Now')}</button>
        ${defenderOk === false ? `<button type="button" class="btn sm" data-ai-action="v15-open-defender">🛡 ${esc(ar ? 'استثناء Defender للكاش' : 'Exclude Cache in Defender')}</button>` : ''}
      </div>
    </div>`

  return `
    ${favoriteCard}
    ${deviceCard}
    ${boostCard}
    <div class="bw-ai-card">
      <h4 class="bw-ai-card-title">${aiEsc('chooseGoal')}</h4>
      <div class="bw-ai-goals" role="group">
        ${goals.map(([id, name, note]) => `
          <button type="button" class="bw-ai-goal-btn" data-ai-action="pick-goal" data-ai-goal="${id}" aria-pressed="${aiStore.goal === id}">
            <strong>${esc(name)}</strong>
            <span>${esc(note)}</span>
          </button>`).join('')}
      </div>
      <div class="bw-ai-actions-row">
        <button type="button" class="btn sm primary" data-ai-action="analyze-now"${busy ? ' disabled' : ''}>
          ✦ ${busy && aiStore.busyAction === 'analyze' ? aiEsc('analyzing') : aiEsc('analyzeBtn')}
        </button>
        <button type="button" class="btn sm" data-ai-action="open-compare"${busy ? ' disabled' : ''}>
          ⇄ ${aiEsc('compareProfilesBtn')}${renderNewBadge()}
        </button>
        ${ov?.canUndo ? `
          <button type="button" class="btn sm" data-ai-action="undo-last"${busy ? ' disabled' : ''}>
            ${busy && aiStore.busyAction === 'undo' ? aiEsc('undoing') : aiEsc('undoLast')}
          </button>` : ''}
      </div>
    </div>
    ${planCard}`
}

function renderMonitorTab(): string {
  const ar = isAr()
  const cfg = ensureAssistantConfig(state.config)
  const ov = aiStore.overview
  const sessions = ov?.sessions ?? []
  const latest = sessions.length ? sessions[sessions.length - 1] : null
  const fav = ov?.favorite
  const bestId = ov?.bestSessionId
  const busy = aiStore.busyAction !== null

  const quickBar = (ov?.canUndo || fav) ? `
    <div class="bw-ai-card bw-ai-fav-card">
      <div class="bw-ai-actions-row">
        ${fav && !fav.matchesCurrent ? `
          <button type="button" class="btn sm primary" data-ai-action="restore-favorite"${busy ? ' disabled' : ''}>
            ↩ ${busy && aiStore.busyAction === 'restore-fav' ? aiEsc('restoringFavorite') : aiEsc('restoreFavoriteBtn')}
          </button>` : ''}
        ${ov?.canUndo ? `
          <button type="button" class="btn sm" data-ai-action="undo-last"${busy ? ' disabled' : ''}>
            ${busy && aiStore.busyAction === 'undo' ? aiEsc('undoing') : aiEsc('undoLast')}
          </button>` : ''}
        <button type="button" class="btn sm" data-ai-action="pin-favorite"${busy ? ' disabled' : ''}>
          ★ ${fav ? aiEsc('updateFavoriteBtn') : aiEsc('pinFavoriteBtn')}
        </button>
      </div>
    </div>` : ''

  const controlsCard = `
    <div class="bw-ai-card">
      <div class="bw-ai-card-head">
        <h4 class="bw-ai-card-title">${aiEsc('analysisModeLabel')}</h4>
        <select class="select-native" style="max-width:210px" data-ai-select="analysisMode" aria-label="${aiEsc('analysisModeLabel')}">
          <option value="live_and_post"${cfg.analysisMode === 'live_and_post' ? ' selected' : ''}>${aiEsc('modeLiveAndPost')}</option>
          <option value="post_only"${cfg.analysisMode === 'post_only' ? ' selected' : ''}>${aiEsc('modePostOnly')}</option>
        </select>
      </div>
      <div class="bw-ai-card-head">
        <span style="font-size:12.5px">${aiEsc('postPopupLabel')}</span>
        ${renderSwitchInline('data-ai-pref="postSessionPopup"', cfg.postSessionPopup, aiStr('postPopupLabel'))}
      </div>
      <div class="bw-ai-card-head">
        <span style="font-size:12.5px">${aiEsc('inGameNoticesLabel')}</span>
        ${renderSwitchInline('data-ai-pref="inGameNotices"', cfg.inGameNotices, aiStr('inGameNoticesLabel'))}
      </div>
    </div>`

  const latestCard = latest ? `
    <div class="bw-ai-card">
      <div class="bw-ai-card-head">
        <h4 class="bw-ai-card-title">${aiEsc('findingsHeading', latest.findings.length)}</h4>
        <button type="button" class="btn sm primary" data-ai-action="open-session-rec" data-ai-session="${esc(latest.id)}">
          ${aiEsc('openRecommendBtn')}
        </button>
      </div>
      ${renderSessionMetricsStrip(latest)}
      ${latest.findings.length
        ? latest.findings.map(f => `
          <div class="bw-ai-finding ${esc(f.severity)}">
            <div class="bw-ai-finding-title">${esc(ar ? f.titleAr : f.titleEn)}</div>
            <p class="bw-ai-finding-detail">${esc(ar ? f.detailAr : f.detailEn)}</p>
          </div>`).join('')
        : `<div class="bw-ai-banner ok">${aiEsc('noFindings')}</div>`}
    </div>` : ''

  const historyCard = `
    <div class="bw-ai-card">
      <div class="bw-ai-card-head">
        <h4 class="bw-ai-card-title">${aiEsc('recentSessions', sessions.length)}</h4>
        ${sessions.length ? `<button type="button" class="btn sm ghost" data-ai-action="clear-sessions">${aiEsc('clearSessionsBtn')}</button>` : ''}
      </div>
      ${sessions.length === 0
        ? `<p class="bw-ai-diff-reason">${aiEsc('noSessionsYet')}</p>`
        : [...sessions].reverse().map(s => {
            const when = new Date(s.endedAt * 1000).toLocaleString(ar ? 'ar' : undefined, { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' })
            const fpsPart = s.metrics.avgFps != null ? ` · ${s.metrics.avgFps.toFixed(0)} FPS` : ''
            const isBest = Boolean(bestId && s.id === bestId)
            const isFavSession = Boolean(fav?.metrics?.sessionId && fav.metrics.sessionId === s.id)
            return `<div class="bw-ai-session-row">
              <div class="bw-ai-session-meta">
                <strong>${esc(when)} · ${esc(formatSecs(s.durationSecs))}${esc(fpsPart)} ${isFavSession ? `<span class="bw-ai-pill star">★ ${aiEsc('favoriteHeading')}</span>` : isBest ? `<span class="bw-ai-pill star">★ ${aiEsc('bestRecordedPill')}</span>` : ''}</strong>
                <span>${s.liveMonitored ? aiEsc('monitoredBadge') : aiEsc('postOnlyBadge')} · ${aiEsc('findingsHeading', s.findings.length)}</span>
              </div>
              <button type="button" class="btn sm" data-ai-action="open-session-rec" data-ai-session="${esc(s.id)}">${aiEsc('openRecommendBtn')}</button>
            </div>`
          }).join('')}
    </div>`

  return quickBar + controlsCard + latestCard + historyCard
}

function renderChatTab(): string {
  const prompts: [string, boolean][] = [
    [aiStr('quickPrompt1'), false],
    [aiStr('quickPrompt2'), false],
    [aiStr('quickPrompt3'), false],
    [aiStr('quickPrompt4'), false],
    [aiStr('quickPrompt5'), false],
    [aiStr('quickPrompt6'), false],
    [aiStr('quickPrompt7'), true],
    [aiStr('quickPrompt8'), true],
  ]

  const feedHtml = aiStore.messages.length === 0
    ? `<div class="bw-ai-msg">${aiEsc('chatIntro')}</div>`
    : aiStore.messages.map((m, idx) => `
      <div class="bw-ai-msg ${m.role === 'user' ? 'user' : 'assistant'}">
        <div>${esc(m.text)}</div>
        ${m.role === 'assistant' ? `
          <div class="bw-ai-msg-meta">
            ${m.verified ? `<span class="bw-ai-pill ok">✓ ${aiEsc('verifiedBadge')}</span>` : ''}
            <span class="bw-ai-pill">${m.source === 'local_llm' ? aiEsc('sourceLlm') : aiEsc('sourceEngine')}</span>
            ${m.proposal && m.proposal.changes.length > 0 ? `
              <button type="button" class="btn sm primary" data-ai-action="load-chat-plan" data-ai-msg="${idx}">
                ✦ ${aiEsc('reviewInOptimizer')} (${m.proposal.changes.length})
              </button>` : ''}
          </div>` : ''}
      </div>`).join('')

  return `
    <div class="bw-ai-chat-wrap">
      <div class="bw-ai-chips">
        ${prompts.map(([p, isNew]) => `<button type="button" class="bw-ai-chip" data-ai-action="quick-chat" data-ai-prompt="${esc(p)}">${esc(p)}${isNew ? renderNewBadge() : ''}</button>`).join('')}
      </div>
      <div class="bw-ai-chat-feed" id="bw-ai-chat-feed">${feedHtml}</div>
      <form class="bw-ai-chat-form" id="bw-ai-chat-form">
        <input type="text" class="bw-ai-chat-input" id="bw-ai-chat-input" value="${esc(aiStore.chatDraft)}"
          placeholder="${aiEsc('chatPlaceholder')}"${aiStore.chatBusy ? ' disabled' : ''}>
        <button type="submit" class="btn sm primary"${aiStore.chatBusy ? ' disabled' : ''}>
          ${aiStore.chatBusy ? aiEsc('thinking') : aiEsc('sendBtn')}
        </button>
      </form>
    </div>`
}

function renderModelTab(): string {
  const ar = isAr()
  const ms = aiStore.overview?.modelStatus
  const prog = aiStore.modelProgress

  const pct = prog && prog.totalBytes && prog.totalBytes > 0
    ? Math.min(100, Math.round((prog.downloadedBytes / prog.totalBytes) * 100))
    : 0
  const isDownloadingSidecar = aiStore.downloadingModelId === 'llama-server'

  return `
    <div class="bw-ai-card">
      <div class="bw-ai-card-head">
        <h4 class="bw-ai-card-title">${aiEsc('modelHeading')}</h4>
        <span class="bw-ai-pill ${ms?.sidecarRunning ? 'ok' : ''}">
          ${ms?.sidecarRunning ? aiEsc('sidecarRunning') : aiEsc('sidecarIdle')}
        </span>
      </div>
      <p class="bw-ai-diff-reason">${aiEsc('modelNotice')}</p>
      <div class="bw-ai-spec">
        <div class="bw-ai-spec-k">${aiEsc('sidecarStatusLabel')}</div>
        <div class="bw-ai-spec-v is-wrap">${ms?.sidecarBinaryFound ? aiEsc('sidecarFound') : aiEsc('sidecarMissing')}</div>
        ${ms?.sidecarPath ? `<div class="bw-ai-popover-key" dir="ltr" style="margin-top:4px">${esc(ms.sidecarPath)}</div>` : ''}
      </div>
      ${!ms?.sidecarBinaryFound ? `
        <p class="bw-ai-diff-reason">${aiEsc('sidecarOptInNote')}</p>
        ${isDownloadingSidecar && prog ? `
          <div class="bw-ai-vram-bar">
            <div class="bw-ai-vram-row">
              <span>${prog.stage === 'verifying' ? aiEsc('verifyingSidecar') : aiEsc('downloadingSidecar', pct)}</span>
              <span dir="ltr">${(prog.downloadedBytes / (1024 * 1024)).toFixed(1)} MB</span>
            </div>
            <div class="bw-ai-vram-track"><div class="bw-ai-vram-fill" style="width:${pct}%"></div></div>
          </div>` : ''}
        <div class="bw-ai-actions-row">
          <button type="button" class="btn sm primary" data-ai-action="download-sidecar"${aiStore.downloadingModelId !== null ? ' disabled' : ''}>
            ${aiEsc('downloadSidecarBtn')}
          </button>
        </div>` : ''}
    </div>

    ${(ms?.catalog ?? []).map(entry => {
      const isRec = ms?.recommendedModelId === entry.id
      const isDownloading = aiStore.downloadingModelId === entry.id
      return `<div class="bw-ai-card">
        <div class="bw-ai-card-head">
          <h4 class="bw-ai-card-title">${esc(entry.name)}</h4>
          <div class="bw-ai-actions-row">
            ${isRec ? `<span class="bw-ai-pill accent">${aiEsc('modelRecommended')}</span>` : ''}
            <span class="bw-ai-pill ${entry.installed ? 'ok' : ''}">${entry.installed ? aiEsc('modelInstalled') : aiEsc('modelNotInstalled')}</span>
          </div>
        </div>
        <p class="bw-ai-diff-reason">${esc(ar ? entry.summaryAr : entry.summaryEn)}</p>
        ${isDownloading && prog ? `
          <div class="bw-ai-vram-bar">
            <div class="bw-ai-vram-row">
              <span>${prog.stage === 'verifying' ? aiEsc('verifyingGguf') : aiEsc('downloadingPct', pct)}</span>
              <span dir="ltr">${(prog.downloadedBytes / (1024 * 1024)).toFixed(0)} MB</span>
            </div>
            <div class="bw-ai-vram-track"><div class="bw-ai-vram-fill" style="width:${pct}%"></div></div>
          </div>` : ''}
        <div class="bw-ai-actions-row">
          ${!entry.installed ? `
            <button type="button" class="btn sm primary" data-ai-action="download-model" data-ai-model="${esc(entry.id)}"${aiStore.downloadingModelId !== null ? ' disabled' : ''}>
              ${aiEsc('downloadModelBtn', entry.sizeGb.toFixed(1))}
            </button>` : `<span class="bw-ai-popover-key" dir="ltr">${esc(entry.path ?? '')}</span>`}
        </div>
      </div>`
    }).join('')}

    <div class="bw-ai-card">
      <div class="bw-ai-actions-row">
        <button type="button" class="btn sm" data-ai-action="import-model">${aiEsc('importGgufBtn')}</button>
        ${ms?.sidecarRunning ? `<button type="button" class="btn sm" data-ai-action="unload-llm">${aiEsc('unloadLlmBtn')}</button>` : ''}
        <button type="button" class="btn sm ghost" data-ai-action="delete-all-data">${aiEsc('deleteAllDataBtn')}</button>
      </div>
    </div>`
}

export function renderAssistantDrawer(): string {
  const cfg = ensureAssistantConfig(state.config)
  const open = aiStore.drawerOpen
  const playing = !!state.process?.active && state.process.kind === 'play'

  const tabs: readonly [AssistantTab, string][] = [
    ['optimize', aiStr('tabOptimize')],
    ['monitor', aiStr('tabMonitor')],
    ['chat', aiStr('tabChat')],
    ['model', aiStr('tabModel')],
  ]

  let bodyHtml = ''
  if (open) {
    switch (aiStore.activeTab) {
      case 'optimize': bodyHtml = renderOptimizeTab(); break
      case 'monitor': bodyHtml = renderMonitorTab(); break
      case 'chat': bodyHtml = renderChatTab(); break
      case 'model': bodyHtml = renderModelTab(); break
    }
  }

  return `
    <div class="bw-ai-backdrop${open ? ' open' : ''}" id="bw-ai-backdrop" data-ai-action="close-drawer"></div>
    <aside class="bw-ai-drawer${open ? ' open' : ''}" id="bw-ai-drawer" role="dialog" aria-modal="true"
      aria-label="${aiEsc('assistantName')}" aria-hidden="${!open}">
      <div class="bw-ai-drawer-head">
        <div class="bw-ai-head-top">
          <div class="bw-ai-brand">
            <span class="bw-ai-fab-glyph" aria-hidden="true">✦</span>
            <div>
              <h2 class="bw-ai-brand-title">${aiEsc('assistantName')}</h2>
              <p class="bw-ai-brand-sub">${aiEsc('assistantSubtitle')}</p>
            </div>
          </div>
          <button type="button" class="btn sm ghost" data-ai-action="close-drawer" aria-label="${aiEsc('close')}">✕</button>
        </div>

        <div class="bw-ai-monitor-bar">
          <div class="bw-ai-monitor-left">
            <span class="bw-ai-status-dot${cfg.liveMonitoring ? ' on' : ''}"></span>
            <span>${playing && cfg.liveMonitoring ? aiEsc('livePlayingNow') : aiEsc('liveMonitorLabel')}</span>
          </div>
          ${renderSwitchInline('data-ai-pref="liveMonitoring"', cfg.liveMonitoring, aiStr('liveMonitorLabel'))}
        </div>
      </div>

      <div class="bw-ai-tabs" role="tablist">
        ${tabs.map(([id, text]) => `
          <button type="button" class="bw-ai-tab" role="tab" data-ai-tab="${id}" aria-selected="${aiStore.activeTab === id}">
            ${esc(text)}
          </button>`).join('')}
      </div>

      <div class="bw-ai-drawer-body" id="bw-ai-drawer-body">
        ${aiStore.banner ? `<div class="bw-ai-banner ${aiStore.banner.kind}">${esc(aiStore.banner.text)}</div>` : ''}
        ${bodyHtml}
      </div>
    </aside>`
}
