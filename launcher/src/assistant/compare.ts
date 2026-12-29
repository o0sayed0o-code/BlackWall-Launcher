import type { ProfileComparison, ProfileTelemetrySummary, ProfileVramSummary } from '../types'
import { esc } from '../ui'
import { aiEsc, isAr, riskText, verdictText } from './copy'
import { renderDiffChecklist, renderVramBar } from './recommend'
import { aiStore } from './store'

function renderProfileTelemetryCard(
  name: string,
  activeName: string,
  vram: ProfileVramSummary,
  tel: ProfileTelemetrySummary | undefined,
): string {
  const isActive = name === activeName
  const vramCls = vram.verdict === 'over' ? 'danger' : vram.verdict === 'tight' ? 'warn' : 'ok'

  const telHtml = tel ? `
    <div class="bw-ai-compare-metrics">
      <div class="bw-ai-metric-tile">
        <span>${aiEsc('metricAvgFps')}</span>
        <strong>${tel.avgFps != null ? `${tel.avgFps.toFixed(1)}` : '—'}</strong>
      </div>
      <div class="bw-ai-metric-tile">
        <span>${aiEsc('metricLowFps')}</span>
        <strong>${tel.p1LowFps != null ? `${tel.p1LowFps.toFixed(1)}` : '—'}</strong>
      </div>
      <div class="bw-ai-metric-tile">
        <span>${aiEsc('metricVramPeak')}</span>
        <strong>${tel.vramPeakGb != null ? `${tel.vramPeakGb.toFixed(1)} GB` : `${vram.estimatedGb.toFixed(1)} GB`}</strong>
      </div>
    </div>
    <span class="bw-ai-spec-k">
      ${tel.source === 'recorded'
        ? aiEsc('compareTelemetryRecorded', tel.sessionCount)
        : aiEsc('compareTelemetryInferred', tel.sessionCount)}
    </span>` : `
    <div class="bw-ai-compare-metrics">
      <div class="bw-ai-metric-tile">
        <span>${aiEsc('vramEstimate')}</span>
        <strong>${vram.estimatedGb.toFixed(1)} / ${vram.budgetGb.toFixed(1)} GB</strong>
      </div>
    </div>
    <span class="bw-ai-spec-k">${aiEsc('compareNoTelemetry')}</span>`

  return `<div class="bw-ai-compare-side">
    <div class="bw-ai-card-head">
      <strong class="bw-ai-card-title">${esc(name)}</strong>
      <div class="bw-ai-actions-row">
        ${isActive ? `<span class="bw-ai-pill accent">${aiEsc('compareActiveBadge')}</span>` : ''}
        <span class="bw-ai-pill ${vramCls}">${esc(verdictText(vram.verdict))}</span>
      </div>
    </div>
    ${telHtml}
  </div>`
}

function renderDiffRows(cmp: ProfileComparison): string {
  if (!cmp.diffs.length) {
    return `<div class="bw-ai-banner ok">${aiEsc('compareNoDiffs')}</div>`
  }
  const ar = isAr()
  return `<div class="bw-ai-compare-table">
    <div class="bw-ai-compare-row is-head">
      <span>${aiEsc('compareColSetting')}</span>
      <span>${esc(cmp.leftProfile)}</span>
      <span>${esc(cmp.rightProfile)}</span>
    </div>
    ${cmp.diffs.map(d => {
      const note = ar ? d.noteAr : d.noteEn
      const leftCls = d.advantage === 'left_lighter' ? ' is-lighter' : ''
      const rightCls = d.advantage === 'right_lighter' ? ' is-lighter' : ''
      return `<div class="bw-ai-compare-item">
        <div class="bw-ai-compare-row">
          <span class="bw-ai-diff-name">
            ${esc(d.label)}
            ${!d.isTunable ? `<span class="bw-ai-pill">${aiEsc('compareCustomBadge')}</span>` : ''}
          </span>
          <span class="bw-ai-compare-val${leftCls}" dir="ltr">
            ${esc(d.leftValue)}
            ${d.advantage === 'left_lighter' ? `<em class="bw-ai-compare-tag">${aiEsc('compareLighterBadge')}</em>` : ''}
          </span>
          <span class="bw-ai-compare-val${rightCls}" dir="ltr">
            ${esc(d.rightValue)}
            ${d.advantage === 'right_lighter' ? `<em class="bw-ai-compare-tag">${aiEsc('compareLighterBadge')}</em>` : ''}
          </span>
        </div>
        <p class="bw-ai-diff-reason">${esc(note)}</p>
      </div>`
    }).join('')}
  </div>`
}

