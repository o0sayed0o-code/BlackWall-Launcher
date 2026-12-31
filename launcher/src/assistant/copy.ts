import { getLanguage } from '../i18n'
import type { AssistantGoal, AssistantRisk } from '../types'
import { esc } from '../ui'

type BiEntry = readonly [en: string, ar: string]

const DICT: Record<string, BiEntry> = {
  assistantName: ['Black Wall AI Assistant', 'مساعد Black Wall الذكي'],
  assistantSubtitle: ['100% Offline · Strict Hardware Validator', 'محلي 100% · مدقق عتاد صارم بلا هلوسة'],
  fabTooltip: ['Open Black Wall AI Assistant (Alt+A) · Drag to move', 'فتح مساعد Black Wall الذكي (Alt+A) · اسحب لتحريك الزر'],
  close: ['Close', 'إغلاق'],
  dismiss: ['Dismiss', 'تجاهل'],
  tabOptimize: ['Optimize', 'التحسين'],
  tabMonitor: ['Monitor', 'المراقبة'],
  tabChat: ['Chat', 'المحادثة'],
  tabModel: ['Local AI', 'النموذج المحلي'],

  // Header & live monitoring controls
  liveMonitorLabel: ['Live monitoring during gameplay', 'المراقبة أثناء اللعب'],
  liveMonitorOn: ['Monitoring active', 'المراقبة مفعّلة'],
  liveMonitorOff: ['Monitoring off', 'المراقبة متوقفة'],
  livePlayingNow: ['Observing active session…', 'جاري مراقبة الجلسة الحالية…'],
  analysisModeLabel: ['Analysis mode', 'وضع التحليل'],
  modeLiveAndPost: ['During & after play', 'أثناء وبعد اللعب'],
  modePostOnly: ['After play only', 'بعد اللعب فقط'],
  postPopupLabel: ['Post-session recommendations window', 'نافذة التوصيات بعد انتهاء اللعب'],
  inGameNoticesLabel: ['Lightweight in-game alerts', 'إشعارات خفيفة أثناء اللعب'],
  enableAssistantLabel: ['Enable Black Wall AI Assistant', 'تفعيل مساعد Black Wall الذكي'],
  enableAssistantDesc: ['Shows the draggable floating assistant button, setting explainer, and post-session tuning.', 'يعرض زر المساعد العائم القابل للسحب، وشارح الإعدادات، ونافذة التوصيات بعد اللعب.'],
  liveMonitorDesc: ['Watches FPS, 1% Low, VRAM pressure, shader stalls, and ViceHook.log during gameplay with zero LLM overhead.', 'يراقب الإطارات، 1% Low، ضغط VRAM، وسجل المودات أثناء اللعب بدون تشغيل النموذج اللغوي.'],
  postPopupDesc: ['Briefly opens a themed recommendation card after gameplay ends with individual checkboxes, Apply, and Undo.', 'يفتح نافذة توصيات موجزة بعد إغلاق اللعبة مع اختيار فردي أو كلي للتعديلات والحفظ والتراجع.'],
  inGameNoticesDesc: ['Allows compact performance notices inside the game overlay (no heavy overlay window).', 'يسمح بإشعارات أداء خفيفة داخل اللعبة فقط (بدون نافذة ثقيلة فوق اللعبة).'],
  launcherSectionTitle: ['AI Assistant (Offline)', 'المساعد الذكي (أوفلاين)'],
  openAssistantBtn: ['Open Assistant', 'فتح المساعد'],

  // Device card & Goals
  yourHardware: ['Detected hardware', 'العتاد المكتشف'],
  vramBudget: ['VRAM budget', 'ميزانية VRAM'],
  ramLabel: ['OS RAM', 'ذاكرة RAM'],
  coresLabel: ['Threads', 'الخيوط'],
  displayLabel: ['Display', 'الشاشة'],
  kbReady: ['{0} settings indexed', 'فهرسة {0} إعداد'],
  chooseGoal: ['Choose your optimization goal', 'اختر هدف التحسين المناسب'],
  goalHandheld: ['Handheld / Battery', 'الأجهزة المحمولة / البطارية'],
  goalHandheldNote: ['Balanced smoothness & thermals', 'سلاسة مستقرة وحرارة منخفضة'],
  goalBalanced: ['Balanced', 'متوازن'],
  goalBalancedNote: ['Recommended quality & FPS mix', 'أفضل توازن بين الجودة والسلاسة'],
  goalSmooth: ['Max Smoothness', 'أقصى سلاسة'],
  goalSmoothNote: ['Highest FPS & 1% Low stability', 'أعلى إطارات وثبات 1% Low'],
  goalQuality: ['Visual Quality', 'أفضل صورة'],
  goalQualityNote: ['Crisper image within VRAM budget', 'أعلى جودة بصرية ضمن VRAM'],
  analyzeBtn: ['Analyze My PC', 'حلّل جهازي الآن'],
  analyzing: ['Analyzing hardware & settings…', 'جاري تحليل الجهاز والإعدادات…'],

  // Diff & Apply/Undo
  proposedChanges: ['Proposed changes ({0}/{1} selected)', 'التعديلات المقترحة ({0} من {1} محدد)'],
  noChangesNeeded: ['Your current settings already match this goal cleanly — no changes needed!', 'إعداداتك الحالية متوافقة ومثالية لهذا الهدف — لا توجد تعديلات مطلوبة!'],
  noFurtherSafeChanges: [
    'All safe in-game settings are already at their recommended performance floor — review the advisories below (power/TDP or mods).',
    'جميع الإعدادات الآمنة داخل اللعبة وصلت بالفعل لأخف حد موصى به — راجع الإرشادات أدناه (وضع الطاقة TDP أو المودات).',
  ],
  vramObservedLabel: ['Observed peak', 'الذروة الفعلية'],
  selectAll: ['Select all', 'تحديد الكل'],
  selectNone: ['Clear selection', 'إلغاء التحديد'],
  vramEstimate: ['Estimated VRAM', 'تقدير استهلاك VRAM'],
  beforeWord: ['Before', 'قبل'],
  afterWord: ['After', 'بعد'],
  saveAsProfile: ['Save into dedicated "AI Tuned" profile (keeps your current profile untouched)', 'الحفظ كبروفايل مستقل "AI Tuned" (يحافظ على بروفايلك الحالي دون تعديل)'],
  applySelected: ['Apply Selected ({0})', 'تطبيق المحدد ({0})'],
  applyAll: ['Apply All ({0})', 'تطبيق كل المقترحات ({0})'],
  applying: ['Validating & applying…', 'جاري التحقق والتطبيق…'],
  undoLast: ['Undo Last AI Change', 'تراجع عن آخر تعديل ذكي'],
  undoing: ['Restoring snapshot…', 'جاري استعادة الحالة السابقة…'],
  appliedToast: ['Applied {0} verified changes to "{1}". You can Undo anytime.', 'تم تطبيق {0} تعديل موثّق على بروفايل "{1}". يمكنك التراجع في أي وقت.'],
  undoneToast: ['Restored exact previous settings ({0}).', 'تمت استعادة الإعدادات السابقة بدقة ({0}).'],

  // ★ Favorite Anchor & 🧪 Experimental Trial
  favoriteHeading: ['Favorite Performance Anchor', 'التعديل المفضّل ★'],
  favoriteActiveBadge: ['Active ★', 'نشط الآن ★'],
  favoriteTrialBadge: ['Trial Active ({0} diffs)', 'تجربة نشطة ({0} فروقات)'],
  favoriteEmptyNote: [
    'Pin your best-feeling setup with ★ so any future AI suggestion is marked as Experimental Trial and you can return to ★ Favorite in 1 click.',
    'ثبّت إعدادك الأفضل بعلامة ★ حتى تظهر أي توصية مستقبلية «للتجربة فقط» وتعود لتعديلك المفضّل بضغطة واحدة متى شئت.',
  ],
  pinFavoriteBtn: ['Pin Current as ★ Favorite', 'تثبيت الحالي كمفضّل ★'],
  updateFavoriteBtn: ['Promote Current to ★ Favorite', 'ترقية الحالي كمفضّل جديد ★'],
  restoreFavoriteBtn: ['Restore ★ Favorite', 'العودة للتعديل المفضّل ★'],
  clearFavoriteBtn: ['Unpin', 'إزالة ★'],
  pinnedFavoriteToast: ['Pinned "{0}" as your ★ Favorite baseline.', 'تم تثبيت «{0}» كتعديلك المفضّل ★ بنجاح.'],
  restoredFavoriteToast: ['Restored your ★ Favorite settings cleanly.', 'تمت العودة إلى تعديلك المفضّل ★ بنجاح.'],
  clearedFavoriteToast: ['Cleared ★ Favorite anchor.', 'تمت إزالة التعديل المفضّل ★.'],
  experimentalTrialPill: ['Experimental Trial', 'للتجربة فقط'],
  bestRecordedPill: ['Best Recorded', 'أفضل أداء مسجّل'],
  pinningFavorite: ['Saving ★ Favorite…', 'جاري تثبيت المفضّل ★…'],
  restoringFavorite: ['Restoring ★ Favorite…', 'جاري استعادة المفضّل ★…'],
  quickLaunchLabel: ['Quick Launch (Shader Preload)', 'الإقلاع السريع (تحميل الشيدرز)'],
  quickLaunchAuto: ['Auto (Default)', 'تلقائي (افتراضي)'],
  quickLaunchDrawn: ['Drawn only (Fastest)', 'المرسومة سابقاً فقط (الأسرع)'],
  compareFavProposalBtn: ['Compare ★ Favorite vs AI Proposal', 'مقارنة المفضّل ★ مع المقترح'],
  compareFavCurrentBtn: ['Compare ★ Favorite vs Current', 'مقارنة المفضّل ★ مع الحالي'],
  hideFavCompareBtn: ['Hide comparison', 'إخفاء المقارنة'],
  keepFavoriteBtn: ['Keep ★ Favorite', 'البقاء على المفضّل ★'],
  tryProposalBtn: ['Try AI Proposal', 'تجربة المقترح 🧪'],
  colFavorite: ['★ Favorite', 'المفضّل ★'],
  colProposal: ['🧪 AI Proposal', 'المقترح 🧪'],
  colCurrent: ['Current', 'الحالي'],
  keptFavoriteToast: ['Keeping ★ Favorite — assistant learned your preference and will only alert on real issues.', 'تم الإبقاء على تعديلك المفضّل ★ — سيتجنب المساعد تكرار هذا المقترح وينبهك فقط عند أي مشكلة حقيقية.'],
  alternativesHeading: ['Alternative plans', 'خطط بديلة'],
  advisoriesHeading: ['Advisories & Mod Notes', 'ملاحظات وتنبيهات المودات'],
  restartBadge: ['Next launch', 'عند التشغيل التالي'],
  confidenceLabel: ['Confidence {0}%', 'نسبة الثقة {0}%'],
  verdictFits: ['Fits cleanly', 'مناسب ومستقر'],
  verdictTight: ['Tight headroom', 'مساحة محدودة'],
  verdictOver: ['Over budget', 'يتجاوز الميزانية'],
  verdictUnknown: ['Estimated', 'تقديري'],
  riskSafe: ['Safe', 'آمن'],
  riskCaution: ['Caution', 'انتباه'],
  riskExperimental: ['Experimental', 'تجريبي'],

  // Monitor & Post-Session
  postSessionTitle: ['Post-Session Recommendations', 'توصيات ما بعد جلسة اللعب'],
  postSessionSubMonitored: ['Recorded live during gameplay · Review & pick any change below', 'تم الرصد أثناء اللعب · راجع واختر أي تعديل فردياً أو طبّق الكل'],
  postSessionSubPost: ['Post-session log review · Review & pick any change below', 'تحليل سجل ما بعد اللعب · راجع واختر أي تعديل فردياً أو طبّق الكل'],
  metricDuration: ['Duration', 'المدة'],
  metricAvgFps: ['Avg FPS', 'متوسط FPS'],
  metricLowFps: ['1% Low', 'أدنى 1%'],
  metricVramPeak: ['VRAM Peak', 'ذروة VRAM'],
  metricSpikes: ['Stutters', 'تقطيعات'],
  findingsHeading: ['Detected issues ({0})', 'الملاحظات المكتشفة ({0})'],
  noFindings: ['Clean run — no performance issues or mod bottlenecks detected.', 'جلسة نظيفة ومستقرة — لم يُرصد أي خلل أداء أو اختناق مودات.'],
  proposeFixBtn: ['Generate Targeted Fix', 'اقتراح حل مخصص'],
  recentSessions: ['Recent sessions (last {0}/20)', 'آخر الجلسات المسجلة ({0} من 20)'],
  noSessionsYet: ['No gameplay sessions recorded yet. Play a session and Black Wall will analyze telemetry here.', 'لا توجد جلسات لعب مسجلة بعد. عند انتهاء أول جلسة لعب ستظهر النتائج والتوصيات هنا.'],
  openRecommendBtn: ['Recommendations', 'عرض التوصيات'],
  clearSessionsBtn: ['Clear history', 'مسح السجل'],
  clearedSessionsToast: ['Session history cleared.', 'تم مسح سجل الجلسات.'],
  crashedBadge: ['Crash detected', 'رُصد إغلاق مفاجئ'],
  monitoredBadge: ['Live monitored', 'مراقبة مباشرة'],
  postOnlyBadge: ['Post-session', 'تحليل بعد اللعب'],

  // Chat
  chatIntro: [
    'Ask me in Arabic or English about your PC specs, any Black Wall setting, FPS drops, VRAM, or mods. All suggestions pass the Strict Hardware Validator.',
    'اسألني بالعربية أو الإنجليزية عن مواصفات جهازك، أو أي إعداد في Black Wall، أو هبوط الإطارات وVRAM والمودات. جميع الاقتراحات تمر عبر المدقق الصارم بلا هلوسة.',
  ],
  chatPlaceholder: ['Ask about FPS, VRAM, settings, or mods…', 'اسأل عن الإطارات، VRAM، أي إعداد، أو المودات…'],
  sendBtn: ['Send', 'إرسال'],
  thinking: ['Analyzing…', 'جاري التحليل…'],
  verifiedBadge: ['Verified', 'موثّق'],
  sourceEngine: ['Deterministic Engine', 'المحرك الخبير المحلي'],
  sourceLlm: ['Local Qwen3 + Validator', 'Qwen3 المحلي + المدقق'],
  reviewInOptimizer: ['Open in Optimizer', 'مراجعة وتطبيق الخطة'],
  quickPrompt1: ['Optimize my PC', 'حلّل جهازي واقترح الأفضل'],
  quickPrompt2: ['Fix stutter / low FPS', 'عندي تقطيع وهبوط فريمات'],
  quickPrompt3: ['Explain upscaler_mode', 'اشرح لي upscaler_mode'],
  quickPrompt4: ['Analyze last session', 'حلّل آخر جلسة لعب'],
  quickPrompt5: ['Compare my profile vs AI Tuned', 'قارن بروفايلي مع AI Tuned'],
  quickPrompt6: ['Check mod conflicts & catalog', 'فحص تعارضات المودات والكتالوج'],
  quickPrompt7: ['Speed up shader startup', 'كيف أسرّع بابينق الشيدرز؟'],
  quickPrompt8: ['Clean background apps for RAM', 'تنظيف تطبيقات الخلفية لزيادة الرام'],

  // Profile Comparison & Smart Hybrid Merge
  compareProfilesBtn: ['Compare with My Profile', 'مقارنة مع بروفايلي'],
  compareTitle: ['Profile Comparison & Smart Hybrid', 'مقارنة البروفايلات والدمج الذكي'],
  compareSub: [
    'Review exact differences and real session metrics, then apply the Smart Hybrid, keep your latest setup, or switch back.',
    'راجع الفروقات الدقيقة وأرقام اللعب الحقيقية، ثم طبّق الدمج الذكي، أو ابقَ على آخر تعديل، أو ارجع لبروفايلك بضغطة واحدة.',
  ],
  compareLoading: ['Comparing profiles & session telemetry…', 'جاري مقارنة البروفايلات وسجلات اللعب…'],
  compareLeftLabel: ['Your profile', 'بروفايلك المخصّص'],
  compareRightLabel: ['Compared against', 'مقابل تعديل الذكاء'],
  compareActiveBadge: ['Active', 'نشط الآن'],
  compareSharedBadge: ['{0} shared settings preserved identically', 'تم الحفاظ على {0} إعداد مشترك بدون تغيير'],
  compareDiffsHeading: ['Actual differences ({0})', 'الفروقات الفعلية فقط ({0})'],
  compareNoDiffs: ['Both profiles currently have identical effective settings.', 'البروفايلان متطابقان تماماً في الإعدادات الفعلية حالياً.'],
  compareColSetting: ['Setting', 'الإعداد'],
  compareTelemetryRecorded: ['Recorded telemetry ({0} runs)', 'أداء مسجّل ({0} جلسات)'],
  compareTelemetryInferred: ['Session history ({0} runs)', 'من سجل الجلسات ({0} جلسات)'],
  compareNoTelemetry: ['No gameplay session recorded on this profile yet', 'لم تُسجَّل جلسة لعب على هذا البروفايل بعد'],
  compareHybridHeading: ['Smart Hybrid Suggestion (Best of Both)', 'مقترح الدمج الهجين الذكي (أفضل ما في البروفايلين)'],
  compareHybridAlreadyOptimal: [
    'Your active profile already matches the Smart Hybrid optimum between these two profiles!',
    'بروفايلك النشط يطابق بالفعل أفضل دمج هجين بين هذين البروفايلين!',
  ],
  compareApplyHybrid: ['Apply Selected Hybrid ({0})', 'تطبيق الدمج المحدد ({0})'],
  compareApplyAllHybrid: ['Apply Full Hybrid ({0})', 'تطبيق كل الدمج ({0})'],
  compareKeepCurrent: ['Keep Current Settings', 'البقاء على آخر تعديل'],
  compareSwitchToProfile: ['Switch Back to "{0}"', 'الرجوع لبروفايلي "{0}"'],
  compareSwitchedToast: ['Switched active profile to "{0}".', 'تم تفعيل بروفايل "{0}" بنجاح.'],
  compareLighterBadge: ['Lighter', 'أخف'],
  compareCustomBadge: ['Custom', 'مخصّص'],

  // Local Model Manager
  modelHeading: ['Offline Local LLM (Optional)', 'نموذج الذكاء الاصطناعي المحلي (أوفلاين)'],
  modelNotice: [
    'The Deterministic Expert Engine works immediately with 0 downloads. Installing Qwen3 adds natural Arabic/English conversation while keeping 100% offline privacy — and automatically unloads from RAM before gameplay starts.',
    'المحرك الخبير يعمل فوراً بدون أي تنزيل. تنزيل نموذج Qwen3 يضيف محادثة عربية وإنجليزية طبيعية بخصوصية 100% أوفلاين — ويُفرَّغ تلقائياً من الذاكرة قبل بدء اللعبة للحفاظ على كامل الأداء.',
  ],
  modelRecommended: ['Recommended for your PC', 'موصى به لجهازك'],
  modelInstalled: ['Installed', 'مثبّت'],
  modelNotInstalled: ['Not downloaded yet', 'غير منزّل بعد'],
  downloadModelBtn: ['Download ({0} GB)', 'تنزيل النموذج ({0} GB)'],
  downloadingPct: ['Downloading… {0}%', 'جاري التنزيل… {0}%'],
  verifyingGguf: ['Verifying GGUF integrity…', 'جاري التحقق من سلامة الملف…'],
  importGgufBtn: ['Import local .gguf file', 'استيراد ملف .gguf محلي'],
  sidecarStatusLabel: ['Sidecar Engine (llama-server)', 'محرك التشغيل المحلي (llama-server)'],
  sidecarFound: ['Ready (auto-unloads before Play)', 'جاهز (يُفرَّغ تلقائياً قبل اللعب)'],
  sidecarMissing: ['Optional sidecar binary not installed yet — deterministic engine active', 'محرك llama-server الاختياري غير مثبّت بعد — المحرك الخبير المحلي يعمل بكامل دقته'],
  sidecarOptInNote: [
    'Optional: nothing is downloaded automatically unless you explicitly click Download below.',
    'اختياري بالكامل: لا يتم تنزيل أي ملف تلقائياً إلا عند ضغطك على زر التنزيل أدناه.',
  ],
  downloadSidecarBtn: ['Download llama-server (~27 MB · SHA-256)', 'تنزيل محرك llama-server (~27 MB · تحقق SHA-256)'],
  downloadingSidecar: ['Downloading llama-server… {0}%', 'جاري تنزيل محرك llama-server… {0}%'],
  verifyingSidecar: ['Verifying SHA-256 & extracting…', 'جاري التحقق من SHA-256 وفك الضغط…'],
  sidecarDownloadedToast: [
    'llama-server downloaded and verified! Qwen3 local AI is ready.',
    'تم تنزيل محرك llama-server والتحقق منه! النموذج المحلي Qwen3 جاهز الآن.',
  ],
  sidecarRunning: ['Running in RAM', 'يعمل حالياً في الذاكرة'],
  sidecarIdle: ['Idle (0 MB RAM)', 'متوقف (0 MB من الذاكرة)'],
  unloadLlmBtn: ['Unload from RAM', 'تفريغ من الذاكرة'],
  deleteAllDataBtn: ['Delete all Assistant data', 'حذف كل بيانات المساعد'],
  deleteAllConfirm: ['All local sessions, undo snapshots, and audit logs were deleted.', 'تم حذف كل الجلسات المسجلة وسجل التراجع والتدقيق بنجاح.'],
  modelImportedToast: ['Verified & linked local GGUF model.', 'تم التحقق من ملف GGUF وربطه بنجاح.'],
  modelDownloadedToast: ['Model downloaded and verified successfully!', 'تم تنزيل النموذج والتحقق من سلامته بنجاح!'],

  // Setting Explain Popover
  explainBtnTitle: ['Explain this setting with Black Wall AI', 'شرح هذا الإعداد عبر مساعد Black Wall'],
  explainHeading: ['Setting Guide', 'دليل الإعداد'],
  explainWhen: ['When to adjust', 'متى تعدّله؟'],
  explainVendorNvidia: ['NVIDIA RTX only', 'كروت NVIDIA RTX فقط'],
  explainVendorAmd: ['AMD Radeon', 'كروت AMD Radeon'],
  explainVendorIntel: ['Intel Arc', 'كروت Intel Arc'],
  explainVendorAny: ['All GPUs', 'جميع الكروت'],
  metricFps: ['FPS', 'الإطارات'],
  metricVram: ['VRAM', 'VRAM'],
  metricCpu: ['CPU', 'المعالج'],
  metricQuality: ['Visuals', 'الجودة'],
  metricLatency: ['Latency', 'الاستجابة'],
  askAboutSetting: ['Ask Assistant about this', 'اسأل المساعد عن هذا الإعداد'],
}

