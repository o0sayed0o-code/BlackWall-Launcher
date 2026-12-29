import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { setLanguage } from '../src/i18n.ts'

registerHooks({
  resolve(specifier, context, next) {
    if (specifier === '@tauri-apps/api/core') {
      return { url: 'data:text/javascript,export async function invoke() { return null }', shortCircuit: true }
    }
    if (specifier === '@tauri-apps/api/event') {
      return { url: 'data:text/javascript,export async function listen() { return () => {} }', shortCircuit: true }
    }
    if (specifier.startsWith('.') && !specifier.endsWith('.ts') && !specifier.endsWith('.css')) {
      return next(specifier + '.ts', context)
    }
    if (specifier.endsWith('.css')) {
      return { url: 'data:text/javascript,export default ""', shortCircuit: true }
    }
    return next(specifier, context)
  },
})

globalThis.document = {
  documentElement: { dir: 'ltr', lang: 'en' },
  getElementById: () => null,
  querySelector: () => null,
  querySelectorAll: () => [],
}

const { state } = await import('../src/state.ts')
const { renderNewBadge, renderV14StabilitySection } = await import('../src/v14-stability-rows.ts')
const {
  filterCatalogItems, renderModCatalog, renderModsSubTabs, renderViseQuickCard,
} = await import('../src/mods-catalog.ts')

const sampleCatalog = {
  viseInstalled: false,
  viseEnabled: false,
  vicehookInstalled: true,
  modsDirReady: true,
  items: [
    {
      id: 'vise',
      name: 'VISE (VI Script Extender)',
      author: 'letilav0',
      category: 'loaders',
      repo: 'letilav0/VISE',
      homepageUrl: 'https://github.com/letilav0/VISE',
      latestKnownTag: 'v1.2.1',
      installMode: 'vise_runner',
      targetKind: 'runner_root',
      requires: [],
      conflictsWith: ['viper'],
      hotkeys: 'Automatic',
      perfImpact: 'low',
      summaryEn: 'Official VISE v1.2.1 Script Extender.',
      summaryAr: 'حزمة VISE v1.2.1 الرسمية.',
      notesEn: '100% opt-in.',
      notesAr: 'اختياري بالكامل.',
      isNew: true,
      pinnedSha256: 'b874dc72a866b4664751e998f58dc87a9cf3fdd95afe233f6984e1f7f20348aa',
      installed: false,
      installedVersion: null,
      missingRequirements: [],
      activeConflicts: [],
      canRollback: false,
    },
    {
      id: 'kerosene',
      name: 'Kerosene',
      author: 'ACDevkit',
      category: 'trainers',
      repo: 'ACDevkit/Kerosene',
      homepageUrl: 'https://github.com/ACDevkit/Kerosene',
      latestKnownTag: 'v0.15.0-alpha',
      installMode: 'auto_zip',
      targetKind: 'mods_dir',
      requires: ['vicehook'],
      conflictsWith: [],
      hotkeys: 'F5',
      perfImpact: 'medium',
      summaryEn: 'Trainer menu (LARP edition).',
      summaryAr: 'قائمة تعديلات Kerosene.',
      notesEn: 'Uses -larp.zip build.',
      notesAr: 'نسخة -larp.zip.',
      isNew: true,
      pinnedSha256: null,
      installed: true,
      installedVersion: 'v0.15.0-alpha',
      missingRequirements: [],
      activeConflicts: [],
      canRollback: true,
    },
    {
      id: 'pandamart',
      name: 'PandaMart (PhoneMod)',
      author: 'Leering',
      category: 'phone',
      repo: 'Leering/PandaMart',
      homepageUrl: 'https://github.com/Leering/PandaMart',
      latestKnownTag: 'v8',
      installMode: 'auto_zip',
      targetKind: 'mods_dir',
      requires: [],
      conflictsWith: ['vcnetwork'],
      hotkeys: 'In-game Phone',
      perfImpact: 'low',
      summaryEn: 'Shopping app on in-game phone.',
      summaryAr: 'تطبيق تسوق داخل الهاتف.',
      notesEn: 'Conflicts with VC Network.',
      notesAr: 'يتعارض مع VC Network.',
      isNew: true,
      pinnedSha256: null,
      installed: true,
      installedVersion: null,
      missingRequirements: [],
      activeConflicts: ['vcnetwork'],
      canRollback: false,
    },
    {
      id: 'worldsmith',
      name: 'WorldSmith Trainer VI',
      author: 'Coalmeow',
      category: 'trainers',
      repo: 'Coalmeow/WorldSmithTrainerVI',
      homepageUrl: 'https://github.com/Coalmeow/WorldSmithTrainerVI',
      latestKnownTag: 'source',
      installMode: 'manual_release',
      targetKind: 'mods_dir',
      requires: [],
      conflictsWith: [],
      hotkeys: 'F6',
      perfImpact: 'low',
      summaryEn: 'Source-only trainer.',
      summaryAr: 'نسخة كود مصدري.',
      notesEn: 'Open GitHub.',
      notesAr: 'افتح GitHub.',
      isNew: true,
      pinnedSha256: null,
      installed: false,
      installedVersion: null,
      missingRequirements: [],
      activeConflicts: [],
      canRollback: false,
    },
  ],
}

