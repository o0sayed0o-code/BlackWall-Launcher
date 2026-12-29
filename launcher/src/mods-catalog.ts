import { icons } from './controls'
import { esc } from './ui'
import { isArabicUi, renderNewBadge } from './v14-stability-rows'

export type CatalogInstallMode = 'auto_zip' | 'auto_file' | 'vise_runner' | 'manual_release'
export type CatalogTargetKind = 'mods_dir' | 'vise_plugins' | 'runner_root'
export type CatalogSubTab = 'installed' | 'catalog'
export type CatalogCategory = 'all' | 'loaders' | 'trainers' | 'phone' | 'controls' | 'extensions' | 'multiplayer'

export interface CatalogItemView {
  id: string
  name: string
  author: string
  category: Exclude<CatalogCategory, 'all'>
  repo: string
  homepageUrl: string
  latestKnownTag: string
  installMode: CatalogInstallMode
  targetKind: CatalogTargetKind
  requires: string[]
  conflictsWith: string[]
  hotkeys: string
  perfImpact: 'low' | 'medium' | 'high'
  summaryEn: string
  summaryAr: string
  notesEn: string
  notesAr: string
  isNew: boolean
  pinnedSha256: string | null
  installed: boolean
  installedVersion: string | null
  missingRequirements: string[]
  activeConflicts: string[]
  canRollback: boolean
}

export interface CatalogView {
  items: CatalogItemView[]
  viseInstalled: boolean
  viseEnabled: boolean
  vicehookInstalled: boolean
  modsDirReady: boolean
}

export interface CatalogProgress {
  id: string
  stage: string
  percent: number
  detail: string
}

const CATEGORIES: readonly { id: CatalogCategory; en: string; ar: string }[] = [
  { id: 'all', en: 'All', ar: 'الكل' },
  { id: 'loaders', en: 'Loaders', ar: 'المحمّلات' },
  { id: 'trainers', en: 'Trainers', ar: 'قوائم التعديل' },
  { id: 'phone', en: 'Phone Apps', ar: 'تطبيقات الهاتف' },
  { id: 'controls', en: 'Controls & QoL', ar: 'التحكم' },
  { id: 'extensions', en: 'Extensions', ar: 'الإضافات' },
  { id: 'multiplayer', en: 'Multiplayer', ar: 'اللعب الجماعي' },
]

export function renderModsSubTabs(
  activeTab: CatalogSubTab,
  catalogCount: number,
  installedCount: number,
): string {
  const ar = isArabicUi()
  const instLabel = ar ? `المثبّتة (${installedCount})` : `Installed (${installedCount})`
  const catLabel = ar ? `استعراض المودات (${catalogCount})` : `Browse Catalog (${catalogCount})`
  return `<div class="mods-subtabs" role="tablist" aria-label="${esc(ar ? 'أقسام المودات' : 'Mods views')}">
    <button type="button" role="tab" class="mods-subtab" data-action="catalog-tab" data-subtab="installed"
      aria-selected="${activeTab === 'installed'}">${esc(instLabel)}</button>
    <button type="button" role="tab" class="mods-subtab" data-action="catalog-tab" data-subtab="catalog"
      aria-selected="${activeTab === 'catalog'}">${esc(catLabel)}${renderNewBadge()}</button>
  </div>`
}

/** Compact opt-in VISE v1.2.1 quick-install banner shown inside Installed when VISE is not yet present. */
export function renderViseQuickCard(
  catalog: CatalogView | undefined,
  busy: boolean,
  progress?: CatalogProgress | null,
): string {
  if (!catalog || catalog.viseInstalled) return ''
  const vise = catalog.items.find(i => i.id === 'vise')
  if (!vise) return ''
  const ar = isArabicUi()
  const activeProg = progress && progress.id === 'vise' ? progress : null
  const title = ar ? 'موسّع السكربتات VISE v1.2.1 (اختياري)' : 'VISE v1.2.1 Script Extender (Opt-In)'
  const desc = ar ? vise.summaryAr : vise.summaryEn
  const btnText = activeProg
    ? `${activeProg.percent}%`
    : ar
      ? 'تثبيت VISE v1.2.1 (تحقق SHA-256)'
      : 'Install VISE v1.2.1 (SHA-256 Verified)'
  const disabled = busy || !catalog.modsDirReady
  return `<div class="vise-quick-card">
    <div class="vise-quick-body">
      <div class="vise-quick-head">
        <strong>${esc(title)}</strong>${renderNewBadge()}
        <span class="cat-pill cat-pill-ok">SHA-256</span>
      </div>
      <p>${esc(desc)}</p>
      ${activeProg ? renderProgressBar(activeProg) : ''}
    </div>
    <div class="vise-quick-actions">
      <button type="button" class="btn primary sm" data-action="catalog-install" data-mod-id="vise" ${disabled ? 'disabled' : ''}>
        ${icons.download}<span>${esc(btnText)}</span>
      </button>
      <button type="button" class="btn ghost sm" data-action="catalog-open" data-mod-id="vise">GitHub</button>
    </div>
  </div>`
}

