import { aiEsc, aiStr, formatSecs, isAr, riskText, verdictText } from './copy'
import { aiStore } from './store'
import type { PlanProposal, SessionRecord } from '../types'
import { esc } from '../ui'

function renderDiffChecklist(plan: PlanProposal, selected: Set<string>, scope: 'drawer' | 'modal' | 'compare', hasFindings = false): string {
  if (!plan.changes.length) {
    const stressed = hasFindings
      || plan.findingsUsed.length > 0
      || plan.advisories.some(a => a.id === 'at_safe_floor' || a.severity !== 'info')
    if (stressed) {
      return `<div class="bw-ai-banner warn">${aiEsc('noFurtherSafeChanges')}</div>`
    }
    return `<div class="bw-ai-banner ok">${aiEsc('noChangesNeeded')}</div>`
  }
  const ar = isAr()
  const countSelected = plan.changes.filter(c => selected.has(c.key)).length
  return `
    <div class="bw-ai-card-head">
      <h4 class="bw-ai-card-title">${aiEsc('proposedChanges', countSelected, plan.changes.length)}</h4>
      <div class="bw-ai-actions-row">
        <button type="button" class="btn sm ghost" data-ai-action="select-all" data-ai-scope="${scope}">${aiEsc('selectAll')}</button>
        <button type="button" class="btn sm ghost" data-ai-action="select-none" data-ai-scope="${scope}">${aiEsc('selectNone')}</button>
      </div>
    </div>
    <div class="bw-ai-diff-list">
      ${plan.changes.map(change => {
        const checked = selected.has(change.key)
        const reason = ar ? change.reasonAr : change.reasonEn
        return `<label class="bw-ai-diff-item">
          <input type="checkbox" data-ai-check="${esc(change.key)}" data-ai-scope="${scope}"${checked ? ' checked' : ''}>
          <div>
            <div class="bw-ai-diff-head">
              <span class="bw-ai-diff-name">${esc(change.label)}</span>
              <span class="bw-ai-diff-vals">
                <span class="bw-ai-val-from">${esc(change.from)}</span>
                <span>→</span>
                <span class="bw-ai-val-to">${esc(change.to)}</span>
              </span>
            </div>
            <p class="bw-ai-diff-reason">${esc(reason)}</p>
          </div>
        </label>`
      }).join('')}
    </div>`
}

export function renderVramBar(plan: PlanProposal): string {
  const budget = Math.max(0.1, plan.fit.budgetGb)
  const observed = plan.fit.observedPeakGb
  const effectiveGb = observed != null && observed > plan.fit.afterGb && plan.changes.length === 0
    ? observed
    : plan.fit.afterGb
  const pct = Math.min(100, Math.round((effectiveGb / budget) * 100))
  const observedOver = observed != null && observed >= budget * 0.98 && plan.changes.length === 0
  const observedTight = observed != null && observed >= budget * 0.90 && plan.changes.length === 0
  const verdict = observedOver ? 'over' : observedTight && plan.fit.afterVerdict.toLowerCase() === 'fits'
    ? 'tight'
    : plan.fit.afterVerdict.toLowerCase()
  const cls = verdict === 'over' ? 'over' : verdict === 'tight' ? 'tight' : ''
  const pillCls = verdict === 'over' ? 'danger' : verdict === 'tight' ? 'warn' : 'ok'
  const observedPart = observed != null && observed > 0
    ? ` · ${aiEsc('vramObservedLabel')}: <strong dir="ltr">${observed.toFixed(1)} GB</strong>`
    : ''
  return `
    <div class="bw-ai-vram-bar">
      <div class="bw-ai-vram-row">
        <span>${aiEsc('vramEstimate')}: <strong dir="ltr">${plan.fit.beforeGb.toFixed(1)} → ${plan.fit.afterGb.toFixed(1)} / ${plan.fit.budgetGb.toFixed(1)} GB</strong>${observedPart}</span>
        <span class="bw-ai-pill ${pillCls}">${esc(verdictText(verdict))}</span>
      </div>
      <div class="bw-ai-vram-track" aria-hidden="true">
        <div class="bw-ai-vram-fill ${cls}" style="width:${pct}%"></div>
      </div>
    </div>`
}

