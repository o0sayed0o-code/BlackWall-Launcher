//! M1: Complete Knowledge Base (Effect Cards + Known Issue Catalog) derived
//! directly from `crate::settings::SETTINGS` so it can never drift from the game.
//!
//! A compile-and-CI test enforces 100% coverage of every setting in `SETTINGS`
//! plus every tunable `LaunchOptions` key.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use crate::settings::{DEFAULT, Page, SETTINGS};

use super::contracts::{
    EffectCard, EffectVector, IssueCatalogEntry, RiskLevel, SettingTarget, Severity,
    TUNABLE_LAUNCH_KEYS, TUNABLE_SETTINGS_KEYS, VendorRequirement, is_denylisted,
};

struct CardSpec {
    risk: RiskLevel,
    vendor: VendorRequirement,
    effects: EffectVector,
    summary_en: &'static str,
    summary_ar: &'static str,
    when_en: &'static str,
    when_ar: &'static str,
}

pub struct KnowledgeBase {
    pub cards: BTreeMap<String, EffectCard>,
}

static KB: OnceLock<KnowledgeBase> = OnceLock::new();

pub fn knowledge_base() -> &'static KnowledgeBase {
    KB.get_or_init(KnowledgeBase::build)
}

pub const ISSUE_CATALOG: &[IssueCatalogEntry] = &[
    IssueCatalogEntry {
        id: "vram_pressure",
        severity: Severity::Warn,
        title_en: "High VRAM Pressure Detected",
        title_ar: "ضغط مرتفع على ذاكرة كرت الشاشة (VRAM)",
        cause_en: "Peak VRAM usage approached or exceeded the safe GPU budget during gameplay, which can soften textures or cause frame drops.",
        cause_ar: "اقترب استهلاك ذاكرة الفيديو (VRAM) من الحد الآمن أو تجاوزه أثناء اللعب، مما يسبب نعومة القوام أو هبوط الإطارات.",
        guidance_en: "Lower texture detail by one level, step down upscaler mode, disable Ray Reconstruction, or switch from Series X to Series S.",
        guidance_ar: "خفّض دقة القوام درجة واحدة أو خفّف وضع الترقية (Upscaler) أو عطّل Ray Reconstruction أو انتقل من Series X إلى Series S.",
        related_settings: &["texture_detail", "upscaler_mode", "ray_reconstruction", "console", "resolution", "full_reflections"],
    },
    IssueCatalogEntry {
        id: "vram_eviction_thrash",
        severity: Severity::Warn,
        title_en: "WDDM VRAM Eviction to System RAM",
        title_ar: "تسرّب ذاكرة كرت الشاشة (VRAM) إلى رام الجهاز",
        cause_en: "Dedicated GPU memory spilled into slower PC system RAM (card memory: MOVED OUT), causing sudden frame-time hitches or device resets on 8–12 GB GPUs.",
        cause_ar: "تجاوز استهلاك VRAM سعة الكرت فاضطر ويندوز لنقل بيانات إلى رام النظام الأبطأ، مما يسبب تقطيعاً حاداً أو انهيار التعريف على كروت 8–12 GB.",
        guidance_en: "Enable 8–12 GB VRAM Spill Guard & Compact Heaps (vramRefusalPark), lower texture detail one step, or allow Ray Reconstruction VRAM deferral.",
        guidance_ar: "فعّل خيار حماية امتلاء VRAM لكروت 8–12 GB (vramRefusalPark)، أو خفّض دقة القوام درجة واحدة، واترك حماية Ray Reconstruction مفعّلة.",
        related_settings: &["vramRefusalPark", "texture_detail", "upscaler_mode", "ray_reconstruction", "console"],
    },
    IssueCatalogEntry {
        id: "vram_oom",
        severity: Severity::Error,
        title_en: "Out of VRAM Failure",
        title_ar: "نفاد ذاكرة كرت الشاشة (Out of VRAM)",
        cause_en: "The GPU ran out of video memory and terminated the session.",
        cause_ar: "نفدت ذاكرة الفيديو في كرت الشاشة مما أدى لإغلاق اللعبة.",
        guidance_en: "Immediately reduce VRAM consumers: use Series S, reduce texture detail, lower output resolution or upscaler mode, and keep experimental neural/RT extras off.",
        guidance_ar: "خفّض مستهلكات VRAM فوراً: استخدم وضع Series S وخفّض دقة القوام ودقة العرض أو وضع الترقية وأوقف الميزات التجريبية.",
        related_settings: &["console", "texture_detail", "resolution", "upscaler_mode", "ray_reconstruction", "neural_rendering", "frame_generation"],
    },
    IssueCatalogEntry {
        id: "gpu_bound",
        severity: Severity::Warn,
        title_en: "GPU Bottleneck (FPS Below Target)",
        title_ar: "اختناق كرت الشاشة (FPS أقل من الهدف)",
        cause_en: "Frame times were consistently limited by GPU rendering workload for the current resolution and quality profile.",
        cause_ar: "زمن الإطار كان محدوداً بحمل كرت الشاشة عند الدقة ومستوى الجودة الحاليين.",
        guidance_en: "Step down upscaler mode (e.g. Quality to Balanced/Performance), reduce draw distance, or enable compatible Frame Generation.",
        guidance_ar: "خفّف وضع الترقية (مثلاً من Quality إلى Balanced أو Performance) أو خفّض مسافة الرسم أو فعّل توليد الإطارات المتوافق مع كرتك.",
        related_settings: &["upscaler_mode", "upscaler", "draw_scale", "frame_generation", "resolution", "full_reflections"],
    },
    IssueCatalogEntry {
        id: "cpu_bound",
        severity: Severity::Warn,
        title_en: "CPU Bottleneck (Crowds / Simulation Load)",
        title_ar: "اختناق المعالج (حمل الزحام والمحاكاة)",
        cause_en: "Simulation, AI crowds, traffic, or command submission saturated CPU threads while VRAM remained within limits.",
        cause_ar: "حمل المحاكاة وكثافة المشاة والمرور أو تحضير أوامر الرسم ضغط على أنوية المعالج بينما كانت VRAM ضمن الحدود الآمنة.",
        guidance_en: "Lower crowd and traffic density, trim draw distance slightly, and keep async compute enabled.",
        guidance_ar: "خفّض كثافة المشاة والمرور وخفّف مسافة الرسم قليلاً مع إبقاء Async Compute مفعّلاً.",
        related_settings: &["crowd_density", "traffic_density", "draw_scale", "asyncCompute", "subrenderWorkers"],
    },
    IssueCatalogEntry {
        id: "stutter_high_p1",
        severity: Severity::Warn,
        title_en: "Frame-Time Spikes / Low 1% FPS",
        title_ar: "تقطيع متكرر وهبوط في 1% Low FPS",
        cause_en: "Large spikes between average FPS and 1% Low FPS indicate uneven frame pacing, on-the-fly pipeline stalls, or heavy background plugins.",
        cause_ar: "الفارق الكبير بين متوسط الإطارات و1% Low يدل على عدم انتظام تزامن الإطارات أو تقطيع تحميل الشيدرز أو إضافات ثقيلة.",
        guidance_en: "Keep Frame Pacing on, cap FPS to a stable sustainable ceiling (40 or 60 on handhelds), enable Allow Tearing (with VSync off), and inspect heavy mods.",
        guidance_ar: "أبقِ Frame Pacing مفعّلاً وحدّد سقف FPS ثابتاً (40 أو 60 للمحمول) وفعّل Allow Tearing مع إيقاف VSync وافحص المودات الثقيلة.",
        related_settings: &["frame_pacing", "frame_rate", "allowTearing", "vsync", "lazyPipelines"],
    },
    IssueCatalogEntry {
        id: "heavy_mod",
        severity: Severity::Warn,
        title_en: "Heavy Mod / Plugin Frame-Time Spike",
        title_ar: "تأخير إطارات بسبب مود/إضافة ثقيلة",
        cause_en: "ViceHook or runtime logs reported a mod script spending more than 5 ms per frame during active gameplay, causing visible hitching.",
        cause_ar: "سجلّ ViceHook أو اللعبة رصد إضافة/مود يستغرق أكثر من 5 مللي ثانية في الإطار الواحد أثناء اللعب مما يسبب تقطيعاً ملحوظاً.",
        guidance_en: "Review the named mod in the Mods tab; disable heavy background mod features or test temporarily toggling it off.",
        guidance_ar: "راجع المود المذكور في تبويب المودات (Mods)؛ عطّل ميزاته الثقيلة في الخلفية أو جرّب إيقافه مؤقتاً للتأكد.",
        related_settings: &[],
    },
    IssueCatalogEntry {
        id: "heavy_mod_startup",
        severity: Severity::Info,
        title_en: "One-Time Mod Startup Initialization Spike",
        title_ar: "تأخير لحظي لمرة واحدة عند تحميل المود في البداية",
        cause_en: "ViceHook logged a single >5 ms frame spike during the first 90 seconds while the mod initialized hooks and restored saved options, then did not recur during play.",
        cause_ar: "سجّل ViceHook وقفة وحيدة أثناء أول 90 ثانية من التشغيل عند تثبيت المود واستعادة خياراته، دون أن تتكرر أثناء اللعب.",
        guidance_en: "This one-time startup pause is normal. Disabling non-essential startup update/workshop checks and menu animations in the mod's settings.ini reduces launch delay without losing mod features.",
        guidance_ar: "هذه الوقفة الأولية طبيعية ولا تؤثر على بقية الجلسة. تعطيل فحص التحديثات والـ Workshop والأنيميشن غير الأساسية في إعدادات المود يخفف زمن الإقلاع دون فقدان أي ميزة.",
        related_settings: &[],
    },
    IssueCatalogEntry {
        id: "system_ram_pressure",
        severity: Severity::Warn,
        title_en: "Critical Windows System RAM Pressure",
        title_ar: "ضغط حرج على ذاكرة النظام (System RAM)",
        cause_en: "Black Wall reported critical free OS RAM (< 1 GB free) and began shedding cached reads/heaps, which causes hitching — common on 16 GB shared-memory handhelds/APUs with large VRAM carve-outs.",
        cause_ar: "رصد Black Wall انخفاضاً حرجاً في ذاكرة النظام الحرة (أقل من 1 GB) مما اضطر المحرك لتفريغ الكاش والذاكرة، وهو شائع في أجهزة 16 GB ذات الذاكرة المشتركة مع كرت الشاشة.",
        guidance_en: "Enable Black Wall's opt-in Background App Cleaner before Play (right inside this Assistant window or Settings) to free 1–2+ GB of RAM from browsers/chat apps safely, and keep texture/density settings light.",
        guidance_ar: "فعّل ميزة منظّف تطبيقات الخلفية الاختيارية في Black Wall (مباشرة من نافذة المساعد أو الإعدادات) لإغلاق المتصفحات وتطبيقات الخلفية بأمان وتحرير 1–2 GB RAM قبل اللعب.",
        related_settings: &["backgroundCleaner", "texture_detail", "console", "draw_scale", "crowd_density", "traffic_density"],
    },
    IssueCatalogEntry {
        id: "startup_ram_throttle",
        severity: Severity::Warn,
        title_en: "Slow Pipeline Startup Due to Low Free RAM",
        title_ar: "تباطؤ تجهيز الـ Pipelines عند البدء بسبب نقص الرام الحر",
        cause_en: "Free Windows RAM was below 4.5 GB at launch, forcing Black Wall to throttle pipeline workers down to 1 thread and pause Tier-1 graphics preloading (doubling startup time and causing mid-play blob stalls).",
        cause_ar: "كان الرام الحر في Windows أقل من 4.5 GB وقت تشغيل اللعبة، مما أجبر Black Wall على خفض عمّال الشيدرز إلى خيط واحد وإيقاف التحميل المسبق للـ Graphics PSOs، فضاعف وقت الانتظار وزاد التقطيع.",
        guidance_en: "Enable the opt-in Background App Cleaner from the Assistant or Settings to close browsers/Discord/Spotify before Play and keep >= 4.5 GB RAM free, plus add a Windows Defender exclusion for the cache folder in System → PC Setup.",
        guidance_ar: "فعّل منظّف تطبيقات الخلفية الاختياري من نافذة المساعد أو الإعدادات لإغلاق المتصفحات والتطبيقات الثقيلة قبل بدء اللعب وتوفير > 4.5 GB رام حر، وأضف استثناء Windows Defender لمجلد الكاش من النظام ← فحص الجهاز.",
        related_settings: &["backgroundCleaner", "backgroundCleanerMode", "preloadNoDepthMode", "prepareMode"],
    },
    IssueCatalogEntry {
        id: "defender_cache_unexcluded",
        severity: Severity::Info,
        title_en: "Shader Cache Folder Not Excluded from Windows Defender",
        title_ar: "مجلد كاش الشيدرز غير مستثنى من Windows Defender",
        cause_en: "The shader & pipeline blob cache holds tens of thousands of tiny files read on every launch; real-time antivirus scanning slows down startup pipeline loading and mid-play blob reads.",
        cause_ar: "يحتوي مجلد الكاش على عشرات الآلاف من ملفات الشيدر والـ blobs الصغيرة المقروءة عند كل إقلاع، وفحصها اللحظي عبر Defender يبطّئ شريط الإقلاع ويزيد زمن التقطيعات.",
        guidance_en: "Open System → PC Setup and click 'Exclude cache folder (Admin)' for a safe, opt-in ~15–35% faster warm startup with zero quality changes.",
        guidance_ar: "افتح النظام ← فحص الجهاز واضغط «استثناء مجلد الكاش (صلاحية مسؤول)» لتسريع الإقلاع اليومي بنسبة ~15–35% بأمان تام دون أي تغيير على الجودة.",
        related_settings: &["prepareMode", "backgroundPreWarm"],
    },
    IssueCatalogEntry {
        id: "thermal_drift",
        severity: Severity::Info,
        title_en: "Gradual Thermal / Heat-Soak FPS Drift",
        title_ar: "تهدئة حرارية تدريجية (تشبّع حرارة الجهاز)",
        cause_en: "FPS drifted down >= 12% late in a long session at equal or lighter scene complexity (common STAPM heat-soak on Ryzen Z1 Extreme / handheld PCs after 20–30+ minutes, especially under Intel XeSS DP4a or while fast-charging).",
        cause_ar: "انخفضت الإطارات تدريجياً بنسبة >= 12% في آخر الجلسة الطويلة عند نفس تعقيد المشهد أو أقل (تهدئة STAPM حرارية طبيعية على الأجهزة المحمولة بعد ~25 دقيقة خاصة مع XeSS أو الشحن السريع).",
        guidance_en: "Do not downgrade visual quality unnecessarily — raise your fan curve (Custom 20–25W + Performance Fan), enable Slow Charging under load, or optionally toggle FSR 3.1 for marathon sessions.",
        guidance_ar: "لا حاجة لتخفيض جودة الصورة — ارفع سرعة المروحة (Custom 20–25W + مروحة أعلى)، فعّل الشحن البطيء أثناء اللعب، أو بدّل اختيارياً إلى FSR 3.1 في الجلسات الطويلة جداً.",
        related_settings: &["frame_rate", "upscaler"],
    },
    IssueCatalogEntry {
        id: "night_draw_spike",
        severity: Severity::Warn,
        title_en: "Heavy Night / Local Lighting Draw-Call Spike",
        title_ar: "طفرة أوامر رسم بسبب الإضاءة الموضعية ليلاً",
        cause_en: "Nighttime streetlamps and local lights pushed draw calls above 4,800/frame with P99 spikes (> 105 ms), creating stutter even when daytime scenes are smooth.",
        cause_ar: "تسبّبت أعمدة الإنارة والإضاءة الموضعية ليلاً بارتفاع أوامر الرسم فوق 4,800 draw/frame مع قفزات P99 (> 105 ms) مما يسبب تقطيعاً ليلياً.",
        guidance_en: "Enable Night Stutter Relief (lighting_quality → low) inside the Black Wall Vision card to cut night draw spikes and lift 1% Low smoothness without reducing texture clarity or Vision sharpness.",
        guidance_ar: "فعّل «تخفيف تقطيع الليل» (lighting_quality ← low) داخل بطاقة Black Wall Vision لتخفيف طفرة الإضاءة الليلية ورفع 1% Low دون المساس بدقة الخامات أو نقاء Vision.",
        related_settings: &["lighting_quality", "draw_scale"],
    },
    IssueCatalogEntry {
        id: "thermal_throttle",
        severity: Severity::Warn,
        title_en: "Sustained FPS Drop (Possible Thermal / Power Throttling)",
        title_ar: "هبوط تدريجي في الإطارات (احتمال خنق حراري أو طاقة)",
        cause_en: "FPS degraded noticeably over a long play session, common on handhelds and laptops hitting thermal or TDP power limits.",
        cause_ar: "تراجع الأداء تدريجياً مع طول مدة اللعب، وهو شائع عند وصول الأجهزة المحمولة أو اللابتوب لحدّ الحرارة أو الطاقة (TDP).",
        guidance_en: "Use the Handheld / Battery goal, cap FPS to 40 or 60, and avoid maxing draw distance and crowds on sustained battery/low-TDP play.",
        guidance_ar: "استخدم وضع الأجهزة المحمولة وحدّد سقف الإطارات عند 40 أو 60 وتجنب رفع مسافة الرسم والزحام لأقصى حد.",
        related_settings: &["frame_rate", "upscaler_mode", "draw_scale", "crowd_density", "traffic_density"],
    },
    IssueCatalogEntry {
        id: "gpu_hang",
        severity: Severity::Error,
        title_en: "GPU Driver Reset / Device Removed (DXGI)",
        title_ar: "توقف أو إعادة تشغيل تعريف كرت الشاشة (DXGI)",
        cause_en: "Direct3D 12 reported a GPU hang or device removal (0x887A0005/6/7), often from unstable overclocks, experimental features, or heavy VRAM pressure.",
        cause_ar: "أبلغ Direct3D 12 عن توقف أو فصل كرت الشاشة، وغالباً ما يكون بسبب كسر سرعة غير مستقر أو ميزات تجريبية أو ضغط VRAM.",
        guidance_en: "Disable experimental features (Neural Rendering, Frame Warp, Ray Reconstruction), trim VRAM headroom, and ensure GPU drivers are current.",
        guidance_ar: "عطّل الميزات التجريبية (Neural Rendering وFrame Warp وRay Reconstruction) وخفّف استهلاك VRAM وتأكد من تحديث تعريف الكرت.",
        related_settings: &["neural_rendering", "frame_warp", "ray_reconstruction", "texture_detail", "deferLists"],
    },
    IssueCatalogEntry {
        id: "pagefile_oom",
        severity: Severity::Error,
        title_en: "Windows Virtual Memory / Pagefile Exhausted",
        title_ar: "نفاد الذاكرة الافتراضية في ويندوز (Pagefile)",
        cause_en: "Windows hit its commit limit (error 1455) while loading game assets.",
        cause_ar: "وصل ويندوز إلى حد الذاكرة الافتراضية (خطأ 1455) أثناء تحميل ملفات اللعبة.",
        guidance_en: "Open the System tab to review and apply the recommended Pagefile size, and keep extra background apps closed.",
        guidance_ar: "افتح تبويب System لمراجعة وتطبيق حجم Pagefile الموصى به مع إغلاق التطبيقات الثقيلة في الخلفية.",
        related_settings: &["console", "texture_detail"],
    },
    IssueCatalogEntry {
        id: "low_memory_32bit",
        severity: Severity::Error,
        title_en: "32-Bit Low Memory Space Exhausted",
        title_ar: "ضيق مساحة الذاكرة المنخفضة (أقل من 4 GB)",
        cause_en: "Another process or injected overlay occupied address space below 4 GB required by the title.",
        cause_ar: "استحوذت إضافة خارجية أو تطبيق Overlay على مساحة الذاكرة المنخفضة التي تحتاجها اللعبة.",
        guidance_en: "Close third-party overlays (rivatuner/recording hooks) or test with mods temporarily disabled in the Mods tab.",
        guidance_ar: "أغلق برامج الـ Overlay الخارجية أو اختبر التشغيل مع إيقاف المودات مؤقتاً من تبويب Mods.",
        related_settings: &[],
    },
    IssueCatalogEntry {
        id: "shader_prep_incomplete",
        severity: Severity::Info,
        title_en: "Runtime Pipeline Compilation Activity",
        title_ar: "نشاط تجميع الشيدرز أثناء اللعب",
        cause_en: "Many pipelines were compiled during gameplay, which can cause brief hitches when entering new areas.",
        cause_ar: "تم تجميع عدد كبير من مسارات الشيدرز أثناء اللعب مما قد يسبب تقطيعاً مؤقتاً عند دخول مناطق جديدة.",
        guidance_en: "Run Prepare Shaders from the Play tab once before launching (never alters your existing cache compatibility).",
        guidance_ar: "شغّل تجهيز الشيدرز (Prepare Shaders) من تبويب Play مرة واحدة قبل اللعب (بدون المساس بتوافق الكاش الحالي).",
        related_settings: &["lazyPipelines"],
    },
    IssueCatalogEntry {
        id: "fg_low_base_fps",
        severity: Severity::Warn,
        title_en: "Frame Generation Active Below 20 Real FPS",
        title_ar: "توليد الإطارات مفعّل تحت 20 إطاراً حقيقياً",
        cause_en: "Generating frames when the real underlying frame rate is below 20 FPS introduces noticeable motion artifacts, ghosting, and extra input lag.",
        cause_ar: "توليد إطارات إضافية عندما يكون الأداء الحقيقي أقل من 20 FPS يسبّب تشوهاً بصرياً وزيادة ملحوظة في التأخير.",
        guidance_en: "Turn Frame Generation off until real base FPS is above 25+, or lighten upscaler/draw settings first.",
        guidance_ar: "أوقف Frame Generation حتى تتجاوز الإطارات الحقيقية 25+ أو خفّف إعدادات الترقية ومسافة الرسم أولاً.",
        related_settings: &["frame_generation", "upscaler_mode", "draw_scale"],
    },
    IssueCatalogEntry {
        id: "dlss_heavy_preset",
        severity: Severity::Warn,
        title_en: "Demanding DLSS Preset on Older RTX Architecture",
        title_ar: "إعداد DLSS ثقيل على معمارية RTX هذه",
        cause_en: "DLSS preset M or L (or non-INT8 Ray Reconstruction) has a high compute cost on RTX 20 (Turing) and RTX 30 (Ampere) cards.",
        cause_ar: "إعداد DLSS M أو L (أو Ray Reconstruction بدون INT8) يستهلك قدرة حسابية عالية على كروت RTX 20 وRTX 30.",
        guidance_en: "Use DLSS preset K on Turing/Ampere GPUs, and enable DLSS INT8 acceleration if Ray Reconstruction is active.",
        guidance_ar: "استخدم DLSS Preset K على كروت Turing/Ampere، وفعّل تسريع DLSS INT8 عند تشغيل Ray Reconstruction.",
        related_settings: &["dlssPreset", "dlssInt8", "ray_reconstruction"],
    },
    IssueCatalogEntry {
        id: "agility_sdk",
        severity: Severity::Error,
        title_en: "Direct3D 12 Agility SDK Missing or Outdated",
        title_ar: "مكتبة Direct3D 12 Agility SDK مفقودة أو قديمة",
        cause_en: "D3D12 failed to initialize (0x887E0003) due to missing Agility SDK files.",
        cause_ar: "فشل تشغيل Direct3D 12 بسبب نقص ملفات Agility SDK.",
        guidance_en: "Open System → Runtimes to repair or reinstall the D3D12 Agility SDK.",
        guidance_ar: "افتح System ← Runtimes لإصلاح أو إعادة تثبيت D3D12 Agility SDK.",
        related_settings: &[],
    },
    IssueCatalogEntry {
        id: "enhanced_barriers",
        severity: Severity::Error,
        title_en: "GPU Driver Missing D3D12 Enhanced Barriers",
        title_ar: "تعريف كرت الشاشة لا يدعم D3D12 Enhanced Barriers",
        cause_en: "The selected GPU or outdated driver does not expose Direct3D 12 Enhanced Barriers (0x887A0004).",
        cause_ar: "الكرت المحدد أو تعريفه القديم لا يدعم ميزة Enhanced Barriers المطلوبة.",
        guidance_en: "Update your GPU driver to the latest stable release and ensure the dedicated GPU is selected.",
        guidance_ar: "حدّث تعريف كرت الشاشة لأحدث إصدار مستقر وتأكد من اختيار الكرت الرئيسي.",
        related_settings: &[],
    },
];

