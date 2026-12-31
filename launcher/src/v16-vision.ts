import { saveTitleSetting } from './persistence'
import { settingValue } from './render'
import { esc } from './ui'
import { isArabicUi, renderNewBadge } from './v14-stability-rows'

export const VISION_SETTING_KEYS = [
  'vision_enabled',
  'vision_preset',
  'vision_split',
  'vision_split_pos',
  'vision_denoise',
  'vision_clarity',
  'vision_contrast',
  'vision_vibrance',
  'vision_warmth',
] as const

export type VisionSettingKey = (typeof VISION_SETTING_KEYS)[number]

export interface VisionPresetMeta {
  id: 'vivid_clear' | 'xess_crystal' | 'photoreal' | 'vice_neon' | 'fsr_rescue' | 'custom'
  nameEn: string
  nameAr: string
  badgeEn?: string
  badgeAr?: string
  descEn: string
  descAr: string
  denoise: number
  clarity: number
  contrast: number
  vibrance: number
  warmth: number
}

export const VISION_PRESETS: readonly VisionPresetMeta[] = [
  {
    id: 'vivid_clear',
    nameEn: 'Black Wall Vivid Clear',
    nameAr: 'وضوح Black Wall الحيوي',
    badgeEn: 'Recommended',
    badgeAr: 'موصى به',
    descEn: 'Balanced clarity: removes grey haze, lifts micro-detail, and refreshes colors while protecting skin tones.',
    descAr: 'توازن واقعي: يزيل الضباب الرمادي، يبرز التفاصيل الدقيقة، وينعش الألوان مع حماية لون البشرة.',
    denoise: 25, clarity: 42, contrast: 30, vibrance: 38, warmth: 0,
  },
  {
    id: 'xess_crystal',
    nameEn: 'XeSS Crystal Detail',
    nameAr: 'نقاوة XeSS الكريستالية',
    badgeEn: 'Best on XeSS',
    badgeAr: 'الأفضل مع XeSS',
    descEn: 'Calibrated for Intel XeSS DP4a on AMD: minimal de-noise, crisp neural edges, rich filmic depth & fresh color.',
    descAr: 'معاير خصيصاً فوق Intel XeSS DP4a: أنقى تفاصيل للحواف والمباني والشعر مع عمق سينمائي وألوان حية.',
    denoise: 10, clarity: 46, contrast: 34, vibrance: 40, warmth: 0,
  },
  {
    id: 'photoreal',
    nameEn: 'Photoreal Filmic',
    nameAr: 'واقعي سينمائي',
    descEn: 'Grounded cinema tone: deeper shadows, clean cool-neutral daylight, and natural highlight protection.',
    descAr: 'طابع سينمائي واقعي: سواد أعمق، إضاءة نهارية متوازنة، وحماية كاملة للسطوع العالي والشمس.',
    denoise: 20, clarity: 36, contrast: 42, vibrance: 22, warmth: -4,
  },
  {
    id: 'vice_neon',
    nameEn: 'Vice Neon',
    nameAr: 'أجواء ليونيدا الحيوية',
    descEn: 'Vibrant tropical sunshine, ocean blues, and neon nightlife without over-saturating faces.',
    descAr: 'ألوان مشرقة للشمس والبحر وأضواء الليل مع الحفاظ على طبيعية الوجوه والبشرة.',
    denoise: 15, clarity: 38, contrast: 28, vibrance: 55, warmth: 5,
  },
  {
    id: 'fsr_rescue',
    nameEn: 'AMD FSR Rescue',
    nameAr: 'إنقاذ وضوح FSR',
    badgeEn: 'For FSR 3.1',
    badgeAr: 'لكروت AMD / FSR',
    descEn: 'Engineered for 720p–800p FSR: smooths hair & glass dither grain first, then restores crisp luma edges.',
    descAr: 'مصمم لدقة 720p–800p مع FSR: ينعّم حبيبات الشعر والزجاج أولاً ثم يبرز التفاصيل الحقيقية بلا هالات.',
    denoise: 48, clarity: 48, contrast: 26, vibrance: 32, warmth: 0,
  },
  {
    id: 'custom',
    nameEn: 'Custom',
    nameAr: 'تخصيص يدوي',
    descEn: 'Tune Anti-Dither De-Noise, Luma Clarity, Filmic Dehaze, Skin-Safe Vibrance, and Warmth live.',
    descAr: 'تحكم كامل بكل شريط على حدة (تنظيف الحبيبات، الوضوح، إزالة الضباب، الحيوية، والدفء).',
    denoise: 25, clarity: 42, contrast: 30, vibrance: 38, warmth: 0,
  },
]

interface VisionSliderMeta {
  key: 'vision_denoise' | 'vision_clarity' | 'vision_contrast' | 'vision_vibrance' | 'vision_warmth'
  labelEn: string
  labelAr: string
  min: number
  max: number
  step: number
  fallback: number
}