export function renderSessionMetricsStrip(session: SessionRecord): string {
  const m = session.metrics
  const tiles: [string, string][] = [
    [aiStr('metricDuration'), formatSecs(session.durationSecs)],
    [aiStr('metricAvgFps'), m.avgFps != null ? `${m.avgFps.toFixed(0)} FPS` : '—'],
    [aiStr('metricLowFps'), m.p1LowFps != null ? `${m.p1LowFps.toFixed(0)} FPS` : '—'],
    [aiStr('metricVramPeak'), m.vramPeakMb != null ? `${(m.vramPeakMb / 1024).toFixed(1)} GB` : '—'],
    [aiStr('metricSpikes'), String(m.stutterSpikes)],
  ]
  return `<div class="bw-ai-metrics-strip">
    ${tiles.map(([k, v]) => `<div class="bw-ai-metric-tile"><span>${esc(k)}</span><strong>${esc(v)}</strong></div>`).join('')}
  </div>`
}

export function renderTrialComparisonBanner(
  plan: PlanProposal,
  busy: boolean,
  scope: 'drawer' | 'modal' = 'drawer',
): string {
  const cmp = plan.trialComparison
  if (!cmp || cmp.verdict === 'matches_favorite') return ''
  const ar = isAr()
  const fav = aiStore.overview?.favorite
  const favDiffMap = new Map((fav?.diffsFromCurrent ?? []).map(d => [d.key, d.favoriteValue]))

  const comparingProposal = plan.changes.length > 0
  const compareRows: { label: string; favVal: string; otherVal: string }[] = comparingProposal
    ? plan.changes.map(ch => ({
        label: ch.label,
        favVal: favDiffMap.get(ch.key) ?? ch.from,
        otherVal: ch.to,
      }))
    : (fav && !fav.matchesCurrent ? (fav.diffsFromCurrent ?? []) : []).map(d => ({
        label: d.label,
        favVal: d.favoriteValue,
        otherVal: d.currentValue,
      }))

  const cls = cmp.verdict === 'worse_than_favorite'
    ? 'is-worse'
    : cmp.verdict === 'better_than_favorite'
      ? 'is-better'
      : ''
  const favFps = cmp.favoriteAvgFps != null || cmp.favoriteP50Fps != null
    ? `★ ${esc(cmp.favoriteLabel)}: ${(cmp.favoriteAvgFps ?? cmp.favoriteP50Fps ?? 0).toFixed(1)} FPS${cmp.favoriteP1LowFps != null ? ` (1% Low ${cmp.favoriteP1LowFps.toFixed(1)})` : ''}`
    : `★ ${esc(cmp.favoriteLabel)}`
  const trialFps = cmp.trialAvgFps != null || cmp.trialP50Fps != null
    ? `🧪 ${ar ? 'التجربة' : 'Trial'}: ${(cmp.trialAvgFps ?? cmp.trialP50Fps ?? 0).toFixed(1)} FPS${cmp.trialP1LowFps != null ? ` (1% Low ${cmp.trialP1LowFps.toFixed(1)})` : ''}`
    : ''

  const compareTableHtml = aiStore.favCompareOpen && compareRows.length > 0
    ? `<div class="bw-ai-fav-compare-wrap">
        <table class="bw-ai-fav-compare-table">
          <thead>
            <tr>
              <th>${aiEsc('compareColSetting')}</th>
              <th>${aiEsc('colFavorite')}</th>
              <th>${comparingProposal ? aiEsc('colProposal') : aiEsc('colCurrent')}</th>
            </tr>
          </thead>
          <tbody>
            ${compareRows.map(r => `<tr>
              <td>${esc(r.label)}</td>
              <td class="bw-ai-fav-val" dir="ltr">${esc(r.favVal)}</td>
              <td class="bw-ai-prop-val" dir="ltr">${esc(r.otherVal)}</td>
            </tr>`).join('')}
          </tbody>
        </table>
      </div>`
    : ''

  return `<div class="bw-ai-trial-banner ${cls}">
    <div class="bw-ai-trial-title">${cmp.verdict === 'worse_than_favorite' ? '⚠ ' : cmp.verdict === 'better_than_favorite' ? '🏆 ' : '🧪 '}${esc(ar ? cmp.headlineAr : cmp.headlineEn)}</div>
    <p class="bw-ai-diff-reason">${esc(ar ? cmp.detailAr : cmp.detailEn)}</p>
    ${trialFps ? `<div class="bw-ai-trial-metrics"><span dir="ltr">${favFps}</span><span>vs</span><span dir="ltr">${trialFps}</span></div>` : ''}
    ${compareTableHtml}
    <div class="bw-ai-actions-row">
      ${compareRows.length > 0 ? `<button type="button" class="btn sm" data-ai-action="toggle-fav-compare">⇄ ${aiStore.favCompareOpen ? aiEsc('hideFavCompareBtn') : (comparingProposal ? aiEsc('compareFavProposalBtn') : aiEsc('compareFavCurrentBtn'))}</button>` : ''}
      ${cmp.suggestRestoreFavorite ? `<button type="button" class="btn sm ${cmp.verdict === 'worse_than_favorite' ? 'primary' : ''}" data-ai-action="restore-favorite"${busy ? ' disabled' : ''}>↩ ${busy && aiStore.busyAction === 'restore-fav' ? aiEsc('restoringFavorite') : aiEsc('restoreFavoriteBtn')}</button>` : ''}
      ${cmp.suggestPromoteFavorite ? `<button type="button" class="btn sm primary" data-ai-action="pin-favorite"${busy ? ' disabled' : ''}>★ ${busy && aiStore.busyAction === 'pin-fav' ? aiEsc('pinningFavorite') : aiEsc('updateFavoriteBtn')}</button>` : ''}
      ${comparingProposal && !cmp.suggestRestoreFavorite ? `
        <button type="button" class="btn sm primary" data-ai-action="keep-favorite" data-ai-scope="${scope}"${busy ? ' disabled' : ''}>★ ${aiEsc('keepFavoriteBtn')}</button>
        <button type="button" class="btn sm" data-ai-action="${scope === 'modal' ? 'apply-modal-all' : 'apply-drawer-all'}"${busy ? ' disabled' : ''}>🧪 ${aiEsc('tryProposalBtn')}</button>` : ''}
    </div>
  </div>`
}