impl KnowledgeBase {
    fn build() -> Self {
        let mut cards = BTreeMap::new();

        // 1) All 14 tunable LaunchOptions cards
        for &key in TUNABLE_LAUNCH_KEYS {
            let card = build_launch_card(key);
            cards.insert(key.to_owned(), card);
        }

        // 2) Every single setting in `crate::settings::SETTINGS` (Picture + Untested + Controller)
        for def in SETTINGS {
            let card = build_setting_card(def);
            // If a key exists in both LaunchOptions and SETTINGS (e.g., "resolution"),
            // store Settings card under its key only when not already claimed by LaunchOptions,
            // keeping the LaunchOption target for resolution since launcher owns `launch.resolution`.
            cards.entry(def.key.to_owned()).or_insert(card);
        }

        Self { cards }
    }

    pub fn card(&self, key: &str) -> Option<&EffectCard> {
        self.cards.get(key)
    }

    #[allow(dead_code)]
    pub fn issue(&self, id: &str) -> Option<&'static IssueCatalogEntry> {
        ISSUE_CATALOG.iter().find(|e| e.id == id)
    }

    /// Lightweight deterministic search used by controlled RAG and the UI explainer.
    pub fn search(&self, query: &str, limit: usize) -> Vec<&EffectCard> {
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return self
                .cards
                .values()
                .filter(|c| c.tunable_by_assistant)
                .take(limit)
                .collect();
        }
        let tokens: Vec<&str> = q.split_whitespace().filter(|w| w.len() >= 2).collect();
        let mut scored: Vec<(i32, &EffectCard)> = self
            .cards
            .values()
            .filter_map(|card| {
                let mut score = 0i32;
                let k = card.key.to_ascii_lowercase();
                let l = card.label.to_ascii_lowercase();
                let se = card.summary_en.to_ascii_lowercase();
                let sa = card.summary_ar.to_ascii_lowercase();
                if k == q || l == q {
                    score += 100;
                }
                if k.contains(&q) || l.contains(&q) {
                    score += 40;
                }
                if se.contains(&q) || sa.contains(&q) {
                    score += 20;
                }
                for tok in &tokens {
                    if k.contains(tok) {
                        score += 15;
                    }
                    if l.contains(tok) {
                        score += 12;
                    }
                    if se.contains(tok) || sa.contains(tok) {
                        score += 6;
                    }
                }
                if score > 0 && card.tunable_by_assistant {
                    score += 4;
                }
                (score > 0).then_some((score, card))
            })
            .collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.key.cmp(&b.1.key)));
        scored.into_iter().take(limit).map(|(_, c)| c).collect()
    }
}

