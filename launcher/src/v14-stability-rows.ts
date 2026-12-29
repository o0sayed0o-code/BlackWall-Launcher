import { flashSaved } from './feedback'
import { getLanguage } from './i18n'
import { saveConfig } from './persistence'
import { isNvidiaGpu } from './render'
import { state } from './state'
import { esc } from './ui'

export type V14LaunchBoolKey =
  | 'prepareRamGuard'
  | 'vramRefusalPark'
  | 'rrForceOn'
  | 'fgAhead'
  | 'xeMfg'

export function isArabicUi(): boolean {
  const lang: string = getLanguage?.() || state.config?.language || 'en'
  if (lang === 'ar') return true
  if (lang === 'auto' && typeof document !== 'undefined') {
    return document.documentElement?.dir === 'rtl' || document.documentElement?.lang?.startsWith('ar')
  }
  return false
}

/** Sleek bilingual v1.4.0 badge: "جديد" in Arabic UI, "NEW" in English / other locales. */
export function renderNewBadge(): string {
  const text = isArabicUi() ? 'جديد' : 'NEW'
  return `<span class="bw-new-badge" aria-label="${esc(text)}">${esc(text)}</span>`
}

interface V14OptionDef {
  key: V14LaunchBoolKey
  defaultVal: boolean
  nvidiaOnly?: boolean
  titleEn: string
  titleAr: string
  descEn: string
  descAr: string
}

const V14_OPTIONS: readonly V14OptionDef[] = [
  {
    key: 'prepareRamGuard',
    defaultVal: true,
    titleEn: 'Prepare Shaders RAM Guard',
    titleAr: 'حماية الرام أثناء تحضير الشيدرز',
    descEn: 'Caps shader preparation worker threads on ≤ 24 GB RAM PCs (4 on ≤ 12 GB, 6 on ≤ 16 GB) so Windows never runs out of memory. Zero shader or cache changes.',
    descAr: 'يُقنّن عدد خيوط المعالجة عند تحضير الشيدرز على أجهزة 16 GB أو أقل لمنع امتلاء الرام وتجمّد ويندوز — بدون أي تغيير في الشيدرز أو الكاش.',
  },
  {
    key: 'vramRefusalPark',
    defaultVal: false,
    titleEn: '8–12 GB VRAM Spill Guard & Compact Heaps',
    titleAr: 'حماية امتلاء VRAM لكروت 8–12 GB وهيبات مدمجة',
    descEn: 'Reserves extra headroom when WDDM spills VRAM into system RAM and uses compact 32 MiB card buffer heaps (LARP_REFUSAL_PARK + LARP_CARD_HEAPS_FIT). Leave off on AMD APU/Legion Go unless testing.',
    descAr: 'يضيف هامش أمان إضافي عند تسرب VRAM للرام مع هيبات مدمجة 32 MiB لتقليل تقطيع الذاكرة على كروت 8–12 GB. اتركه مغلقاً على أجهزة AMD المحمولة ما لم تكن تختبره.',
  },
  {
    key: 'rrForceOn',
    defaultVal: false,
    nvidiaOnly: true,
    titleEn: 'Force DLSS Ray Reconstruction On (< 9.5 GB VRAM)',
    titleAr: 'إجبار تشغيل Ray Reconstruction على كروت أقل من 9.5 GB',
    descEn: 'By default v1.4.0 safely defers Ray Reconstruction on 8–10 GB NVIDIA cards while Frame Gen or VRAM recovery is active. Turn on to override (LARP_RR_FORCE=1).',
    descAr: 'افتراضياً يؤجّل v1.4.0 ميزة Ray Reconstruction على كروت NVIDIA بذاكرة 8–10 GB مع توليد الإطارات لتفادي الانهيار. فعّله لتجاوز الحماية يدوياً.',
  },
  {
    key: 'fgAhead',
    defaultVal: false,
    nvidiaOnly: true,
    titleEn: 'Pre-Allocate DLSS Frame Gen Resources',
    titleAr: 'التخصيص المسبق لموارد DLSS Frame Generation',
    descEn: 'Pre-allocates NVIDIA Streamline DLSS-G resources during intro/menus to eliminate the 60–100 ms hitch on the first gameplay frame (LARP_FG_AHEAD=1).',
    descAr: 'يُجهّز موارد NVIDIA Streamline أثناء القوائم لتقليل التقطيعة الأولى (60–100 مللي ثانية) عند دخول عالم اللعبة.',
  },
  {
    key: 'xeMfg',
    defaultVal: false,
    titleEn: 'Enable Intel XeSS Frame Gen (XeMFG)',
    titleAr: 'تفعيل توليد إطارات Intel XeSS (XeMFG)',
    descEn: 'Opt-in quick toggle for Intel XeSS Frame Generation (2× on NVIDIA/AMD, up to 4× on Intel Arc) with v1.4.0 non-Intel SDK warning handling. Requires libxess_fg.dll & libxell.dll.',
    descAr: 'تفعيل اختياري لتوليد إطارات Intel XeSS (‏2× على NVIDIA/AMD وحتى 4× على Intel Arc) مع إصلاح تحذيرات SDK في v1.4.0. يتطلب ملفّي libxess_fg.dll وlibxell.dll.',
  },
]

