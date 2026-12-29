import { saveConfig } from '../persistence'
import { state } from '../state'
import { aiEsc, isAr } from './copy'
import { aiStore, ensureAssistantConfig } from './store'

let dragBound = false

export function renderFab(): string {
  const cfg = ensureAssistantConfig(state.config)
  if (!cfg.enabled) {
    return `<button type="button" class="bw-ai-fab" id="bw-ai-fab" hidden></button>`
  }
  const playing = !!state.process?.active && state.process.kind === 'play'
  const monitoring = cfg.liveMonitoring
  const unread = aiStore.unreadRecommendCount

  return `<button type="button" class="bw-ai-fab" id="bw-ai-fab"
    aria-label="${aiEsc('fabTooltip')}" title="${aiEsc('fabTooltip')}"
    aria-expanded="${aiStore.drawerOpen}" aria-controls="bw-ai-drawer">
    <span class="bw-ai-fab-glyph" aria-hidden="true">✦</span>
    <span class="bw-ai-fab-label">AI</span>
    ${monitoring ? `<span class="bw-ai-fab-dot${playing ? ' is-pulsing' : ''}" aria-hidden="true"></span>` : ''}
    ${unread > 0 ? `<span class="bw-ai-fab-badge">${unread}</span>` : ''}
  </button>`
}

export function applyFabPosition(): void {
  const fab = document.getElementById('bw-ai-fab')
  if (!fab || fab.hidden) return
  const cfg = ensureAssistantConfig(state.config)
  const vw = window.innerWidth
  const vh = window.innerHeight
  const fw = fab.offsetWidth || 78
  const fh = fab.offsetHeight || 50
  const minX = 12
  const maxX = Math.max(minX, vw - fw - 12)
  const minY = 44
  const maxY = Math.max(minY, vh - fh - 86) // Stay cleanly above 72px bottom actionbar

  let x: number
  let y: number
  if (typeof cfg.fabX === 'number' && Number.isFinite(cfg.fabX) && typeof cfg.fabY === 'number' && Number.isFinite(cfg.fabY)) {
    x = Math.round((cfg.fabX / 100) * vw)
    y = Math.round((cfg.fabY / 100) * vh)
  } else {
    // Default smart corner: bottom-end above the actionbar (respects Arabic RTL!)
    x = isAr() ? 20 : vw - fw - 20
    y = maxY
  }

  fab.style.left = `${Math.max(minX, Math.min(maxX, x))}px`
  fab.style.top = `${Math.max(minY, Math.min(maxY, y))}px`
}

export function wireFabDragging(onToggleDrawer: () => void): void {
  if (dragBound) return
  dragBound = true

  let pointerId: number | null = null
  let startX = 0
  let startY = 0
  let originLeft = 0
  let originTop = 0
  let moved = false

  document.addEventListener('pointerdown', event => {
    const fab = (event.target as Element | null)?.closest<HTMLButtonElement>('#bw-ai-fab')
    if (!fab || event.button !== 0) return
    pointerId = event.pointerId
    startX = event.clientX
    startY = event.clientY
    const rect = fab.getBoundingClientRect()
    originLeft = rect.left
    originTop = rect.top
    moved = false
    fab.setPointerCapture(pointerId)
  })

  document.addEventListener('pointermove', event => {
    if (pointerId === null || event.pointerId !== pointerId) return
    const fab = document.getElementById('bw-ai-fab')
    if (!fab) return
    const dx = event.clientX - startX
    const dy = event.clientY - startY
    if (!moved && Math.hypot(dx, dy) > 6) {
      moved = true
      fab.classList.add('is-dragging')
    }
    if (!moved) return
    const vw = window.innerWidth
    const vh = window.innerHeight
    const fw = fab.offsetWidth || 78
    const fh = fab.offsetHeight || 50
    const nx = Math.max(12, Math.min(vw - fw - 12, originLeft + dx))
    const ny = Math.max(44, Math.min(vh - fh - 86, originTop + dy))
    fab.style.left = `${Math.round(nx)}px`
    fab.style.top = `${Math.round(ny)}px`
  })

  const finishDrag = (event: PointerEvent) => {
    if (pointerId === null || event.pointerId !== pointerId) return
    const fab = document.getElementById('bw-ai-fab')
    const wasMoved = moved
    pointerId = null
    moved = false
    if (fab) {
      fab.classList.remove('is-dragging')
      try { fab.releasePointerCapture(event.pointerId) } catch { /* ignore */ }
      if (wasMoved) {
        const rect = fab.getBoundingClientRect()
        const cfg = ensureAssistantConfig(state.config)
        cfg.fabX = Number(((rect.left / Math.max(1, window.innerWidth)) * 100).toFixed(2))
        cfg.fabY = Number(((rect.top / Math.max(1, window.innerHeight)) * 100).toFixed(2))
        void saveConfig().catch(() => undefined)
      } else {
        onToggleDrawer()
      }
    }
  }

  document.addEventListener('pointerup', finishDrag)
  document.addEventListener('pointercancel', finishDrag)
  window.addEventListener('resize', applyFabPosition)
}
