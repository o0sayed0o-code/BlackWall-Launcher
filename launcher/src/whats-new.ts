//! v1.5.0 One-Time Bilingual "What's New" Release Notes Modal (Requirement `b`).
//! Appears once per launcher version with a "Don't show again for this update"
//! checkbox persisted in `config.seenReleaseNotesVersion`, and can be reopened
//! anytime from System.

import { saveConfig } from './persistence'
import { state } from './state'
import { esc } from './ui'
import { isArabicUi, renderNewBadge } from './v14-stability-rows'

export const WHATS_NEW_VERSION = '1.5.0'

interface HighlightItem {
  icon: string
  titleEn: string
  titleAr: string
  descEn: string
  descAr: string
}

const HIGHLIGHTS: readonly HighlightItem[] = [
  {
    icon: '⚡',
    titleEn: '5 Safe Shader & Pipeline Speedups + Pre-Launch RAM Guard',
    titleAr: 'تسريع الشيدرز والـ Pipelines (النقاط الـ 5 + حارس الـ RAM)',
    descEn: 'Incremental archive scan index (< 2s re-scans), Balanced default Prepare mode (3–5× faster), Silent Background Pre-Warm, Quick Launch (drawn), Windows Defender cache exclusion in System → PC Setup, and automatic launcher RAM trimming — with 0 bytes changed in shaders or quality.',
    descAr: 'فهرس مسح تدريجي للأرشيفات (< 2 ثانية)، وضع Balanced افتراضي (أسرع 3–5×)، تسخين خلفي صامت، إقلاع سريع (drawn)، استثناء Windows Defender لمجلد الكاش من النظام ← فحص الجهاز، وتقليص ذاكرة اللانشر تلقائياً — مع 0 بايت تغيير في الشيدرز أو الجودة.',
  },
  {
    icon: '🧹',
    titleEn: 'Safe Opt-In Background App Cleaner (Game Boost)',
    titleAr: 'منظّف تطبيقات الخلفية الآمن قبل اللعب (Game Boost)',
    descEn: 'Safely closes heavy user apps (browsers, Discord, Spotify) before Play with immutable protection for Windows, GPU drivers, controllers, Legion Go tools, OneDrive & Cloud Files — offering both a 1-click RAM popup and silent auto-clean, plus a strict guard watching ONLY the apps you closed.',
    descAr: 'يغلق التطبيقات الثقيلة بالخلفية (المتصفحات، Discord، Spotify) بلطف قبل اللعب مع حماية مطلقة لنظام Windows والتعريفات والكنترولر وأدوات Legion Go وتطبيق OneDrive — ويدعم نافذة التأكيد السريعة والتنظيف التلقائي الصامت مع حارس يراقب فقط التطبيقات التي اخترت إغلاقها.',
  },
  {
    icon: '🎯',
    titleEn: 'Classic Engine Precision Upgrades (AMD + NVIDIA · 0-Byte Shader Diff)',
    titleAr: 'ترقيات المحرك الكلاسيكي لكروت AMD وNVIDIA (بـ 0 بايت فرق شيدرز)',
    descEn: 'Preserves the rock-solid VODKA AMD core & 100% shader cache compatibility while adding Series S mip-bias shimmer cleanup under FSR/DLSS/XeSS, NVIDIA Ray Reconstruction Model E (Balanced+) with >=32 jitter phases, profile-aware NVIDIA DXCache tracking, and <20 FPS Frame Generation warnings.',
    descAr: 'يحافظ على استقرار نواة VODKA لكروت AMD وتوافق كاش الشيدرز 100%، مع إضافة تنظيف تموجات Series S تحت FSR/DLSS/XeSS، وترقية NVIDIA Ray Reconstruction إلى Model E + 32 موضع Jitter وتتبع DXCache للبروفايل، وتحذير توليد الإطارات تحت 20 FPS حقيقية.',
  },
  {
    icon: '✦',
    titleEn: 'Smarter Offline AI Assistant (Undo-Respecting & Crash-Safe)',
    titleAr: 'مساعد ذكي أوفلاين أدق (يحترم التراجع Undo وآمن بعد الكراش)',
    descEn: 'Detects startup RAM throttling and warm pipeline caches accurately, respects your Undo choices without forcing fruitless quality downgrades, locks settings safely after early crashes, and updates Qwen3 with full v1.5.0 knowledge.',
    descAr: 'يرصد تباطؤ إقلاع الشيدرز وحالة الكاش الساخن بدقة، يحترم قرارات التراجع (Undo) ولا يفرض تخفيض جودة بلا مكسب FPS، يحفظ إعداداتك بعد الكراش المبكر دون قفزات عشوائية، مع تحديث كامل لنموذج Qwen3.',
  },
  {
    icon: '⌨',
    titleEn: 'Auto-Refreshing Mods + In-Launcher Mod Hotkey Editor',
    titleAr: 'تحديث تلقائي للمودات + محرّر أزرار المودات وكاشف التعارضات',
    descEn: 'Newly downloaded mods refresh automatically with instant On/Off toggles in both Catalog & Installed views. Edit keyboard & controller combos (Kerosene, ViceHook & config-backed mods) with automatic cross-mod & F5–F10 conflict badges.',
    descAr: 'تتحدث قائمة المودات أوتوماتيكياً فور تنزيل أي مود مع مفتاح تشغيل/إيقاف فوري. كما يمكنك تعديل أزرار الكيبورد والكنترولر للمودات مباشرة من اللانشر مع تنبيهات فورية لأي تعارض مفاتيح.',
  },
]