test('renderNewBadge adapts cleanly to English (NEW) and Arabic (جديد)', async () => {
  await setLanguage('en', null)
  assert.match(renderNewBadge(), /class="bw-new-badge"[^>]*>NEW</)
  await setLanguage('ar', null)
  assert.match(renderNewBadge(), /class="bw-new-badge"[^>]*>جديد</)
  await setLanguage('en', null)
})

test('renderV14StabilitySection renders all 5 options with NEW/جديد badges and dims NVIDIA-only toggles on AMD', async () => {
  state.hardware = { vendorId: 0x1002, gpu: 'AMD Radeon Graphics' }
  state.config = {
    language: 'en',
    launch: {
      prepareRamGuard: true,
      vramRefusalPark: false,
      rrForceOn: false,
      fgAhead: false,
      xeMfg: false,
    },
  }
  await setLanguage('en', null)
  const amdEn = renderV14StabilitySection()
  for (const key of ['prepareRamGuard', 'vramRefusalPark', 'rrForceOn', 'fgAhead', 'xeMfg']) {
    assert.ok(amdEn.includes(`data-v14-launch="${key}"`), `missing ${key}`)
  }
  assert.ok(amdEn.includes('>NEW<'))
  assert.match(amdEn, /id="v14-launch-rrForceOn"[^>]*disabled/)
  assert.match(amdEn, /id="v14-launch-fgAhead"[^>]*disabled/)
  assert.doesNotMatch(amdEn, /id="v14-launch-prepareRamGuard"[^>]*disabled/)

  // NVIDIA enables rrForceOn and fgAhead
  state.hardware = { vendorId: 0x10de, gpu: 'NVIDIA GeForce RTX 4080' }
  await setLanguage('ar', null)
  const nvAr = renderV14StabilitySection()
  assert.ok(nvAr.includes('>جديد<'))
  assert.doesNotMatch(nvAr, /id="v14-launch-rrForceOn"[^>]*disabled/)
  assert.doesNotMatch(nvAr, /id="v14-launch-fgAhead"[^>]*disabled/)
  await setLanguage('en', null)
})

test('Mods Catalog filters by category & bilingual search and renders VISE SHA-256 + conflict/rollback controls', async () => {
  assert.equal(filterCatalogItems(sampleCatalog.items, 'all', '').length, 4)
  assert.equal(filterCatalogItems(sampleCatalog.items, 'trainers', '').length, 2)
  assert.equal(filterCatalogItems(sampleCatalog.items, 'all', 'تطبيق تسوق').length, 1)
  assert.equal(filterCatalogItems(sampleCatalog.items, 'all', 'F5').length, 1)

  for (const lang of ['en', 'ar']) {
    await setLanguage(lang, null)
    const tabs = renderModsSubTabs('catalog', 19, 2)
    assert.ok(tabs.includes(lang === 'ar' ? 'جديد' : 'NEW'))

    const viseCard = renderViseQuickCard(sampleCatalog, false)
    assert.ok(viseCard.includes('data-mod-id="vise"'))
    assert.ok(viseCard.includes('SHA-256'))

    const html = renderModCatalog(sampleCatalog, 'all', '', false)
    assert.ok(html.includes('data-catalog-card="kerosene"'))
    assert.ok(html.includes('data-action="catalog-rollback"'))
    assert.ok(html.includes('cat-alert-danger'), 'active conflict banner must show for PandaMart')
    assert.ok(html.includes('data-releases="1"'), 'manual_release mod must open GitHub releases')
  }
  await setLanguage('en', null)
})
