import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { setLanguage } from '../src/i18n.ts'

registerHooks({
  resolve(specifier, context, next) {
    if (specifier === '@tauri-apps/api/core') {
      return {
        url: 'data:text/javascript,export async function invoke() { return null } export function isTauri() { return false }',
        shortCircuit: true,
      }
    }
    if (specifier === '@tauri-apps/api/event') {
      return {
        url: 'data:text/javascript,export async function listen() { return () => {} }',
        shortCircuit: true,
      }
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
const { shouldShowWhatsNew, WHATS_NEW_VERSION } = await import('../src/whats-new.ts')
const { renderV15SpeedBoostSection, v15State } = await import('../src/v15-boost.ts')
const { renderModHotkeyHelpStrip, renderModRowHotkeys } = await import('../src/mods-hotkeys.ts')
const { renderModDetailPanel } = await import('../src/mods-catalog.ts')
const { renderTrialComparisonBanner } = await import('../src/assistant/recommend.ts')
const { aiStore } = await import('../src/assistant/store.ts')
const { aiStr } = await import('../src/assistant/copy.ts')

test('What’s New modal gates once per v1.6.0 update and stays hidden during first run or once dismissed', () => {
  state.firstRunPending = false
  state.config = { seenReleaseNotesVersion: '1.5.0' }
  assert.equal(WHATS_NEW_VERSION, '1.6.0')
  assert.equal(shouldShowWhatsNew(), true)

  state.firstRunPending = true
  assert.equal(shouldShowWhatsNew(), false)

  state.firstRunPending = false
  state.config.seenReleaseNotesVersion = '1.6.0'
  assert.equal(shouldShowWhatsNew(), false)
})

test('renderV15SpeedBoostSection renders Shader Speedup & Background Cleaner controls in EN & AR with RAM badge', async () => {
  state.config = {
    language: 'en',
    launch: {
      backgroundPreWarm: true,
      preloadNoDepthMode: 'drawn',
      backgroundCleaner: false,
      backgroundCleanerMode: 'confirm',
      backgroundCleanerGuard: true,
      backgroundCleanerRestore: false,
    },
  }
  v15State.lastScan = {
    ram: {
      totalPhysMb: 16384,
      availPhysMb: 3800,
      totalCommitMb: 24576,
      availCommitMb: 8000,
      recommendedMinMb: 4600,
      lowHeadroom: true,
      sharedMemoryDevice: true,
    },
    apps: [{ exeName: 'chrome.exe', displayName: 'Google Chrome', category: 'browser', processCount: 6, ramMb: 1200, exePath: null, selectedByDefault: true, excluded: false }],
    totalRecoverableMb: 1200,
    lastClosedCount: 0,
  }

  for (const lang of ['en', 'ar']) {
    await setLanguage(lang, null)
    const html = renderV15SpeedBoostSection()
    assert.ok(html.includes('data-v15-launch="backgroundPreWarm"'))
    assert.ok(html.includes('data-v15-select="preloadNoDepthMode"'))
    assert.ok(html.includes('data-v15-launch="backgroundCleaner"'))
    assert.ok(html.includes('data-v15-select="backgroundCleanerMode"'))
    assert.ok(html.includes('data-v15-launch="backgroundCleanerGuard"'))
    assert.ok(html.includes('data-v15-launch="backgroundCleanerRestore"'))
    assert.ok(html.includes('data-v15-action="clean-now"'))
    assert.ok(html.includes('data-v15-action="restore-apps"'))
    assert.ok(html.includes('3800 MB free / 16384 MB'))
    assert.ok(html.includes('bw-v15-pill warn'))
    assert.ok(html.includes(lang === 'ar' ? 'جديد' : 'NEW'))
    assert.ok(html.includes('is-dimmed'), 'sub-rows dim while cleaner is off')
  }
  await setLanguage('en', null)
})

test('Mod Hotkey help strip (? icon), editable button, fixed-by-mod badge, and conflict alerts render in EN & AR', async () => {
  const sampleHotkeys = [
    {
      modName: 'Kerosene.asi',
      modPath: 'C:\\mods\\Kerosene.asi',
      enabled: true,
      configPath: 'C:\\mods\\Kerosene\\settings.ini',
      editable: true,
      displayHotkey: 'F4 · RB+Left',
      bindings: [{ key: 'menu_key', labelEn: 'Open Menu', labelAr: 'فتح القائمة', value: 'F5', defaultValue: 'F4', kind: 'keyboard', section: null, editable: true }],
      conflicts: [{
        bindingKey: 'menu_key',
        value: 'F5',
        withName: 'Black Wall (F5)',
        isReservedBlackwall: true,
        messageEn: "Key 'F5' conflicts with Black Wall (F5).",
        messageAr: "المفتاح 'F5' يتعارض مع Black Wall (F5).",
      }],
    },
    {
      modName: 'HardcodedMod.dll',
      modPath: 'C:\\mods\\HardcodedMod.dll',
      enabled: true,
      configPath: null,
      editable: false,
      displayHotkey: 'F8',
      bindings: [],
      conflicts: [],
    },
  ]

  for (const lang of ['en', 'ar']) {
    await setLanguage(lang, null)
    const strip = renderModHotkeyHelpStrip(sampleHotkeys)
    assert.ok(strip.includes('bw-hk-help-icon'))
    assert.ok(strip.includes('>?<'))
    assert.ok(strip.includes('has-conflicts'))
    assert.ok(strip.includes(lang === 'ar' ? 'تعارض مفاتيح نشط' : 'active hotkey conflict'))

    const rowEditable = renderModRowHotkeys(sampleHotkeys[0], false)
    assert.ok(rowEditable.includes('data-action="mods-hotkeys"'))
    assert.ok(rowEditable.includes('bw-hk-conflict-line'))
    assert.ok(rowEditable.includes(lang === 'ar' ? 'يتعارض مع Black Wall' : 'conflicts with Black Wall'))

    const rowFixed = renderModRowHotkeys(sampleHotkeys[1], false)
    assert.ok(rowFixed.includes('bw-hk-fixed-tag'))
    assert.ok(!rowFixed.includes('data-action="mods-hotkeys"'))
  }
  await setLanguage('en', null)
})

test('Installed catalog mod details panel renders instant On/Off switch bound to data-mod', async () => {
  await setLanguage('ar', null)
  const item = {
    id: 'kerosene',
    name: 'Kerosene',
    author: 'ACDevkit',
    category: 'trainers',
    repo: 'ACDevkit/Kerosene',
    homepageUrl: 'https://github.com/ACDevkit/Kerosene',
    latestKnownTag: 'v0.15.0',
    installMode: 'auto_zip',
    targetKind: 'mods_dir',
    requires: [],
    conflictsWith: [],
    hotkeys: 'F4',
    perfImpact: 'medium',
    summaryEn: 'Trainer',
    summaryAr: 'قائمة تعديل',
    notesEn: 'Note',
    notesAr: 'ملاحظة',
    isNew: false,
    pinnedSha256: null,
    installed: true,
    installedVersion: 'v0.15.0',
    missingRequirements: [],
    activeConflicts: [],
    canRollback: true,
    toggleKind: 'file',
    toggleTarget: 'C:\\mods\\Kerosene.asi',
    toggleEnabled: true,
  }
  const html = renderModDetailPanel(item, { items: [item], viseInstalled: true, viseEnabled: true, vicehookInstalled: true, modsDirReady: true }, false, null, true)
  assert.ok(html.includes('cat-inline-toggle'))
  assert.ok(html.includes('data-mod='))
  assert.ok(html.includes('checked'))
  await setLanguage('en', null)
})

test('Favorite Anchor & Experimental Trial comparison banner renders restore/promote actions in EN & AR', async () => {
  const basePlan = {
    schema: 1,
    planId: 'bw-handheld-trial',
    goal: 'handheld',
    goalLabelEn: 'Handheld',
    goalLabelAr: 'المحمول',
    deviceLabel: 'Legion Go',
    formFactor: 'handheld',
    changes: [],
    fit: { beforeVerdict: 'fits', afterVerdict: 'fits', beforeGb: 6.5, afterGb: 6.5, budgetGb: 10.0 },
    confidence: 0.94,
    risk: 'safe',
    alternatives: [],
    advisories: [],
    findingsUsed: [],
    planHash: 'abc123',
    createdAt: 1798692500,
    isExperimentalTrial: true,
    trialComparison: {
      verdict: 'worse_than_favorite',
      favoriteLabel: '07:44 Sweet Spot',
      favoritePinnedAt: 1798692272,
      favoriteAvgFps: 17.7,
      favoriteP50Fps: 17.1,
      favoriteP1LowFps: 9.4,
      trialAvgFps: 17.2,
      trialP50Fps: 18.2,
      trialP1LowFps: 2.7,
      headlineEn: 'Trial did not beat ★ 07:44 Sweet Spot',
      headlineAr: 'التعديل التجريبي لم يتفوّق على تعديلك المفضّل ★ 07:44 Sweet Spot',
      detailEn: 'Would you like to return to ★ Favorite in 1 click?',
      detailAr: 'هل تريد العودة لتعديلك المفضّل بضغطة واحدة؟',
      suggestRestoreFavorite: true,
      suggestPromoteFavorite: false,
    },
  }

  for (const lang of ['en', 'ar']) {
    await setLanguage(lang, null)
    const worseHtml = renderTrialComparisonBanner(basePlan, false)
    assert.ok(worseHtml.includes('is-worse'))
    assert.ok(worseHtml.includes('data-ai-action="restore-favorite"'))
    assert.ok(!worseHtml.includes('data-ai-action="pin-favorite"'))
    assert.ok(worseHtml.includes('17.7 FPS'))
    assert.ok(worseHtml.includes('17.2 FPS'))
    assert.ok(aiStr('experimentalTrialPill').length > 0)
    assert.ok(aiStr('quickLaunchDrawn').length > 0)

    const betterHtml = renderTrialComparisonBanner({
      ...basePlan,
      trialComparison: {
        ...basePlan.trialComparison,
        verdict: 'better_than_favorite',
        suggestRestoreFavorite: true,
        suggestPromoteFavorite: true,
      },
    }, false)
    assert.ok(betterHtml.includes('is-better'))
    assert.ok(betterHtml.includes('data-ai-action="pin-favorite"'))
    assert.ok(betterHtml.includes('data-ai-action="restore-favorite"'))

    // Inline ★ Favorite vs 🧪 AI Proposal comparison table
    aiStore.favCompareOpen = true
    const proposalPlan = {
      ...basePlan,
      changes: [
        { key: 'upscaler_mode', label: 'Upscaler mode', target: 'settings-ini', from: 'balanced', to: 'performance', reasonId: 'gpu', reasonEn: '', reasonAr: '', effect: { fps: 1, vram: 0, cpu: 0, quality: -1, latency: 0 }, requiresRestart: false, risk: 'safe' },
      ],
      trialComparison: {
        ...basePlan.trialComparison,
        verdict: 'experimental',
        suggestRestoreFavorite: false,
        suggestPromoteFavorite: false,
      },
    }
    const cmpHtml = renderTrialComparisonBanner(proposalPlan, false, 'drawer')
    assert.ok(cmpHtml.includes('bw-ai-fav-compare-table'))
    assert.ok(cmpHtml.includes('balanced'))
    assert.ok(cmpHtml.includes('performance'))
    assert.ok(cmpHtml.includes('data-ai-action="toggle-fav-compare"'))
    assert.ok(cmpHtml.includes('data-ai-action="keep-favorite"'))
    assert.ok(cmpHtml.includes('data-ai-action="apply-drawer-all"'))
    aiStore.favCompareOpen = false
  }
  await setLanguage('en', null)
})