export function shouldShowWhatsNew(): boolean {
  if (!state.config || state.firstRunPending) return false
  return (state.config.seenReleaseNotesVersion ?? '') !== WHATS_NEW_VERSION
}

export function openWhatsNewModal(fromAutoBoot = false): void {
  if (typeof document === 'undefined') return
  const existing = document.getElementById('bw-whats-new-dialog') as HTMLDialogElement | null
  if (existing) existing.remove()

  const ar = isArabicUi()
  const alreadySeen = (state.config?.seenReleaseNotesVersion ?? '') === WHATS_NEW_VERSION
  const title = ar
    ? `ما الجديد في Black Wall v${WHATS_NEW_VERSION}`
    : `What’s New in Black Wall v${WHATS_NEW_VERSION}`
  const subtitle = ar
    ? 'ترقية شاملة لتسريع إقلاع الشيدرز، تنظيف الخلفية الآمن، المساعد الذكي، وإدارة أزرار المودات — مع الحفاظ الكامل على جودة اللعب والكاش.'
    : 'A major performance & usability upgrade for faster shader startup, safe background cleaning, smarter offline AI, and in-launcher mod hotkeys — with zero quality or shader changes.'
  const checkLabel = ar
    ? `لا تظهر هذه النافذة مجدداً لهذا التحديث (v${WHATS_NEW_VERSION})`
    : `Don’t show again for this update (v${WHATS_NEW_VERSION})`
  const closeLabel = ar ? 'ابدأ الاستخدام' : 'Got It'

  const itemsHtml = HIGHLIGHTS.map(item => `
    <div class="bw-wn-item">
      <div class="bw-wn-icon" aria-hidden="true">${item.icon}</div>
      <div class="bw-wn-body">
        <strong>${esc(ar ? item.titleAr : item.titleEn)}</strong>
        <p>${esc(ar ? item.descAr : item.descEn)}</p>
      </div>
    </div>`).join('')

  const dialog = document.createElement('dialog')
  dialog.id = 'bw-whats-new-dialog'
  dialog.className = 'bw-modal bw-whats-new-dialog'
  dialog.dir = ar ? 'rtl' : 'ltr'
  dialog.setAttribute('aria-labelledby', 'bw-wn-title')
  dialog.innerHTML = `
    <form method="dialog" class="bw-wn-form">
      <div class="bw-wn-head">
        <div>
          <div class="bw-wn-title-row">
            <h2 id="bw-wn-title">${esc(title)}</h2>
            ${renderNewBadge()}
          </div>
          <p class="bw-wn-sub">${esc(subtitle)}</p>
        </div>
        <button type="submit" class="btn sm ghost icon-only" value="close" aria-label="${esc(closeLabel)}">✕</button>
      </div>
      <div class="bw-wn-list">${itemsHtml}</div>
      <div class="bw-wn-foot">
        <label class="bw-wn-check">
          <input type="checkbox" id="bw-wn-dont-show"${fromAutoBoot || alreadySeen ? ' checked' : ''}>
          <span>${esc(checkLabel)}</span>
        </label>
        <div class="bw-wn-actions">
          <button type="submit" class="btn primary sm" value="ok">${esc(closeLabel)}</button>
        </div>
      </div>
    </form>`

  document.body.append(dialog)
  dialog.onclose = () => {
    const chk = dialog.querySelector<HTMLInputElement>('#bw-wn-dont-show')
    const hideNext = Boolean(chk?.checked)
    dialog.remove()
    if (!state.config) return
    const nextVal = hideNext ? WHATS_NEW_VERSION : ''
    if ((state.config.seenReleaseNotesVersion ?? '') !== nextVal) {
      state.config.seenReleaseNotesVersion = nextVal
      void saveConfig().catch(() => undefined)
    }
  }
  dialog.showModal()
}

export function maybeShowWhatsNew(): void {
  if (!shouldShowWhatsNew()) return
  window.setTimeout(() => {
    if (shouldShowWhatsNew()) openWhatsNewModal(true)
  }, 650)
}
