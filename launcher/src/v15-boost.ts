//! v1.5.0 Shader Speedup Controls, Silent Background Pre-Warm, and Safe Opt-In
//! Background App Cleaner (merging BOTH Quick Confirmation Popup AND Silent Auto-Clean).

import { invoke, isTauri } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { flashSaved, setNotice } from './feedback'
import { saveConfig } from './persistence'
import { state } from './state'
import { esc } from './ui'
import { isArabicUi, renderNewBadge } from './v14-stability-rows'

export interface RamHeadroom {
  totalPhysMb: number
  availPhysMb: number
  totalCommitMb: number
  availCommitMb: number
  recommendedMinMb: number
  lowHeadroom: boolean
  sharedMemoryDevice: boolean
}

export interface BackgroundAppGroup {
  exeName: string
  displayName: string
  category: string
  processCount: number
  ramMb: number
  exePath: string | null
  selectedByDefault: boolean
  excluded: boolean
}

export interface BackgroundScan {
  ram: RamHeadroom
  apps: BackgroundAppGroup[]
  totalRecoverableMb: number
  lastClosedCount: number
}

export interface CleanReport {
  closedApps: string[]
  closedPids: number
  skippedProtected: string[]
  availBeforeMb: number
  availAfterMb: number
  freedMb: number
  launcherTrimmed: boolean
  restorableCount: number
}

export interface PreWarmStatus {
  active: boolean
  cacheWarm: boolean
  mode: string
  done: number | null
  total: number | null
  detail: string
}

export const v15State = {
  lastScan: null as BackgroundScan | null,
  prewarm: null as PreWarmStatus | null,
  defenderExcluded: null as boolean | null,
  prewarmListenerBound: false,
}

export async function refreshV15Telemetry(): Promise<void> {
  if (!isTauri() || !state.config) return
  const exclusions = state.config.launch.backgroundCleanerExclusions ?? []
  const cacheDir = state.config.paths.cacheDir ?? ''
  const [scan, prewarm, defender] = await Promise.all([
    invoke<BackgroundScan>('scan_background_apps', { exclusions }).catch(() => null),
    invoke<PreWarmStatus>('bg_prewarm_status', { cacheDir }).catch(() => null),
    invoke<boolean>('defender_cache_status', { cacheDir }).catch(() => null),
  ])
  if (scan) v15State.lastScan = scan
  if (prewarm) v15State.prewarm = prewarm
  if (defender !== null) v15State.defenderExcluded = defender
}

export async function initBackgroundPreWarm(onStatusChange?: () => void): Promise<void> {
  if (!isTauri() || !state.config) return
  if (!v15State.prewarmListenerBound) {
    v15State.prewarmListenerBound = true
    await listen<PreWarmStatus>('bg-prewarm-status', event => {
      v15State.prewarm = event.payload
      renderPreWarmChip()
      onStatusChange?.()
    }).catch(() => {
      v15State.prewarmListenerBound = false
    })
  }
  await refreshV15Telemetry()
  renderPreWarmChip()

  if (
    state.config.launch.backgroundPreWarm &&
    !state.firstRunPending &&
    !state.process?.active &&
    v15State.prewarm &&
    !v15State.prewarm.cacheWarm &&
    !v15State.prewarm.active &&
    state.config.paths.gameDir &&
    state.config.paths.larpExe
  ) {
    window.setTimeout(() => {
      if (state.config?.launch.backgroundPreWarm && !state.process?.active && !state.starting) {
        void startBackgroundPreWarm(false)
      }
    }, 4000)
  }
}

export async function startBackgroundPreWarm(force = false): Promise<void> {
  if (!isTauri() || !state.config) return
  try {
    const status = await invoke<PreWarmStatus>('bg_prewarm_start', { config: state.config, force })
    v15State.prewarm = status
    renderPreWarmChip()
  } catch (err) {
    setNotice(err, true)
  }
}

export async function stopBackgroundPreWarm(): Promise<void> {
  if (!isTauri()) return
  await invoke('bg_prewarm_stop').catch(() => undefined)
  if (v15State.prewarm) {
    v15State.prewarm = { ...v15State.prewarm, active: false }
  }
  renderPreWarmChip()
}

