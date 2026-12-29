import { explainSetting } from './api'
import { aiEsc, aiStr, isAr } from './copy'
import { aiStore } from './store'
import type { EffectCard } from '../types'
import { esc } from '../ui'

function formatSigned(n: number): string {
  if (n > 0) return '+' + n
  return String(n)
}

function effectClass(metric: 'fps' | 'vram' | 'cpu' | 'quality' | 'latency', n: number): string {
  if (n === 0) return ''
  // For FPS & Quality, positive is beneficial; for VRAM, CPU & Latency, negative means lighter/better
  if (metric === 'fps' || metric === 'quality') return n > 0 ? 'is-pos' : 'is-neg'
  return n < 0 ? 'is-pos' : 'is-neg'
}

function vendorBadge(vendor: EffectCard['requiresVendor']): string {
  switch (vendor) {
    case 'nvidia': return aiEsc('explainVendorNvidia')
    case 'amd': return aiEsc('explainVendorAmd')
    case 'intel': return aiEsc('explainVendorIntel')
    default: return aiEsc('explainVendorAny')
  }
}

export function renderExplainPopover(): string {
  const card = aiStore.explainCard
  if (!aiStore.explainKey || !card) {
    return `<div class="bw-ai-popover" id="bw-ai-explain-popover" role="dialog" aria-label="${aiEsc('explainHeading')}" hidden></div>`
  }

  const ar = isAr()
  const summary = ar ? card.summaryAr : card.summaryEn
  const when = ar ? card.whenToChangeAr : card.whenToChangeEn
  const metrics: readonly ['fps' | 'vram' | 'cpu' | 'quality' | 'latency', string, number][] = [
    ['fps', aiStr('metricFps'), card.effects.fps],
    ['vram', aiStr('metricVram'), card.effects.vram],
    ['cpu', aiStr('metricCpu'), card.effects.cpu],
    ['quality', aiStr('metricQuality'), card.effects.quality],
    ['latency', aiStr('metricLatency'), card.effects.latency],
  ]

  return `<div class="bw-ai-popover" id="bw-ai-explain-popover" role="dialog" aria-label="${esc(card.label)}">
    <div class="bw-ai-popover-head">
      <div>
        <h3 class="bw-ai-popover-title">✦ ${esc(card.label)}</h3>
        <span class="bw-ai-popover-key">${esc(card.key)} · ${vendorBadge(card.requiresVendor)}</span>
      </div>
      <button type="button" class="btn sm ghost" data-ai-action="close-explain" aria-label="${aiEsc('close')}">✕</button>
    </div>
    <p class="bw-ai-popover-summary">${esc(summary)}</p>
    <div class="bw-ai-effects-grid">
      ${metrics.map(([id, heading, val]) => `
        <div class="bw-ai-effect-cell">
          <span class="bw-ai-effect-name">${esc(heading)}</span>
          <span class="bw-ai-effect-val ${effectClass(id, val)}" dir="ltr">${esc(formatSigned(val))}</span>
        </div>`).join('')}
    </div>
    <p class="bw-ai-popover-when">
      <strong>${aiEsc('explainWhen')}</strong>
      ${esc(when)}
    </p>
    <div class="bw-ai-actions-row">
      <button type="button" class="btn sm" data-ai-action="ask-setting" data-ai-key="${esc(card.key)}">✦ ${aiEsc('askAboutSetting')}</button>
    </div>
  </div>`
}

export function positionExplainPopover(): void {
  const pop = document.getElementById('bw-ai-explain-popover')
  const rect = aiStore.explainAnchorRect
  if (!pop || pop.hidden || !rect) return

  const vw = window.innerWidth
  const vh = window.innerHeight
  const pw = pop.offsetWidth || 340
  const ph = pop.offsetHeight || 240
  let left = isAr() ? rect.right - pw : rect.left
  left = Math.max(12, Math.min(vw - pw - 12, left))
  let top = rect.bottom + 8
  if (top + ph > vh - 16) {
    top = Math.max(12, rect.top - ph - 8)
  }
  pop.style.left = `${Math.round(left)}px`
  pop.style.top = `${Math.round(top)}px`
}

export async function openSettingExplain(key: string, anchor: HTMLElement, rerender: () => void): Promise<void> {
  if (aiStore.explainKey === key && aiStore.explainCard) {
    aiStore.explainKey = null
    aiStore.explainCard = null
    aiStore.explainAnchorRect = null
    rerender()
    return
  }
  const rect = anchor.getBoundingClientRect()
  try {
    const card = await explainSetting(key)
    if (!card) return
    aiStore.explainKey = key
    aiStore.explainCard = card
    aiStore.explainAnchorRect = rect
    rerender()
    requestAnimationFrame(positionExplainPopover)
  } catch {
    // Ignore outside Tauri or for unknown setting keys
  }
}

export function closeSettingExplain(rerender: () => void): void {
  if (!aiStore.explainKey) return
  aiStore.explainKey = null
  aiStore.explainCard = null
  aiStore.explainAnchorRect = null
  rerender()
}