export function renderRecommendModal(): string {
  const session = aiStore.recommendSession
  if (!aiStore.recommendOpen || !session) {
    return `<div class="bw-ai-modal-backdrop" id="bw-ai-recommend-modal" hidden></div>`
  }

  const ar = isAr()
  const plan = session.recommendedPlan
  const selected = aiStore.recommendSelectedKeys
  const selectedCount = plan ? plan.changes.filter(c => selected.has(c.key)).length : 0
  const totalCount = plan ? plan.changes.length : 0
  const canUndo = !!aiStore.overview?.canUndo
  const fav = aiStore.overview?.favorite
  const busy = aiStore.busyAction !== null

  const findingsHtml = session.findings.length
    ? session.findings.map(f => `
      <div class="bw-ai-finding ${esc(f.severity)}">
        <div class="bw-ai-finding-title">${esc(ar ? f.titleAr : f.titleEn)}</div>
        <p class="bw-ai-finding-detail">${esc(ar ? f.detailAr : f.detailEn)}</p>
      </div>`).join('')
    : `<div class="bw-ai-banner ok">${aiEsc('noFindings')}</div>`

  const advisoriesHtml = plan?.advisories.length
    ? `<div class="bw-ai-card">
        <h4 class="bw-ai-card-title">${aiEsc('advisoriesHeading')}</h4>
        ${plan.advisories.map(adv => `<div class="bw-ai-finding ${esc(adv.severity)}"><p class="bw-ai-finding-detail">${esc(ar ? adv.textAr : adv.textEn)}</p></div>`).join('')}
      </div>`
    : ''

  return `<div class="bw-ai-modal-backdrop" id="bw-ai-recommend-modal" role="dialog" aria-modal="true" aria-labelledby="bw-ai-rec-title">
    <div class="bw-ai-modal">
      <div class="bw-ai-modal-head">
        <div>
          <h2 id="bw-ai-rec-title">✦ ${aiEsc('postSessionTitle')}</h2>
          <p>${session.liveMonitored ? aiEsc('postSessionSubMonitored') : aiEsc('postSessionSubPost')}</p>
        </div>
        <div class="bw-ai-actions-row">
          ${plan?.isExperimentalTrial ? `<span class="bw-ai-pill trial">🧪 ${aiEsc('experimentalTrialPill')}</span>` : ''}
          <span class="bw-ai-pill ${session.liveMonitored ? 'ok' : ''}">${session.liveMonitored ? aiEsc('monitoredBadge') : aiEsc('postOnlyBadge')}</span>
          <button type="button" class="btn sm ghost" data-ai-action="close-recommend" aria-label="${aiEsc('close')}">✕</button>
        </div>
      </div>

      <div class="bw-ai-modal-body">
        ${aiStore.banner ? `<div class="bw-ai-banner ${aiStore.banner.kind}">${esc(aiStore.banner.text)}</div>` : ''}
        ${renderSessionMetricsStrip(session)}
        ${plan ? renderTrialComparisonBanner(plan, busy, 'modal') : ''}

        <div class="bw-ai-card">
          <div class="bw-ai-card-head">
            <h4 class="bw-ai-card-title">${aiEsc('findingsHeading', session.findings.length)}</h4>
            ${session.metrics.crashed ? `<span class="bw-ai-pill danger">${aiEsc('crashedBadge')}</span>` : ''}
          </div>
          ${findingsHtml}
        </div>

        ${plan ? `<div class="bw-ai-card">
          <div class="bw-ai-card-head">
            <div class="bw-ai-actions-row">
              <span class="bw-ai-pill accent">${esc(ar ? plan.goalLabelAr : plan.goalLabelEn)}</span>
              ${plan.isExperimentalTrial ? `<span class="bw-ai-pill trial">🧪 ${aiEsc('experimentalTrialPill')}</span>` : ''}
            </div>
            <span class="bw-ai-pill">${aiEsc('confidenceLabel', Math.round(plan.confidence * 100))} · ${esc(riskText(plan.risk))}</span>
          </div>
          ${renderVramBar(plan)}
          ${renderDiffChecklist(plan, selected, 'modal', session.findings.length > 0)}
        </div>` : ''}

        ${advisoriesHtml}
      </div>

      <div class="bw-ai-modal-foot">
        ${plan && totalCount > 0 ? `
          <label class="bw-ai-check-row">
            <input type="checkbox" data-ai-profile-toggle="modal"${aiStore.recommendAsNewProfile ? ' checked' : ''}>
            <span>${aiEsc('saveAsProfile')}</span>
          </label>` : ''}
        <div class="bw-ai-actions-row">
          ${plan && totalCount > 0 ? `
            <button type="button" class="btn sm primary" data-ai-action="apply-modal-selected"${busy || selectedCount === 0 ? ' disabled' : ''}>
              ${busy && aiStore.busyAction === 'apply' ? aiEsc('applying') : aiEsc('applySelected', selectedCount)}
            </button>
            <button type="button" class="btn sm" data-ai-action="apply-modal-all"${busy ? ' disabled' : ''}>
              ${aiEsc('applyAll', totalCount)}
            </button>` : ''}
          ${fav && !fav.matchesCurrent ? `
            <button type="button" class="btn sm" data-ai-action="restore-favorite"${busy ? ' disabled' : ''}>
              ↩ ${busy && aiStore.busyAction === 'restore-fav' ? aiEsc('restoringFavorite') : aiEsc('restoreFavoriteBtn')}
            </button>` : ''}
          <button type="button" class="btn sm" data-ai-action="pin-favorite" data-ai-session="${esc(session.id)}"${busy ? ' disabled' : ''}>
            ★ ${fav ? aiEsc('updateFavoriteBtn') : aiEsc('pinFavoriteBtn')}
          </button>
          ${canUndo ? `
            <button type="button" class="btn sm" data-ai-action="undo-last"${busy ? ' disabled' : ''}>
              ${busy && aiStore.busyAction === 'undo' ? aiEsc('undoing') : aiEsc('undoLast')}
            </button>` : ''}
          <button type="button" class="btn sm ghost" data-ai-action="dismiss-recommend">${aiEsc('dismiss')}</button>
        </div>
      </div>
    </div>
  </div>`
}

export { renderDiffChecklist }