function switchMarkup(key: V14LaunchBoolKey, checked: boolean, disabled: boolean, aria: string): string {
  return `<span class="switch">
    <input type="checkbox" role="switch" id="v14-launch-${esc(key)}" data-v14-launch="${esc(key)}"
      aria-label="${esc(aria)}"${checked ? ' checked' : ''}${disabled ? ' disabled' : ''}>
    <span class="switch-track" aria-hidden="true"></span>
  </span>`
}

export function renderV14StabilitySection(): string {
  const ar = isArabicUi()
  const nv = isNvidiaGpu()
  const launch = state.config?.launch
  const sectionTitle = ar
    ? `استقرار NVIDIA وVRAM وتحضير الشيدرز (v1.4.0) ${renderNewBadge()}`
    : `NVIDIA, VRAM & Prepare Stability (v1.4.0) ${renderNewBadge()}`

  const rows = V14_OPTIONS.map(opt => {
    const raw = launch?.[opt.key]
    const checked = typeof raw === 'boolean' ? raw : opt.defaultVal
    const disabled = Boolean(opt.nvidiaOnly && !nv)
    const label = ar ? opt.titleAr : opt.titleEn
    const desc = ar ? opt.descAr : opt.descEn
    const nvNote = disabled
      ? `<p class="setting-desc setting-dim-hint">${esc(ar ? 'متاح لكروت NVIDIA RTX فقط — مسار AMD المستقر محمي بدون تغيير.' : 'NVIDIA RTX GPUs only — Black Wall’s stable AMD path is untouched.')}</p>`
      : ''
    return `
      <div class="setting-row${disabled ? ' is-dimmed' : ''}" data-row-key="${esc(opt.key)}">
        <div class="setting-info">
          <div class="setting-label-row">
            <label class="setting-label" for="v14-launch-${esc(opt.key)}">${esc(label)}</label>
            ${renderNewBadge()}
          </div>
          <p class="setting-desc">${esc(desc)}</p>
          ${nvNote}
        </div>
        <div class="setting-control-cell">
          ${switchMarkup(opt.key, checked, disabled, label)}
        </div>
      </div>`
  }).join('')

  return `
    <div class="adv-section v14-stability-section">
      <h3 class="adv-section-title">${sectionTitle}</h3>
      <div class="flat-rows">${rows}</div>
    </div>`
}

export async function updateV14LaunchOption(
  key: V14LaunchBoolKey,
  checked: boolean,
  onSynced?: () => void,
): Promise<void> {
  if (!state.config?.launch) return
  state.config.launch[key] = checked
  const def = V14_OPTIONS.find(o => o.key === key)
  const ar = isArabicUi()
  const label = def ? (ar ? def.titleAr : def.titleEn) : key
  const status = checked ? (ar ? 'مفعّل' : 'On') : (ar ? 'متوقف' : 'Off')
  await saveConfig(`${label}: ${status}`).catch(() => undefined)
  flashSaved(`${label}: ${status}`)
  onSynced?.()
}
