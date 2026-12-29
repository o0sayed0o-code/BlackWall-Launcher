import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { registerHooks } from 'node:module'
import test from 'node:test'

// Resolve extensionless TypeScript imports as Vite does.
registerHooks({
  resolve(specifier, context, next) {
    if (specifier.endsWith('.css')) return { shortCircuit: true, url: 'data:text/javascript,' }
    if (specifier.startsWith('@tauri-apps/')) {
      return {
        shortCircuit: true,
        url: 'data:text/javascript,export const invoke = async () => null; export const isTauri = () => false; export const listen = async () => () => {}; export const open = async () => null;',
      }
    }
    return next(specifier.startsWith('.') && !specifier.endsWith('.ts') ? specifier + '.ts' : specifier, context)
  },
})

globalThis.document = {
  documentElement: { lang: 'en', dir: 'ltr' },
  getElementById: () => null,
  body: { contains: () => false, append() {} },
  addEventListener() {},
}
globalThis.window = {
  innerWidth: 1280,
  innerHeight: 800,
  addEventListener() {},
  setTimeout: () => 0,
  clearTimeout() {},
}

const { setLanguage } = await import('../src/i18n.ts')
const { state } = await import('../src/state.ts')
const { aiStore, defaultAssistantSettings } = await import('../src/assistant/store.ts')
const { aiStr, formatSecs, goalText, verdictText } = await import('../src/assistant/copy.ts')
const { renderFab } = await import('../src/assistant/fab.ts')
const { renderRecommendModal } = await import('../src/assistant/recommend.ts')
const { renderCompareModal } = await import('../src/assistant/compare.ts')
const { renderAssistantDrawer } = await import('../src/assistant/panel.ts')
const { renderAssistantLauncherSection } = await import('../src/assistant/controls-rows.ts')

const sampleProposal = {
  schema: 1,
  planId: 'plan-1',
  goal: 'handheld',
  goalLabelEn: 'Handheld / Battery',
  goalLabelAr: 'وضع الأجهزة المحمولة / البطارية',
  deviceLabel: 'AMD Radeon Graphics',
  formFactor: 'handheld',
  changes: [
    {
      key: 'frame_rate',
      label: 'Frame rate cap',
      target: 'settings-ini',
      from: 'default',
      to: '40',
      reasonId: 'handheld_cap',
      reasonEn: 'Smooth 40 FPS cap for handheld battery & thermals.',
      reasonAr: 'سقف 40 إطار ثابت لسلاسة الجهاز المحمول وتقليل الحرارة.',
      effect: { fps: 0, vram: 0, cpu: -1, quality: 0, latency: 0 },
      requiresRestart: false,
      risk: 'safe',
    },
    {
      key: 'upscaler_mode',
      label: 'Upscaler mode',
      target: 'settings-ini',
      from: 'quality',
      to: 'balanced',
      reasonId: 'vram_relief',
      reasonEn: 'Balances sharpness and VRAM headroom on 6 GB UMA.',
      reasonAr: 'يوازن الحدة ومساحة VRAM على ذاكرة 6 GB المشتركة.',
      effect: { fps: 2, vram: -1, cpu: 0, quality: -1, latency: 0 },
      requiresRestart: false,
      risk: 'safe',
    },
  ],
  fit: { beforeVerdict: 'tight', afterVerdict: 'fits', beforeGb: 5.8, afterGb: 4.9, budgetGb: 9.7 },
  confidence: 0.92,
  risk: 'safe',
  alternatives: [],
  advisories: [],
  findingsUsed: ['stutter_spikes'],
  planHash: 'abc123',
  createdAt: 1700000000,
}

const sampleSession = {
  id: 'sess-1',
  startedAt: 1700000000,
  endedAt: 1700001200,
  durationSecs: 1200,
  liveMonitored: true,
  analysisMode: 'live_and_post',
  metrics: {
    durationSecs: 1200,
    avgFps: 54.2,
    p50Fps: 55.0,
    p1LowFps: 31.4,
    avgFrameMs: 18.4,
    p99FrameMs: 32.1,
    vramPeakMb: 5420,
    vramBudgetMb: 9932,
    maxVramPressure: 0,
    stutterSpikes: 4,
    crashed: false,
    crashSummary: null,
  },
  findings: [
    {
      id: 'stutter_spikes',
      severity: 'warn',
      confidence: 0.88,
      titleEn: 'Frame-time stutter spikes detected',
      titleAr: 'تم رصد تقطيع في زمن الإطارات',
      detailEn: '4 severe frame-time spikes observed.',
      detailAr: 'تم رصد 4 قفزات تقطيع شديدة في الإطارات.',
      evidence: [],
      relatedSettings: ['frame_rate'],
    },
  ],
  recommendedPlan: sampleProposal,
  dismissed: false,
}

