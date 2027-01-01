import { saveTitleSetting } from './persistence'
import { settingValue } from './render'
import { esc } from './ui'
import { isArabicUi, renderNewBadge } from './v14-stability-rows'

export const VISION_SETTING_KEYS = [
  'vision_enabled',
  'vision_preset',
  'vision_ultra_enabled',
  'vision_ultra_preset',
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

export interface VisionUltraPresetMeta {
  id: 'paradise_crystal' | 'cinema_imax' | 'hyper_photoreal' | 'vice_nightlife'
  icon: string
  nameEn: string
  nameAr: string
  badgeEn?: string
  badgeAr?: string
  descEn: string
  descAr: string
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

export const VISION_ULTRA_PRESETS: readonly VisionUltraPresetMeta[] = [
  {
    id: 'paradise_crystal',
    icon: '🏝️',
    nameEn: 'Paradise Crystal',
    nameAr: 'جزر تايلاند الكريستالية',
    badgeEn: 'Signature ULTRA',
    badgeAr: 'الأيقوني ULTRA',
    descEn: 'Clean tropical turquoise ocean, pure sky & natural fresh palms with zero phone-HDR neon, 90% skin lock & readable night.',
    descAr: 'مياه فيروزية صافية كجزر تايلاند، سماء نقية ونخيل بأخضر طبيعي نظيف (بلا تشبّع HDR حاد)، حماية بشرة 90% ورؤية ليلية واضحة.',
  },
  {
    id: 'cinema_imax',
    icon: '🎬',
    nameEn: 'Cinema IMAX',
    nameAr: 'فيلم سينمائي IMAX',
    badgeEn: '70mm Master',
    badgeAr: 'طابع هوليوود',
    descEn: 'Natural 70mm film contrast with rich daylight depth, zero night black-crush, clean color separation & soft optical highlight glow.',
    descAr: 'تباين أفلام 70mm الطبيعي: عمق نهاري فاخر، رؤية ليلية واضحة بلا سحق للسواد، ألوان نظيفة وتوهّج إضاءة ناعم.',
  },
  {
    id: 'hyper_photoreal',
    icon: '💎',
    nameEn: 'Hyper Photoreal',
    nameAr: 'واقعية قصوى فائقة النقاء',
    badgeEn: 'Natural Real-Eye',
    badgeAr: 'الطبيعي الواقعي',
    descEn: 'Pure lens-grade clarity & true-to-life natural colors across sky, water, skin, grass & clothes — day and night.',
    descAr: 'أقرب للرؤية بالعين الطبيعية: نقاء عدسة عالٍ وألوان نظيفة محايدة للسماء والبحر والملابس والعشب والبشرة ليلاً ونهاراً.',
  },
  {
    id: 'vice_nightlife',
    icon: '🌆',
    nameEn: 'Vice Nightlife',
    nameAr: 'ليونيدا الليلية والنيون',
    badgeEn: 'Night Tuned',
    badgeAr: 'مخصّص لليل',
    descEn: 'Tuned for night clarity: keeps faces, beaches & streets 100% readable while giving streetlights & neon a clean cinema glow.',
    descAr: 'مضبوط خصيصاً للعب الليلي: يبقي الوجوه والشوارع والشاطئ واضحة 100% مع توهّج نظيف لأضواء الشوارع والنيون.',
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

function currentUltraEnabled(): boolean {
  return settingValue('vision_ultra_enabled') === 'on'
}

function currentVisionPreset(): VisionPresetMeta['id'] {
  const raw = settingValue('vision_preset')
  const found = VISION_PRESETS.find(p => p.id === raw)
  return found ? found.id : 'vivid_clear'
}

function currentUltraPreset(): VisionUltraPresetMeta['id'] {
  const raw = settingValue('vision_ultra_preset')
  const found = VISION_ULTRA_PRESETS.find(p => p.id === raw)
  return found ? found.id : 'paradise_crystal'
}

function currentSplitMode(): 'off' | 'on' | 'vs_vision' {
  const raw = settingValue('vision_split')
  if (raw === 'vs_vision') return 'vs_vision'
  if (raw === 'on') return 'on'
  return 'off'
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

function currentNightLightingRelief(): boolean {
  return settingValue('lighting_quality') === 'low'
}

export function renderV16VisionSection(): string {
  const ar = isArabicUi()
  const enabled = currentVisionEnabled()
  const ultraEnabled = currentUltraEnabled()
  const anyActive = enabled || ultraEnabled
  const presetId = currentVisionPreset()
  const ultraPresetId = currentUltraPreset()
  const preset = VISION_PRESETS.find(p => p.id === presetId) ?? VISION_PRESETS[0]
  const ultraPreset = VISION_ULTRA_PRESETS.find(p => p.id === ultraPresetId) ?? VISION_ULTRA_PRESETS[0]
  const splitMode = currentSplitMode()
  const splitPos = snapStep(parsePct('vision_split_pos', 50), 10, 90, 5)
  const upscaler = settingValue('upscaler')
  const nightRelief = currentNightLightingRelief()
  const currentLighting = settingValue('lighting_quality') || 'medium'

  const t1Status = ultraEnabled
    ? (ar ? 'متوقف لصالح ULTRA (أو قارنه بـ Vision | ULTRA)' : 'Superseded by ULTRA (or compare via Vision | ULTRA)')
    : enabled
      ? (ar ? `مفعّل · ${preset.nameAr}` : `ON · ${preset.nameEn}`)
      : (ar ? 'متوقف · الصورة الأصلية (0 ms)' : 'OFF · Original Picture (0 ms)')

  const ultraStatus = ultraEnabled
    ? (ar ? `ULTRA مفعّل · ${ultraPreset.nameAr} (~0.4 ms)` : `ULTRA ON · ${ultraPreset.nameEn} (~0.4 ms)`)
    : (ar ? 'متوقف (خيار سينمائي طبيعي مستقل)' : 'OFF (Independent Natural Cinema Tier)')

  const presetCards = VISION_PRESETS.map(p => {
    const active = enabled && !ultraEnabled && p.id === presetId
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

  const ultraCards = VISION_ULTRA_PRESETS.map(p => {
    const active = ultraEnabled && p.id === ultraPresetId
    const badge = ar ? (p.badgeAr ?? '') : (p.badgeEn ?? '')
    return `
      <button type="button" class="bw-vision-preset bw-vision-ultra-tile${active ? ' is-active' : ''}"
        data-v16-ultra-preset="${esc(p.id)}" aria-pressed="${active}">
        <div class="bw-vision-preset-top">
          <strong>${p.icon} ${esc(ar ? p.nameAr : p.nameEn)}</strong>
          ${badge ? `<span class="bw-vision-tag bw-vision-ultra-tag">${esc(badge)}</span>` : ''}
        </div>
        <p>${esc(ar ? p.descAr : p.descEn)}</p>
      </button>`
  }).join('')

  const customBlock = enabled && !ultraEnabled && presetId === 'custom'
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

  const splitBlock = anyActive
    ? `<div class="bw-vision-split-box">
        <div class="bw-vision-split-head">
          <div>
            <strong>${esc(ar ? 'مقارنة الشاشة المنقسمة الحيّة (قبل | بعد)' : 'Live Split-Screen Comparison (Before | After)')}</strong>
            <p class="setting-desc">${esc(ar
              ? 'قارن مباشرة أثناء اللعب داخل F10 بين الصورة الأصلية والطور النشط — أو قارن Vision العادي يساراً مع ULTRA يميناً!'
              : 'Compare live during gameplay in F10: Original vs Active — or Standard Vision on the left vs ULTRA on the right!')}</p>
          </div>
          <div class="bw-vision-split-pills" role="group" aria-label="${esc(ar ? 'وضع الشاشة المنقسمة' : 'Split-Screen mode')}">
            <button type="button" class="bw-vision-split-btn${splitMode === 'off' ? ' is-active' : ''}"
              data-v16-split-mode="off" aria-pressed="${splitMode === 'off'}">${esc(ar ? 'إيقاف' : 'Off')}</button>
            <button type="button" class="bw-vision-split-btn${splitMode === 'on' ? ' is-active' : ''}"
              data-v16-split-mode="on" aria-pressed="${splitMode === 'on'}">${esc(ar ? 'الأصل | النشط' : 'Original | Active')}</button>
            ${ultraEnabled ? `
              <button type="button" class="bw-vision-split-btn${splitMode === 'vs_vision' ? ' is-active' : ''}"
                data-v16-split-mode="vs_vision" aria-pressed="${splitMode === 'vs_vision'}">Vision | ULTRA</button>` : ''}
          </div>
        </div>
        ${splitMode !== 'off' ? `
          <div class="bw-vision-slider-row bw-vision-split-slider">
            <div class="bw-vision-slider-head">
              <label for="v16-vision-split-pos">${esc(
                splitMode === 'vs_vision'
                  ? (ar ? 'موضع الفاصل (يسار: Vision العادي | يمين: ULTRA)' : 'Divider Position (Left: Vision | Right: ULTRA)')
                  : (ar ? 'موضع الفاصل (يسار: أصلي | يمين: نشط)' : 'Divider Position (Left: Original | Right: Active)')
              )}</label>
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
    <div class="adv-section bw-vision-section${anyActive ? ' is-enabled' : ''}${ultraEnabled ? ' is-ultra' : ''}" data-vision-card="1">
      <div class="bw-vision-header">
        <div class="bw-vision-title-group">
          <h3 class="adv-section-title">
            <span>✦ Black Wall Vision</span>
            ${renderNewBadge()}
          </h3>
          <span class="bw-vision-pill${enabled && !ultraEnabled ? ' is-on' : ''}">${esc(t1Status)}</span>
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
          ? 'المستوى الأول الآمن يومياً (< 0.35 ms · 0.0 FPS فرق · 0 بايت فرق في الشيدرز · القوائم والـ HUD محمية 100% · تبديل حي من F10).'
          : 'Tier 1 everyday safe clarity engine (< 0.35 ms · ~0 FPS impact · 0B shader diff · HUD 100% untouched · live F10 tuning).')}
      </p>

      <div class="bw-vision-presets${enabled && !ultraEnabled ? '' : ' is-muted'}" role="group" aria-label="${esc(ar ? 'بروفايلات Black Wall Vision' : 'Black Wall Vision presets')}">
        ${presetCards}
      </div>

      ${customBlock}

      <!-- TIER 2: BLACK WALL VISION ULTRA -->
      <div class="bw-vision-ultra-panel${ultraEnabled ? ' is-on' : ''}" data-vision-ultra-card="1">
        <div class="bw-vision-header">
          <div class="bw-vision-title-group">
            <h4 class="bw-vision-ultra-title">
              <span>✦✦ Black Wall Vision ULTRA</span>
              <span class="bw-vision-ultra-badge">ULTRA</span>
              ${renderNewBadge()}
            </h4>
            <span class="bw-vision-pill${ultraEnabled ? ' is-ultra-on' : ''}">${esc(ultraStatus)}</span>
          </div>
          <div class="bw-vision-master-toggle">
            <span class="bw-vision-toggle-label">${esc(ultraEnabled ? (ar ? 'ULTRA مفعّل' : 'ULTRA ON') : (ar ? 'متوقف' : 'OFF'))}</span>
            <span class="switch">
              <input type="checkbox" role="switch" id="v16-ultra-enabled" data-v16-ultra-enabled="1"
                aria-label="${esc(ar ? 'تشغيل أو إطفاء Black Wall Vision ULTRA' : 'Enable or disable Black Wall Vision ULTRA')}"${ultraEnabled ? ' checked' : ''}>
              <span class="switch-track" aria-hidden="true"></span>
            </span>
          </div>
        </div>
        <p class="bw-vision-subtitle">
          ${esc(ar
            ? 'المستوى السينمائي الطبيعي فائق النقاء (~0.4 ms): وضوح عدسة ذكي بلا قرمشة HDR + رؤية ليلية واضحة بلا سحق للسواد + ألوان طيفية نظيفة لـ 6 نطاقات (مياه تايلاند الفيروزية + حماية بشرة 90% · 0 بايت فرق شيدرز · HUD محمي 100%).'
            : 'Tier 2 natural cinema flagship (~0.4 ms): variance-aware lens clarity with zero phone-HDR crunch + zero night black-crush + 6-band clean spectral color (tropical turquoise water + 90% skin lock · 0B shader diff · HUD untouched).')}
        </p>
        <div class="bw-vision-presets bw-vision-ultra-grid${ultraEnabled ? '' : ' is-muted'}" role="group" aria-label="${esc(ar ? 'بروفايلات Black Wall Vision ULTRA' : 'Black Wall Vision ULTRA presets')}">
          ${ultraCards}
        </div>
      </div>

      ${splitBlock}

      <!-- OPTIONAL NIGHT LIGHTING RELIEF (OFF BY DEFAULT) -->
      <div class="bw-vision-night-relief${nightRelief ? ' is-on' : ''}" data-vision-night-relief-card="1">
        <div class="bw-vision-night-info">
          <div class="bw-vision-night-head">
            <strong>🌙 ${esc(ar ? 'تخفيف تقطيع الليل (Lighting Quality ← Low)' : 'Night Stutter Relief (Low Lighting Quality)')}</strong>
            <span class="bw-vision-pill${nightRelief ? ' is-on' : ''}">${esc(
              nightRelief
                ? (ar ? 'مفعّل · lighting_quality = low' : 'ON · lighting_quality = low')
                : (ar ? `متوقف (افتراضي · ${currentLighting})` : `OFF (default · ${currentLighting})`)
            )}</span>
          </div>
          <p class="setting-desc">${esc(ar
            ? 'خيار اختياري متوقف افتراضياً: يخفض جودة الإضاءة الموضعية ليلاً (lighting_quality ← low) لتخفيف طفرة أعمدة الإنارة (5,500–6,400 draw) على الأجهزة المحمولة وكروت iGPU دون تقليل دقة الخامات أو نقاء Black Wall Vision.'
            : 'Optional (Off by default): lowers local lighting quality (lighting_quality → low) to tame heavy nighttime streetlamp draw spikes (5,500–6,400 draws) on handhelds & iGPUs without reducing texture detail or Black Wall Vision clarity.')}</p>
        </div>
        <div class="bw-vision-master-toggle">
          <span class="bw-vision-toggle-label">${esc(nightRelief ? (ar ? 'مفعّل' : 'ON') : (ar ? 'متوقف' : 'OFF'))}</span>
          <span class="switch">
            <input type="checkbox" role="switch" id="v16-night-lighting-relief" data-v16-night-lighting-relief="1"
              aria-label="${esc(ar ? 'تخفيف تقطيع الليل عبر lighting_quality' : 'Toggle Night Stutter Relief via lighting_quality')}"${nightRelief ? ' checked' : ''}>
            <span class="switch-track" aria-hidden="true"></span>
          </span>
        </div>
      </div>
    </div>`
}

export function setVisionEnabled(checked: boolean, onSynced?: () => void): void {
  saveTitleSetting('vision_enabled', checked ? 'on' : 'off')
  onSynced?.()
}

export function selectVisionPreset(presetId: string, onSynced?: () => void): void {
  if (!VISION_PRESETS.some(p => p.id === presetId)) return
  if (currentUltraEnabled()) {
    saveTitleSetting('vision_ultra_enabled', 'off')
  }
  if (!currentVisionEnabled()) {
    saveTitleSetting('vision_enabled', 'on')
  }
  saveTitleSetting('vision_preset', presetId)
  onSynced?.()
}

export function setVisionUltraEnabled(checked: boolean, onSynced?: () => void): void {
  saveTitleSetting('vision_ultra_enabled', checked ? 'on' : 'off')
  if (!checked && currentSplitMode() === 'vs_vision') {
    saveTitleSetting('vision_split', 'off')
  }
  onSynced?.()
}

export function selectVisionUltraPreset(presetId: string, onSynced?: () => void): void {
  if (!VISION_ULTRA_PRESETS.some(p => p.id === presetId)) return
  if (!currentUltraEnabled()) {
    saveTitleSetting('vision_ultra_enabled', 'on')
  }
  saveTitleSetting('vision_ultra_preset', presetId)
  onSynced?.()
}

export function setVisionSplitMode(mode: 'off' | 'on' | 'vs_vision', onSynced?: () => void): void {
  if (!['off', 'on', 'vs_vision'].includes(mode)) return
  saveTitleSetting('vision_split', mode)
  onSynced?.()
}

export function setNightLightingRelief(checked: boolean, onSynced?: () => void): void {
  saveTitleSetting('lighting_quality', checked ? 'low' : 'medium')
  onSynced?.()
}

export interface VisionActionbarPill {
  text: string
  tooltip: string
  tone: 'ultra' | 'vision' | 'night' | 'off'
}

/** Compact live Vision / ULTRA / Night Relief status pill shown beside Play in the actionbar. */
export function visionActionbarPillState(): VisionActionbarPill {
  const ar = isArabicUi()
  const enabled = currentVisionEnabled()
  const ultraEnabled = currentUltraEnabled()
  const nightRelief = currentNightLightingRelief()
  const nightSuffix = nightRelief ? (ar ? ' · 🌙 ليل' : ' · 🌙 Night') : ''
  if (ultraEnabled) {
    const p = VISION_ULTRA_PRESETS.find(x => x.id === currentUltraPreset()) ?? VISION_ULTRA_PRESETS[0]
    const label = ar ? p.nameAr : p.nameEn
    return {
      text: `✦✦ ULTRA · ${label}${nightSuffix}`,
      tooltip: ar
        ? `Black Wall Vision ULTRA مفعّل (${label}) — اضغط لفتح إعدادات Vision`
        : `Black Wall Vision ULTRA active (${label}) — click to open Vision settings`,
      tone: 'ultra',
    }
  }
  if (enabled) {
    const p = VISION_PRESETS.find(x => x.id === currentVisionPreset()) ?? VISION_PRESETS[0]
    const label = ar ? p.nameAr : p.nameEn
    return {
      text: `✦ Vision · ${label}${nightSuffix}`,
      tooltip: ar
        ? `Black Wall Vision مفعّل (${label}) — اضغط لفتح إعدادات Vision`
        : `Black Wall Vision active (${label}) — click to open Vision settings`,
      tone: 'vision',
    }
  }
  if (nightRelief) {
    return {
      text: ar ? '🌙 تخفيف الليل' : '🌙 Night Relief',
      tooltip: ar
        ? 'تخفيف تقطيع الليل (lighting_quality = low) مفعّل — اضغط لفتح بطاقة Black Wall Vision'
        : 'Night Stutter Relief (lighting_quality = low) active — click to open Black Wall Vision',
      tone: 'night',
    }
  }
  return {
    text: ar ? '✦ Vision: متوقف' : '✦ Vision: OFF',
    tooltip: ar
      ? 'Black Wall Vision متوقف — اضغط لفتح وتفعيل Vision أو ULTRA'
      : 'Black Wall Vision is off — click to open & enable Vision or ULTRA',
    tone: 'off',
  }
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