export function renderPreWarmChip(): void {
  if (typeof document === 'undefined') return
  const existing = document.getElementById('bw-prewarm-chip')
  const st = v15State.prewarm
  if (!st || !st.active) {
    existing?.remove()
    return
  }
  const ar = isArabicUi()
  const pct = st.done != null && st.total && st.total > 0
    ? ` ${Math.min(100, Math.round((st.done / st.total) * 100))}%`
    : ''
  const label = ar
    ? `تسخين الشيدرز بالخلفية (${st.mode})${pct}`
    : `Background pre-warming (${st.mode})${pct}`
  const stopLabel = ar ? 'إيقاف' : 'Stop'

  const chip = existing ?? document.createElement('div')
  chip.id = 'bw-prewarm-chip'
  chip.className = 'bw-prewarm-chip'
  chip.setAttribute('role', 'status')
  chip.innerHTML = `<span class="bw-prewarm-dot" aria-hidden="true"></span>
    <span>${esc(label)}</span>
    <button type="button" class="btn sm ghost" data-v15-action="stop-prewarm">${esc(stopLabel)}</button>`
  if (!existing) {
    const rail = document.querySelector('.top .rail-links')
    if (rail?.parentElement) {
      rail.parentElement.insertBefore(chip, rail)
    }
  }
}

/**
 * Merges BOTH Option A (Silent Auto-Clean) and Option B (Quick 1-Click Confirm Popup)
 * right before `Play` starts. Returns `'proceed'` to continue launching or `'cancel'` to abort.
 */
export async function runPreLaunchCleanerIfEnabled(): Promise<'proceed' | 'cancel'> {
  if (!isTauri() || !state.config?.launch.backgroundCleaner) return 'proceed'
  const ar = isArabicUi()
  const exclusions = state.config.launch.backgroundCleanerExclusions ?? []
  const scan = await invoke<BackgroundScan>('scan_background_apps', { exclusions }).catch(() => null)
  if (!scan) return 'proceed'
  v15State.lastScan = scan

  const eligible = scan.apps.filter(a => !a.excluded)
  if (eligible.length === 0) {
    return 'proceed'
  }

  const mode = state.config.launch.backgroundCleanerMode ?? 'confirm'
  if (mode === 'auto') {
    const targets = eligible.filter(a => a.selectedByDefault).map(a => a.exeName)
    if (targets.length > 0) {
      const report = await invoke<CleanReport>('clean_background_apps', {
        apps: targets,
        exclusions,
      }).catch(() => null)
      if (report && (report.closedApps.length > 0 || report.freedMb > 0)) {
        const msg = ar
          ? `تم تنظيف الخلفية تلقائياً: إغلاق ${report.closedApps.length} تطبيق(ات) وتحرير ~${report.freedMb} MB RAM (المتاح الآن ${report.availAfterMb} MB).`
          : `Background Boost: closed ${report.closedApps.length} app(s) & freed ~${report.freedMb} MB RAM (${report.availAfterMb} MB free).`
        setNotice(msg, false)
      }
    }
    return 'proceed'
  }

  // Option B: Crisp 1-Click Confirmation Modal with live MB & checkboxes + quick switch to Auto mode!
  return openCleanerConfirmModal(scan, true)
}