function renderProgressBar(p: CatalogProgress): string {
  const pct = Math.max(0, Math.min(100, Math.round(p.percent)))
  return `<div class="cat-progress" role="progressbar" aria-valuenow="${pct}" aria-valuemin="0" aria-valuemax="100">
    <div class="cat-progress-track"><span class="cat-progress-fill" style="width:${pct}%"></span></div>
    <small>${esc(p.detail)}</small>
  </div>`
}

function perfPill(impact: CatalogItemView['perfImpact'], ar: boolean): string {
  const map = {
    low: { en: 'Perf: Low', ar: 'الأداء: خفيف', cls: 'cat-pill-ok' },
    medium: { en: 'Perf: Medium', ar: 'الأداء: متوسط', cls: 'cat-pill-warn' },
    high: { en: 'Perf: Heavy', ar: 'الأداء: مرتفع', cls: 'cat-pill-danger' },
  } as const
  const entry = map[impact] ?? map.low
  return `<span class="cat-pill ${entry.cls}">${esc(ar ? entry.ar : entry.en)}</span>`
}

function loaderPill(item: CatalogItemView, ar: boolean): string {
  if (item.targetKind === 'runner_root') {
    return `<span class="cat-pill">${esc(ar ? 'مجلد التشغيل' : 'Runner Root')}</span>`
  }
  if (item.requires.length > 0) {
    const reqs = item.requires.map(r => (r === 'vicehook' ? 'ViceHook' : r.toUpperCase())).join(' + ')
    const missing = item.missingRequirements.length > 0
    return `<span class="cat-pill ${missing ? 'cat-pill-warn' : ''}">${esc(ar ? `يتطلب: ${reqs}` : `Requires: ${reqs}`)}</span>`
  }
  return `<span class="cat-pill">${esc(ar ? 'مستقل (mods\\)' : 'Standalone (mods\\)')}</span>`
}

export function filterCatalogItems(
  items: readonly CatalogItemView[],
  category: CatalogCategory,
  query: string,
): CatalogItemView[] {
  const q = query.trim().toLowerCase()
  return items.filter(item => {
    if (category !== 'all' && item.category !== category) return false
    if (!q) return true
    const hay = [
      item.id,
      item.name,
      item.author,
      item.repo,
      item.category,
      item.hotkeys,
      item.summaryEn,
      item.summaryAr,
      item.notesEn,
      item.notesAr,
    ]
      .join(' ')
      .toLowerCase()
    return hay.includes(q)
  })
}

export function renderModCatalog(
  catalog: CatalogView | undefined,
  category: CatalogCategory,
  query: string,
  busy: boolean,
  progress?: CatalogProgress | null,
): string {
  const ar = isArabicUi()
  if (!catalog) {
    return `<div class="cat-empty"><p>${esc(ar ? 'جارٍ تحميل كتالوج المودات…' : 'Loading mods catalog…')}</p></div>`
  }

  const filtered = filterCatalogItems(catalog.items, category, query)
  const catPills = CATEGORIES.map(cat => {
    const count = cat.id === 'all'
      ? catalog.items.length
      : catalog.items.filter(i => i.category === cat.id).length
    const active = cat.id === category
    return `<button type="button" class="cat-filter-pill" data-action="catalog-cat" data-category="${cat.id}"
      aria-pressed="${active}">${esc(ar ? cat.ar : cat.en)} <span class="cat-count">${count}</span></button>`
  }).join('')

  const warningBanner = !catalog.modsDirReady
    ? `<p class="callout" role="status">${esc(ar
      ? 'حدّد مسار blackwall.exe في الإعدادات ← المشغّل ← المجلدات أولاً لتفعيل التثبيت المباشر.'
      : 'Set blackwall.exe in Settings → Launcher → Folders first to enable direct installation.')}</p>`
    : ''

  const optInNote = `<div class="cat-toolbar-note">
    ${esc(ar
      ? 'جميع الروابط موثّقة من GitHub — لا يتم تنزيل أي ملف تلقائياً إلا عند ضغطك على زر التثبيت مع فحص SHA-256 وحماية ضد الملفات التنفيذية.'
      : 'All links are verified GitHub repositories — zero automatic downloads; files install only when you click Install, with SHA-256 checks & safe archive filtering.')}
  </div>`

  const cards = filtered.length
    ? filtered.map(item => renderCatalogCard(item, catalog, busy, progress, ar)).join('')
    : `<div class="cat-empty"><p>${esc(ar ? 'لا توجد مودات مطابقة لبحثك.' : 'No mods match your search.')}</p></div>`

  return `<div class="cat-shell">
    <div class="cat-toolbar">
      <div class="cat-search-wrap">
        <span class="search-icon">${icons.search}</span>
        <input type="search" class="input cat-search-input" id="catalog-search"
          data-catalog-search="1" value="${esc(query)}" autocomplete="off" spellcheck="false"
          placeholder="${esc(ar ? 'ابحث باسم المود، المطور، الاختصار أو الوصف…' : 'Search by mod name, author, hotkey, or feature…')}"
          aria-label="${esc(ar ? 'بحث في كتالوج المودات' : 'Search mods catalog')}">
      </div>
      <div class="cat-filters" role="group" aria-label="${esc(ar ? 'تصنيفات المودات' : 'Mod categories')}">
        ${catPills}
      </div>
    </div>
    ${optInNote}
    ${warningBanner}
    <div class="cat-grid">${cards}</div>
  </div>`
}

