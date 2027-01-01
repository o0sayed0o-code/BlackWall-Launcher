/* ==========================================================================
   Black Wall Launcher — Interactive Flagship Website Logic
   ========================================================================== */

(() => {
  let lang = 'en';
  let activeScenario = 'thermal-night';
  let activeArch = 'vision';
  let activeVisionScene = 'day';
  let mods = [];
  let activeCategory = 'all';
  let onlyAuto = false;
  let searchQuery = '';
  let selectedModId = 'vise';

  const PRESETS = {
    'max-fps': {
      vram: '4.3–4.6 of 9.5 GB', pct: 48,
      upscaler: 'FSR / DLSS', mode: 'Performance', sharpness: '0.35', rr: 'Off',
      summary_en: 'Maximum frame rate headroom for 8 GB GPUs & handheld APUs.',
      summary_ar: 'أقصى معدل إطارات لكروت 8 جيجابايت والأجهزة المحمولة.'
    },
    'performance': {
      vram: '5.1–5.4 of 9.5 GB', pct: 57,
      upscaler: 'DLSS / FSR', mode: 'Performance', sharpness: '0.30', rr: 'Auto',
      summary_en: 'Smooth 60+ FPS balance tuned for crisp motion and low frametime spikes.',
      summary_ar: 'توازن سلس لـ 60+ إطار مع تقليل تقطيع الإطارات.'
    },
    'balanced': {
      vram: '6.4–6.8 of 9.5 GB', pct: 71,
      upscaler: 'DLSS / FSR', mode: 'Balanced', sharpness: '0.25', rr: 'Auto',
      summary_en: 'Everyday fidelity & strong frame pacing across RTX and RDNA 2/3 GPUs.',
      summary_ar: 'جودة بصرية متوازنة وثبات عالٍ لكروت RTX وRDNA 2/3.'
    },
    'quality': {
      vram: '8.1–8.6 of 9.5 GB', pct: 89,
      upscaler: 'DLSS / XeSS', mode: 'Quality', sharpness: '0.20', rr: 'On (9.5 GB+)',
      summary_en: 'High visual fidelity with automatic 9.5 GiB Ray Reconstruction VRAM guard.',
      summary_ar: 'أعلى دقة بصرية مع حماية تلقائية لـ Ray Reconstruction عند 9.5 جيجابايت.'
    },
    'custom': {
      vram: '5.1–5.4 of 9.5 GB', pct: 56,
      upscaler: 'AI Tuned', mode: 'Smart Hybrid', sharpness: '0.30', rr: 'Guarded',
      summary_en: 'Custom + Offline AI Tuned hybrid profile verified by Black Wall Validator.',
      summary_ar: 'بروفايل مخصص مدمج مع توصيات المساعد الذكي الأوفلاين.'
    }
  };

  const AI_SCENARIOS = {
    'thermal-night': {
      tag_en: 'NEW in v1.6.0 · Thermal Drift & Night Stutter Relief', tag_ar: 'جديد في v1.6.0 · كاشف الحرارة وتخفيف تقطيع الليل',
      title_en: 'Thermal Drift Suppression + 1-Click Night Relief', title_ar: 'رصد التهدئة الحرارية + توصية تخفيف الليل بضغطة زر',
      metrics: [
        { k: 'Session Drift', v: '17.5 → 14.5 FPS (Same Draws)', cls: 'warn' },
        { k: 'Night Streetlamps', v: '5,420 draws · P99 124 ms', cls: 'warn' },
        { k: 'Engine Verdict', v: 'No Quality Cut · Night Relief Ready', cls: 'ok' }
      ],
      diffs: [
        { key: 'thermal_drift', label_en: 'Draw-Normalized Thermal Check', label_ar: 'كاشف التهدئة الحرارية بالرسم', from: 'False Downgrade', to: 'Quality Protected · Fan / Slow-Charge Tip' },
        { key: 'lighting_quality', label_en: '🌙 Night Stutter Relief', label_ar: '🌙 تخفيف تقطيع الليل', from: 'Medium (Heavy Lamps)', to: 'Low (+15% 1% Low · −15.9 ms P99)' },
        { key: 'vision_ultra_enabled', label_en: '✦✦ Black Wall Vision ULTRA v2', label_ar: '✦✦ Black Wall Vision ULTRA v2', from: 'Unchanged', to: 'Active (~0.4 ms · 0% Night Crush)' }
      ],
      note_en: 'During long 30+ minute handheld sessions, Observer separates gradual thermal soak (same draw calls, lower FPS) from real GPU overload so it never blindly downgrades your sharpness or textures. When nighttime streetlamps spike above 4,800 draws, it recommends 🌙 Night Stutter Relief (lighting_quality → low) first.',
      note_ar: 'أثناء جلسات اللعب الطويلة (+30 دقيقة) على الأجهزة المحمولة، يفصل المراقب التهدئة الحرارية الطبيعية (نفس الـ draws مع هبوط تدريجي في FPS) عن اختناق الكرت الحقيقي فلا يخفض جودتك خطأً، وعند ارتفاع إضاءات الليل فوق 4,800 draw يقترح 🌙 تخفيف تقطيع الليل أولاً مع الحفاظ على الخامات وVision ULTRA.',
      guards_en: ['✓ Zero Blind Downgrades', '✓ 0 B Shader Diff', '✓ Preserves ★ Favorite', '✓ 100% Offline'],
      guards_ar: ['✓ منع التخفيض الأعمى للجودة', '✓ 0 بايت فرق في الشيدرز', '✓ يحمي التعديل المفضّل ★', '✓ أوفلاين 100%']
    },
    'favorite-anchor': {
      tag_en: 'NEW in v1.5.0 · ★ Favorite Baseline & Trial Mode', tag_ar: 'جديد في v1.5.0 · التعديل المفضّل ★ ووضع التجربة',
      title_en: '★ Favorite Anchor + Inline Comparison (Zero Nagging)', title_ar: 'تثبيت التعديل المفضّل ★ + مقارنة فورية بدون إزعاج',
      metrics: [
        { k: '★ Favorite Baseline', v: '37.41 s Boot · 11.0 1% Low', cls: 'ok' },
        { k: 'Free RAM (Cleaner)', v: '6,030 MB · 0 Skips', cls: 'ok' },
        { k: 'Active Verdict', v: 'Preference Kept · Alert on Hazards', cls: 'ok' }
      ],
      diffs: [
        { key: 'favorite_anchor', label_en: '★ Favorite Baseline (Local Only)', label_ar: '★ التعديل المفضّل (محلي بالكامل)', from: 'Unpinned', to: 'Pinned · ★ Best Recorded' },
        { key: 'trial_compare', label_en: '⇄ Compare ★ Favorite vs AI', label_ar: '⇄ مقارنة ★ المفضّل مقابل AI', from: 'Guesswork', to: '3-Column Table + Keep / Try' },
        { key: 'dismiss_learning', label_en: 'Dismiss / Restore Memory', label_ar: 'تعلّم من الإغلاق أو الاستعادة', from: 'Repeats Nag', to: 'Silent Until Real Hazard (VRAM ≥ 92%)' }
      ],
      note_en: 'Pin your sharpest real-world configuration as ★ Favorite. Future AI tweaks are labeled "🧪 Experimental Trial", offer an inline 3-column comparison, remember both Restore ★ Favorite and Dismiss so they never nag you, and still wake up immediately on real hazards (VRAM ≥ 92%, OOM, or crashes).',
      note_ar: 'ثبّت أفضل إعداد مجرّب لديك كـ ★ التعديل المفضّل. أي اقتراح لاحق يظهر بشارة «🧪 تعديل تجريبي» مع جدول مقارنة مباشر من 3 أعمدة، ويتعلّم من زر الاستعادة أو الإغلاق ليحترم اختيارك بدون إزعاج مع بقائه متيقّظاً لأي خطر حقيقي (VRAM ≥ 92% أو كراش).',
      guards_en: ['✓ Local-Only favorite.json', '✓ Wait-for-New-Session Guard', '✓ Zero-Cost Tweaks Protected', '✓ Active Hazard Wakeup'],
      guards_ar: ['✓ ملف favorite.json محلي لكل مستخدم', '✓ منع التصعيد قبل جلسة جديدة', '✓ حماية التعديلات صفرية التكلفة', '✓ تنبيه فوري عند المخاطر الحقيقية']
    },
    'rtx-vram': {
      tag_en: 'NVIDIA RTX 4060 · 8 GB VRAM', tag_ar: 'NVIDIA RTX 4060 · ذاكرة 8 GB',
      title_en: 'WDDM VRAM Eviction Thrash Detected', title_ar: 'رصد طرد ذاكرة VRAM (WDDM Eviction)',
      metrics: [
        { k: 'Observed Spill', v: 'MOVED OUT 612 MiB', cls: 'warn' },
        { k: '99% Frametime', v: '38.4 ms → 14.2 ms', cls: 'ok' },
        { k: 'Engine Verdict', v: '3 Safe Fixes · 0 Risks', cls: 'ok' }
      ],
      diffs: [
        { key: 'vramRefusalPark', label_en: 'VRAM Spill Guard (8–12 GB)', label_ar: 'حماية طرد VRAM', from: 'Off', to: 'On (256 MiB Reserve)' },
        { key: 'ray_reconstruction', label_en: 'DLSS Ray Reconstruction', label_ar: 'إعادة بناء الأشعة RR', from: 'Forced', to: 'Auto (9.5 GiB Deferral)' },
        { key: 'texture_detail', label_en: 'Texture Detail', label_ar: 'دقة الخامات', from: 'Ultra', to: 'High (-1.1 GB VRAM)' }
      ],
      note_en: 'Observer parsed "card memory: MOVED OUT 612 MiB" from your last play session. Deterministic Engine proposes enabling VRAM Spill Guard and deferring RR below 9.5 GiB, saving cleanly into the isolated "AI Tuned" profile with 1-click Undo.',
      note_ar: 'رصد المراقب سطر "card memory: MOVED OUT 612 MiB" من آخر جلسة لعب. يقترح المحرك الحتمي تفعيل حماية طرد VRAM وتأجيل Ray Reconstruction تحت 9.5 جيجابايت مع الحفظ في بروفايل "AI Tuned" المستقل وإمكانية Undo بضغطة واحدة.',
      guards_en: ['✓ Vendor Gate: NVIDIA Verified', '✓ Zero Hallucination (engine.rs)', '✓ Custom Profile Untouched', '✓ Qwen3 Unloaded Before Play (0 MB)'],
      guards_ar: ['✓ فحص العتاد: NVIDIA موثّق', '✓ صفر هلوسة (engine.rs)', '✓ بروفايلك الخاص محفوظ', '✓ تفريغ Qwen3 قبل اللعب (0 MB)']
    },
    'legion-amd': {
      tag_en: 'AMD Ryzen Z1 Extreme · Radeon 780M', tag_ar: 'AMD Ryzen Z1 Extreme · Radeon 780M',
      title_en: 'Handheld Pacing & Mod Startup Spike', title_ar: 'تقطيع بداية التشغيل وثبات الإطارات',
      metrics: [
        { k: 'ViceHook.log', v: 'Startup Spike Classified', cls: 'warn' },
        { k: 'Shader Prep', v: 'RAM Guard (6 Workers)', cls: 'ok' },
        { k: 'AMD Path', v: 'Stable v0.9.2 Intact', cls: 'ok' }
      ],
      diffs: [
        { key: 'rrForceOn', label_en: 'NVIDIA-Only Switches', label_ar: 'خيارات NVIDIA الحصرية', from: 'Blocked', to: 'Safely Disabled on AMD' },
        { key: 'upscaler_mode', label_en: 'FSR Upscaling Mode', label_ar: 'وضع FSR لرفع الدقة', from: 'Quality', to: 'Performance (1280×800)' },
        { key: 'prepareRamGuard', label_en: 'Prepare Shaders RAM Guard', label_ar: 'حماية الرام لتحضير الشيدرز', from: 'Default', to: 'Active (Zero OOM)' }
      ],
      note_en: 'Full ViceHook.log scan separated one-time mod initialization from gameplay frame pacing. Validator automatically blocks NVIDIA-only overrides on AMD Radeon 780M and tunes FSR + RAM Guard without touching stable AMD shaders.',
      note_ar: 'فحص سجل ViceHook بالكامل وفصل تقطيع تهيئة المودات الأولي عن أداء اللعب الفعلي. يمنع المدقّق تلقائياً أي خيار خاص بـ NVIDIA على كرت AMD Radeon 780M ويضبط FSR وحماية الرام مع بقاء مسار AMD المستقر بلا تغيير.',
      guards_en: ['✓ Vendor Gate: AMD Protected', '✓ 0-Byte Shader Diff', '✓ Anti-Oscillation Hysteresis', '✓ 100% Offline'],
      guards_ar: ['✓ حماية عتاد AMD تلقائية', '✓ 0 بايت فرق في الشيدرز', '✓ منع التذبذب Hysteresis', '✓ أوفلاين 100%']
    },
    'hybrid-merge': {
      tag_en: 'Profile Comparison · Smart Hybrid', tag_ar: 'مقارنة البروفايلات · دمج هجين ذكي',
      title_en: 'Custom Profile vs. AI Tuned Side-by-Side', title_ar: 'مقارنة تعديلك الخاص مع AI Tuned جنباً إلى جنب',
      metrics: [
        { k: 'Custom Avg', v: '46.2 FPS (21 hitches)', cls: 'warn' },
        { k: 'AI Tuned Avg', v: '57.8 FPS (2 hitches)', cls: 'ok' },
        { k: 'Diff Count', v: '4 Key Differences', cls: 'ok' }
      ],
      diffs: [
        { key: 'crowd_density', label_en: 'Crowd Density', label_ar: 'كثافة المشاة', from: '100% (Custom)', to: '65% (AI Tuned)' },
        { key: 'shadow_distance', label_en: 'Shadow Distance', label_ar: 'مدى الظلال', from: 'High (Custom)', to: 'Medium (AI Tuned)' },
        { key: 'frame_pacing', label_en: 'Smooth Frame Pacing', label_ar: 'تنعيم وتيرة الإطارات', from: 'Off (Custom)', to: 'On (AI Tuned)' }
      ],
      note_en: 'Pick exactly which settings to keep from your Custom profile and which to adopt from AI Tuned via per-row checkboxes, preview the telemetry impact, and apply or rollback at any time.',
      note_ar: 'اختر بدقة الإعدادات التي تحتفظ بها من بروفايلك الخاص والتي تعتمدها من AI Tuned عبر خانات اختيار فردية مع عرض نتائج الـ FPS والتقطيع الحقيقية وإمكانية التراجع بأي لحظة.',
      guards_en: ['✓ Side-by-Side Real Telemetry', '✓ Per-Setting Checkboxes', '✓ Instant 1-Click Undo', '✓ Zero Guesswork'],
      guards_ar: ['✓ مقارنة بقياسات حقيقية', '✓ اختيار فردي لكل إعداد', '✓ تراجع فوري Undo', '✓ صفر تخمين']
    },
    'mod-conflicts': {
      tag_en: 'Grounded 49-Mod Tooling', tag_ar: 'فحص موثّق لكتالوج 49 مود',
      title_en: 'Loader & Proxy Conflict Audit', title_ar: 'فحص تعارض المحمّلات وملفات الوكيل',
      metrics: [
        { k: 'Catalog Indexed', v: '49 Live-Verified Mods', cls: 'ok' },
        { k: 'Loader Check', v: 'VISE v1.2.1 Active', cls: 'ok' },
        { k: 'Conflict Alert', v: 'VISE ↔ VIper Blocked', cls: 'warn' }
      ],
      diffs: [
        { key: 'vise', label_en: 'VISE v1.2.1 (SHA-256 Pinned)', label_ar: 'VISE v1.2.1 (تحقق SHA-256)', from: 'xinput1_4.dll', to: 'Verified + Toggleable' },
        { key: 'viper', label_en: 'VIper Framework', label_ar: 'إطار VIper', from: 'Proxy Overlap', to: 'Conflict Warned Before Install' },
        { key: 'pandamart', label_en: 'PandaMart (~284 MB)', label_ar: 'مود PandaMart (~284 MB)', from: 'Needs VISE', to: '1-Click Streamed Install Ready' }
      ],
      note_en: 'Both deterministic chat commands and optional Qwen3 tool calls read directly from Black Wall’s 49-mod catalog—explaining exact contents, hotkeys, missing loaders, and proxy conflicts with zero invented URLs.',
      note_ar: 'تقرأ أوامر المحادثة الحتمية ونموذج Qwen3 الاختياري مباشرة من بيانات الكتالوج الـ 49 الموثّقة — فتشرح محتويات كل مود واختصاراته والمتطلبات وتمنع تعارضات المحمّلات بدون أي روابط مخترعة.',
      guards_en: ['✓ Backed by catalog_data.rs', '✓ SHA-256 Verified VISE 1.2.1', '✓ Configs Preserved on Update', '✓ Transactional Rollback'],
      guards_ar: ['✓ مبني على catalog_data.rs', '✓ تحقق SHA-256 لـ VISE 1.2.1', '✓ حفظ إعداداتك عند التحديث', '✓ استعادة Rollback آمنة']
    }
  };

  const ARCH_PANELS = {
    vision: [
      {
        h_en: 'Native D3D12 Pre-UI Optical Pipeline', h_ar: 'محرك بصري أصلي بـ Direct3D 12 قبل الواجهة',
        p_en: 'Runs inside the native D3D12 post-present chain strictly before HUD/UI composition and Frame Generation—so menus, radar, and subtitles stay 100% crisp with 0 bytes changed in game shaders.',
        p_ar: 'يعمل مباشرة داخل مسار D3D12 الأصلي قبل رسم الواجهة والـ HUD وقبل Frame Generation — فتبقى القوائم والخطوط والخريطة نقية 100% مع 0 بايت فرق في شيدرز اللعبة.'
      },
      {
        h_en: 'Vision v2 + ULTRA v2 (Fast 9-Tap Pyramid)', h_ar: 'Vision v2 + ULTRA v2 (هرم بصري سريع 9-Tap)',
        p_en: 'Two independent ON/OFF tiers (both OFF by default). ULTRA v2 combines variance-aware lens clarity, daylight-only dehaze, zero night black-crush, 90% skin lock, and 6-band spectral color at ~0.4 ms.',
        p_ar: 'مستويان مستقلان (كلاهما مطفأ افتراضياً). يجمع ULTRA v2 بين نقاوة عدسة تحمي العشب من التخشين، وإزالة ضباب النهار فقط، وصفر سحق للظلام ليلاً، وحماية 90% للون البشرة بتكلفة ~0.4 ملّي ثانية فقط.'
      },
      {
        h_en: 'Live F10 Split-Screen & Night Relief', h_ar: 'شاشة مقارنة حية F10 وتخفيف تقطيع الليل',
        p_en: 'Compare Original | Active or Vision | ULTRA live in-game via F10 with full SDR BT.709 & HDR10 BT.2020 PQ support, plus a 1-click 🌙 Night Stutter Relief switch (+15% 1% Low, −15.9 ms P99).',
        p_ar: 'قارن مباشرة داخل اللعبة عبر F10 بين الأصل والمحرك النشط أو بين Vision وULTRA بدعم SDR وHDR10 PQ كامل، مع مفتاح 🌙 تخفيف تقطيع الليل بضغطة واحدة.'
      }
    ],
    shaders: [
      {
        h_en: 'Smart BLAKE3 Skip & Quick Launch (Drawn)', h_ar: 'تخطّي BLAKE3 الذكي والإقلاع السريع (Drawn)',
        p_en: 'Re-scans warm caches in 1.8 s and defers unvisited depth-only pipelines (preloadNoDepthMode = drawn), cutting Boot → render phases from 87.6–92.1 s down to 37.41 s (2.4× faster).',
        p_ar: 'يعيد فحص الكاش الدافئ خلال 1.8 ثانية ويؤجّل البايبلاينز غير المرسومة (drawn)، مما يقلّص إجمالي الإقلاع من 87.6–92.1 ثانية إلى 37.41 ثانية (أسرع 2.4×).'
      },
      {
        h_en: 'Pre-Warm + Parallel PSO Deserialization', h_ar: 'تسخين الكاش المسبق + فك التشفير المتوازي',
        p_en: 'Warms cache blobs asynchronously into Windows page cache before Play and deserializes PSOs across parallel threads—slashing render phases hold from 12.8 s to 0.167 s (74× faster).',
        p_ar: 'يسخّن ملفات الكاش في خلفية ويندوز قبل اللعب ويفكّ بايبلاينز D3D12 بالتوازي — ليخفض توقّف render phases من 12.8 ثانية إلى 0.167 ثانية (أسرع 74×).'
      },
      {
        h_en: 'Background App Cleaner + OneDrive Guard', h_ar: 'منظّف الخلفية + حماية OneDrive الصارمة',
        p_en: 'Opt-in pre-launch RAM cleaner frees up to 6,030 MB (0 preload skips) with silent/confirm modes, auto-relaunch on exit, and immutable OneDrive / Cloud Files protection (zero 0xC0000006 crashes).',
        p_ar: 'منظّف اختياري قبل اللعب يحرّر حتى 6,030 MB رام (0 تخطّيات) مع إعادة فتح تلقائية بعد اللعب وحماية مطلقة لخدمات ويندوز وOneDrive لمنع كراش 0xC0000006.'
      }
    ],
    nvidia: [
      {
        h_en: '9.5 GiB Ray Reconstruction + Model E + ≥ 32 Jitter', h_ar: 'حماية Ray Reconstruction + Model E + ≥ 32 Jitter',
        p_en: 'Defers DLSS Ray Reconstruction on 8–10 GB NVIDIA RTX cards with 15 s hysteresis hold, upgrades jitter phase count to ≥ 32, and selects Model E from Balanced up (plus Force On override).',
        p_ar: 'يؤجّل DLSS Ray Reconstruction تلقائياً على كروت 8–10 GB بثبات 15 ثانية، ويرقّي Jitter إلى ≥ 32 ويعتمد Model E من Balanced فأعلى لتقليل التشويش والـ ghosting.'
      },
      {
        h_en: 'Profile-Aware DXCache & Streamline Cleanup', h_ar: 'كاش DXCache لكل بروفايل وتحرير Streamline الفوري',
        p_en: 'Separates driver PSO caches per console/graphics profile (dx_cache_<console>_<graphics>), calls slFreeResources on DLSS-G disable, and offers opt-in LARP_FG_AHEAD=1 pre-allocation.',
        p_ar: 'يفصل كاش السائق حسب كل بروفايل لمنع إبطال الكاش عند التبديل، ويستدعي slFreeResources فور إيقاف DLSS-G مع خيار التهيئة المسبقة.'
      },
      {
        h_en: 'WDDM Eviction Guard & Compact Heaps', h_ar: 'حماية طرد VRAM والـ Heaps المدمجة',
        p_en: 'Logs dedicated-GPU WDDM spills ("card memory: MOVED OUT") and adds opt-in 256 MiB recovery reserve + compact 32 MiB buffer heaps for 8–12 GB cards.',
        p_ar: 'يرصد طرد ذاكرة الكرت في ويندوز ويوفّر خيار حجز 256 MiB للطوارئ مع تقليص حجم الـ heaps إلى 32 MiB لكروت 8–12 GB.'
      }
    ],
    amd: [
      {
        h_en: 'Crisp Classic AMD + UMA VRAM Recognition', h_ar: 'مسار AMD النقي + قراءة ميزانية UMA الحقيقية',
        p_en: 'Suppresses over-aggressive Series S -1.5 negative mip bias on AMD and recognizes real observed DXGI UMA VRAM budgets (e.g. 9.76 GB on Legion Go / ROG Ally) with zero false 6 GB warnings.',
        p_ar: 'يوقف تحيّز mip السلبي (-1.5) على Series S للحفاظ على نقاوة الخامات على AMD، ويقرأ ميزانية UMA الحقيقية (مثل 9.76 GB على Legion Go) بلا تحذيرات 6 GB خاطئة.'
      },
      {
        h_en: 'Prepare Shaders RAM Guard (Default On)', h_ar: 'حماية الرام أثناء تحضير الشيدرز (افتراضي)',
        p_en: 'Caps shader preparation worker threads on <= 24 GB RAM systems (4 on <= 12 GB, 6 on <= 16 GB, 8 on <= 24 GB) to prevent Windows commit OOM crashes.',
        p_ar: 'يحدّ عدد خيوط تحضير الشيدرز على أنظمة <= 24 GB رام لمنع انهيار الذاكرة دون التأثير على ناتج الشيدرز أو الكاش.'
      },
      {
        h_en: 'Zero-Touch Shader & Cache Parity', h_ar: 'توافق كامل 100% للشيدرز والكاش',
        p_en: '0 bytes diff across shader translation and replacement DXIL files; SHADER_PACK_SHA256 is verified automatically on every release build.',
        p_ar: 'فرق 0 بايت في الشيدرز والكاش مع تحقق آلي من SHADER_PACK_SHA256 في كل إصدار رسمي.'
      }
    ],
    xess: [
      {
        h_en: 'Intel XeSS FG / XeMFG SDK Fix', h_ar: 'توافق Intel XeSS FG / XeMFG لكل الكروت',
        p_en: 'Treats positive Intel XeSS SDK warning codes (>= 0) as success so opt-in XeSS Frame Generation runs cleanly across NVIDIA, AMD, and Intel Arc.',
        p_ar: 'يعالج رموز التحذير الإيجابية في مكتبة XeSS SDK لتعمل ميزة XeSS FG / XeMFG بثبات على NVIDIA وAMD وIntel Arc.'
      },
      {
        h_en: 'Native DualSense & SDL3 Switching', h_ar: 'دعم DualSense الأصلي وتبديل SDL3',
        p_en: 'Full Xbox & PlayStation controller support with adaptive triggers, PadLights RGB, per-action key remapping, and instant Native/SDL3 switching.',
        p_ar: 'دعم كامل لأذرع Xbox وPlayStation مع الزناد التكيّفي وإضاءة PadLights وتبديل فوري بين الوضع الأصلي وSDL3.'
      },
      {
        h_en: 'HDR10, First-Person & Live Overlays', h_ar: 'معايرة HDR10 والمنظور الأول والـ Overlays',
        p_en: '4-slider HDR10 calibration, F7 First-Person camera (70°–120° FOV), F9 frame-time hitch graph, F10 in-game settings menu, and per-display memory.',
        p_ar: 'معايرة HDR10 دقيقة، كاميرا منظور أول (F7)، ومخطط الإطارات والتقطيع (F9) وقائمة الإعدادات داخل اللعب (F10).'
      }
    ],
    privacy: [
      {
        h_en: 'Zero Leaked Local Build Paths', h_ar: 'صفر مسارات شخصية داخل التنفيذيات',
        p_en: 'Release executables are compiled with --remap-path-prefix and /PDBALTPATH:%_PDB% and audited for 0 ASCII & 0 UTF-16 host path leaks.',
        p_ar: 'تُبنى الملفات التنفيذية مع تصفية كاملة لمسارات جهاز البناء وتدقيق ثنائي يثبت 0 تسريبات ASCII وUTF-16.'
      },
      {
        h_en: '100% Isolated Data & Portable Mode', h_ar: 'عزل تام للبيانات ووضع محمول بدون تثبيت',
        p_en: 'Never reads or writes other launchers’ folders. Stores config in %APPDATA%\\app.blackwall.launcher or beside the exe with blackwall-portable.txt.',
        p_ar: 'لا يلمس ملفات أي مشغّل آخر؛ يحفظ إعدادات كل مستخدم بمعزل تام مع دعم التشغيل المحمول الكامل بدون تثبيت.'
      },
      {
        h_en: 'Opt-In Everything & SHA-256 Pinned', h_ar: 'تنزيلات اختيارية 100% وتحقق SHA-256',
        p_en: 'Zero telemetry, zero API keys, zero automatic downloads of Qwen3 GGUF, llama-server, VISE, or catalog mods. Every package verified via SHA256SUMS.txt.',
        p_ar: 'صفر تتبّع وصفر مفاتيح API وصفر تنزيلات تلقائية لأي نموذج ذكاء أو مود، مع بصمات SHA-256 موثّقة لكل إصدار.'
      }
    ]
  };

  const CAT_LABELS = {
    all: { en: 'All Mods', ar: 'الكل' },
    loaders: { en: 'Loaders', ar: 'المحمّلات' },
    trainers: { en: 'Trainers', ar: 'الترينرز' },
    pc_fixes: { en: 'PC Fixes & QoL', ar: 'إصلاحات الحاسوب' },
    phone: { en: 'Phone Apps', ar: 'تطبيقات الهاتف' },
    fun: { en: 'World & Fun', ar: 'العالم والمتعة' },
    multiplayer: { en: 'Multiplayer', ar: 'اللعب الجماعي' }
  };

  const CAT_ORDER = ['loaders', 'trainers', 'pc_fixes', 'phone', 'fun', 'multiplayer'];

  function esc(s) {
    return String(s ?? '')
      .replace(/&/g, '&amp;').replace(/</g, '&lt;')
      .replace(/>/g, '&gt;').replace(/"/g, '&quot;');
  }

  function applyStaticLang() {
    document.documentElement.lang = lang;
    document.documentElement.dir = lang === 'ar' ? 'rtl' : 'ltr';
    const langBtn = document.getElementById('lang-toggle');
    if (langBtn) langBtn.textContent = lang === 'ar' ? 'English' : 'العربية';
    document.querySelectorAll('[data-en][data-ar]').forEach(el => {
      el.textContent = el.dataset[lang];
    });
    const search = document.getElementById('cat-search');
    if (search) {
      search.placeholder = lang === 'ar'
        ? 'ابحث بين 49 موداً بالعربية أو الإنجليزية (مثل: VISE, Kerosene, PandaMart)...'
        : 'Search 49 mods in English or Arabic (e.g., VISE, Kerosene, PandaMart)...';
    }
    renderVisionScene();
    renderPreset(document.querySelector('.skew-btn.active')?.dataset.preset || 'performance');
    renderAiScenario();
    renderArchPanel();
    renderCatalog();
  }

  /* 0. Interactive Black Wall Vision ULTRA Before | After Slider */
  const VISION_SCENES = {
    day: {
      before: 'vision-day-before.jpg',
      after: 'vision-day-ultra.jpg',
      caption_en: 'Daylight Tropical Water & Natural Foliage — Drag the divider to compare Original vs. ✦✦ Vision ULTRA v2 (Paradise Crystal · ~0.4 ms · 0 B shader diff).',
      caption_ar: 'المياه الاستوائية والطبيعة نهاراً — اسحب الخط للمقارنة الحية بين الأصل و✦✦ Vision ULTRA v2 (Paradise Crystal · تكلفة ~0.4 ms · 0 بايت فرق شيدرز).'
    },
    night: {
      before: 'vision-night-before.jpg',
      after: 'vision-night-ultra.jpg',
      caption_en: 'Nighttime Streets & Neon Reflections — Zero black-crush shadows, preserved skin tones, and +15% smoother 1% Low with 🌙 Night Stutter Relief.',
      caption_ar: 'شوارع الليل وانعكاسات النيون — صفر سحق للظلام، ألوان بشرة طبيعية محفوظة 90%، وثبات أعلى بـ +15% مع 🌙 تخفيف تقطيع الليل.'
    }
  };

  function setVisionSplit(pct) {
    const clamped = Math.max(0, Math.min(100, Number(pct)));
    const stage = document.getElementById('vision-stage');
    const range = document.getElementById('vision-range');
    if (stage) stage.style.setProperty('--pos', `${clamped}%`);
    if (range) range.value = String(Math.round(clamped));
  }

  function renderVisionScene() {
    const s = VISION_SCENES[activeVisionScene] || VISION_SCENES.day;
    const beforeImg = document.getElementById('vision-before-img');
    const afterImg = document.getElementById('vision-after-img');
    const cap = document.getElementById('vision-caption');
    if (beforeImg) beforeImg.src = s.before;
    if (afterImg) afterImg.src = s.after;
    if (cap) cap.textContent = lang === 'ar' ? s.caption_ar : s.caption_en;
    document.querySelectorAll('.vision-tab').forEach(btn => {
      btn.setAttribute('aria-selected', String(btn.dataset.scene === activeVisionScene));
    });
  }

  document.querySelectorAll('.vision-tab').forEach(btn => {
    btn.addEventListener('click', () => {
      activeVisionScene = btn.dataset.scene;
      renderVisionScene();
    });
  });

  const visionRange = document.getElementById('vision-range');
  if (visionRange) {
    visionRange.addEventListener('input', e => setVisionSplit(e.target.value));
  }
  document.querySelectorAll('.vision-mini-btn[data-pos]').forEach(btn => {
    btn.addEventListener('click', () => setVisionSplit(btn.dataset.pos));
  });
  const peekBtn = document.getElementById('vision-peek-orig');
  if (peekBtn) {
    let savedPos = 50;
    const startPeek = () => {
      savedPos = Number(document.getElementById('vision-range')?.value || 50);
      setVisionSplit(100);
    };
    const endPeek = () => setVisionSplit(savedPos);
    peekBtn.addEventListener('pointerdown', startPeek);
    peekBtn.addEventListener('pointerup', endPeek);
    peekBtn.addEventListener('pointerleave', endPeek);
  }

  /* 1. Theme switcher */
  document.querySelectorAll('.theme-dot').forEach(btn => {
    btn.addEventListener('click', () => {
      const theme = btn.dataset.theme;
      document.documentElement.dataset.theme = theme;
      document.querySelectorAll('.theme-dot').forEach(b => b.setAttribute('aria-pressed', String(b === btn)));
    });
  });

  /* 2. Language switcher */
  document.getElementById('lang-toggle')?.addEventListener('click', () => {
    lang = lang === 'en' ? 'ar' : 'en';
    applyStaticLang();
  });

  /* 3. Interactive Hero Mockup Quality Presets */
  function renderPreset(id) {
    const p = PRESETS[id] || PRESETS.performance;
    document.querySelectorAll('.skew-btn').forEach(b => b.classList.toggle('active', b.dataset.preset === id));
    const vramEl = document.getElementById('m-vram-txt');
    const barEl = document.getElementById('m-vram-fill');
    const upEl = document.getElementById('m-upscaler');
    const modeEl = document.getElementById('m-mode');
    const sharpEl = document.getElementById('m-sharp');
    const rrEl = document.getElementById('m-rr');
    const noteEl = document.getElementById('m-preset-note');
    if (vramEl) vramEl.textContent = p.vram;
    if (barEl) barEl.style.width = `${p.pct}%`;
    if (upEl) upEl.textContent = p.upscaler;
    if (modeEl) modeEl.textContent = p.mode;
    if (sharpEl) sharpEl.textContent = p.sharpness;
    if (rrEl) rrEl.textContent = p.rr;
    if (noteEl) noteEl.textContent = lang === 'ar' ? p.summary_ar : p.summary_en;
  }
  document.querySelectorAll('.skew-btn').forEach(btn => {
    btn.addEventListener('click', () => renderPreset(btn.dataset.preset));
  });

  /* 4. Interactive Offline AI Simulator */
  function renderAiScenario() {
    const s = AI_SCENARIOS[activeScenario];
    if (!s) return;
    document.querySelectorAll('.ai-scenario-btn').forEach(b => {
      b.setAttribute('aria-selected', String(b.dataset.scenario === activeScenario));
    });
    const host = document.getElementById('ai-console-body');
    const titleEl = document.getElementById('ai-console-title');
    if (titleEl) titleEl.textContent = lang === 'ar' ? s.title_ar : s.title_en;
    if (!host) return;
    const metricsHtml = s.metrics.map(m =>
      `<div class="ai-metric ${m.cls}"><span>${esc(m.k)}:</span> <strong>${esc(m.v)}</strong></div>`
    ).join('');
    const diffsHtml = s.diffs.map(d => `
      <div class="ai-diff">
        <div><strong>${esc(lang === 'ar' ? d.label_ar : d.label_en)}</strong> <code>${esc(d.key)}</code></div>
        <div class="ai-change"><span class="ai-from">${esc(d.from)}</span> <span>→</span> <span class="ai-to">${esc(d.to)}</span></div>
      </div>`).join('');
    const guards = (lang === 'ar' ? s.guards_ar : s.guards_en).map(g => `<span>${esc(g)}</span>`).join('');
    host.innerHTML = `
      <div class="ai-metrics">${metricsHtml}</div>
      <div class="ai-diff-list">${diffsHtml}</div>
      <div class="ai-note">${esc(lang === 'ar' ? s.note_ar : s.note_en)}</div>
      <div class="ai-guards">${guards}</div>`;
  }
  document.querySelectorAll('.ai-scenario-btn').forEach(btn => {
    btn.addEventListener('click', () => {
      activeScenario = btn.dataset.scenario;
      renderAiScenario();
    });
  });

  /* 5. Architecture Tabs */
  function renderArchPanel() {
    const items = ARCH_PANELS[activeArch] || ARCH_PANELS.nvidia;
    document.querySelectorAll('.arch-tab').forEach(t => {
      t.setAttribute('aria-selected', String(t.dataset.arch === activeArch));
    });
    const host = document.getElementById('arch-panel');
    if (!host) return;
    host.innerHTML = items.map(it => `
      <div class="arch-card">
        <h3>${esc(lang === 'ar' ? it.h_ar : it.h_en)}</h3>
        <p>${esc(lang === 'ar' ? it.p_ar : it.p_en)}</p>
      </div>`).join('');
  }
  document.querySelectorAll('.arch-tab').forEach(tab => {
    tab.addEventListener('click', () => {
      activeArch = tab.dataset.arch;
      renderArchPanel();
    });
  });

  /* 6. Real Live Interactive 49-Mod Catalog Browser */
  function renderCatalogPills() {
    const pillsEl = document.getElementById('cat-pills');
    if (!pillsEl) return;
    const counts = { all: mods.length };
    for (const m of mods) counts[m.category] = (counts[m.category] || 0) + 1;
    const keys = ['all', ...CAT_ORDER];
    pillsEl.innerHTML = keys.map(k => {
      const lbl = lang === 'ar' ? CAT_LABELS[k].ar : CAT_LABELS[k].en;
      return `<button type="button" class="cat-pill" data-cat="${k}" aria-pressed="${activeCategory === k}">${esc(lbl)} (${counts[k] || 0})</button>`;
    }).join('');
    pillsEl.querySelectorAll('.cat-pill').forEach(btn => {
      btn.addEventListener('click', () => {
        activeCategory = btn.dataset.cat;
        renderCatalog();
      });
    });
  }

  function filteredMods() {
    const q = searchQuery.trim().toLowerCase();
    return mods.filter(m => {
      if (activeCategory !== 'all' && m.category !== activeCategory) return false;
      if (onlyAuto && m.mode === 'manual') return false;
      if (!q) return true;
      return [m.name, m.author, m.repo, m.summary_en, m.summary_ar, m.details_en, m.details_ar, m.hotkeys]
        .some(v => String(v || '').toLowerCase().includes(q));
    });
  }

  function modeBadge(mode) {
    if (mode === 'vise') return `<span class="mode-tag vise">${lang === 'ar' ? 'VISE SHA-256' : 'VISE SHA-256'}</span>`;
    if (mode === 'auto') return `<span class="mode-tag auto">${lang === 'ar' ? 'بضغطة واحدة' : '1-Click'}</span>`;
    return `<span class="mode-tag">${lang === 'ar' ? 'إصدار رسمي' : 'Official'}</span>`;
  }

  function renderModDetail(mod) {
    const host = document.getElementById('mod-detail');
    if (!host) return;
    if (!mod) {
      host.innerHTML = `<p class="mod-detail-desc">${lang === 'ar' ? 'لا توجد نتائج مطابقة لبحثك.' : 'No mods match your current filter.'}</p>`;
      return;
    }
    const includes = (lang === 'ar' ? mod.includes_ar : mod.includes_en) || [];
    const catLbl = CAT_LABELS[mod.category] ? CAT_LABELS[mod.category][lang] : mod.category;
    const reqTxt = (mod.requires && mod.requires.length) ? mod.requires.join(', ') : (lang === 'ar' ? 'لا يوجد (مستقل)' : 'None (Standalone)');
    const confTxt = (mod.conflicts && mod.conflicts.length) ? mod.conflicts.join(', ') : (lang === 'ar' ? 'لا يوجد' : 'None known');
    const note = lang === 'ar' ? mod.notes_ar : mod.notes_en;

    host.innerHTML = `
      <div class="mod-detail-head">
        <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;margin-bottom:6px;">
          <h3>${esc(mod.name)}</h3>
          ${modeBadge(mod.mode)}
        </div>
        <div class="mod-detail-meta">
          <span>${esc(mod.author)}</span> · <span>${esc(mod.repo)}</span> · <span>${esc(mod.tag)}</span>
        </div>
      </div>
      <p class="mod-detail-desc">${esc(lang === 'ar' ? mod.details_ar : mod.details_en)}</p>
      <div class="mod-includes">
        <h4>${lang === 'ar' ? 'ماذا يحتوي المود' : "What's Included"}</h4>
        <ul>${includes.map(item => `<li>${esc(item)}</li>`).join('')}</ul>
      </div>
      <div class="spec-grid">
        <div class="spec-cell"><small>${lang === 'ar' ? 'التصنيف' : 'Category'}</small><strong>${esc(catLbl)}</strong></div>
        <div class="spec-cell"><small>${lang === 'ar' ? 'الحجم التقريبي' : 'Approx. Size'}</small><strong>${esc(mod.size || '—')}</strong></div>
        <div class="spec-cell"><small>${lang === 'ar' ? 'الاختصارات' : 'Hotkeys'}</small><strong>${esc(mod.hotkeys || '—')}</strong></div>
        <div class="spec-cell"><small>${lang === 'ar' ? 'المتطلبات' : 'Requires'}</small><strong>${esc(reqTxt)}</strong></div>
        <div class="spec-cell"><small>${lang === 'ar' ? 'التعارضات' : 'Conflicts'}</small><strong>${esc(confTxt)}</strong></div>
        <div class="spec-cell"><small>${lang === 'ar' ? 'التأثير على الأداء' : 'Perf Impact'}</small><strong>${esc(mod.perf || 'low')}</strong></div>
      </div>
      ${note ? `<div class="mod-note-box">${esc(note)}</div>` : ''}
      <div style="display:flex;gap:10px;flex-wrap:wrap;">
        <a class="btn primary sm" href="#download">${lang === 'ar' ? 'ثبّت عبر Black Wall' : 'Install via Black Wall'}</a>
        <a class="btn sm" href="${esc(mod.url)}" target="_blank" rel="noopener">${lang === 'ar' ? 'المستودع الرسمي ↗' : 'Official Repo ↗'}</a>
      </div>`;
  }

  function renderCatalog() {
    renderCatalogPills();
    const listEl = document.getElementById('cat-list');
    if (!listEl) return;
    const list = filteredMods();
    if (!list.length) {
      listEl.innerHTML = `<div class="card"><p>${lang === 'ar' ? 'لا توجد مودات مطابقة للبحث.' : 'No mods match your search.'}</p></div>`;
      renderModDetail(null);
      return;
    }
    if (!list.some(m => m.id === selectedModId)) selectedModId = list[0].id;
    const grouped = new Map();
    for (const c of CAT_ORDER) grouped.set(c, []);
    for (const m of list) {
      if (!grouped.has(m.category)) grouped.set(m.category, []);
      grouped.get(m.category).push(m);
    }
    let html = '';
    for (const [cat, items] of grouped) {
      if (!items.length) continue;
      const lbl = CAT_LABELS[cat] ? CAT_LABELS[cat][lang] : cat;
      html += `<div>
        <div class="cat-group-title"><span>${esc(lbl)}</span><span>${items.length}</span></div>
        <div class="cat-tiles">${items.map(m => `
          <button type="button" class="mod-tile" data-mod-id="${esc(m.id)}" aria-selected="${m.id === selectedModId}">
            <div class="mod-tile-top">
              <strong>${esc(m.name)}</strong>
              ${modeBadge(m.mode)}
            </div>
            <p>${esc(lang === 'ar' ? m.summary_ar : m.summary_en)}</p>
          </button>`).join('')}
        </div>
      </div>`;
    }
    listEl.innerHTML = html;
    listEl.querySelectorAll('.mod-tile').forEach(btn => {
      btn.addEventListener('click', () => {
        selectedModId = btn.dataset.modId;
        listEl.querySelectorAll('.mod-tile').forEach(b => b.setAttribute('aria-selected', String(b === btn)));
        renderModDetail(list.find(m => m.id === selectedModId));
      });
    });
    renderModDetail(list.find(m => m.id === selectedModId));
  }

  document.getElementById('cat-search')?.addEventListener('input', e => {
    searchQuery = e.target.value;
    renderCatalog();
  });
  document.getElementById('cat-auto-only')?.addEventListener('click', e => {
    onlyAuto = !onlyAuto;
    e.currentTarget.setAttribute('aria-pressed', String(onlyAuto));
    renderCatalog();
  });

  /* 7. Copy SHA-256 button */
  document.getElementById('copy-sha')?.addEventListener('click', async e => {
    const btn = e.currentTarget;
    try {
      await navigator.clipboard.writeText(document.getElementById('sha-text').textContent);
      btn.textContent = lang === 'ar' ? 'تم النسخ!' : 'Copied!';
      setTimeout(() => { btn.textContent = lang === 'ar' ? 'نسخ' : 'Copy'; }, 1600);
    } catch {}
  });

  /* 8. Fetch live 49-mod JSON & GitHub star count gracefully */
  async function boot() {
    applyStaticLang();
    try {
      const res = await fetch('mods-data.json');
      if (res.ok) {
        mods = await res.json();
        renderCatalog();
      }
    } catch {}
    try {
      const gh = await fetch('https://api.github.com/repos/o0sayed0o-code/BlackWall-Launcher');
      if (gh.ok) {
        const data = await gh.json();
        const starEl = document.getElementById('gh-stars');
        if (starEl && typeof data.stargazers_count === 'number') {
          starEl.textContent = `★ ${data.stargazers_count}`;
        }
      }
    } catch {}
  }

  boot();
})();
