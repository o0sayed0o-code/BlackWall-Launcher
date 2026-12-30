//! v1.5.0 In-Launcher Mod Hotkey & Gamepad Combo Editor + Cross-Mod Conflict UI (Requirement `f`).

import { invoke } from '@tauri-apps/api/core'
import type { Config } from './types'
import { esc } from './ui'
import { isArabicUi, renderNewBadge } from './v14-stability-rows'

export interface ModHotkeyBinding {
  key: string
  labelEn: string
  labelAr: string
  value: string
  defaultValue: string
  kind: 'keyboard' | 'gamepad' | string
  section: string | null
  editable: boolean
}

export interface ModHotkeyConflict {
  bindingKey: string
  value: string
  withName: string
  isReservedBlackwall: boolean
  messageEn: string
  messageAr: string
}

export interface ModHotkeyInfo {
  modName: string
  modPath: string
  enabled: boolean
  configPath: string | null
  editable: boolean
  displayHotkey: string
  bindings: ModHotkeyBinding[]
  conflicts: ModHotkeyConflict[]
}

const KEYBOARD_PRESETS: readonly string[] = [
  'none', 'F1', 'F2', 'F3', 'F4', 'F8', 'F11', 'F12',
  'Insert', 'Delete', 'Home', 'End', 'Page Up', 'Page Down',
  '`', '=', 'Num *', 'Num +', 'Num -', 'Num 9',
]

const GAMEPAD_MODIFIERS: readonly string[] = ['RB', 'LB', 'LT', 'RT', 'LS', 'RS']
const GAMEPAD_SECONDARY: readonly string[] = ['Left', 'Right', 'Up', 'Down', 'A', 'B', 'X', 'Y', 'View', 'Menu']

const BLACKWALL_RESERVED = new Set(['f5', 'f6', 'f7', 'f9', 'f10'])

function domKeyToModToken(event: KeyboardEvent): string | null {
  const k = event.key
  if (k === 'Escape') return null
  if (/^F([1-9]|1[0-2])$/.test(k)) return k
  const map: Record<string, string> = {
    Insert: 'Insert',
    Delete: 'Delete',
    Home: 'Home',
    End: 'End',
    PageUp: 'Page Up',
    PageDown: 'Page Down',
    Pause: 'Pause',
    ScrollLock: 'Scroll Lock',
    '`': '`',
    '=': '=',
    '[': '[',
    ']': ']',
    ';': ';',
    "'": "'",
    ',': ',',
    '.': '.',
    '/': '/',
  }
  if (map[k]) return map[k]
  if (k.length === 1 && /[a-zA-Z0-9]/.test(k)) return k.toUpperCase()
  return null
}

/** Renders the bilingual `?` Help Icon banner at the top of the Mods tab (Requirement `f`). */
export function renderModHotkeyHelpStrip(allHotkeys: readonly ModHotkeyInfo[]): string {
  const ar = isArabicUi()
  const totalConflicts = allHotkeys.reduce((acc, h) => acc + h.conflicts.length, 0)
  const tipTitle = ar ? 'نصيحة لتجنب تعارض مفاتيح المودات' : 'Mod Hotkey Conflict Guide'
  const tipText = ar
    ? 'من أجل ألا يحدث أي تعارض في مفاتيح المودات داخل اللعبة، يُرجى اختيار مفاتيح مختلفة لكل مود عن الآخر وعن أزرار Black Wall الأساسية (F5–F10). إذا ظهر تنبيه تعارض على أي مود، غيّر مفتاحه من زر «الأزرار» أو أوقف أحد المودين المتعارضين أولاً.'
    : 'To prevent mod hotkey conflicts in-game, please choose different hotkeys for each mod and avoid Black Wall’s reserved keys (F5–F10). If a conflict badge appears, change its key via “Hotkeys” or disable one of the conflicting mods first.'
  const conflictSummary = totalConflicts > 0
    ? `<span class="bw-hk-conflict-pill">${esc(ar
        ? `⚠ ${totalConflicts} تعارض مفاتيح نشط — راجع المودات المعلّمة أدناه`
        : `⚠ ${totalConflicts} active hotkey conflict(s) — review flagged mods below`)}</span>`
    : ''

  return `<div class="bw-hk-help-strip${totalConflicts > 0 ? ' has-conflicts' : ''}">
    <div class="bw-hk-help-icon" title="${esc(tipTitle)}" aria-label="${esc(tipTitle)}">?</div>
    <div class="bw-hk-help-body">
      <div class="bw-hk-help-head">
        <strong>${esc(tipTitle)}</strong>${renderNewBadge()}${conflictSummary}
      </div>
      <p>${esc(tipText)}</p>
    </div>
  </div>`
}