fn build_launch_card(key: &str) -> EffectCard {
    let (label, choices, default_val, spec) = match key {
        "console" => (
            "Console quality",
            vec!["series-s", "series-x"],
            "series-s",
            CardSpec {
                risk: RiskLevel::Safe,
                vendor: VendorRequirement::Any,
                effects: EffectVector::new(-2, -3, -1, 3, 0),
                summary_en: "Selects the base console graphics tier (Series S for 6–10 GB / handhelds, Series X for higher-VRAM GPUs).",
                summary_ar: "يحدد مستوى رسوميات الكونسول الأساسي (Series S لكروت 6–10 GB والمحمول، وSeries X للكروت ذات VRAM الأعلى).",
                when_en: "Use Series S on handhelds and 8 GB GPUs for safe VRAM headroom; choose Series X on 12 GB+ desktop GPUs.",
                when_ar: "استخدم Series S للأجهزة المحمولة وكروت 8 GB للحفاظ على مساحة VRAM، وSeries X لكروت 12 GB فأعلى.",
            },
        ),
        "resolution" => (
            "Resolution",
            SETTINGS
                .iter()
                .find(|s| s.key == "resolution")
                .map(|s| s.choices.iter().map(|c| c.text).collect())
                .unwrap_or_else(|| vec!["1280x800", "1920x1080", "2560x1440", "3840x2160"]),
            DEFAULT,
            CardSpec {
                risk: RiskLevel::Safe,
                vendor: VendorRequirement::Any,
                effects: EffectVector::new(-3, -2, 0, 3, 0),
                summary_en: "Sets the game output resolution. Higher pixel counts sharpen image detail at a direct GPU and VRAM cost.",
                summary_ar: "يحدد دقة العرض النهائية للعبة. الدقة الأعلى تزيد الحدة على حساب مباشر لأداء الكرت وذاكرة VRAM.",
                when_en: "Match your display aspect ratio; on handhelds keep 1280×800 or 1600×900 for steady FPS and battery life.",
                when_ar: "طابق نسبة أبعاد شاشتك؛ وفي الأجهزة المحمولة يُنصح بـ 1280×800 لتحقيق ثبات إطارات وبطارية أفضل.",
            },
        ),
        "dlssPreset" => (
            "DLSS preset",
            vec!["default", "K", "J", "M", "L"],
            DEFAULT,
            CardSpec {
                risk: RiskLevel::Safe,
                vendor: VendorRequirement::Nvidia,
                effects: EffectVector::new(-1, 0, 0, 1, 0),
                summary_en: "Chooses the NVIDIA DLSS Super Resolution transformer/model preset.",
                summary_ar: "يحدد نموذج معالجة DLSS على كروت NVIDIA.",
                when_en: "Use preset K on RTX 20/30 (Turing/Ampere) to avoid heavy compute overhead of presets M and L.",
                when_ar: "استخدم Preset K على كروت RTX 20/30 لتجنب الحمل الحسابي الثقيل لنموذجي M وL.",
            },
        ),
        "rrPreset" => (
            "Ray Reconstruction preset",
            vec!["auto", "D", "E"],
            "auto",
            CardSpec {
                risk: RiskLevel::Safe,
                vendor: VendorRequirement::Nvidia,
                effects: EffectVector::new(0, 0, 0, 1, 0),
                summary_en: "Selects the NVIDIA DLSS Ray Reconstruction model variant when Ray Reconstruction is active.",
                summary_ar: "يحدد إصدار نموذج DLSS Ray Reconstruction عند تفعيل إعادة بناء تتبع الأشعة على كروت NVIDIA.",
                when_en: "Leave on Auto so Black Wall picks the best verified model for your RTX architecture.",
                when_ar: "اتركه على Auto ليختار Black Wall النموذج الأنسب لمعمارية كرت RTX لديك.",
            },
        ),
        "dlssInt8" => (
            "DLSS INT8 acceleration",
            vec!["off", "m-int8", "l-int8", "m-perf", "l-perf"],
            "off",
            CardSpec {
                risk: RiskLevel::Caution,
                vendor: VendorRequirement::Nvidia,
                effects: EffectVector::new(1, 1, 0, 0, 0),
                summary_en: "Uses lighter INT8 quantized DLSS models to speed up Ray Reconstruction and Super Resolution on RTX 20/30 GPUs.",
                summary_ar: "يستخدم نماذج DLSS مضغوطة (INT8) لتسريع Ray Reconstruction وتقليل الحمل على كروت RTX 20/30.",
                when_en: "Enable m-int8 on RTX 20/30 cards when Ray Reconstruction is turned on; keep off on AMD/Intel or RTX 40/50.",
                when_ar: "فعّل m-int8 على كروت RTX 20/30 عند تشغيل Ray Reconstruction؛ وأبقه مطفأً على AMD أو RTX 40/50.",
            },
        ),
        "subrenderWorkers" => (
            "Subrender worker threads",
            vec!["0", "5", "6", "7", "8"],
            "0",
            CardSpec {
                risk: RiskLevel::Safe,
                vendor: VendorRequirement::Any,
                effects: EffectVector::new(1, 0, 1, 0, 0),
                summary_en: "Controls how many CPU worker threads record rendering command lists (0 lets Black Wall auto-scale safely).",
                summary_ar: "يحدد عدد خيوط المعالج المخصصة لتسجيل أوامر الرسم (0 يترك Black Wall يضبطها تلقائياً حسب أنوية جهازك).",
                when_en: "Keep 0 (Auto) on most PCs so hybrid and 8-core CPUs balance cleanly without starving game logic.",
                when_ar: "اتركه على 0 (تلقائي) لمعظم الأجهزة ليوازن Black Wall الأنوية بدون ضغط على منطق اللعبة.",
            },
        ),
        "lazyPipelines" => (
            "Lazy pipeline creation",
            vec!["false", "true"],
            "false",
            CardSpec {
                risk: RiskLevel::Safe,
                vendor: VendorRequirement::Any,
                effects: EffectVector::new(0, 1, 0, 0, 0),
                summary_en: "Defers D3D12 pipeline object creation until first use, speeding up game startup and saving memory.",
                summary_ar: "يؤجّل إنشاء مسارات D3D12 حتى أول استخدام لها، مما يسرّع الإقلاع ويقلل استهلاك الذاكرة.",
                when_en: "Turn on for faster startup and lower RAM/VRAM overhead; turn off if you pre-prepared full pipelines and want minimal hitches.",
                when_ar: "فعّله لإقلاع أسرع واستهلاك ذاكرة أقل؛ أو أوقفه إذا جهّزت كل الشيدرز مسبقاً وتريد تقليل أي تقطيع لحظي.",
            },
        ),
        "allowTearing" => (
            "Allow tearing (Variable Refresh)",
            vec!["false", "true"],
            "true",
            CardSpec {
                risk: RiskLevel::Safe,
                vendor: VendorRequirement::Any,
                effects: EffectVector::new(1, 0, 0, 0, 2),
                summary_en: "Allows DXGI tearing in borderless mode when VSync is off, lowering input latency and supporting VRR/FreeSync/G-Sync.",
                summary_ar: "يسمح بتقليل زمن الاستجابة في وضع Borderless عند إيقاف VSync ويدعم شاشات FreeSync/G-Sync/VRR.",
                when_en: "Keep enabled alongside VSync Off for the lowest latency and smoothest VRR pacing.",
                when_ar: "أبقه مفعّلاً مع إيقاف VSync لأقل تأخير استجابة وأفضل سلاسة مع VRR.",
            },
        ),
        "vsync" => (
            "VSync",
            vec!["false", "true"],
            "false",
            CardSpec {
                risk: RiskLevel::Safe,
                vendor: VendorRequirement::Any,
                effects: EffectVector::new(-1, 0, 0, 0, -2),
                summary_en: "Synchronizes frame presentation to monitor refresh intervals, preventing tearing at the cost of extra input latency.",
                summary_ar: "يزامن عرض الإطارات مع تردد الشاشة لمنع تمزق الصورة مقابل زيادة طفيفة في زمن الاستجابة.",
                when_en: "Keep off when using Frame Pacing + FPS cap or VRR displays; turn on only if screen tearing bothers you.",
                when_ar: "أوقفه عند استخدام Frame Pacing وسقف إطارات أو شاشة VRR؛ وفعّله فقط إذا لاحظت تمزقاً مزعجاً بالصورة.",
            },
        ),
        "asyncCompute" => (
            "Async compute",
            vec!["false", "true"],
            "true",
            CardSpec {
                risk: RiskLevel::Safe,
                vendor: VendorRequirement::Any,
                effects: EffectVector::new(1, 0, 1, 0, 0),
                summary_en: "Runs GPU compute workloads concurrently with graphics work on supported D3D12 queues.",
                summary_ar: "يشغّل مهام الحوسبة والرسوميات بالتوازي على كرت الشاشة لرفع كفاءة الاستغلال والأداء.",
                when_en: "Keep enabled on modern AMD RDNA and NVIDIA RTX GPUs for better GPU utilization.",
                when_ar: "أبقه مفعّلاً على كروت AMD RDNA وNVIDIA RTX الحديثة للاستفادة القصوى من الكرت.",
            },
        ),
        "deferLists" => (
            "Deferred command list translation",
            vec!["default", "off", "on", "auto"],
            DEFAULT,
            CardSpec {
                risk: RiskLevel::Caution,
                vendor: VendorRequirement::Any,
                effects: EffectVector::new(0, 0, 1, 0, 0),
                summary_en: "Opt-in override controlling deferred command list translation behavior.",
                summary_ar: "خيار متقدم يتحكم بطريقة ترجمة قوائم أوامر الرسم المؤجلة.",
                when_en: "Keep on Default unless diagnosing specific driver or CPU command-recording bottlenecks.",
                when_ar: "أبقه على Default للاستقرار الأقصى إلا عند اختبار اختناق معين في تسجيل الأوامر.",
            },
        ),
        "preludeUploads" => (
            "Graphics-queue prelude uploads",
            vec!["default", "on", "all"],
            DEFAULT,
            CardSpec {
                risk: RiskLevel::Caution,
                vendor: VendorRequirement::Any,
                effects: EffectVector::new(0, 0, 0, 0, 0),
                summary_en: "Opt-in override for graphics-queue buffer prelude uploads.",
                summary_ar: "خيار متقدم للتحكم برفع بيانات البداية عبر صف الرسوميات.",
                when_en: "Keep on Default for maximum stability across all GPUs.",
                when_ar: "أبقه على Default لضمان أعلى استقرار على جميع الكروت.",
            },
        ),
        "rainFix" => (
            "Rain Fix",
            vec!["false", "true"],
            "true",
            CardSpec {
                risk: RiskLevel::Safe,
                vendor: VendorRequirement::Any,
                effects: EffectVector::new(0, 0, 0, 1, 0),
                summary_en: "Restores missing free-roam rainfall visual effects with negligible performance impact.",
                summary_ar: "يستعيد مؤثرات المطر المفقودة أثناء التجوال الحر بأثر شبه معدوم على الأداء.",
                when_en: "Keep enabled for complete weather visuals.",
                when_ar: "أبقه مفعّلاً للحصول على طقس كامل وواقعي.",
            },
        ),
        "useMfgUnlocker" => (
            "DLSS Multi-Frame Generation unlocker",
            vec!["false", "true"],
            "true",
            CardSpec {
                risk: RiskLevel::Caution,
                vendor: VendorRequirement::Nvidia,
                effects: EffectVector::new(2, -1, 0, 0, -1),
                summary_en: "Allows Multi-Frame Generation support on eligible NVIDIA RTX GPUs when the external unlocker DLL is installed.",
                summary_ar: "يتيح دعم توليد الإطارات المتعدد على كروت NVIDIA RTX المؤهلة عند توفر ملف الأداة.",
                when_en: "Only relevant on NVIDIA RTX GPUs; automatically ignored and kept off on AMD/Intel hardware.",
                when_ar: "خاص بكروت NVIDIA RTX فقط؛ يُعطَّل تلقائياً على كروت AMD وIntel.",
            },
        ),
        "rrForceOn" => (
            "Force DLSS Ray Reconstruction On",
            vec!["false", "true"],
            "false",
            CardSpec {
                risk: RiskLevel::Experimental,
                vendor: VendorRequirement::Nvidia,
                effects: EffectVector::new(-1, -2, 0, 2, 0),
                summary_en: "Overrides v1.4.0's automatic 9.5 GB VRAM deferral guard for NVIDIA DLSS Ray Reconstruction (LARP_RR_FORCE=1).",
                summary_ar: "يتجاوز حماية v1.4.0 التي تؤجّل DLSS Ray Reconstruction على كروت NVIDIA الأقل من 9.5 GB عند امتلاء VRAM أو تشغيل Frame Gen.",
                when_en: "Leave off on 8–10 GB NVIDIA cards for crash-free stability; enable only if you explicitly want Ray Reconstruction forced on.",
                when_ar: "اتركه مطفأً على كروت NVIDIA بذاكرة 8–10 GB للاستقرار؛ فعّله فقط إذا أردت إجبار Ray Reconstruction يدوياً.",
            },
        ),
        "fgAhead" => (
            "Pre-Allocate DLSS Frame Gen",
            vec!["false", "true"],
            "false",
            CardSpec {
                risk: RiskLevel::Caution,
                vendor: VendorRequirement::Nvidia,
                effects: EffectVector::new(1, -1, 0, 0, 0),
                summary_en: "Pre-allocates NVIDIA Streamline DLSS-G resources during menus to reduce the 60–100 ms first-frame hitch (LARP_FG_AHEAD=1).",
                summary_ar: "يخصص موارد NVIDIA Streamline DLSS-G مسبقاً في القوائم لتقليل تقطيعة أول إطار (60–100 ms) عند دخول العالم.",
                when_en: "Opt-in for NVIDIA RTX cards with 12 GB+ VRAM using DLSS Frame Generation; never used on AMD.",
                when_ar: "خيار اختياري لكروت NVIDIA RTX بذاكرة 12 GB فأعلى مع DLSS Frame Generation؛ لا يُستخدم على AMD.",
            },
        ),
        "vramRefusalPark" => (
            "8–12 GB VRAM Spill Guard & Compact Heaps",
            vec!["false", "true"],
            "false",
            CardSpec {
                risk: RiskLevel::Safe,
                vendor: VendorRequirement::Any,
                effects: EffectVector::new(1, 2, 0, 0, 0),
                summary_en: "Adds a 256 MiB copy-admission buffer during WDDM VRAM spill recovery and enables compact 32 MiB card buffer heaps (LARP_REFUSAL_PARK + LARP_CARD_HEAPS_FIT).",
                summary_ar: "يضيف هامش أمان 256 MiB عند تسرب VRAM للرام مع هيبات مدمجة 32 MiB لتقليل تقطيع الذاكرة على كروت 8–12 GB.",
                when_en: "Enable on 8–12 GB dedicated GPUs experiencing WDDM VRAM evictions (MOVED OUT warnings); leave off on AMD handheld APUs.",
                when_ar: "فعّله على كروت الشاشة المنفصلة 8–12 GB عند حدوث تسرّب VRAM؛ واتركه مطفأً على أجهزة AMD المحمولة.",
            },
        ),
        "xeMfg" => (
            "Intel XeSS Frame Generation (XeMFG)",
            vec!["false", "true"],
            "false",
            CardSpec {
                risk: RiskLevel::Experimental,
                vendor: VendorRequirement::Any,
                effects: EffectVector::new(2, -1, 0, 0, -1),
                summary_en: "Opt-in toggle for Intel XeSS Frame Generation (2× on NVIDIA/AMD, up to 4× on Intel Arc) with v1.4.0 SDK warning tolerance.",
                summary_ar: "تفعيل اختياري لتوليد إطارات Intel XeSS (‏2× على NVIDIA/AMD وحتى 4× على Intel Arc) مع دعم تحذيرات SDK في v1.4.0.",
                when_en: "Requires libxess_fg.dll and libxell.dll. Keep off if you already use FSR FG on AMD or DLSS FG on NVIDIA.",
                when_ar: "يتطلب ملفي libxess_fg.dll وlibxell.dll. اتركه مطفأً إذا كنت تستخدم FSR FG على AMD أو DLSS FG على NVIDIA.",
            },
        ),
        "prepareRamGuard" => (
            "Prepare Shaders RAM Guard",
            vec!["false", "true"],
            "true",
            CardSpec {
                risk: RiskLevel::Safe,
                vendor: VendorRequirement::Any,
                effects: EffectVector::new(0, 0, 1, 0, 0),
                summary_en: "Caps shader preparation worker threads on ≤ 24 GB RAM systems (4 on ≤ 12 GB, 6 on ≤ 16 GB) to prevent Windows commit OOM without touching shader output.",
                summary_ar: "يُقنّن خيوط تحضير الشيدرز على أجهزة 24 GB RAM أو أقل (4 خيوط لـ 12 GB و6 خيوط لـ 16 GB) لمنع امتلاء الذاكرة بدون أي تعديل على الشيدرز.",
                when_en: "Keep enabled by default — zero impact on 32 GB+ systems and prevents OOM crashes on 16 GB PCs & handhelds.",
                when_ar: "اتركه مفعّلاً افتراضياً — لا يؤثر على أجهزة 32 GB ويحمي أجهزة 16 GB والأجهزة المحمولة من الانهيار أثناء التحضير.",
            },
        ),
        "prepareMode" => (
            "Prepare Shaders Mode",
            vec!["balanced", "fast", "full"],
            "balanced",
            CardSpec {
                risk: RiskLevel::Safe,
                vendor: VendorRequirement::Any,
                effects: EffectVector::new(1, 0, 1, 0, 0),
                summary_en: "Controls offline Prepare Shaders depth without changing shader quality or cache format: Balanced (3–5x faster, warms compute + drawn), Fast (DXIL-only, fastest), or Full (every shader).",
                summary_ar: "يتحكم بعمق أداة تحضير الشيدرز دون أي تغيير على الجودة أو الكاش: Balanced (أسرع 3–5×، يجهّز Compute + Drawn)، أو Fast (ترجمة DXIL فقط الأسرع)، أو Full (شامل).",
                when_en: "Use Balanced as the fast recommended default (especially on first setup or after a GPU driver update); run Prepare Shaders once before your first play session.",
                when_ar: "استخدم Balanced كافتراضي سريع وموصى به (خاصة في أول مرة أو بعد تحديث تعريف الكرت)، ويُنصح بتشغيل تحضير الشيدرز مرة واحدة قبل أول جلسة لعب.",
            },
        ),
        "preloadNoDepthMode" => (
            "Quick Launch Pipeline Preload (LARP_PRELOAD_NO_DEPTH)",
            vec!["auto", "drawn"],
            "auto",
            CardSpec {
                risk: RiskLevel::Safe,
                vendor: VendorRequirement::Any,
                effects: EffectVector::new(0, 1, 1, 0, 0),
                summary_en: "Controls startup graphics PSO preloading without touching shaders: 'drawn' preloads only previously drawn pipelines (saving ~15–40s & ~600 MB RAM on non-lazy starts) vs 'auto'.",
                summary_ar: "يتحكم بتحميل الـ Graphics PSOs عند الإقلاع دون لمس الشيدرز: وضع drawn يحمّل المرسوم سابقاً فقط (يوفر 15–40 ثانية و~600 MB RAM) مقابل auto.",
                when_en: "Set to 'drawn' on <= 16 GB RAM PCs or when Lazy Pipelines is off for much faster startup.",
                when_ar: "اضبطه على drawn على أجهزة 16 GB RAM أو عند إيقاف Lazy Pipelines لتسريع الإقلاع.",
            },
        ),
        "backgroundPreWarm" => (
            "Silent Background Shader Pre-Warm",
            vec!["false", "true"],
            "false",
            CardSpec {
                risk: RiskLevel::Safe,
                vendor: VendorRequirement::Any,
                effects: EffectVector::new(1, 0, 0, 0, 0),
                summary_en: "Opt-in low-priority (Below Normal) shader preparation that runs silently while you configure the launcher and pauses immediately when you click Play.",
                summary_ar: "تحضير صامت للشيدرز بأولوية منخفضة بالخلفية أثناء تصفح الإعدادات أو المودات ويتوقف تلقائياً فور ضغطك على Play.",
                when_en: "Enable so first-time or post-driver-update shader prep finishes quietly in the background without waiting.",
                when_ar: "فعّله ليجهّز الشيدرز بهدوء في الخلفية في أول مرة أو بعد تحديث تعريف الكرت دون انتظار.",
            },
        ),
        "backgroundCleaner" => (
            "Background App Cleaner (Game Boost)",
            vec!["false", "true"],
            "false",
            CardSpec {
                risk: RiskLevel::Safe,
                vendor: VendorRequirement::Any,
                effects: EffectVector::new(2, 2, 2, 0, 1),
                summary_en: "Opt-in safe pre-launch cleaner that gracefully closes heavy user apps (browsers, Discord, Spotify, cloud sync) while strictly protecting Windows, drivers, audio, and handheld/controller tools.",
                summary_ar: "منظّف اختياري آمن يغلق التطبيقات الثقيلة في الخلفية (المتصفحات، Discord، Spotify...) قبل اللعب مع حماية مطلقة لنظام Windows والتعريفات والكنترولر لتسريع بابينق الشيدر ومنع التجمّد.",
                when_en: "Strongly recommended on <= 16 GB RAM / handheld devices (like Legion Go) whenever free RAM drops below 4.5 GB before Play.",
                when_ar: "موصى به بشدة للأجهزة الضعيفة أو ذات 16 GB RAM والأجهزة المحمولة لمنع هبوط عمال الشيدر وتجمّد اللعب وتحقيق أعلى استقرار.",
            },
        ),
        "backgroundCleanerMode" => (
            "Background Cleaner Trigger Mode",
            vec!["confirm", "auto"],
            "confirm",
            CardSpec {
                risk: RiskLevel::Safe,
                vendor: VendorRequirement::Any,
                effects: EffectVector::default(),
                summary_en: "Chooses how Background App Cleaner acts on Play: 'confirm' shows a fast 1-click RAM preview popup before closing, while 'auto' cleans silently and shows freed MB.",
                summary_ar: "يحدد أسلوب عمل منظّف الخلفية عند الضغط على Play: وضع confirm يعرض نافذة تأكيد سريعة بالتطبيقات والرام، ووضع auto ينظف تلقائياً بهدوء.",
                when_en: "Use 'confirm' to review apps each launch or 'auto' for instant one-click Game Boost.",
                when_ar: "استخدم confirm لمراجعة التطبيقات قبل كل إطلاق أو auto لتنظيف تلقائي فوري بضغطة واحدة.",
            },
        ),
        _ => (
            key,
            vec![DEFAULT],
            DEFAULT,
            CardSpec {
                risk: RiskLevel::Caution,
                vendor: VendorRequirement::Any,
                effects: EffectVector::default(),
                summary_en: "Launcher runtime configuration option.",
                summary_ar: "إعداد تشغيل متقدم في المشغّل.",
                when_en: "Leave on default unless specifically needed.",
                when_ar: "اتركه على الافتراضي ما لم توجد حاجة محددة.",
            },
        ),
    };

    EffectCard {
        key: key.to_owned(),
        target: SettingTarget::LaunchOption,
        page: "Launch".into(),
        label: label.to_owned(),
        choices: choices.into_iter().map(str::to_owned).collect(),
        default_value: default_val.to_owned(),
        requires_restart: true,
        tunable_by_assistant: !is_denylisted(key),
        risk: spec.risk,
        requires_vendor: spec.vendor,
        effects: spec.effects,
        summary_en: spec.summary_en.to_owned(),
        summary_ar: spec.summary_ar.to_owned(),
        when_to_change_en: spec.when_en.to_owned(),
        when_to_change_ar: spec.when_ar.to_owned(),
    }
}