const CUSTOM_SLIDERS: readonly VisionSliderMeta[] = [
  { key: 'vision_denoise', labelEn: 'Anti-Dither De-Noise', labelAr: 'تنعيم حبيبات الضوضاء', min: 0, max: 100, step: 5, fallback: 25 },
  { key: 'vision_clarity', labelEn: 'Luma Clarity & Detail', labelAr: 'وضوح التفاصيل الدقيقة (Luma)', min: 0, max: 100, step: 5, fallback: 42 },
  { key: 'vision_contrast', labelEn: 'Filmic Dehaze & Contrast', labelAr: 'إزالة الضباب وعمق التباين', min: 0, max: 100, step: 5, fallback: 30 },
  { key: 'vision_vibrance', labelEn: 'Skin-Safe Vibrance', labelAr: 'حيوية الألوان (حماية البشرة)', min: 0, max: 100, step: 5, fallback: 38 },
  { key: 'vision_warmth', labelEn: 'Colour Warmth', labelAr: 'حرارة الألوان (بارد / دافئ)', min: -50, max: 50, step: 5, fallback: 0 },
]

function currentVisionEnabled(): boolean {
  return settingValue('vision_enabled') === 'on'
}

function currentVisionPreset(): VisionPresetMeta['id'] {
  const raw = settingValue('vision_preset')
  const found = VISION_PRESETS.find(p => p.id === raw)
  return found ? found.id : 'vivid_clear'
}

function currentVisionSplit(): boolean {
  return settingValue('vision_split') === 'on'
}

function parsePct(key: string, fallback: number): number {
  const raw = settingValue(key)
  if (!raw || raw === 'default') return fallback
  const n = Number(raw.replace('%', ''))
  return Number.isFinite(n) ? n : fallback
}

function snapStep(val: number, min: number, max: number, step: number): number {
  const clamped = Math.max(min, Math.min(max, val))
  return Math.round(clamped / step) * step
}