export function isAr(): boolean {
  return getLanguage() === 'ar'
}

export function aiStr(key: keyof typeof DICT, ...args: (string | number)[]): string {
  const pair = DICT[key]
  const raw = pair ? (isAr() ? pair[1] : pair[0]) : String(key)
  if (!args.length) return raw
  return raw.replace(/\{(\d+)\}/g, (match, i) => {
    const val = args[Number(i)]
    return val == null ? match : String(val)
  })
}

export function aiEsc(key: keyof typeof DICT, ...args: (string | number)[]): string {
  return esc(aiStr(key, ...args))
}

export function goalText(goal: AssistantGoal): string {
  switch (goal) {
    case 'handheld': return aiStr('goalHandheld')
    case 'balanced': return aiStr('goalBalanced')
    case 'max-smoothness': return aiStr('goalSmooth')
    case 'visual-quality': return aiStr('goalQuality')
  }
}

export function verdictText(verdict: string): string {
  switch (verdict.toLowerCase()) {
    case 'fits': return aiStr('verdictFits')
    case 'tight': return aiStr('verdictTight')
    case 'over': return aiStr('verdictOver')
    default: return aiStr('verdictUnknown')
  }
}

export function riskText(risk: AssistantRisk): string {
  switch (risk) {
    case 'safe': return aiStr('riskSafe')
    case 'caution': return aiStr('riskCaution')
    case 'experimental': return aiStr('riskExperimental')
  }
}

export function formatSecs(secs: number): string {
  const s = Math.max(0, Math.floor(secs))
  const m = Math.floor(s / 60)
  const h = Math.floor(m / 60)
  if (h > 0) return `${h}h ${m % 60}m`
  if (m > 0) return `${m}m ${s % 60}s`
  return `${s}s`
}