fn build_setting_card(def: &'static crate::settings::Setting) -> EffectCard {
    let key = def.key;
    let verified_page = def.page == Page::Picture || key == "lighting_quality";
    let tunable = !is_denylisted(key)
        && verified_page
        && TUNABLE_SETTINGS_KEYS.contains(&key);
    let page_name = match def.page {
        Page::Picture => "Picture",
        Page::Controller => "Controller",
        Page::Untested => "Untested",
    };

    let spec = curated_picture_spec(key).unwrap_or_else(|| match def.page {
        Page::Untested => untested_spec(key),
        Page::Controller => controller_spec(key),
        Page::Picture => CardSpec {
            risk: RiskLevel::Safe,
            vendor: VendorRequirement::Any,
            effects: EffectVector::default(),
            summary_en: def.about,
            summary_ar: "إعداد عرض أو واجهة داخل اللعبة يمكن تعديله حسب تفضيلك الشخصي.",
            when_en: "Adjust according to personal visual or interface preference.",
            when_ar: "عدّله حسب تفضيلك الشخصي للعرض أو الواجهة.",
        },
    });

    EffectCard {
        key: key.to_owned(),
        target: SettingTarget::SettingsIni,
        page: page_name.to_owned(),
        label: def.label.to_owned(),
        choices: def.choices.iter().map(|c| c.text.to_owned()).collect(),
        default_value: def.target.layer_default().unwrap_or(DEFAULT).to_owned(),
        requires_restart: def.at_launch(),
        tunable_by_assistant: tunable,
        risk: spec.risk,
        requires_vendor: spec.vendor,
        effects: spec.effects,
        summary_en: spec.summary_en.to_owned(),
        summary_ar: spec.summary_ar.to_owned(),
        when_to_change_en: spec.when_en.to_owned(),
        when_to_change_ar: spec.when_ar.to_owned(),
    }
}