export function renderV16VisionSection(): string {
  const ar = isArabicUi()
  const enabled = currentVisionEnabled()
  const presetId = currentVisionPreset()
  const preset = VISION_PRESETS.find(p => p.id === presetId) ?? VISION_PRESETS[0]
  const splitOn = currentVisionSplit()
  const splitPos = snapStep(parsePct('vision_split_pos', 50), 10, 90, 5)
  const upscaler = settingValue('upscaler')

  const statusText = enabled
    ? (ar ? `مفعّل · ${preset.nameAr}` : `ON · ${preset.nameEn}`)
    : (ar ? 'متوقف · الصورة الأصلية (0 ms)' : 'OFF · Original Picture (0 ms)')

  const presetCards = VISION_PRESETS.map(p => {
    const active = enabled && p.id === presetId
    const recommendedHint = (upscaler === 'xess' && p.id === 'xess_crystal')
      || (upscaler === 'fsr' && p.id === 'fsr_rescue')
    const badge = ar ? (p.badgeAr ?? '') : (p.badgeEn ?? '')
    return `
      <button type="button" class="bw-vision-preset${active ? ' is-active' : ''}${recommendedHint ? ' is-matched' : ''}"
        data-v16-vision-preset="${esc(p.id)}" aria-pressed="${active}">
        <div class="bw-vision-preset-top">
          <strong>${esc(ar ? p.nameAr : p.nameEn)}</strong>
          ${badge ? `<span class="bw-vision-tag">${esc(badge)}</span>` : ''}
        </div>
        <p>${esc(ar ? p.descAr : p.descEn)}</p>
      </button>`
  }).join('')

  const customBlock = enabled && presetId === 'custom'
    ? `<div class="bw-vision-sliders">
        ${CUSTOM_SLIDERS.map(sl => {
          const val = snapStep(parsePct(sl.key, sl.fallback), sl.min, sl.max, sl.step)
          const pctFill = ((val - sl.min) / (sl.max - sl.min)) * 100
          const readout = sl.key === 'vision_warmth' && val > 0 ? `+${val}%` : `${val}%`
          return `
            <div class="bw-vision-slider-row">
              <div class="bw-vision-slider-head">
                <label for="v16-${esc(sl.key)}">${esc(ar ? sl.labelAr : sl.labelEn)}</label>
                <span class="bw-vision-readout">${esc(readout)}</span>
              </div>
              <input id="v16-${esc(sl.key)}" type="range" class="bw-vision-range"
                data-v16-vision-slider="${esc(sl.key)}"
                min="${sl.min}" max="${sl.max}" step="${sl.step}" value="${val}"
                style="--fill:${pctFill.toFixed(1)}%">
            </div>`
        }).join('')}
      </div>`
    : ''

  const splitBlock = enabled
    ? `<div class="bw-vision-split-box">
        <div class="setting-row bw-vision-inline-row" data-row-key="vision_split">
          <div class="setting-info">
            <div class="setting-label-row">
              <label class="setting-label" for="v16-vision-split">${esc(ar ? 'مقارنة الشاشة المنقسمة الحيّة (قبل | بعد)' : 'Live Split-Screen Comparison (Before | After)')}</label>
            </div>
            <p class="setting-desc">${esc(ar ? 'تقسم الشاشة مباشرة أثناء اللعب: الصورة الأصلية يساراً وBlack Wall Vision يميناً — وقابلة للتبديل والتحريك حياً من قائمة F10.' : 'Splits the screen live during gameplay: Original on the left, Black Wall Vision on the right — also controllable live in F10.')}</p>
          </div>
          <div class="setting-control-cell">
            <span class="switch">
              <input type="checkbox" role="switch" id="v16-vision-split" data-v16-vision-split="1"
                aria-label="${esc(ar ? 'مقارنة الشاشة المنقسمة' : 'Split-Screen Before After')}"${splitOn ? ' checked' : ''}>
              <span class="switch-track" aria-hidden="true"></span>
            </span>
          </div>
        </div>
        ${splitOn ? `
          <div class="bw-vision-slider-row bw-vision-split-slider">
            <div class="bw-vision-slider-head">
              <label for="v16-vision-split-pos">${esc(ar ? 'موضع الخط الفاصل (يسار: أصلي | يمين: Vision)' : 'Divider Position (Left: Original | Right: Vision)')}</label>
              <span class="bw-vision-readout">${splitPos}%</span>
            </div>
            <input id="v16-vision-split-pos" type="range" class="bw-vision-range"
              data-v16-vision-slider="vision_split_pos"
              min="10" max="90" step="5" value="${splitPos}"
              style="--fill:${(((splitPos - 10) / 80) * 100).toFixed(1)}%">
          </div>` : ''}
      </div>`
    : ''

  return `
    <div class="adv-section bw-vision-section${enabled ? ' is-enabled' : ''}" data-vision-card="1">
      <div class="bw-vision-header">
        <div class="bw-vision-title-group">
          <h3 class="adv-section-title">
            <span>✦ Black Wall Vision</span>
            ${renderNewBadge()}
          </h3>
          <span class="bw-vision-pill${enabled ? ' is-on' : ''}">${esc(statusText)}</span>
        </div>
        <div class="bw-vision-master-toggle">
          <span class="bw-vision-toggle-label">${esc(enabled ? (ar ? 'مفعّل' : 'ON') : (ar ? 'متوقف' : 'OFF'))}</span>
          <span class="switch">
            <input type="checkbox" role="switch" id="v16-vision-enabled" data-v16-vision-enabled="1"
              aria-label="${esc(ar ? 'تشغيل أو إطفاء Black Wall Vision' : 'Enable or disable Black Wall Vision')}"${enabled ? ' checked' : ''}>
            <span class="switch-track" aria-hidden="true"></span>
          </span>
        </div>
      </div>

      <p class="bw-vision-subtitle">
        ${esc(ar
          ? 'محرك الوضوح والواقعية المدمج في Direct3D 12 (تمريرة واحدة < 0.35 ms · 0 بايت فرق في الشيدرز والكاش · القوائم والـ HUD محمية 100% · تبديل حي من F10). مصمم خصيصاً لرفع نقاوة وحيوية الصورة على كروت AMD (XeSS / FSR) وNVIDIA.'
          : 'Native single-pass Direct3D 12 clarity, filmic dehaze, and skin-safe color engine (< 0.35 ms · 0B shader/cache diff · HUD 100% untouched · live F10 tuning). Built to elevate AMD (XeSS / FSR) and NVIDIA clarity without hurting FPS.')}
      </p>

      <div class="bw-vision-presets${enabled ? '' : ' is-muted'}" role="group" aria-label="${esc(ar ? 'بروفايلات Black Wall Vision' : 'Black Wall Vision presets')}">
        ${presetCards}
      </div>

      ${customBlock}
      ${splitBlock}
    </div>`
}

export function setVisionEnabled(checked: boolean, onSynced?: () => void): void {
  saveTitleSetting('vision_enabled', checked ? 'on' : 'off')
  onSynced?.()
}

export function selectVisionPreset(presetId: string, onSynced?: () => void): void {
  if (!VISION_PRESETS.some(p => p.id === presetId)) return
  if (!currentVisionEnabled()) {
    saveTitleSetting('vision_enabled', 'on')
  }
  saveTitleSetting('vision_preset', presetId)
  onSynced?.()
}

export function setVisionSplit(checked: boolean, onSynced?: () => void): void {
  saveTitleSetting('vision_split', checked ? 'on' : 'off')
  onSynced?.()
}

export function setVisionSlider(key: VisionSettingKey, rawNumber: number, onSynced?: () => void): void {
  const meta = CUSTOM_SLIDERS.find(s => s.key === key)
  if (key === 'vision_split_pos') {
    const snapped = snapStep(rawNumber, 10, 90, 5)
    saveTitleSetting('vision_split_pos', `${snapped}%`)
  } else if (meta) {
    const snapped = snapStep(rawNumber, meta.min, meta.max, meta.step)
    saveTitleSetting(key, `${snapped}%`)
  }
  onSynced?.()
}