export function openCleanerConfirmModal(
  scan: BackgroundScan,
  forLaunch: boolean,
): Promise<'proceed' | 'cancel'> {
  return new Promise(resolve => {
    const ar = isArabicUi()
    const existing = document.getElementById('bw-cleaner-dialog') as HTMLDialogElement | null
    if (existing) existing.remove()

    const title = forLaunch
      ? ar
        ? 'تنظيف تطبيقات الخلفية قبل اللعب (Game Boost)'
        : 'Clean Background Apps Before Play (Game Boost)'
      : ar
        ? 'فحص وتنظيف تطبيقات الخلفية الآن'
        : 'Scan & Clean Background Apps Now'

    const ramWarn = scan.ram.lowHeadroom
      ? ar
        ? `الرام الحر حالياً ${scan.ram.availPhysMb} MB (أقل من ${scan.ram.recommendedMinMb} MB الموصى به — إغلاق التطبيقات أدناه يمنع تباطؤ بابينق الشيدر والتجمّد).`
        : `Current free RAM is ${scan.ram.availPhysMb} MB (below ${scan.ram.recommendedMinMb} MB — closing heavy apps below prevents pipeline worker throttling & stutters).`
      : ar
        ? `الرام الحر حالياً ${scan.ram.availPhysMb} MB — يمكنك تحرير ~${scan.totalRecoverableMb} MB إضافية بأمان.`
        : `Current free RAM is ${scan.ram.availPhysMb} MB — up to ~${scan.totalRecoverableMb} MB can be safely reclaimed.`

    const safeNote = ar
      ? 'محمي بالكامل: عمليات Windows، تعريف AMD/NVIDIA، الصوت، أدوات الكنترولر وLegion Go لا تُغلق أبداً.'
      : 'Strictly protected: Windows system, AMD/NVIDIA drivers, audio, controller & Legion Go utilities are never touched.'

    const rowsHtml = scan.apps.length
      ? scan.apps.map(app => `
          <label class="bw-clean-row">
            <input type="checkbox" class="bw-clean-chk" value="${esc(app.exeName)}"${app.selectedByDefault && !app.excluded ? ' checked' : ''}>
            <span class="bw-clean-name">
              <strong>${esc(app.displayName)}</strong>
              <small dir="ltr">${esc(app.exeName)} · ${app.processCount} proc</small>
            </span>
            <span class="bw-clean-mb" dir="ltr">~${app.ramMb} MB</span>
          </label>`).join('')
      : `<p class="bw-clean-empty">${esc(ar ? 'ممتاز! لا توجد تطبيقات ثقيلة تعمل في الخلفية حالياً.' : 'Clean! No heavy user background apps are currently running.')}</p>`

    const autoCheckHtml = forLaunch
      ? `<label class="bw-wn-check">
          <input type="checkbox" id="bw-clean-switch-auto">
          <span>${esc(ar ? 'في المرات القادمة نظّف تلقائياً بهدوء دون إظهار هذه النافذة (الوضع التلقائي)' : 'Next time clean silently without asking (switch to Auto mode)')}</span>
        </label>`
      : ''

    const dialog = document.createElement('dialog')
    dialog.id = 'bw-cleaner-dialog'
    dialog.className = 'bw-modal bw-cleaner-dialog'
    dialog.dir = ar ? 'rtl' : 'ltr'
    dialog.innerHTML = `
      <form method="dialog" class="bw-wn-form">
        <div class="bw-wn-head">
          <div>
            <div class="bw-wn-title-row">
              <h2>${esc(title)}</h2>
              ${renderNewBadge()}
            </div>
            <p class="bw-wn-sub">${esc(ramWarn)}</p>
          </div>
          <button type="submit" class="btn sm ghost icon-only" value="cancel" aria-label="Close">✕</button>
        </div>
        <div class="bw-clean-list">${rowsHtml}</div>
        <p class="bw-clean-safe">${esc(safeNote)}</p>
        ${autoCheckHtml}
        <div class="bw-wn-foot">
          <div class="bw-wn-actions">
            ${forLaunch ? `<button type="submit" class="btn sm" value="skip">${esc(ar ? 'تخطي واللعب' : 'Skip & Play')}</button>` : ''}
            <button type="submit" class="btn sm ghost" value="cancel">${esc(ar ? 'إلغاء' : 'Cancel')}</button>
            ${scan.apps.length ? `<button type="submit" class="btn sm primary" value="clean">${esc(forLaunch ? (ar ? 'تنظيف واللعب' : 'Clean & Play') : (ar ? 'تنظيف المحدد الآن' : 'Clean Selected Now'))}</button>` : (forLaunch ? `<button type="submit" class="btn sm primary" value="skip">${esc(ar ? 'العب الآن' : 'Play Now')}</button>` : '')}
          </div>
        </div>
      </form>`

    document.body.append(dialog)
    dialog.onclose = async () => {
      const action = dialog.returnValue
      const selected = [...dialog.querySelectorAll<HTMLInputElement>('.bw-clean-chk:checked')].map(i => i.value)
      const switchAuto = Boolean(dialog.querySelector<HTMLInputElement>('#bw-clean-switch-auto')?.checked)
      dialog.remove()

      if (action === 'cancel' || !action) {
        resolve('cancel')
        return
      }
      if (switchAuto && state.config) {
        state.config.launch.backgroundCleanerMode = 'auto'
        void saveConfig().catch(() => undefined)
      }
      if (action === 'clean' && selected.length > 0) {
        const exclusions = state.config?.launch.backgroundCleanerExclusions ?? []
        const report = await invoke<CleanReport>('clean_background_apps', {
          apps: selected,
          exclusions,
        }).catch(() => null)
        if (report) {
          const msg = ar
            ? `تم إغلاق ${report.closedApps.length} تطبيق(ات) وتحرير ~${report.freedMb} MB RAM (المتاح الآن ${report.availAfterMb} MB).`
            : `Closed ${report.closedApps.length} app(s) & freed ~${report.freedMb} MB RAM (${report.availAfterMb} MB free).`
          setNotice(msg, false)
          void refreshV15Telemetry()
        }
      }
      resolve('proceed')
    }
    dialog.showModal()
  })
}