/** Renders compact inline hotkey badge + conflict badge + Edit button on a mod row. */
export function renderModRowHotkeys(info: ModHotkeyInfo | undefined, busy: boolean): string {
  if (!info) return ''
  const ar = isArabicUi()
  const hasConflict = info.conflicts.length > 0
  const pillText = info.displayHotkey
    ? info.displayHotkey
    : (ar ? 'تلقائي / بلا زر' : 'Auto / No key')

  const conflictHtml = hasConflict
    ? info.conflicts.slice(0, 2).map(c => `
        <div class="bw-hk-conflict-line" role="alert">
          ⚠ ${esc(ar ? c.messageAr : c.messageEn)}
        </div>`).join('')
    : ''

  const editBtn = info.editable && info.configPath
    ? `<button type="button" class="btn sm" data-action="mods-hotkeys" data-mod-path="${esc(info.modPath)}"${busy ? ' disabled' : ''}>
        ⌨ ${esc(ar ? 'الأزرار' : 'Hotkeys')}
      </button>`
    : (info.displayHotkey
        ? `<span class="bw-hk-fixed-tag" title="${esc(ar ? 'أزرار هذا المود ثابتة داخل ملف DLL ولا يملك ملف إعدادات خارجي.' : 'Fixed inside compiled mod DLL (no external config file).')}">${esc(ar ? 'ثابت من مطوّر المود' : 'Fixed by mod')}</span>`
        : '')

  return `<div class="bw-hk-row-bar">
    <span class="bw-hk-pill" dir="ltr">⌨ ${esc(pillText)}</span>
    ${editBtn}
    ${conflictHtml}
  </div>`
}