export function renderCompareModal(): string {
  if (!aiStore.compareOpen) {
    return `<div class="bw-ai-modal-backdrop" id="bw-ai-compare-modal" hidden></div>`
  }

  const ar = isAr()
  const cmp = aiStore.compareData
  const busy = aiStore.busyAction !== null || aiStore.compareLoading
  const canUndo = !!aiStore.overview?.canUndo
  const hybrid = cmp?.hybridPlan
  const selectedCount = hybrid ? hybrid.changes.filter(c => aiStore.compareSelectedKeys.has(c.key)).length : 0
  const totalHybrid = hybrid ? hybrid.changes.length : 0

  const pickersHtml = cmp && cmp.availableProfiles.length > 0 ? `
    <div class="bw-ai-compare-pickers">
      <label class="bw-ai-compare-picker">
        <span class="bw-ai-spec-k">${aiEsc('compareLeftLabel')}</span>
        <select class="select-native" data-ai-compare-select="left"${busy ? ' disabled' : ''}>
          ${cmp.availableProfiles.map(p => `<option value="${esc(p)}"${p === cmp.leftProfile ? ' selected' : ''}>${esc(p)}</option>`).join('')}
        </select>
      </label>
      <span class="bw-ai-compare-vs" aria-hidden="true">⇄</span>
      <label class="bw-ai-compare-picker">
        <span class="bw-ai-spec-k">${aiEsc('compareRightLabel')}</span>
        <select class="select-native" data-ai-compare-select="right"${busy ? ' disabled' : ''}>
          ${cmp.availableProfiles.map(p => `<option value="${esc(p)}"${p === cmp.rightProfile ? ' selected' : ''}>${esc(p)}</option>`).join('')}
        </select>
      </label>
    </div>` : ''

  const bodyContent = aiStore.compareLoading || !cmp
    ? `<div class="bw-ai-banner">${aiEsc('compareLoading')}</div>`
    : `
      ${pickersHtml}
      <div class="bw-ai-banner ok">${esc(ar ? cmp.verdictAr : cmp.verdictEn)}</div>

      <div class="bw-ai-compare-grid">
        ${renderProfileTelemetryCard(cmp.leftProfile, cmp.activeProfile, cmp.leftVram, cmp.leftTelemetry)}
        ${renderProfileTelemetryCard(cmp.rightProfile, cmp.activeProfile, cmp.rightVram, cmp.rightTelemetry)}
      </div>

      <div class="bw-ai-card">
        <div class="bw-ai-card-head">
          <h4 class="bw-ai-card-title">${aiEsc('compareDiffsHeading', cmp.diffs.length)}</h4>
          <span class="bw-ai-pill ok">${aiEsc('compareSharedBadge', cmp.identicalCount)}</span>
        </div>
        ${renderDiffRows(cmp)}
      </div>

      ${hybrid ? `<div class="bw-ai-card">
        <div class="bw-ai-card-head">
          <h4 class="bw-ai-card-title">✦ ${aiEsc('compareHybridHeading')}</h4>
          <span class="bw-ai-pill">${aiEsc('confidenceLabel', Math.round(hybrid.confidence * 100))} · ${esc(riskText(hybrid.risk))}</span>
        </div>
        ${renderVramBar(hybrid)}
        ${totalHybrid > 0
          ? renderDiffChecklist(hybrid, aiStore.compareSelectedKeys, 'compare', false)
          : `<div class="bw-ai-banner ok">${aiEsc('compareHybridAlreadyOptimal')}</div>`}
        ${hybrid.advisories.map(adv => `<div class="bw-ai-finding info"><p class="bw-ai-finding-detail">${esc(ar ? adv.textAr : adv.textEn)}</p></div>`).join('')}
      </div>` : ''}`

  const canSwitchBack = cmp && cmp.leftProfile !== cmp.activeProfile && cmp.availableProfiles.includes(cmp.leftProfile)

  return `<div class="bw-ai-modal-backdrop" id="bw-ai-compare-modal" role="dialog" aria-modal="true" aria-labelledby="bw-ai-cmp-title">
    <div class="bw-ai-modal bw-ai-modal-wide">
      <div class="bw-ai-modal-head">
        <div>
          <h2 id="bw-ai-cmp-title">⇄ ${aiEsc('compareTitle')}</h2>
          <p>${aiEsc('compareSub')}</p>
        </div>
        <button type="button" class="btn sm ghost" data-ai-action="close-compare" aria-label="${aiEsc('close')}">✕</button>
      </div>

      <div class="bw-ai-modal-body">
        ${aiStore.banner ? `<div class="bw-ai-banner ${aiStore.banner.kind}">${esc(aiStore.banner.text)}</div>` : ''}
        ${bodyContent}
      </div>

      <div class="bw-ai-modal-foot">
        ${hybrid && totalHybrid > 0 ? `
          <label class="bw-ai-check-row">
            <input type="checkbox" data-ai-profile-toggle="compare"${aiStore.compareAsNewProfile ? ' checked' : ''}>
            <span>${aiEsc('saveAsProfile')}</span>
          </label>` : ''}
        <div class="bw-ai-actions-row">
          ${hybrid && totalHybrid > 0 ? `
            <button type="button" class="btn sm primary" data-ai-action="apply-compare-selected"${busy || selectedCount === 0 ? ' disabled' : ''}>
              ${aiStore.busyAction === 'apply' ? aiEsc('applying') : aiEsc('compareApplyHybrid', selectedCount)}
            </button>
            <button type="button" class="btn sm" data-ai-action="apply-compare-all"${busy ? ' disabled' : ''}>
              ${aiEsc('compareApplyAllHybrid', totalHybrid)}
            </button>` : ''}
          <button type="button" class="btn sm" data-ai-action="close-compare">
            ${aiEsc('compareKeepCurrent')}
          </button>
          ${canSwitchBack ? `
            <button type="button" class="btn sm ghost" data-ai-action="switch-to-profile" data-ai-profile="${esc(cmp.leftProfile)}"${busy ? ' disabled' : ''}>
              ${aiEsc('compareSwitchToProfile', cmp.leftProfile)}
            </button>` : ''}
          ${canUndo ? `
            <button type="button" class="btn sm ghost" data-ai-action="undo-last"${busy ? ' disabled' : ''}>
              ${aiStore.busyAction === 'undo' ? aiEsc('undoing') : aiEsc('undoLast')}
            </button>` : ''}
        </div>
      </div>
    </div>
  </div>`
}
