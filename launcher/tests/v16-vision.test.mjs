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
  VISION_SETTING_KEYS,
  renderV16VisionSection,
} = await import('../src/v16-vision.ts')

test('Black Wall Vision UI renders prominent ON/OFF toggle, 6 presets, and Split-Screen controls in EN & AR', async () => {
  globalThis.document = { documentElement: { dir: 'ltr', lang: 'en' } }
  const prevValues = state.values
  try {
    await setLanguage('en', null)
    state.values = { upscaler: 'xess', vision_enabled: 'off', vision_preset: 'xess_crystal' }
    const offHtml = renderV16VisionSection()
    assert.match(offHtml, /data-v16-vision-enabled="1"/)
    assert.match(offHtml, /OFF · Original Picture \(0 ms\)/)
    assert.match(offHtml, /XeSS Crystal Detail/)
    assert.match(offHtml, /AMD FSR Rescue/)
    assert.doesNotMatch(offHtml, /data-v16-vision-split="1"/)

    state.values = {
      upscaler: 'xess',
      vision_enabled: 'on',
      vision_preset: 'custom',
      vision_split: 'on',
      vision_split_pos: '60%',
      vision_clarity: '50%',
      vision_warmth: '10%',
    }
    const onHtml = renderV16VisionSection()
    assert.match(onHtml, /data-v16-vision-enabled="1"[^>]*checked/)
    assert.match(onHtml, /ON · Custom/)
    assert.match(onHtml, /data-v16-vision-split="1"[^>]*checked/)
    assert.match(onHtml, /data-v16-vision-slider="vision_split_pos"[^>]*value="60"/)
    assert.match(onHtml, /data-v16-vision-slider="vision_clarity"[^>]*value="50"/)
    assert.match(onHtml, /\+10%/)

    globalThis.document.documentElement = { dir: 'rtl', lang: 'ar' }
    await setLanguage('ar', null)
    const arHtml = renderV16VisionSection()
    assert.match(arHtml, /جديد/)
    assert.match(arHtml, /مفعّل/)
    assert.match(arHtml, /نقاوة XeSS الكريستالية/)
    assert.match(arHtml, /مقارنة الشاشة المنقسمة/)

    assert.equal(VISION_PRESETS.length, 6)
    assert.equal(VISION_SETTING_KEYS.length, 9)
  } finally {
    state.values = prevValues
    globalThis.document.documentElement = { dir: 'ltr', lang: 'en' }
    await setLanguage('en', null)
  }
})