fn curated_picture_spec(key: &str) -> Option<CardSpec> {
    let s = match key {
        "resolution" => CardSpec {
            risk: RiskLevel::Safe,
            vendor: VendorRequirement::Any,
            effects: EffectVector::new(-3, -2, 0, 3, 0),
            summary_en: "Output display resolution in pixels.",
            summary_ar: "دقة العرض النهائية بالبكسل.",
            when_en: "Lower to gain FPS and save VRAM; match native display ratio.",
            when_ar: "خفّضها لزيادة الإطارات وتوفير VRAM، وطابق نسبة أبعاد الشاشة.",
        },
        "lighting_quality" => CardSpec {
            risk: RiskLevel::Safe,
            vendor: VendorRequirement::Any,
            effects: EffectVector::new(-2, -1, -2, 1, 0),
            summary_en: "Local lighting & nighttime streetlamp shading quality (also controlled by Night Stutter Relief inside Black Wall Vision).",
            summary_ar: "جودة الإضاءة الموضعية وأعمدة الإنارة ليلاً (مرتبط أيضاً بمفتاح تخفيف تقطيع الليل داخل بطاقة Black Wall Vision).",
            when_en: "Lower to Low if nighttime streetlamp scenes cause 4,800+ draw-call spikes or 1% Low stutter on handhelds/iGPUs — keeps textures and Vision clarity untouched.",
            when_ar: "خفّضه إلى Low عند حدوث تقطيع ليلي أو طفرات draw calls (4,800+) عند أعمدة الإنارة — يحافظ على دقة الخامات ونقاء Black Wall Vision بالكامل.",
        },
        "display_mode" => CardSpec {
            risk: RiskLevel::Safe,
            vendor: VendorRequirement::Any,
            effects: EffectVector::new(0, 0, 0, 0, 1),
            summary_en: "Switches between Borderless Fullscreen and Windowed presentation.",
            summary_ar: "يبدّل بين وضع ملء الشاشة بلا حدود (Borderless) والنافذة (Windowed).",
            when_en: "Borderless is recommended for best frame pacing, VRR support, and clean Alt+Tab.",
            when_ar: "يُوصى بـ Borderless لأفضل تزامن إطارات ودعم VRR.",
        },
        "hdr" | "hdr_peak_brightness" | "hdr_black_level" | "hdr_brightness" | "hdr_paper_white" => CardSpec {
            risk: RiskLevel::Safe,
            vendor: VendorRequirement::Any,
            effects: EffectVector::new(0, 0, 0, 1, 0),
            summary_en: "Controls HDR10 output and tone-mapping brightness calibration.",
            summary_ar: "يتحكم بإخراج HDR10 ومعايرة السطوع واللون الأبيض على الشاشات الداعمة.",
            when_en: "Only enable and calibrate when playing on an HDR10-capable display with Windows HDR enabled.",
            when_ar: "فعّله وعايره فقط عند اللعب على شاشة تدعم HDR10 مع تفعيل HDR في ويندوز.",
        },
        "frame_rate" => CardSpec {
            risk: RiskLevel::Safe,
            vendor: VendorRequirement::Any,
            effects: EffectVector::new(2, 0, -1, 0, 1),
            summary_en: "Sets the target FPS cap (20 to 240 FPS) to stabilize frame times, heat, and battery use.",
            summary_ar: "يحدد سقف الإطارات (من 20 إلى 240 FPS) لتثبيت السلاسة وتقليل الحرارة واستهلاك البطارية.",
            when_en: "Cap to 40 or 60 on handhelds for rock-solid pacing; 60–144+ on desktop GPUs matching monitor Hz.",
            when_ar: "ثبّته على 40 أو 60 في الأجهزة المحمولة لسلاسة ثابتة، وعلى 60–144+ في المكتبي حسب تردد شاشتك.",
        },
        "frame_pacing" => CardSpec {
            risk: RiskLevel::Safe,
            vendor: VendorRequirement::Any,
            effects: EffectVector::new(1, 0, 0, 0, 1),
            summary_en: "Smooths interval timing between consecutive rendered frames to reduce micro-stutter.",
            summary_ar: "ينظّم الفواصل الزمنية بين الإطارات المتتالية لتقليل التقطيع الدقيق (Micro-stutter).",
            when_en: "Keep On for smoother 1% low frame times, especially when using an FPS cap.",
            when_ar: "أبقه مفعّلاً لتحسين 1% Low ومنع التذبذب خاصة مع وجود سقف إطارات.",
        },
        "upscaler" => CardSpec {
            risk: RiskLevel::Safe,
            vendor: VendorRequirement::Any,
            effects: EffectVector::new(3, 1, 0, 1, 0),
            summary_en: "Selects the temporal upscaling backend: NVIDIA DLSS, AMD FSR, Intel XeSS, or Title native.",
            summary_ar: "يختار محرك الترقية الذكية للصورة: DLSS لكروت NVIDIA أو FSR لكروت AMD/المحمول أو XeSS.",
            when_en: "Use DLSS on NVIDIA RTX, FSR on AMD GPUs and handheld APUs (like Radeon 780M), and XeSS on Intel Arc.",
            when_ar: "استخدم DLSS على كروت NVIDIA RTX، وFSR على كروت AMD والأجهزة المحمولة، وXeSS على Intel Arc.",
        },
        "upscaler_mode" => CardSpec {
            risk: RiskLevel::Safe,
            vendor: VendorRequirement::Any,
            effects: EffectVector::new(-3, -2, 0, 3, 0),
            summary_en: "Controls internal render resolution scale before upscaling (Performance, Balanced, Quality, Ultra Quality, Native).",
            summary_ar: "يحدد دقة الرندر الداخلية قبل الترقية (Performance للأداء، Balanced للتوازن، Quality للوضوح).",
            when_en: "Use Performance for max FPS, Balanced on handhelds/8 GB cards, and Quality on strong GPUs.",
            when_ar: "استخدم Performance لأعلى فريمات، وBalanced للمحمول وكروت 8 GB، وQuality للكروت القوية.",
        },
        "upscaler_sharpening" => CardSpec {
            risk: RiskLevel::Safe,
            vendor: VendorRequirement::Any,
            effects: EffectVector::new(0, 0, 0, 1, 0),
            summary_en: "Adjusts post-upscaling sharpening strength (0.0 to 1.0) to restore crispness after FSR/DLSS.",
            summary_ar: "يضبط قوة زيادة حدة الصورة بعد الترقية (من 0 إلى 1) لتعويض أي نعومة ناتجة عن FSR أو DLSS.",
            when_en: "0.2–0.3 gives crisp textures without ringing halos on FSR/DLSS Balanced and Performance.",
            when_ar: "قيمة 0.2 إلى 0.3 تعطي وضوحاً ممتازاً بدون حواف حادة مزعجة مع Balanced أو Performance.",
        },
        "upscaler_sharpener" => CardSpec {
            risk: RiskLevel::Safe,
            vendor: VendorRequirement::Any,
            effects: EffectVector::new(0, 0, 0, 1, 0),
            summary_en: "Chooses the sharpening filter algorithm (AMD RCAS, AMD CAS, or NVIDIA NIS).",
            summary_ar: "يختار خوارزمية زيادة الحدة (RCAS أو CAS أو NIS).",
            when_en: "RCAS is the cleanest default across both AMD and NVIDIA GPUs.",
            when_ar: "خوارزمية RCAS هي الأنقى والأكثر توازناً على جميع الكروت.",
        },
        "ray_reconstruction" => CardSpec {
            risk: RiskLevel::Caution,
            vendor: VendorRequirement::Nvidia,
            effects: EffectVector::new(-2, -2, 0, 2, 0),
            summary_en: "NVIDIA DLSS Ray Reconstruction replaces hand-tuned ray-tracing denoisers with an AI denoiser.",
            summary_ar: "ميزة DLSS Ray Reconstruction من NVIDIA لتحسين تنقية إضاءة وانعكاسات تتبع الأشعة بالذكاء الاصطناعي.",
            when_en: "NVIDIA RTX + DLSS only. Turn off if VRAM is tight or you want higher FPS; enable on 12 GB+ RTX 40/50 for Visual Quality.",
            when_ar: "لكروت NVIDIA RTX مع DLSS فقط. أوقفها عند ضيق VRAM أو لزيادة الفريمات، وفعّلها على كروت 12 GB+ للجودة القصوى.",
        },
        "raw_reflections" => CardSpec {
            risk: RiskLevel::Caution,
            vendor: VendorRequirement::Nvidia,
            effects: EffectVector::new(-1, 0, 0, 1, 0),
            summary_en: "Hands unfiltered reflection rays directly to DLSS Ray Reconstruction.",
            summary_ar: "يمرّر أشعة الانعكاسات الخام مباشرة إلى DLSS Ray Reconstruction لتحسين دقة التفاصيل.",
            when_en: "Only use when Ray Reconstruction is active on NVIDIA RTX GPUs.",
            when_ar: "تُستخدم فقط عندما تكون ميزة Ray Reconstruction مفعّلة على كرت NVIDIA.",
        },
        "neural_rendering" => CardSpec {
            risk: RiskLevel::Experimental,
            vendor: VendorRequirement::Nvidia,
            effects: EffectVector::new(-2, -2, 0, 1, -1),
            summary_en: "Experimental DLSS 5 neural post-processing pass over the finished frame.",
            summary_ar: "معالجة عصبية تجريبية (DLSS 5) فوق الصورة النهائية، تستهلك VRAM وقدرة GPU ملحوظة.",
            when_en: "Keep Off for stability and VRAM safety; never auto-enabled by optimization plans.",
            when_ar: "أبقها مطفأة للاستقرار وتوفير VRAM؛ ولا يفعّلها المحرك تلقائياً أبداً.",
        },
        "neural_rendering_scale"
        | "neural_rendering_passes"
        | "neural_rendering_style"
        | "neural_rendering_strength"
        | "neural_rendering_detail"
        | "neural_rendering_local_tone"
        | "neural_rendering_skin_detail"
        | "neural_rendering_auto_mask"
        | "neural_rendering_preset" => CardSpec {
            risk: RiskLevel::Experimental,
            vendor: VendorRequirement::Nvidia,
            effects: EffectVector::new(-1, -1, 0, 1, 0),
            summary_en: "Fine-tuning parameter for experimental DLSS 5 Neural Rendering.",
            summary_ar: "معامل ضبط تفصيلي لميزة المعالجة العصبية التجريبية DLSS 5.",
            when_en: "Only relevant if you manually opt into experimental Neural Rendering on a high-VRAM RTX GPU.",
            when_ar: "يُستخدم فقط إذا فعّلت المعالجة العصبية التجريبية يدوياً على كرت RTX عالي الذاكرة.",
        },
        "frame_generation" => CardSpec {
            risk: RiskLevel::Caution,
            vendor: VendorRequirement::Any,
            effects: EffectVector::new(3, -2, 0, 0, -1),
            summary_en: "Synthesizes intermediate frames (2x, 3x, 4x) to boost perceived smoothness at a small VRAM and latency cost.",
            summary_ar: "يولّد إطارات إضافية (2x/3x/4x) لمضاعفة السلاسة مقابل استهلاك بسيط من VRAM وزمن استجابة إضافي طفيف.",
            when_en: "Best when base FPS is >= 40 and VRAM has headroom. Avoid if VRAM is tight or on 30 FPS base rates.",
            when_ar: "الأفضل عندما تكون الإطارات الأساسية 40+ وتوجد مساحة VRAM؛ تجنّبه عند ضيق الذاكرة.",
        },
        "frame_generator" => CardSpec {
            risk: RiskLevel::Safe,
            vendor: VendorRequirement::Any,
            effects: EffectVector::new(0, 0, 0, 1, 0),
            summary_en: "Chooses which Frame Generation backend runs (DLSS FG on NVIDIA RTX 40/50, FSR FG on AMD/general GPUs).",
            summary_ar: "يختار محرك توليد الإطارات (DLSS FG لكروت NVIDIA RTX 40/50 أو FSR FG لكروت AMD وغيرها).",
            when_en: "Match your GPU vendor: DLSS on NVIDIA RTX 40/50 with Streamline, FSR on AMD GPUs.",
            when_ar: "طابق نوع كرتك: DLSS لكروت NVIDIA الحديثة، وFSR لكروت AMD.",
        },
        "reflex" => CardSpec {
            risk: RiskLevel::Safe,
            vendor: VendorRequirement::Nvidia,
            effects: EffectVector::new(0, 0, 0, 0, 3),
            summary_en: "NVIDIA Reflex Low Latency minimizes CPU-to-GPU render queue delay for snappier controls.",
            summary_ar: "تقنية NVIDIA Reflex لتقليل زمن الاستجابة بين التحكم والعرض على الشاشة.",
            when_en: "Enable On or Boost on NVIDIA GPUs (especially with Frame Generation); automatically off on AMD/Intel.",
            when_ar: "فعّلها (On أو Boost) على كروت NVIDIA وخاصة مع توليد الإطارات؛ ولا تُستخدم على AMD/Intel.",
        },
        "frame_warp" | "frame_warp_reach" => CardSpec {
            risk: RiskLevel::Experimental,
            vendor: VendorRequirement::Nvidia,
            effects: EffectVector::new(0, -1, 0, 0, 2),
            summary_en: "Experimental NVIDIA Reflex 2 Frame Warp reprojects camera movement right before display scanout.",
            summary_ar: "ميزة Reflex 2 Frame Warp التجريبية من NVIDIA لإعادة إسقاط حركة الكاميرا وتقليل التأخير.",
            when_en: "Experimental; keep Off in stability-first plans or when VRAM is constrained.",
            when_ar: "تجريبية؛ يُنصح بإبقائها مطفأة للاستقرار أو عند ضيق VRAM.",
        },
        "texture_detail" => CardSpec {
            risk: RiskLevel::Safe,
            vendor: VendorRequirement::Any,
            effects: EffectVector::new(1, 3, 0, -2, 0),
            summary_en: "Steps streamed texture mip levels down by 1 or 2 levels to recover substantial VRAM headroom.",
            summary_ar: "يخفض دقة القوام المحمّلة درجة أو درجتين لتوفير مساحة VRAM كبيرة ومنع التقطيع.",
            when_en: "Keep Full (default) while VRAM fits; drop 1 level down on 6–8 GB cards or when VRAM pressure is detected.",
            when_ar: "أبقه Full ما دامت VRAM كافية؛ وخفّضه درجة واحدة عند رصد ضغط VRAM أو على كروت 6–8 GB.",
        },
        "texture_sharpness" => CardSpec {
            risk: RiskLevel::Safe,
            vendor: VendorRequirement::Any,
            effects: EffectVector::new(0, 0, 0, 1, 0),
            summary_en: "Controls secondary mip bias applied to material textures during upscaling.",
            summary_ar: "يتحكم بحدة القوام التفصيلية المستخدمة مع الترقية الذكية.",
            when_en: "Leave on default for crisp textures; choose softer if distant surfaces shimmer.",
            when_ar: "اتركه على الافتراضي للوضوح، أو اختر softer إذا لاحظت وميضاً في القوام البعيدة.",
        },
        "anisotropic_filtering" => CardSpec {
            risk: RiskLevel::Safe,
            vendor: VendorRequirement::Any,
            effects: EffectVector::new(0, 0, 0, 2, 0),
            summary_en: "Forces 16x anisotropic texture filtering for crisp roads and angled surfaces with almost zero FPS cost.",
            summary_ar: "يفرض ترشيح قوام 16x لجعل الطرق والأسطح المائلة واضحة جداً بتكلفة أداء شبه معدومة.",
            when_en: "Keep on 16x (default) on virtually every GPU.",
            when_ar: "أبقه على 16x (الافتراضي) على جميع الكروت تقريباً.",
        },
        "full_reflections" => CardSpec {
            risk: RiskLevel::Safe,
            vendor: VendorRequirement::Any,
            effects: EffectVector::new(-2, -1, 0, 2, 0),
            summary_en: "Traces ray-traced reflections on the full-resolution grid even below Ultra.",
            summary_ar: "يحسب انعكاسات تتبع الأشعة على الشبكة الكاملة لجودة أعلى مقابل حمل أكبر على كرت الشاشة.",
            when_en: "Turn off on handhelds and mainstream GPUs for faster FPS; enable on high-end GPUs for Visual Quality.",
            when_ar: "أوقفه في المحمول والكروت المتوسطة لزيادة الفريمات؛ وفعّله في الكروت القوية لوضع الجودة.",
        },
        "draw_scale" => CardSpec {
            risk: RiskLevel::Safe,
            vendor: VendorRequirement::Any,
            effects: EffectVector::new(-2, -1, -2, 2, 0),
            summary_en: "Composite draw-distance scale affecting distant objects, grass LOD, and small-object culling.",
            summary_ar: "مقياس مسافة رسم العالم (المباني والأعشاب والتفاصيل البعيدة)، يؤثر على المعالج وكرت الشاشة معاً.",
            when_en: "Use 60–80% on handhelds/8 GB GPUs for smoother driving; 100% on balanced/high-end desktop rigs.",
            when_ar: "استخدم 60–80% في المحمول وكروت 8 GB لقيادة أسلس، و100% في الأجهزة المكتبية القوية.",
        },
        "crowd_density" => CardSpec {
            risk: RiskLevel::Safe,
            vendor: VendorRequirement::Any,
            effects: EffectVector::new(-2, 0, -3, 1, 0),
            summary_en: "Controls pedestrian crowd multiplier in open-world streets; strongly impacts CPU load.",
            summary_ar: "يتحكم بكثافة المشاة في الشوارع؛ يؤثر بشكل مباشر وقوي على استهلاك المعالج (CPU).",
            when_en: "Lower to 40–60% when CPU-bound or on handhelds; keep 75–100% on fast desktop CPUs.",
            when_ar: "خفّضه إلى 40–60% عند اختناق المعالج أو على الأجهزة المحمولة، وأبقه 75–100% على المعالجات المكتبية القوية.",
        },
        "traffic_density" => CardSpec {
            risk: RiskLevel::Safe,
            vendor: VendorRequirement::Any,
            effects: EffectVector::new(-2, -1, -3, 1, 0),
            summary_en: "Controls road and parked vehicle density; significantly impacts CPU simulation and streaming.",
            summary_ar: "يتحكم بكثافة السيارات والمرور؛ يؤثر بشدة على المعالج وتحميل العالم أثناء القيادة السريعة.",
            when_en: "Lower to 40–60% for higher 1% low FPS during fast driving or on handhelds.",
            when_ar: "خفّضه إلى 40–60% لتقليل التقطيع أثناء القيادة السريعة وعلى الأجهزة المحمولة.",
        },
        "motion_blur" | "motion_blur_limit" | "motion_blur_scale" => CardSpec {
            risk: RiskLevel::Safe,
            vendor: VendorRequirement::Any,
            effects: EffectVector::new(0, 0, 0, 0, 0),
            summary_en: "Controls camera and object motion blur effect.",
            summary_ar: "يتحكم بتأثير ضبابية الحركة (Motion Blur) أثناء تحريك الكاميرا أو القيادة.",
            when_en: "Turn off for clearer motion at high FPS; keep on for cinematic 30–40 FPS feel.",
            when_ar: "أوقفه لوضوح أعلى عند الإطارات العالية، أو أبقه مفعّلاً لإحساس سينمائي على 30–40 FPS.",
        },
        "depth_of_field" | "vignette" | "aim_vignette" | "dark_edges" | "heat_haze" => CardSpec {
            risk: RiskLevel::Caution,
            vendor: VendorRequirement::Any,
            effects: EffectVector::new(0, 0, 0, 0, 0),
            summary_en: "Screen-space post-processing effect toggle (keeps title look by default).",
            summary_ar: "تبديل مؤثر بصري بعد المعالجة (يُبقي مظهر اللعبة الأصلي افتراضياً).",
            when_en: "Leave on default unless you specifically dislike the effect.",
            when_ar: "اتركه على الافتراضي ما لم ترغب بإزالة المؤثر شخصياً.",
        },
        "first_person" | "first_person_fov" | "color_filter" | "gamma" | "scaling_mode" | "taa" | "sync_interval" | "rain_fix" => CardSpec {
            risk: RiskLevel::Safe,
            vendor: VendorRequirement::Any,
            effects: EffectVector::new(0, 0, 0, 1, 0),
            summary_en: "Visual presentation, camera, or color-tone preference setting.",
            summary_ar: "إعداد للعرض أو الكاميرا أو نغمة الألوان حسب التفضيل الشخصي.",
            when_en: "Adjust to taste; minimal direct VRAM or FPS cost.",
            when_ar: "اضبطه حسب ذوقك الشخصي؛ تأثيره على الأداء طفيف.",
        },
        "vision_enabled" | "vision_preset" | "vision_ultra_enabled" | "vision_ultra_preset"
        | "vision_split" | "vision_split_pos"
        | "vision_denoise" | "vision_clarity" | "vision_contrast" | "vision_vibrance" | "vision_warmth" => CardSpec {
            risk: RiskLevel::Safe,
            vendor: VendorRequirement::Any,
            effects: EffectVector::new(0, 0, 0, 2, 0),
            summary_en: "Black Wall Vision & Black Wall Vision ULTRA — two-tier native single-pass D3D12 visual clarity & cinema mastering engine (Tier 1 <0.35 ms, Tier 2 ULTRA 3-scale pyramid + tropical crystal water + atmospheric dehaze + optical bloom + skin lock ~0.7 ms; 0-byte shader diff, HUD 100% untouched, live F10 Split-Screen).",
            summary_ar: "Black Wall Vision وBlack Wall Vision ULTRA — محرك الوضوح والواقعية السينمائية بمستويين مستقلين في Direct3D 12 (المستوى الأول <0.35 ms، وULTRA بهرم نقاء ثلاثي + مياه فيروزية كريستالية + إزالة ضباب + توهّج شمس بصري + حماية البشرة ~0.7 ms؛ فرق 0 بايت في الشيدرز، حماية كاملة للـ HUD، ومقارنة شاشة منقسمة حيّة في F10).",
            when_en: "Toggle Vision or Vision ULTRA ON/OFF independently anytime! Choose Paradise Crystal for vibrant tropical island water, Cinema IMAX for 70mm depth, Hyper Photoreal for maximum clarity, or Vice Nightlife for neon glow.",
            when_ar: "قابل للتشغيل والإطفاء بضغطة زر لكل مستوى باستقلال تام! اختر جزر تايلاند الكريستالية للمياه الفيروزية الفاتحة، أو Cinema IMAX للطابع السينمائي، أو Hyper Photoreal لأقصى نقاء، أو Vice Nightlife لأجواء الليل.",
        },
        "menu_key" | "first_person_key" | "panel_key" => CardSpec {
            risk: RiskLevel::Safe,
            vendor: VendorRequirement::Any,
            effects: EffectVector::default(),
            summary_en: "In-game Black Wall keyboard shortcut (protected from automated AI edits).",
            summary_ar: "اختصار لوحة مفاتيح خاص بـ Black Wall (محمي ولا يعدّله المساعد تلقائياً منعاً لتعارض المودات).",
            when_en: "Change manually only if rebinding around external mods.",
            when_ar: "عدّله يدوياً فقط عند الحاجة لتنسيق أزرارك.",
        },
        "perf_overlay" | "panel_scale" | "perf_alerts" => CardSpec {
            risk: RiskLevel::Safe,
            vendor: VendorRequirement::Any,
            effects: EffectVector::default(),
            summary_en: "Controls Black Wall's lightweight in-game performance overlay and problem alerts.",
            summary_ar: "يتحكم بشريط الأداء الخفيف والتنبيهات الذكية داخل اللعبة عند حدوث ضغط VRAM أو اختناق.",
            when_en: "Keep Perf Alerts on Auto so Black Wall notifies you only when a real bottleneck occurs.",
            when_ar: "أبقِ Perf Alerts على Auto لتظهر التنبيهات فقط عند وجود مشكلة حقيقية.",
        },
        "left_stick_sensitivity" | "left_stick_curve" | "right_stick_sensitivity" | "right_stick_curve" => CardSpec {
            risk: RiskLevel::Safe,
            vendor: VendorRequirement::Any,
            effects: EffectVector::default(),
            summary_en: "Controller analog stick sensitivity and response curve (personal preference, never changed by AI).",
            summary_ar: "حساسية ومنحنى استجابة عصا التحكم (تفضيل شخصي لا يغيّره المساعد تلقائياً).",
            when_en: "Tune manually in Controls to match your preferred aim/movement feel.",
            when_ar: "اضبطها يدوياً من Controls لتناسب أسلوب لعبك.",
        },
        _ => return None,
    };
    Some(s)
}

