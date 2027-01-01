//! v1.6.0 One-Time Bilingual "What's New" Release Notes Modal.
//! Appears once per launcher version with a "Don't show again for this update"
//! checkbox persisted in `config.seenReleaseNotesVersion`, and can be reopened
//! anytime from System.

import { saveConfig } from './persistence'
import { state } from './state'
import { esc } from './ui'
import { isArabicUi, renderNewBadge } from './v14-stability-rows'

export const WHATS_NEW_VERSION = '1.6.0'

interface HighlightItem {
  icon: string
  titleEn: string
  titleAr: string
  descEn: string
  descAr: string
}

const HIGHLIGHTS: readonly HighlightItem[] = [
  {
    icon: '✦',
    titleEn: 'Black Wall Vision v2 — Exclusive Native Pre-UI D3D12 Clarity Engine',
    titleAr: 'Black Wall Vision v2 — محرك وضوح D3D12 أصلي وحصري',
    descEn: 'Instant ON/OFF master switch (< 0.35 ms, ~0 FPS impact, 0-byte shader/cache diff, HUD 100% untouched, SDR & HDR10). Features 6 curated presets (Vivid Clear, XeSS Crystal Detail, Photoreal Filmic, Vice Neon, AMD FSR Rescue, Custom), zero night black-crush, and silky foliage handling.',
    descAr: 'مفتاح تشغيل/إطفاء فوري (< 0.35 ms، تأثير ~0 FPS، فرق 0 بايت في الشيدرز، القوائم والـ HUD محمية 100% في SDR وHDR10). يضم 6 بروفايلات مدروسة (بما فيها XeSS Crystal Detail وAMD FSR Rescue) مع رؤية ليلية واضحة بلا سحق للسواد.',
  },
  {
    icon: '🏝️',
    titleEn: 'Black Wall Vision ULTRA v2 — Natural Cinema Mastery (~0.4 ms)',
    titleAr: 'Black Wall Vision ULTRA v2 — النقاء السينمائي الطبيعي (~0.4 ms)',
    descEn: 'Independent second ON/OFF tier powered by a fast 9-tap optical pyramid, daylight-only atmospheric dehaze, zero night black-crush, ARRI-style natural color separation (zero phone-HDR oversaturation), 90% cinema skin-tone lock, and 4 flagship presets: Paradise Crystal, Cinema IMAX, Hyper Photoreal & Vice Nightlife.',
    descAr: 'مستوى ثانٍ مستقل بمفتاح ON/OFF خاص: هرم بصري سريع من 9 عيّنات، إزالة ضباب نهارية فقط، رؤية ليلية نقية، ألوان طبيعية نظيفة بلا حدة Phone HDR، حماية بشرة 90%، و4 بروفايلات فاخرة: جزر تايلاند الكريستالية، فيلم IMAX، واقعية قصوى، وليونيدا الليلية.',
  },
  {
    icon: '◧',
    titleEn: '3-Mode Live Split-Screen (F10 + Launcher) & Quick Actionbar Status Pill',
    titleAr: 'شاشة منقسمة حيّة بـ 3 أوضاع (F10 + اللانشر) + شارة الحالة السريعة',
    descEn: 'Drag the live Before | After divider right inside gameplay via F10 → Graphics → Black Wall Vision to compare Original | Active or Vision | ULTRA side by side, and view your active Vision / Night Relief state right next to Play.',
    descAr: 'اسحب خط المقارنة الحي مباشرة أثناء اللعب من F10 للمقارنة بين الأصل | النشط أو بين Vision | ULTRA جنباً إلى جنب، مع شارة حالة سريعة بجانب زر Play للتحقق والوصول بنقرة واحدة.',
  },
  {
    icon: '🌙',
    titleEn: 'Opt-In Night Stutter Relief (Low Lighting Quality Toggle)',
    titleAr: 'خيار تخفيف تقطيع الليل الاختياري (Lighting Quality ← Low)',
    descEn: 'Off by default right beside Black Wall Vision: tames heavy nighttime streetlamp draw-call spikes (4,800–6,400 draws) on handhelds & iGPUs (+15% smoother 1% Low, -15.9 ms P99 spikes) without reducing texture detail or Vision clarity.',
    descAr: 'متوقف افتراضياً بجانب بطاقة Vision: يخفف طفرة أعمدة الإنارة الليلية على الأجهزة المحمولة وكروت iGPU (يرفع 1% Low بـ +15% ويخفض طفرات P99) مع الحفاظ الكامل على دقة الخامات ونقاء Vision.',
  },
  {
    icon: '🤖',
    titleEn: 'AI Thermal Heat-Soak Drift & Night Draw-Spike Intelligence',
    titleAr: 'ذكاء اصطناعي يفهم التشبّع الحراري وطفرة إضاءة الليل',
    descEn: 'The offline AI Assistant now detects gradual STAPM thermal drift in long sessions and advises fan/charging tuning instead of blindly lowering quality — and proactively recommends Night Stutter Relief when nighttime draw spikes occur.',
    descAr: 'يرصد المساعد الذكي الأوفلاين التهدئة الحرارية التدريجية في الجلسات الطويلة فينصح بضبط المروحة/الشحن بدل خفض الجودة خطأً، كما يقترح تفعيل تخفيف تقطيع الليل تلقائياً عند رصد طفرات إضاءة ليلية.',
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
    ? 'إطلاق محركَي Black Wall Vision v2 وBlack Wall Vision ULTRA v2 الأصليين في D3D12 مع شاشة المقارنة المنقسمة الحية، تخفيف تقطيع الليل، وكاشف الحرارة الذكي — مع 0 بايت فرق في الشيدرز.'
    : 'Introducing Black Wall Vision v2 & Black Wall Vision ULTRA v2 native D3D12 clarity engines with 3-mode live Split-Screen, opt-in Night Stutter Relief, and AI Thermal Drift intelligence — with 0-byte shader diff.'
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