function renderCatalogCard(
  item: CatalogItemView,
  catalog: CatalogView,
  busy: boolean,
  progress: CatalogProgress | null | undefined,
  ar: boolean,
): string {
  const activeProg = progress && progress.id === item.id ? progress : null
  const summary = ar ? item.summaryAr : item.summaryEn
  const notes = ar ? item.notesAr : item.notesEn
  const isManual = item.installMode === 'manual_release'

  const statusBadge = item.installed
    ? `<span class="cat-pill cat-pill-ok">${esc(
      item.installedVersion
        ? (ar ? `مثبّت (${item.installedVersion})` : `Installed (${item.installedVersion})`)
        : (ar ? 'مثبّت' : 'Installed'),
    )}</span>`
    : `<span class="cat-pill cat-pill-muted">${esc(item.latestKnownTag)}</span>`

  const alerts: string[] = []
  if (item.missingRequirements.length > 0) {
    const names = item.missingRequirements.map(id => catalog.items.find(x => x.id === id)?.name ?? id).join(', ')
    alerts.push(`<div class="cat-alert cat-alert-warn">${esc(
      ar ? `يتطلب تثبيت: ${names}` : `Requires: ${names}`,
    )}</div>`)
  }
  if (item.activeConflicts.length > 0) {
    const names = item.activeConflicts.map(id => catalog.items.find(x => x.id === id)?.name ?? id).join(', ')
    alerts.push(`<div class="cat-alert cat-alert-danger">${esc(
      ar ? `تعارض محتمل مع مود مثبّت: ${names}` : `Potential conflict with installed mod: ${names}`,
    )}</div>`)
  }

  const installDisabled = busy || !catalog.modsDirReady
  const primaryBtn = isManual
    ? `<button type="button" class="btn sm" data-action="catalog-open" data-mod-id="${esc(item.id)}" data-releases="1">
        ${icons.download}<span>${esc(ar ? 'فتح صفحة GitHub' : 'Open GitHub Releases')}</span>
      </button>`
    : `<button type="button" class="btn sm ${item.installed ? '' : 'primary'}" data-action="catalog-install" data-mod-id="${esc(item.id)}" ${installDisabled ? 'disabled' : ''}>
        ${icons.download}<span>${esc(
          activeProg
            ? `${activeProg.percent}%`
            : item.installed
              ? (ar ? 'تحديث / إعادة تثبيت' : 'Update / Reinstall')
              : (ar ? 'تثبيت' : 'Install'),
        )}</span>
      </button>`

  const rollbackBtn = item.canRollback
    ? `<button type="button" class="btn sm ghost" data-action="catalog-rollback" data-mod-id="${esc(item.id)}" ${busy ? 'disabled' : ''}>
        ${icons.revert}<span>${esc(ar ? 'إزالة / تراجع' : 'Uninstall / Rollback')}</span>
      </button>`
    : ''

  return `<article class="cat-card${item.installed ? ' is-installed' : ''}" data-catalog-card="${esc(item.id)}">
    <div class="cat-card-head">
      <div class="cat-card-title-wrap">
        <h3 class="cat-card-title"><bdi>${esc(item.name)}</bdi>${item.isNew ? renderNewBadge() : ''}</h3>
        <span class="cat-card-author" dir="ltr">${esc(item.author)} · ${esc(item.repo)}</span>
      </div>
      <div class="cat-card-status">${statusBadge}</div>
    </div>
    <p class="cat-card-summary">${esc(summary)}</p>
    <p class="cat-card-notes">${esc(notes)}</p>
    <div class="cat-meta-row">
      ${loaderPill(item, ar)}
      ${perfPill(item.perfImpact, ar)}
      <span class="cat-pill" dir="ltr">${esc(item.hotkeys)}</span>
      ${item.pinnedSha256 ? '<span class="cat-pill cat-pill-ok">SHA-256</span>' : ''}
    </div>
    ${alerts.join('')}
    ${activeProg ? renderProgressBar(activeProg) : ''}
    <div class="cat-card-actions">
      ${primaryBtn}
      ${rollbackBtn}
      <button type="button" class="btn sm ghost" data-action="catalog-open" data-mod-id="${esc(item.id)}">GitHub</button>
    </div>
  </article>`
}