export async function runManualCleanerModal(): Promise<void> {
  if (!isTauri() || !state.config) return
  const exclusions = state.config.launch.backgroundCleanerExclusions ?? []
  const scan = await invoke<BackgroundScan>('scan_background_apps', { exclusions }).catch(() => null)
  if (!scan) return
  v15State.lastScan = scan
  await openCleanerConfirmModal(scan, false)
}

export async function restoreClosedBackgroundApps(): Promise<void> {
  if (!isTauri()) return
  const ar = isArabicUi()
  const reopened = await invoke<string[]>('restore_background_apps').catch(() => [])
  if (reopened.length) {
    setNotice(
      ar
        ? `تمت إعادة فتح ${reopened.length} تطبيق(ات) بنجاح.`
        : `Reopened ${reopened.length} previously closed app(s).`,
      false,
    )
  } else {
    setNotice(
      ar
        ? 'لا توجد تطبيقات مغلقة محفوظة لإعادة فتحها.'
        : 'No previously closed apps queued for restore.',
      false,
    )
  }
  await refreshV15Telemetry()
}

export type V15LaunchKey =
  | 'backgroundPreWarm'
  | 'preloadNoDepthMode'
  | 'backgroundCleaner'
  | 'backgroundCleanerMode'
  | 'backgroundCleanerGuard'
  | 'backgroundCleanerRestore'