test('AI Assistant bilingual copy covers English and Arabic with RTL switching', async () => {
  await setLanguage('en', null)
  assert.equal(document.documentElement.dir, 'ltr')
  assert.equal(aiStr('assistantName'), 'Black Wall AI Assistant')
  assert.equal(goalText('handheld'), 'Handheld / Battery')
  assert.equal(verdictText('fits'), 'Fits cleanly')
  assert.equal(formatSecs(125), '2m 5s')

  await setLanguage('ar', null)
  assert.equal(document.documentElement.dir, 'rtl')
  assert.match(aiStr('assistantName'), /Black Wall/)
  assert.match(aiStr('assistantName'), /\p{Script=Arabic}/u)
  assert.match(aiStr('postSessionTitle'), /\p{Script=Arabic}/u)
  assert.match(aiStr('liveMonitorLabel'), /\p{Script=Arabic}/u)
  await setLanguage('en', null)
})

test('Post-Session Recommendation modal renders individual checkboxes, Apply All, Save as AI Tuned, and Undo in EN & AR', async () => {
  state.config = { assistant: defaultAssistantSettings() }
  aiStore.overview = { canUndo: true, sessions: [sampleSession], auditCount: 1, kbCount: 276, profile: null, modelStatus: null }
  aiStore.openRecommendation(sampleSession)

  // Uncheck one setting to verify individual selection count (1/2)
  aiStore.recommendSelectedKeys.delete('upscaler_mode')

  for (const lang of ['en', 'ar']) {
    await setLanguage(lang, null)
    const html = renderRecommendModal()
    assert.ok(!html.includes('hidden>'), lang)
    assert.ok(html.includes('data-ai-check="frame_rate" data-ai-scope="modal" checked'), lang)
    assert.ok(html.includes('data-ai-check="upscaler_mode" data-ai-scope="modal">'), lang)
    assert.ok(html.includes('data-ai-profile-toggle="modal" checked'), lang)
    assert.ok(html.includes('data-ai-action="apply-modal-selected"'), lang)
    assert.ok(html.includes('data-ai-action="apply-modal-all"'), lang)
    assert.ok(html.includes('data-ai-action="undo-last"'), lang)
    assert.ok(html.includes('54 FPS'), lang)
    assert.ok(html.includes('31 FPS'), lang)
    if (lang === 'ar') {
      assert.ok(html.includes('تم رصد تقطيع في زمن الإطارات'))
      assert.ok(html.includes('سقف 40 إطار ثابت'))
    } else {
      assert.ok(html.includes('Frame-time stutter spikes detected'))
    }
  }
  aiStore.recommendOpen = false
  await setLanguage('en', null)
})

test('Draggable FAB reflects enabled state, live monitoring pulse, and unread recommendation count', async () => {
  state.config = { assistant: { ...defaultAssistantSettings(), enabled: false } }
  assert.ok(renderFab().includes('hidden'))

  state.config = { assistant: { ...defaultAssistantSettings(), enabled: true, liveMonitoring: true } }
  state.process = { kind: 'play', active: true }
  aiStore.unreadRecommendCount = 2
  const html = renderFab()
  assert.ok(!html.includes(' hidden>'))
  assert.ok(html.includes('bw-ai-fab-dot is-pulsing'))
  assert.ok(html.includes('<span class="bw-ai-fab-badge">2</span>'))
  state.process = undefined
  aiStore.unreadRecommendCount = 0
})

