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
          <span class="bw-ai-pill ${session.liveMonitored ? 'ok' : ''}">${session.liveMonitored ? aiEsc('monitoredBadge') : aiEsc('postOnlyBadge')}</span>
          <button type="button" class="btn sm ghost" data-ai-action="close-recommend" aria-label="${aiEsc('close')}">✕</button>
        </div>
      </div>

      <div class="bw-ai-modal-body">
        ${aiStore.banner ? `<div class="bw-ai-banner ${aiStore.banner.kind}">${esc(aiStore.banner.text)}</div>` : ''}
        ${renderSessionMetricsStrip(session)}

        <div class="bw-ai-card">
          <div class="bw-ai-card-head">
            <h4 class="bw-ai-card-title">${aiEsc('findingsHeading', session.findings.length)}</h4>
            ${session.metrics.crashed ? `<span class="bw-ai-pill danger">${aiEsc('crashedBadge')}</span>` : ''}
          </div>
          ${findingsHtml}
        </div>

        ${plan ? `<div class="bw-ai-card">
          <div class="bw-ai-card-head">
            <span class="bw-ai-pill accent">${esc(ar ? plan.goalLabelAr : plan.goalLabelEn)}</span>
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
          ${canUndo ? `
            <button type="button" class="btn sm" data-ai-action="undo-last"${busy ? ' disabled' : ''}>
              ${busy && aiStore.busyAction === 'undo' ? aiEsc('undoing') : aiEsc('undoLast')}
            </button>` : ''}
          <button type="button" class="btn sm ghost" data-ai-action="close-recommend">${aiEsc('dismiss')}</button>
        </div>
      </div>
    </div>
  </div>`
}

export { renderDiffChecklist }