export function renderV15SpeedBoostSection(): string {
  const ar = isArabicUi()
  const launch = state.config?.launch
  const bgPreWarm = Boolean(launch?.backgroundPreWarm)
  const preloadMode = launch?.preloadNoDepthMode ?? 'auto'
  const cleanerOn = Boolean(launch?.backgroundCleaner)
  const cleanerMode = launch?.backgroundCleanerMode ?? 'confirm'
  const cleanerGuard = launch?.backgroundCleanerGuard ?? true
  const cleanerRestore = Boolean(launch?.backgroundCleanerRestore)
  const ram = v15State.lastScan?.ram
  const ramBadge = ram
    ? `<span class="bw-v15-pill ${ram.lowHeadroom ? 'warn' : 'ok'}" dir="ltr">${ram.availPhysMb} MB free / ${ram.totalPhysMb} MB</span>`
    : ''

  const sw = (key: V15LaunchKey, checked: boolean, aria: string) => `<span class="switch">
    <input type="checkbox" role="switch" id="v15-launch-${esc(key)}" data-v15-launch="${esc(key)}"
      aria-label="${esc(aria)}"${checked ? ' checked' : ''}>
    <span class="switch-track" aria-hidden="true"></span>
  </span>`

  const title = ar
    ? `تسريع الشيدرز وتنظيف الخلفية (v1.5.0) ${renderNewBadge()}`
    : `Shader Speedup & Background Game Boost (v1.5.0) ${renderNewBadge()}`

  return `
    <div class="adv-section v15-boost-section">
      <div class="adv-section-head">
        <h3 class="adv-section-title">${title}</h3>
        ${ramBadge}
      </div>
      <div class="flat-rows">
        <div class="setting-row" data-row-key="backgroundPreWarm">
          <div class="setting-info">
            <div class="setting-label-row">
              <label class="setting-label" for="v15-launch-backgroundPreWarm">${esc(ar ? 'التسخين الخلفي الصامت للشيدرز' : 'Silent Background Shader Pre-Warm')}</label>
              ${renderNewBadge()}
            </div>
            <p class="setting-desc">${esc(ar
              ? 'يحضّر الشيدرز بهدوء بأولوية منخفضة (Below Normal) أثناء تصفحك الإعدادات والمودات ويتوقف فوراً لحظة الضغط على Play. صفر تأثير على الجودة.'
              : 'Quietly warms shaders at Below Normal priority while you browse settings or mods and yields immediately when you click Play. Zero visual change.')}</p>
          </div>
          <div class="setting-control-cell">
            ${sw('backgroundPreWarm', bgPreWarm, 'Silent Background Pre-Warm')}
          </div>
        </div>

        <div class="setting-row" data-row-key="preloadNoDepthMode">
          <div class="setting-info">
            <div class="setting-label-row">
              <label class="setting-label" for="v15-select-preloadNoDepthMode">${esc(ar ? 'وضع الإقلاع السريع للـ Pipelines' : 'Quick Launch Pipeline Preload')}</label>
              ${renderNewBadge()}
            </div>
            <p class="setting-desc">${esc(ar
              ? 'وضع «المرسوم سابقاً فقط (Drawn)» يختصر 15–40 ثانية ويوفر ~600 MB RAM على أجهزة 16 GB دون لمس الشيدرز (LARP_PRELOAD_NO_DEPTH=drawn).'
              : '“Drawn Only” preloads only previously drawn graphics pipelines, saving ~15–40s & ~600 MB RAM on ≤ 16 GB PCs without touching shaders.')}</p>
          </div>
          <div class="setting-control-cell">
            <select class="select-native" id="v15-select-preloadNoDepthMode" data-v15-select="preloadNoDepthMode">
              <option value="auto"${preloadMode === 'auto' ? ' selected' : ''}>${esc(ar ? 'تلقائي (Auto)' : 'Auto (Default)')}</option>
              <option value="drawn"${preloadMode === 'drawn' ? ' selected' : ''}>${esc(ar ? 'إقلاع سريع — Drawn فقط' : 'Quick Launch (Drawn Only)')}</option>
            </select>
          </div>
        </div>

        <div class="setting-row" data-row-key="backgroundCleaner">
          <div class="setting-info">
            <div class="setting-label-row">
              <label class="setting-label" for="v15-launch-backgroundCleaner">${esc(ar ? 'منظّف تطبيقات الخلفية قبل اللعب (Game Boost)' : 'Background App Cleaner Before Play (Game Boost)')}</label>
              ${renderNewBadge()}
              <span class="bw-v15-pill ok">${esc(ar ? 'موصى به للأجهزة الضعيفة / 16 GB' : 'Recommended ≤ 16 GB')}</span>
            </div>
            <p class="setting-desc">${esc(ar
              ? 'خيار اختياري آمن يغلق المتصفحات وتطبيقات الخلفية الثقيلة (Chrome، Edge، Discord، Spotify...) قبل بدء اللعب لتوفير > 4.5 GB رام ومنع تباطؤ بابينق الشيدر والتجمّد. عمليات Windows والتعريفات والكنترولر محمية بالكامل.'
              : 'Optional & safe: gracefully closes heavy background apps (browsers, Discord, Spotify...) before Play so free RAM stays > 4.5 GB and shader workers never throttle. System, drivers & controllers are always protected.')}</p>
          </div>
          <div class="setting-control-cell">
            ${sw('backgroundCleaner', cleanerOn, 'Background App Cleaner')}
          </div>
        </div>

        <div class="setting-row${!cleanerOn ? ' is-dimmed' : ''}" data-row-key="backgroundCleanerMode">
          <div class="setting-info">
            <div class="setting-label-row">
              <label class="setting-label" for="v15-select-backgroundCleanerMode">${esc(ar ? 'أسلوب تشغيل منظّف الخلفية عند الضغط على Play' : 'Background Cleaner Trigger Mode')}</label>
            </div>
            <p class="setting-desc">${esc(ar
              ? 'اختر بين نافذة تأكيد سريعة تعرض التطبيقات والرام قبل الإغلاق، أو التنظيف التلقائي الصامت فور الضغط على Play.'
              : 'Choose either a fast 1-click confirmation preview before Play or silent automatic cleaning.')}</p>
          </div>
          <div class="setting-control-cell">
            <select class="select-native" id="v15-select-backgroundCleanerMode" data-v15-select="backgroundCleanerMode"${!cleanerOn ? ' disabled' : ''}>
              <option value="confirm"${cleanerMode === 'confirm' ? ' selected' : ''}>${esc(ar ? 'نافذة تأكيد سريعة قبل اللعب' : 'Quick Confirm Popup Before Play')}</option>
              <option value="auto"${cleanerMode === 'auto' ? ' selected' : ''}>${esc(ar ? 'تنظيف تلقائي صامت (Auto)' : 'Silent Auto-Clean on Play')}</option>
            </select>
          </div>
        </div>

        <div class="setting-row${!cleanerOn ? ' is-dimmed' : ''}" data-row-key="backgroundCleanerGuard">
          <div class="setting-info">
            <div class="setting-label-row">
              <label class="setting-label" for="v15-launch-backgroundCleanerGuard">${esc(ar ? 'منع عودة التطبيقات المغلقة أثناء اللعب' : 'Keep Closed Apps Guarded During Play')}</label>
            </div>
            <p class="setting-desc">${esc(ar
              ? 'يمنع عمليات التحديث الخلفية للتطبيقات التي أغلقتها من إعادة التشغيل وسرقة الرام أثناء الشيدر واللعب.'
              : 'Prevents auto-updating helpers of your closed apps from respawning and stealing RAM during shader startup & gameplay.')}</p>
          </div>
          <div class="setting-control-cell">
            ${sw('backgroundCleanerGuard', cleanerGuard, 'Guard During Play')}
          </div>
        </div>

        <div class="setting-row${!cleanerOn ? ' is-dimmed' : ''}" data-row-key="backgroundCleanerRestore">
          <div class="setting-info">
            <div class="setting-label-row">
              <label class="setting-label" for="v15-launch-backgroundCleanerRestore">${esc(ar ? 'إعادة فتح التطبيقات تلقائياً بعد إغلاق اللعبة' : 'Auto-Restore Closed Apps After Exiting Game')}</label>
            </div>
            <p class="setting-desc">${esc(ar
              ? 'يعيد تشغيل التطبيقات التي أغلقها المنظّف تلقائياً فور خروجك من اللعبة.'
              : 'Automatically relaunches apps closed by Game Boost once you exit GTA VI.')}</p>
          </div>
          <div class="setting-control-cell">
            ${sw('backgroundCleanerRestore', cleanerRestore, 'Auto Restore Apps')}
          </div>
        </div>

        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row">
              <span class="setting-label">${esc(ar ? 'إجراءات سريعة للخلفية والذاكرة' : 'Quick Background & RAM Actions')}</span>
            </div>
            <p class="setting-desc">${esc(ar
              ? 'يمكنك فحص وتنظيف التطبيقات الآن يدوياً، أو استعادة التطبيقات المغلقة، أو فتح فحص استثناء Windows Defender في تبويب النظام.'
              : 'Scan & clean heavy background apps manually right now, reopen closed apps, or jump to the Windows Defender cache exclusion check in System.')}</p>
          </div>
          <div class="setting-control-cell bw-v15-btn-row">
            <button type="button" class="btn sm primary" data-v15-action="clean-now">${esc(ar ? 'فحص وتنظيف الآن' : 'Scan & Clean Now')}</button>
            <button type="button" class="btn sm" data-v15-action="restore-apps">${esc(ar ? 'استعادة المغلقة' : 'Restore Apps')}</button>
          </div>
        </div>
      </div>
    </div>`
}

export async function updateV15LaunchOption(
  key: V15LaunchKey,
  value: boolean | string,
  onSynced?: () => void,
): Promise<void> {
  if (!state.config?.launch) return
  ;(state.config.launch as unknown as Record<string, unknown>)[key] = value
  const ar = isArabicUi()
  const label = key === 'backgroundCleaner'
    ? (ar ? 'منظّف الخلفية' : 'Background Cleaner')
    : key === 'backgroundPreWarm'
      ? (ar ? 'التسخين الخلفي' : 'Background Pre-Warm')
      : key
  await saveConfig(`${label}`).catch(() => undefined)
  flashSaved(`${label}`)
  if (key === 'backgroundPreWarm') {
    if (value === true) void startBackgroundPreWarm(false)
    else void stopBackgroundPreWarm()
  }
  onSynced?.()
}