test('Drawer exposes Live Monitoring toggle and Launcher settings section includes all 4 assistant toggles', async () => {
  state.config = { assistant: defaultAssistantSettings() }
  aiStore.drawerOpen = true
  aiStore.activeTab = 'optimize'
  const drawer = renderAssistantDrawer()
  assert.ok(drawer.includes('data-ai-pref="liveMonitoring"'))
  assert.ok(drawer.includes('data-ai-tab="optimize"'))
  assert.ok(drawer.includes('data-ai-tab="monitor"'))
  assert.ok(drawer.includes('data-ai-tab="chat"'))
  assert.ok(drawer.includes('data-ai-tab="model"'))

  const launcherRows = renderAssistantLauncherSection()
  for (const key of ['enabled', 'liveMonitoring', 'postSessionPopup', 'inGameNotices']) {
    assert.ok(launcherRows.includes(`data-assistant-pref="${key}"`), key)
  }
  aiStore.drawerOpen = false
})

test('assistant.css relies on Black Wall theme tokens and supports RTL logical properties', () => {
  const css = readFileSync(new URL('../src/assistant/assistant.css', import.meta.url), 'utf8')
  for (const token of ['--bg-elevated', '--surface', '--border-strong', '--fg', '--fg-muted', '--accent', '--accent-fg', '--ok', '--warn', '--danger']) {
    assert.ok(css.includes(`var(${token})`), `missing theme token ${token}`)
  }
  assert.ok(css.includes('html[dir="rtl"]'), 'missing RTL rules')
  assert.ok(css.includes('inset-inline-end'), 'missing logical inline positioning')
})

test('Empty plan with active findings shows honest floor warning and observed VRAM peak', async () => {
  state.config = { assistant: defaultAssistantSettings() }
  const stressedSession = {
    ...sampleSession,
    recommendedPlan: {
      ...sampleProposal,
      changes: [],
      fit: { beforeVerdict: 'fits', afterVerdict: 'fits', beforeGb: 5.5, afterGb: 5.5, budgetGb: 9.5, observedPeakGb: 9.73 },
      advisories: [{ id: 'at_safe_floor', severity: 'info', textEn: 'At safe floor', textAr: 'وصل لأخف حد آمن' }],
    },
  }
  aiStore.overview = { canUndo: true, sessions: [stressedSession], auditCount: 1, kbCount: 276, profile: null, modelStatus: null }
  aiStore.openRecommendation(stressedSession)

  for (const lang of ['en', 'ar']) {
    await setLanguage(lang, null)
    const html = renderRecommendModal()
    assert.ok(html.includes('bw-ai-banner warn'), `${lang}: expected honest warn banner instead of ok`)
    assert.ok(!html.includes(aiStr('noChangesNeeded')), `${lang}: must NOT show noChangesNeeded when findings exist`)
    assert.ok(html.includes('9.7 GB'), `${lang}: expected observed peak VRAM display`)
  }
  aiStore.recommendOpen = false
  await setLanguage('en', null)
})

test('Local AI tab renders opt-in llama-server download button only when missing', async () => {
  state.config = { assistant: defaultAssistantSettings() }
  aiStore.drawerOpen = true
  aiStore.activeTab = 'model'
  aiStore.overview = {
    canUndo: false,
    sessions: [],
    auditCount: 0,
    kbCount: 276,
    profile: null,
    modelStatus: {
      activeModelId: 'qwen3-4b',
      recommendedModelId: 'qwen3-4b',
      installedPath: null,
      installedSizeMb: null,
      sidecarBinaryFound: false,
      sidecarPath: null,
      sidecarRunning: false,
      mode: 'deterministic_offline',
      catalog: [],
    },
  }
  for (const lang of ['en', 'ar']) {
    await setLanguage(lang, null)
    const html = renderAssistantDrawer()
    assert.ok(html.includes('data-ai-action="download-sidecar"'), `${lang}: missing download-sidecar button`)
    assert.ok(html.includes(aiStr('sidecarOptInNote')), `${lang}: missing opt-in note`)
  }

  aiStore.overview.modelStatus.sidecarBinaryFound = true
  aiStore.overview.modelStatus.sidecarPath = 'C:\\test\\runtime\\llama-server.exe'
  const readyHtml = renderAssistantDrawer()
  assert.ok(!readyHtml.includes('data-ai-action="download-sidecar"'), 'button should hide once sidecar installed')
  assert.ok(readyHtml.includes('llama-server.exe'))
  aiStore.drawerOpen = false
  await setLanguage('en', null)
})