fn untested_spec(key: &str) -> CardSpec {
    if key.contains("rt_") || key.contains("bvh") || key.contains("reflection") || key.contains("mirror") || key.contains("global_illumination") {
        CardSpec {
            risk: RiskLevel::Experimental,
            vendor: VendorRequirement::Any,
            effects: EffectVector::new(-2, -2, 0, 2, 0),
            summary_en: "Advanced engine ray-tracing, GI, or reflection quality override (Untested page; excluded from automatic AI plans for stability).",
            summary_ar: "إعداد محرك متقدم لتتبع الأشعة أو الانعكاسات أو الإضاءة الشاملة (ضمن قائمة Untested ولا يغيّره المساعد تلقائياً حفاظاً على الاستقرار).",
            when_en: "Leave on default unless testing custom high-VRAM visual profiles manually.",
            when_ar: "اتركه على الافتراضي إلا عند التجربة اليدوية على كروت ذات VRAM مرتفع.",
        }
    } else if key.contains("shadow") || key.contains("volumetric") || key.contains("water") || key.contains("lighting") || key.contains("ssro") {
        CardSpec {
            risk: RiskLevel::Experimental,
            vendor: VendorRequirement::Any,
            effects: EffectVector::new(-2, -1, 0, 2, 0),
            summary_en: "Advanced engine lighting, shadow, water, or volumetric quality override (Untested page; excluded from automatic AI plans).",
            summary_ar: "إعداد محرك متقدم للظلال أو الإضاءة أو المياه أو المؤثرات الحجمية (لا يعدّله المساعد تلقائياً حفاظاً على الاستقرار).",
            when_en: "Keep on default; use Black Wall's verified Console/Draw/Upscaler presets instead.",
            when_ar: "اتركه على الافتراضي واستخدم إعدادات الكونسول والترقية ومسافة الرسم المعتمدة.",
        }
    } else if key.contains("tex_") || key.contains("texture") || key.contains("mip") || key.contains("decoration") || key.contains("hair_gpu") {
        CardSpec {
            risk: RiskLevel::Experimental,
            vendor: VendorRequirement::Any,
            effects: EffectVector::new(-1, -2, 0, 2, 0),
            summary_en: "Advanced engine texture streaming or LOD bias parameter (Untested page; excluded from automatic AI plans).",
            summary_ar: "إعداد محرك متقدم لبث القوام ومسافات تفاصيلها (لا يلمسه المساعد تلقائياً لمنع ضغط الذاكرة أو الأعطال).",
            when_en: "Keep on default and use the verified Texture Detail setting instead.",
            when_ar: "اتركه على الافتراضي واستخدم إعداد Texture Detail المعتمد بدلاً منه.",
        }
    } else {
        CardSpec {
            risk: RiskLevel::Experimental,
            vendor: VendorRequirement::Any,
            effects: EffectVector::new(-1, 0, -1, 1, 0),
            summary_en: "Advanced internal engine tuning field (Untested page; kept read-only by automated assistant plans).",
            summary_ar: "إعداد محرك داخلي متقدم (ضمن Untested؛ محمي من التعديل التلقائي لضمان استقرار اللعبة).",
            when_en: "Leave on default unless experimenting manually.",
            when_ar: "اتركه على الافتراضي ما لم تقم بتجربة يدوية.",
        }
    }
}