/** Opens the interactive Keyboard + Gamepad Combo editor dialog for a config-backed mod. */
export function openModHotkeyModal(
  info: ModHotkeyInfo,
  allHotkeys: readonly ModHotkeyInfo[],
  config: Config,
  callbacks: {
    onSaved: (next: ModHotkeyInfo[]) => void
    onFlash?: (label: string) => void
    onError?: (err: unknown) => void
  },
): void {
  if (!info.editable || !info.configPath) return
  const ar = isArabicUi()
  const existing = document.getElementById('bw-mod-hotkey-dialog') as HTMLDialogElement | null
  if (existing) existing.remove()

  // Map other active mods' keys for live conflict preview before saving
  const otherKeys = new Map<string, string>()
  for (const other of allHotkeys) {
    if (!other.enabled || other.modPath === info.modPath) continue
    for (const b of other.bindings) {
      const norm = b.value.trim().toLowerCase()
      if (norm && norm !== 'none' && norm !== 'auto' && norm !== 'off') {
        otherKeys.set(norm, other.modName)
      }
    }
  }

  const rowsHtml = info.bindings.map((b, i) => {
    const label = ar ? b.labelAr : b.labelEn
    if (b.kind === 'gamepad') {
      const parts = b.value.includes('+') ? b.value.split('+') : ['', '']
      const mod1 = parts[0]?.trim() ?? ''
      const mod2 = parts[1]?.trim() ?? ''
      return `<div class="bw-hke-row" data-idx="${i}" data-key="${esc(b.key)}" data-kind="gamepad" data-section="${esc(b.section ?? '')}">
        <div class="bw-hke-info">
          <strong>${esc(label)}</strong>
          <small dir="ltr">${esc(b.key)} · ${esc(ar ? 'الافتراضي:' : 'Default:')} ${esc(b.defaultValue)}</small>
          <div class="bw-hke-warn" data-warn-idx="${i}"></div>
        </div>
        <div class="bw-hke-controls">
          <select class="select-native bw-hke-pad1" data-idx="${i}" aria-label="Gamepad modifier">
            <option value="none"${b.value.toLowerCase() === 'none' || !mod1 ? ' selected' : ''}>${esc(ar ? 'بدون' : 'None')}</option>
            ${GAMEPAD_MODIFIERS.map(m => `<option value="${m}"${mod1.toUpperCase() === m ? ' selected' : ''}>${m}</option>`).join('')}
          </select>
          <span class="bw-hke-plus">+</span>
          <select class="select-native bw-hke-pad2" data-idx="${i}" aria-label="Gamepad button">
            ${GAMEPAD_SECONDARY.map(m => `<option value="${m}"${mod2.toLowerCase() === m.toLowerCase() ? ' selected' : ''}>${m}</option>`).join('')}
          </select>
        </div>
      </div>`
    }

    const opts = KEYBOARD_PRESETS.includes(b.value) ? KEYBOARD_PRESETS : [b.value, ...KEYBOARD_PRESETS]
    return `<div class="bw-hke-row" data-idx="${i}" data-key="${esc(b.key)}" data-kind="keyboard" data-section="${esc(b.section ?? '')}">
      <div class="bw-hke-info">
        <strong>${esc(label)}</strong>
        <small dir="ltr">${esc(b.key)} · ${esc(ar ? 'الافتراضي:' : 'Default:')} ${esc(b.defaultValue)}</small>
        <div class="bw-hke-warn" data-warn-idx="${i}"></div>
      </div>
      <div class="bw-hke-controls">
        <button type="button" class="btn sm bw-hke-capture" data-capture-idx="${i}">${esc(ar ? 'اضغط زر…' : 'Press key…')}</button>
        <select class="select-native bw-hke-kb" data-idx="${i}" aria-label="${esc(label)}">
          ${opts.map(opt => `<option value="${esc(opt)}"${opt.toLowerCase() === b.value.toLowerCase() ? ' selected' : ''}>${esc(opt === 'none' ? (ar ? 'بدون (none)' : 'None') : opt)}</option>`).join('')}
        </select>
      </div>
    </div>`
  }).join('')

  const dialog = document.createElement('dialog')
  dialog.id = 'bw-mod-hotkey-dialog'
  dialog.className = 'bw-modal bw-hke-dialog'
  dialog.dir = ar ? 'rtl' : 'ltr'
  dialog.innerHTML = `
    <form method="dialog" class="bw-wn-form">
      <div class="bw-wn-head">
        <div>
          <div class="bw-wn-title-row">
            <h2>⌨ ${esc(ar ? `أزرار تشغيل المود: ${info.modName}` : `Mod Hotkeys: ${info.modName}`)}</h2>
            ${renderNewBadge()}
          </div>
          <p class="bw-wn-sub" dir="ltr">${esc(info.configPath)}</p>
        </div>
        <button type="submit" class="btn sm ghost icon-only" value="cancel" aria-label="Close">✕</button>
      </div>
      <p class="bw-clean-safe">${esc(ar
        ? 'تُحفظ التعديلات بأمان مع نسخة احتياطية (.bak) دون المساس بسياراتك أو إعداداتك المحفوظة. تجنّب أزرار Black Wall الأساسية (F5–F10) وأزرار المودات الأخرى.'
        : 'Saved safely with a .bak backup without touching your saved vehicles or mod options. Avoid Black Wall’s reserved keys (F5–F10) and active sibling mods.')}</p>
      <div class="bw-hke-list">${rowsHtml}</div>
      <div class="bw-wn-foot">
        <button type="button" class="btn sm ghost" id="bw-hke-reset">${esc(ar ? 'استعادة الافتراضي' : 'Reset Defaults')}</button>
        <div class="bw-wn-actions">
          <button type="submit" class="btn sm ghost" value="cancel">${esc(ar ? 'إلغاء' : 'Cancel')}</button>
          <button type="submit" class="btn sm primary" value="save">${esc(ar ? 'حفظ الأزرار' : 'Save Hotkeys')}</button>
        </div>
      </div>
    </form>`

  function readRowValue(row: HTMLElement): string {
    if (row.dataset.kind === 'gamepad') {
      const p1 = row.querySelector<HTMLSelectElement>('.bw-hke-pad1')?.value ?? 'none'
      const p2 = row.querySelector<HTMLSelectElement>('.bw-hke-pad2')?.value ?? 'Left'
      return p1 === 'none' ? 'none' : `${p1}+${p2}`
    }
    return row.querySelector<HTMLSelectElement>('.bw-hke-kb')?.value ?? 'none'
  }

  function refreshLiveWarnings(): void {
    const rows = [...dialog.querySelectorAll<HTMLElement>('.bw-hke-row')]
    const localCounts = new Map<string, number>()
    for (const row of rows) {
      const norm = readRowValue(row).trim().toLowerCase()
      if (norm && norm !== 'none') localCounts.set(norm, (localCounts.get(norm) ?? 0) + 1)
    }
    for (const row of rows) {
      const idx = row.dataset.idx!
      const warnEl = dialog.querySelector<HTMLElement>(`[data-warn-idx="${idx}"]`)
      if (!warnEl) continue
      const val = readRowValue(row).trim()
      const norm = val.toLowerCase()
      const msgs: string[] = []
      if (norm && norm !== 'none') {
        if (BLACKWALL_RESERVED.has(norm)) {
          msgs.push(ar
            ? `⚠ يتعارض مع أزرار Black Wall الأساسية (${val}) — اختر مفتاحاً آخر.`
            : `⚠ Conflicts with Black Wall’s reserved key (${val}) — choose another key.`)
        }
        const other = otherKeys.get(norm)
        if (other) {
          msgs.push(ar
            ? `⚠ يتعارض مع المود ${other} — اختر مفتاحاً مختلفاً أو أوقفه أولاً.`
            : `⚠ Conflicts with ${other} — pick a different key or disable it first.`)
        }
        if ((localCounts.get(norm) ?? 0) > 1) {
          msgs.push(ar
            ? `⚠ المفتاح (${val}) مكرر في أكثر من خيار داخل هذا المود.`
            : `⚠ Key (${val}) is duplicated inside this mod.`)
        }
      }
      warnEl.textContent = msgs.join(' ')
    }
  }

  let capturingRow: HTMLElement | null = null
  const onKeyCapture = (event: KeyboardEvent) => {
    if (!capturingRow) return
    event.preventDefault()
    event.stopPropagation()
    const btn = capturingRow.querySelector<HTMLButtonElement>('.bw-hke-capture')
    if (event.key === 'Escape') {
      if (btn) btn.textContent = ar ? 'اضغط زر…' : 'Press key…'
      capturingRow = null
      return
    }
    const token = domKeyToModToken(event)
    if (token) {
      const sel = capturingRow.querySelector<HTMLSelectElement>('.bw-hke-kb')
      if (sel) {
        if (![...sel.options].some(o => o.value.toLowerCase() === token.toLowerCase())) {
          const opt = document.createElement('option')
          opt.value = token
          opt.textContent = token
          sel.prepend(opt)
        }
        sel.value = [...sel.options].find(o => o.value.toLowerCase() === token.toLowerCase())?.value ?? token
      }
      if (btn) btn.textContent = ar ? 'اضغط زر…' : 'Press key…'
      capturingRow = null
      refreshLiveWarnings()
    }
  }

  dialog.addEventListener('click', event => {
    const target = event.target as HTMLElement
    const capBtn = target.closest<HTMLButtonElement>('.bw-hke-capture')
    if (capBtn) {
      const row = capBtn.closest<HTMLElement>('.bw-hke-row')
      if (row) {
        capturingRow = row
        capBtn.textContent = ar ? 'بانتظار الضغط… (Esc)' : 'Listening… (Esc)'
      }
      return
    }
    if (target.id === 'bw-hke-reset') {
      for (const row of dialog.querySelectorAll<HTMLElement>('.bw-hke-row')) {
        const idx = Number(row.dataset.idx)
        const b = info.bindings[idx]
        if (!b) continue
        if (row.dataset.kind === 'gamepad') {
          const p1 = row.querySelector<HTMLSelectElement>('.bw-hke-pad1')
          const p2 = row.querySelector<HTMLSelectElement>('.bw-hke-pad2')
          if (b.defaultValue.includes('+')) {
            const [a, c] = b.defaultValue.split('+')
            if (p1) p1.value = a.trim()
            if (p2) p2.value = c.trim()
          } else if (p1) {
            p1.value = 'none'
          }
        } else {
          const sel = row.querySelector<HTMLSelectElement>('.bw-hke-kb')
          if (sel) sel.value = b.defaultValue
        }
      }
      refreshLiveWarnings()
    }
  })

  dialog.addEventListener('change', refreshLiveWarnings)
  window.addEventListener('keydown', onKeyCapture, true)

  document.body.append(dialog)
  refreshLiveWarnings()
  dialog.onclose = async () => {
    window.removeEventListener('keydown', onKeyCapture, true)
    const action = dialog.returnValue
    const updates = [...dialog.querySelectorAll<HTMLElement>('.bw-hke-row')].map(row => ({
      key: row.dataset.key!,
      value: readRowValue(row),
      section: row.dataset.section || null,
    }))
    dialog.remove()
    if (action !== 'save') return
    try {
      const next = await invoke<ModHotkeyInfo[]>('save_mod_hotkeys', {
        config,
        configPath: info.configPath,
        updates,
      })
      callbacks.onFlash?.(ar ? `تم حفظ أزرار ${info.modName}` : `Saved hotkeys for ${info.modName}`)
      callbacks.onSaved(next)
    } catch (err) {
      callbacks.onError?.(err)
    }
  }
  dialog.showModal()
}