test('Profile Comparison modal renders diffs, telemetry, Smart Hybrid checkboxes, and 3 decision actions in EN & AR', async () => {
  state.config = { assistant: defaultAssistantSettings() }
  aiStore.overview = { canUndo: true, sessions: [], auditCount: 2, kbCount: 276, profile: null, modelStatus: null }
  aiStore.compareOpen = true
  aiStore.compareLoading = false
  aiStore.setComparison({
    availableProfiles: ['Default', 'AI Tuned', 'Profile 1'],
    activeProfile: 'AI Tuned',
    leftProfile: 'Profile 1',
    rightProfile: 'AI Tuned',
    identicalCount: 62,
    diffs: [
      {
        key: 'upscaler_mode',
        label: 'Upscaler mode',
        target: 'settings-ini',
        isTunable: true,
        leftValue: 'balanced',
        rightValue: 'performance',
        advantage: 'right_lighter',
        noteEn: 'AI Tuned renders fewer pixels (faster GPU).',
        noteAr: 'AI Tuned أخف على كرت الشاشة (إطارات أعلى).',
      },
      {
        key: 'draw_scale',
        label: 'Draw distance scale',
        target: 'settings-ini',
        isTunable: true,
        leftValue: '50%',
        rightValue: '60%',
        advantage: 'left_lighter',
        noteEn: 'Profile 1 lowers geometry & draw calls.',
        noteAr: 'Profile 1 أخف على عدد الرسمات والأداء.',
      },
    ],
    leftVram: { estimatedGb: 5.2, budgetGb: 10.0, verdict: 'fits' },
    rightVram: { estimatedGb: 5.5, budgetGb: 10.0, verdict: 'fits' },
    leftTelemetry: {
      sessionCount: 1,
      durationSecs: 16200,
      avgFps: 18.1,
      p50Fps: 17.1,
      p1LowFps: 11.2,
      p99FrameMs: 89.3,
      vramPeakGb: 8.71,
      vramBudgetGb: 9.55,
      ramPressureHits: 0,
      findingsCount: 1,
      source: 'inferred',
    },
    rightTelemetry: {
      sessionCount: 1,
      durationSecs: 744,
      avgFps: 17.2,
      p50Fps: 17.1,
      p1LowFps: 10.8,
      p99FrameMs: 92.5,
      vramPeakGb: 7.18,
      vramBudgetGb: 10.01,
      ramPressureHits: 14,
      findingsCount: 2,
      source: 'recorded',
    },
    hybridPlan: {
      ...sampleProposal,
      planId: 'bw-hybrid-1234',
      changes: [
        {
          key: 'draw_scale',
          label: 'Draw distance scale',
          target: 'settings-ini',
          from: '60%',
          to: '50%',
          reasonId: 'hybrid_profile_merge',
          reasonEn: 'Adopted smoother value from Profile 1.',
          reasonAr: 'اعتماد القيمة الأخف من Profile 1.',
          effect: { fps: 2, vram: -1, cpu: -1, quality: -1, latency: 0 },
          requiresRestart: false,
          risk: 'safe',
        },
      ],
    },
    verdictEn: 'Found 2 differing setting(s): Smart Hybrid proposes 1 validated tweak(s).',
    verdictAr: 'تم رصد 2 فروقات فعلية: يقترح الدمج الهجين 1 تعديل موثّق.',
  })

  for (const lang of ['en', 'ar']) {
    await setLanguage(lang, null)
    const html = renderCompareModal()
    assert.ok(html.includes('Profile 1'), `${lang}: left profile missing`)
    assert.ok(html.includes('AI Tuned'), `${lang}: right profile missing`)
    assert.ok(html.includes('18.1'), `${lang}: left FPS telemetry missing`)
    assert.ok(html.includes('17.2'), `${lang}: right FPS telemetry missing`)
    assert.ok(html.includes('data-ai-action="apply-compare-selected"'), `${lang}: apply hybrid button missing`)
    assert.ok(html.includes('data-ai-action="close-compare"'), `${lang}: keep current button missing`)
    assert.ok(html.includes('data-ai-action="switch-to-profile"'), `${lang}: switch back to profile button missing`)
    assert.ok(html.includes('data-ai-action="undo-last"'), `${lang}: undo button missing`)
    assert.ok(html.includes('data-ai-check="draw_scale"'), `${lang}: hybrid checkbox missing`)
  }

  aiStore.compareOpen = false
  aiStore.setComparison(null)
  await setLanguage('en', null)
})