fn controller_spec(key: &str) -> CardSpec {
    if key.starts_with("controller_remap_") || key.starts_with("controller_edge_") {
        CardSpec {
            risk: RiskLevel::Safe,
            vendor: VendorRequirement::Any,
            effects: EffectVector::default(),
            summary_en: "Custom controller button remapping (personal control preference; strictly protected from AI edits).",
            summary_ar: "إعادة تعيين أزرار يد التحكم (تفضيل شخصي محمي بالكامل ولا يغيّره المساعد).",
            when_en: "Configure manually in Settings → Controls.",
            when_ar: "عدّله يدوياً من الإعدادات ← Controls.",
        }
    } else {
        CardSpec {
            risk: RiskLevel::Safe,
            vendor: VendorRequirement::Any,
            effects: EffectVector::default(),
            summary_en: "Controller feedback, audio, lightbar, or adaptive trigger preference (never altered by performance plans).",
            summary_ar: "إعداد خاص بيد التحكم (الاهتزاز أو الإضاءة أو السماعة أو الزناد التكيفي؛ لا يغيّره المساعد).",
            when_en: "Adjust manually in Settings → Controls according to your controller.",
            when_ar: "اضبطه يدوياً من Controls حسب نوع يد التحكم لديك.",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// M1 CI Gate: Every single setting in `crates/larp-game/src/settings.rs`
    /// plus every tunable `LaunchOptions` key MUST have a complete bilingual
    /// Effect Card with valid ranges and strict Denylist separation.
    #[test]
    fn kb_covers_every_game_setting_and_respects_denylist() {
        let kb = knowledge_base();
        assert!(
            SETTINGS.len() >= 250,
            "expected full SETTINGS catalog, got {}",
            SETTINGS.len()
        );

        for def in SETTINGS {
            let card = kb
                .card(def.key)
                .unwrap_or_else(|| panic!("Missing KB EffectCard for SETTINGS key '{}'", def.key));
            assert!(!card.summary_en.trim().is_empty(), "empty summary_en for {}", def.key);
            assert!(!card.summary_ar.trim().is_empty(), "empty summary_ar for {}", def.key);
            assert!(!card.when_to_change_en.trim().is_empty(), "empty when_en for {}", def.key);
            assert!(!card.when_to_change_ar.trim().is_empty(), "empty when_ar for {}", def.key);
            assert!(card.effects.is_valid(), "out-of-range EffectVector for {}", def.key);

            let verified_page = def.page == Page::Picture || def.key == "lighting_quality";
            if is_denylisted(def.key) || !verified_page {
                assert!(
                    !card.tunable_by_assistant,
                    "denylisted or non-Picture key '{}' must NOT be tunable_by_assistant",
                    def.key
                );
            }
        }

        for &key in TUNABLE_LAUNCH_KEYS {
            assert!(!is_denylisted(key), "launch key '{key}' is also denylisted!");
            let card = kb.card(key).unwrap_or_else(|| panic!("Missing launch card '{key}'"));
            assert!(card.tunable_by_assistant, "launch key '{key}' must be tunable");
            assert_eq!(card.target, SettingTarget::LaunchOption);
            assert!(card.effects.is_valid());
        }

        for &key in TUNABLE_SETTINGS_KEYS {
            assert!(!is_denylisted(key), "settings key '{key}' is also denylisted!");
            assert!(
                SETTINGS
                    .iter()
                    .any(|s| s.key == key && (s.page == Page::Picture || key == "lighting_quality")),
                "tunable settings key '{key}' is missing or not a verified tunable setting"
            );
            let card = kb.card(key).unwrap_or_else(|| panic!("Missing settings card '{key}'"));
            assert!(card.tunable_by_assistant, "settings key '{key}' must be tunable");
        }

        assert!(ISSUE_CATALOG.len() >= 12);
        for issue in ISSUE_CATALOG {
            assert!(!issue.title_en.is_empty() && !issue.title_ar.is_empty());
            assert!(!issue.guidance_en.is_empty() && !issue.guidance_ar.is_empty());
            for &rel in issue.related_settings {
                assert!(kb.card(rel).is_some(), "issue {} references unknown key {rel}", issue.id);
            }
        }
    }

    #[test]
    fn kb_search_finds_bilingual_matches() {
        let kb = knowledge_base();
        let res = kb.search("vram", 5);
        assert!(!res.is_empty());
        let ar = kb.search("الزحام", 5);
        assert!(!ar.is_empty() || !kb.search("المشاة", 5).is_empty());
    }
}
