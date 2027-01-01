import assert from 'node:assert/strict'
import test from 'node:test'
import { registerHooks } from 'node:module'

registerHooks({
  resolve(specifier, context, next) {
    if (specifier.startsWith('.') && !/\.(?:ts|js|mjs|css|json)$/.test(specifier)) {
      return next(specifier + '.ts', context)
    }
    return next(specifier, context)
  },
})

const { state } = await import('../src/state.ts')
const { setLanguage } = await import('../src/i18n.ts')
const {
  VISION_PRESETS,
  VISION_ULTRA_PRESETS,
  VISION_SETTING_KEYS,
  renderV16VisionSection,
  visionActionbarPillState,
} = await import('../src/v16-vision.ts')

test('Black Wall Vision & Vision ULTRA UI renders two independent ON/OFF switches, 4 ULTRA presets, and dual Split-Screen in EN & AR', async () => {
  globalThis.document = { documentElement: { dir: 'ltr', lang: 'en' } }
  const prevValues = state.values
  try {
    await setLanguage('en', null)
    state.values = { upscaler: 'xess', vision_enabled: 'off', vision_ultra_enabled: 'off', lighting_quality: 'medium' }
    const offHtml = renderV16VisionSection()
    assert.match(offHtml, /data-v16-vision-enabled="1"/)
    assert.match(offHtml, /data-v16-ultra-enabled="1"/)
    assert.match(offHtml, /data-v16-night-lighting-relief="1"/)
    assert.doesNotMatch(offHtml, /data-v16-night-lighting-relief="1"[^>]*checked/)
    assert.match(offHtml, /Paradise Crystal/)
    assert.match(offHtml, /Cinema IMAX/)
    assert.match(offHtml, /Hyper Photoreal/)
    assert.match(offHtml, /Vice Nightlife/)
    assert.doesNotMatch(offHtml, /data-v16-split-mode="vs_vision"/)

    state.values = {
      upscaler: 'xess',
      vision_enabled: 'on',
      vision_preset: 'xess_crystal',
      vision_ultra_enabled: 'on',
      vision_ultra_preset: 'paradise_crystal',
      vision_split: 'vs_vision',
      vision_split_pos: '55%',
      lighting_quality: 'low',
    }
    const ultraHtml = renderV16VisionSection()
    assert.match(ultraHtml, /data-v16-ultra-enabled="1"[^>]*checked/)
    assert.match(ultraHtml, /data-v16-night-lighting-relief="1"[^>]*checked/)
    assert.match(ultraHtml, /ULTRA ON · Paradise Crystal/)
    assert.match(ultraHtml, /data-v16-split-mode="vs_vision"[^>]*aria-pressed="true"/)
    assert.match(ultraHtml, /data-v16-vision-slider="vision_split_pos"[^>]*value="55"/)

    globalThis.document.documentElement = { dir: 'rtl', lang: 'ar' }
    await setLanguage('ar', null)
    const arHtml = renderV16VisionSection()
    assert.match(arHtml, /جديد/)
    assert.match(arHtml, /جزر تايلاند الكريستالية/)
    assert.match(arHtml, /فيلم سينمائي IMAX/)
    assert.match(arHtml, /تخفيف تقطيع الليل/)
    assert.match(arHtml, /Vision \| ULTRA/)

    assert.equal(VISION_PRESETS.length, 6)
    assert.equal(VISION_ULTRA_PRESETS.length, 4)
    assert.equal(VISION_SETTING_KEYS.length, 11)

    const pillAr = visionActionbarPillState()
    assert.equal(pillAr.tone, 'ultra')
    assert.match(pillAr.text, /ULTRA/)
    assert.match(pillAr.text, /🌙/)

    await setLanguage('en', null)
    state.values = { vision_enabled: 'off', vision_ultra_enabled: 'off', lighting_quality: 'medium' }
    const pillOff = visionActionbarPillState()
    assert.equal(pillOff.tone, 'off')
    assert.match(pillOff.text, /Vision: OFF/)
  } finally {
    state.values = prevValues
    globalThis.document.documentElement = { dir: 'ltr', lang: 'en' }
    await setLanguage('en', null)
  }
})
