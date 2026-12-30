import { icons } from './controls'
import type { ModChange } from './mods'
import { esc, renderSwitch } from './ui'
import { isArabicUi, renderNewBadge } from './v14-stability-rows'

export type CatalogSourceHost = 'git_hub' | 'git_hub_semver_tag' | 'gta_hub'
export type CatalogInstallMode = 'auto_zip' | 'auto_file' | 'vise_runner' | 'manual_release'
export type CatalogTargetKind = 'mods_dir' | 'vise_plugins' | 'vise_scripts' | 'runner_root'
export type CatalogSubTab = 'installed' | 'catalog'
export type CatalogCategory =
  | 'all'
  | 'loaders'
  | 'trainers'
  | 'pc_fixes'
  | 'phone'
  | 'fun'
  | 'multiplayer'

export interface CatalogItemView {
  id: string
  name: string
  author: string
  category: Exclude<CatalogCategory, 'all'>
  sourceHost?: CatalogSourceHost
  repo: string
  homepageUrl: string
  latestKnownTag: string
  installMode: CatalogInstallMode
  targetKind: CatalogTargetKind
  approxSize?: string
  requires: string[]
  conflictsWith: string[]
  hotkeys: string
  perfImpact: 'low' | 'medium' | 'high'
  summaryEn: string
  summaryAr: string
  detailsEn?: string
  detailsAr?: string
  includesEn?: string[]
  includesAr?: string[]
  notesEn: string
  notesAr: string
  isNew: boolean
  pinnedSha256: string | null
  installed: boolean
  installedVersion: string | null
  missingRequirements: string[]
  activeConflicts: string[]
  canRollback: boolean
  toggleKind?: 'file' | 'plugin' | 'script' | 'vise' | null
  toggleTarget?: string | null
  toggleEnabled?: boolean | null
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

export interface CatalogFilterOptions {
  autoOnly?: boolean
  installedOnly?: boolean
}

const CATEGORIES: readonly { id: CatalogCategory; en: string; ar: string }[] = [
  { id: 'all', en: 'All', ar: 'الكل' },
  { id: 'loaders', en: 'Loaders', ar: 'المحمّلات' },
  { id: 'trainers', en: 'Trainers', ar: 'قوائم التعديل' },
  { id: 'pc_fixes', en: 'PC Fixes & QoL', ar: 'إصلاحات الحاسوب' },
  { id: 'phone', en: 'Phone Apps', ar: 'تطبيقات الهاتف' },
  { id: 'fun', en: 'World & Fun', ar: 'العالم والمتعة' },
  { id: 'multiplayer', en: 'Multiplayer', ar: 'اللعب الجماعي' },
]

export function categoryLabel(cat: CatalogCategory, ar: boolean): string {
  const found = CATEGORIES.find(c => c.id === cat)
  return found ? (ar ? found.ar : found.en) : cat
}

export function renderModsSubTabs(
  activeTab: CatalogSubTab,
  catalogCount: number,
  installedCount: number,
): string {
  const ar = isArabicUi()
  const instLabel = ar ? `المثبّتة (${installedCount})` : `Installed (${installedCount})`
  const catLabel = ar ? `كتالوج المودات (${catalogCount})` : `Mods Catalog (${catalogCount})`
  return `<div class="mods-subtabs" role="tablist" aria-label="${esc(ar ? 'أقسام المودات' : 'Mods views')}">
    <button type="button" role="tab" class="mods-subtab" data-action="catalog-tab" data-subtab="installed"
      aria-selected="${activeTab === 'installed'}">${esc(instLabel)}</button>
    <button type="button" role="tab" class="mods-subtab" data-action="catalog-tab" data-subtab="catalog"
      aria-selected="${activeTab === 'catalog'}">${esc(catLabel)}${renderNewBadge()}</button>
  </div>`
}

/** Prominent discovery strip shown in Installed so users immediately see the full 49-mod catalog. */
export function renderCatalogPromoBanner(catalog: CatalogView | undefined): string {
  const ar = isArabicUi()
  const total = catalog?.items.length ?? 49
  const autoCount = catalog
    ? catalog.items.filter(i => i.installMode !== 'manual_release').length
    : 36
  const title = ar
    ? `كتالوج المودات الموثّق (${total} موداً — ${autoCount} بتثبيت مباشر)`
    : `Curated Mods Catalog (${total} verified mods · ${autoCount} one-click installs)`
  const desc = ar
    ? 'تصفّح جميع مودات AmericasLauncher والمجتمع مقسّمة في كتالوجات منظّمة مع تفاصيل كاملة لما يحتويه كل مود وفحص SHA-256.'
    : 'Browse every curated loader, trainer, PC fix, phone app, world expansion & multiplayer mod organized by category with full details & SHA-256 verification.'
  const btn = ar ? `فتح كتالوج المودات (${total})` : `Open Mods Catalog (${total})`
  return `<div class="catalog-promo-card">
    <div class="catalog-promo-body">
      <div class="vise-quick-head">
        <strong>${esc(title)}</strong>${renderNewBadge()}
      </div>
      <p>${esc(desc)}</p>
    </div>
    <div class="vise-quick-actions">
      <button type="button" class="btn primary sm" data-action="catalog-tab" data-subtab="catalog">
        ${icons.search}<span>${esc(btn)}</span>
      </button>
    </div>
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
      <button type="button" class="btn sm" data-action="catalog-inspect" data-mod-id="vise">
        <span>${esc(ar ? 'التفاصيل' : 'Details')}</span>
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

function targetLabel(kind: CatalogTargetKind, ar: boolean): string {
  switch (kind) {
    case 'mods_dir': return ar ? 'مجلد mods\\' : 'mods\\ folder'
    case 'vise_plugins': return ar ? 'إضافات VISE (plugins\\)' : 'VISE plugins\\'
    case 'vise_scripts': return ar ? 'سكربتات VISE (scripts\\)' : 'VISE scripts\\'
    case 'runner_root': return ar ? 'مجلد التشغيل (Runner Root)' : 'Runner Root'
  }
}

function sourceHostLabel(host: CatalogSourceHost | undefined): string {
  return host === 'gta_hub' ? 'GTAHub' : 'GitHub'
}

function loaderPill(item: CatalogItemView, ar: boolean): string {
  if (item.id === 'vise') {
    return `<span class="cat-pill">${esc(ar ? 'مجلد التشغيل' : 'Runner Root')}</span>`
  }
  if (item.requires.length > 0) {
    const reqs = item.requires.map(r => (r === 'vicehook' ? 'ViceHook' : r.toUpperCase())).join(' + ')
    const missing = item.missingRequirements.length > 0
    return `<span class="cat-pill ${missing ? 'cat-pill-warn' : ''}">${esc(ar ? `يتطلب: ${reqs}` : `Requires: ${reqs}`)}</span>`
  }
  return `<span class="cat-pill">${esc(ar ? 'مستقل (mods\\)' : 'Standalone')}</span>`
}

export function filterCatalogItems(
  items: readonly CatalogItemView[],
  category: CatalogCategory,
  query: string,
  opts?: CatalogFilterOptions,
): CatalogItemView[] {
  const q = query.trim().toLowerCase()
  return items.filter(item => {
    if (category !== 'all' && item.category !== category) return false
    if (opts?.autoOnly && item.installMode === 'manual_release') return false
    if (opts?.installedOnly && !item.installed) return false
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
      item.detailsEn ?? '',
      item.detailsAr ?? '',
      ...(item.includesEn ?? []),
      ...(item.includesAr ?? []),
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
  selectedModId?: string | null,
  opts?: CatalogFilterOptions,
): string {
  const ar = isArabicUi()
  if (!catalog) {
    return `<div class="cat-empty"><p>${esc(ar ? 'جارٍ تحميل كتالوج المودات…' : 'Loading mods catalog…')}</p></div>`
  }

  const filtered = filterCatalogItems(catalog.items, category, query, opts)
  const selectedItem =
    filtered.find(i => i.id === selectedModId)
    ?? catalog.items.find(i => i.id === selectedModId)
    ?? filtered[0]
    ?? null

  const catPills = CATEGORIES.map(cat => {
    const count = cat.id === 'all'
      ? catalog.items.length
      : catalog.items.filter(i => i.category === cat.id).length
    const active = cat.id === category
    return `<button type="button" class="cat-filter-pill" data-action="catalog-cat" data-category="${cat.id}"
      aria-pressed="${active}">${esc(ar ? cat.ar : cat.en)} <span class="cat-count">${count}</span></button>`
  }).join('')

  const autoCount = catalog.items.filter(i => i.installMode !== 'manual_release').length
  const instCount = catalog.items.filter(i => i.installed).length

  const quickFilters = `<div class="cat-quick-toggles">
    <button type="button" class="cat-filter-pill cat-filter-soft" data-action="catalog-toggle-auto"
      aria-pressed="${Boolean(opts?.autoOnly)}">${esc(ar ? `تثبيت مباشر فقط (${autoCount})` : `1-Click Install (${autoCount})`)}</button>
    <button type="button" class="cat-filter-pill cat-filter-soft" data-action="catalog-toggle-installed"
      aria-pressed="${Boolean(opts?.installedOnly)}">${esc(ar ? `المثبّتة فقط (${instCount})` : `Installed (${instCount})`)}</button>
  </div>`

  const warningBanner = !catalog.modsDirReady
    ? `<p class="callout" role="status">${esc(ar
      ? 'حدّد مسار blackwall.exe في الإعدادات ← المشغّل ← المجلدات أولاً لتفعيل التثبيت المباشر.'
      : 'Set blackwall.exe in Settings → Launcher → Folders first to enable direct installation.')}</p>`
    : ''

  const optInNote = `<div class="cat-toolbar-note">
    ${esc(ar
      ? `اضغط على أي مود لعرض تفاصيله الكاملة وما يحتويه قبل التثبيت · جميع الروابط الـ ${catalog.items.length} موثّقة ومفحوصة بدون أي تنزيل تلقائي ومع تحقق SHA-256 وحماية ضد السكربتات.`
      : `Click any mod to inspect its full description & contents before installing · All ${catalog.items.length} repositories are verified with zero auto-downloads, SHA-256 checks & safe archive filtering.`)}
  </div>`

  const listMarkup = renderGroupedCatalogList(filtered, selectedItem?.id ?? null, progress, ar, category === 'all')
  const detailMarkup = selectedItem
    ? renderModDetailPanel(selectedItem, catalog, busy, progress, ar)
    : `<div class="cat-detail-empty"><p>${esc(ar ? 'اختر موداً من القائمة لعرض تفاصيله.' : 'Select a mod from the catalog to view its full details.')}</p></div>`

  return `<div class="cat-shell">
    <div class="cat-toolbar">
      <div class="cat-toolbar-top">
        <div class="cat-search-wrap">
          <span class="search-icon">${icons.search}</span>
          <input type="search" class="input cat-search-input" id="catalog-search"
            data-catalog-search="1" value="${esc(query)}" autocomplete="off" spellcheck="false"
            placeholder="${esc(ar ? 'ابحث باسم المود، المطور، الاختصار أو الميزة…' : 'Search by mod name, author, hotkey, or feature…')}"
            aria-label="${esc(ar ? 'بحث في كتالوج المودات' : 'Search mods catalog')}">
        </div>
        ${quickFilters}
      </div>
      <div class="cat-filters" role="group" aria-label="${esc(ar ? 'تصنيفات المودات' : 'Mod categories')}">
        ${catPills}
      </div>
    </div>
    ${optInNote}
    ${warningBanner}
    <div class="cat-browser">
      <div class="cat-list-col" role="region" aria-label="${esc(ar ? 'قائمة المودات' : 'Catalog list')}">
        ${listMarkup}
      </div>
      <aside class="cat-detail-col" id="catalog-detail-panel" role="region" aria-label="${esc(ar ? 'تفاصيل المود المحدد' : 'Selected mod details')}">
        ${detailMarkup}
      </aside>
    </div>
  </div>`
}

function renderGroupedCatalogList(
  items: readonly CatalogItemView[],
  selectedId: string | null,
  progress: CatalogProgress | null | undefined,
  ar: boolean,
  groupByCategory: boolean,
): string {
  if (!items.length) {
    return `<div class="cat-empty"><p>${esc(ar ? 'لا توجد مودات مطابقة لبحثك.' : 'No mods match your filter.')}</p></div>`
  }

  if (!groupByCategory) {
    return `<div class="cat-tile-grid">${items.map(item => renderModTile(item, selectedId, progress, ar)).join('')}</div>`
  }

  const orderedCats = CATEGORIES.filter(c => c.id !== 'all')
  const sections: string[] = []
  for (const cat of orderedCats) {
    const group = items.filter(i => i.category === cat.id)
    if (!group.length) continue
    sections.push(`<section class="cat-group-section" data-catalog-group="${cat.id}">
      <header class="cat-group-head">
        <h3>${esc(ar ? cat.ar : cat.en)}</h3>
        <span class="cat-group-count">${group.length}</span>
      </header>
      <div class="cat-tile-grid">
        ${group.map(item => renderModTile(item, selectedId, progress, ar)).join('')}
      </div>
    </section>`)
  }
  return sections.join('')
}

function renderModTile(
  item: CatalogItemView,
  selectedId: string | null,
  progress: CatalogProgress | null | undefined,
  ar: boolean,
): string {
  const selected = item.id === selectedId
  const activeProg = progress && progress.id === item.id ? progress : null
  const summary = ar ? item.summaryAr : item.summaryEn
  const isManual = item.installMode === 'manual_release'

  const statusBadge = activeProg
    ? `<span class="cat-pill cat-pill-accent">${activeProg.percent}%</span>`
    : item.installed
      ? item.toggleEnabled === false
        ? `<span class="cat-pill cat-pill-warn">${esc(ar ? 'مثبّت (متوقف)' : 'Installed (Off)')}</span>`
        : `<span class="cat-pill cat-pill-ok">${esc(ar ? 'مثبّت ومفعّل' : 'Installed · On')}</span>`
      : isManual
        ? `<span class="cat-pill cat-pill-muted">${esc(ar ? 'إصدار رسمي' : 'Releases')}</span>`
        : `<span class="cat-pill cat-pill-muted">${esc(item.latestKnownTag)}</span>`

  const sizePill = item.approxSize
    ? `<span class="cat-pill cat-pill-muted" dir="ltr">${esc(item.approxSize)}</span>`
    : ''

  return `<button type="button" class="cat-tile${selected ? ' is-selected' : ''}${item.installed ? ' is-installed' : ''}"
    data-action="catalog-select" data-mod-id="${esc(item.id)}" data-catalog-card="${esc(item.id)}"
    aria-pressed="${selected}">
    <div class="cat-tile-head">
      <div class="cat-tile-title-wrap">
        <strong class="cat-tile-title"><bdi>${esc(item.name)}</bdi>${item.isNew ? renderNewBadge() : ''}</strong>
        <span class="cat-card-author" dir="ltr">${esc(item.author)}</span>
      </div>
      <div class="cat-tile-status">${statusBadge}</div>
    </div>
    <p class="cat-tile-summary">${esc(summary)}</p>
    <div class="cat-meta-row">
      ${loaderPill(item, ar)}
      ${sizePill}
      ${item.activeConflicts.length > 0 ? `<span class="cat-pill cat-pill-danger">${esc(ar ? 'تعارض' : 'Conflict')}</span>` : ''}
    </div>
  </button>`
}

export function renderModDetailPanel(
  item: CatalogItemView,
  catalog: CatalogView,
  busy: boolean,
  progress: CatalogProgress | null | undefined,
  ar: boolean,
): string {
  const activeProg = progress && progress.id === item.id ? progress : null
  const details = ar
    ? (item.detailsAr || item.summaryAr)
    : (item.detailsEn || item.summaryEn)
  const includes = ar
    ? (item.includesAr && item.includesAr.length ? item.includesAr : [item.summaryAr])
    : (item.includesEn && item.includesEn.length ? item.includesEn : [item.summaryEn])
  const notes = ar ? item.notesAr : item.notesEn
  const isManual = item.installMode === 'manual_release'
  const hostName = sourceHostLabel(item.sourceHost)

  const statusBadge = item.installed
    ? `<span class="cat-pill cat-pill-ok">${esc(
      item.installedVersion
        ? (ar ? `مثبّت (${item.installedVersion})` : `Installed (${item.installedVersion})`)
        : (ar ? 'مثبّت' : 'Installed'),
    )}</span>`
    : `<span class="cat-pill cat-pill-muted">${esc(item.latestKnownTag)}</span>`

  const alerts: string[] = []
  if (item.missingRequirements.length > 0) {
    const reqBtns = item.missingRequirements.map(reqId => {
      const reqSpec = catalog.items.find(x => x.id === reqId)
      const reqName = reqSpec?.name ?? reqId
      const reqCanAuto = reqSpec && reqSpec.installMode !== 'manual_release' && catalog.modsDirReady
      return `<div class="cat-alert cat-alert-warn cat-alert-with-btn">
        <span>${esc(ar ? `يتطلب تثبيت ${reqName} أولاً ليعمل هذا المود.` : `Requires ${reqName} to be installed first.`)}</span>
        ${reqCanAuto ? `<button type="button" class="btn sm primary" data-action="catalog-install" data-mod-id="${esc(reqId)}" ${busy ? 'disabled' : ''}>
          ${icons.download}<span>${esc(ar ? `تثبيت ${reqName}` : `Install ${reqName}`)}</span>
        </button>` : ''}
      </div>`
    }).join('')
    alerts.push(reqBtns)
  }

  if (item.activeConflicts.length > 0) {
    const names = item.activeConflicts.map(id => catalog.items.find(x => x.id === id)?.name ?? id).join(', ')
    alerts.push(`<div class="cat-alert cat-alert-danger">${esc(
      ar ? `تعارض محتمل مع مود مثبّت: ${names}` : `Potential conflict with installed mod: ${names}`,
    )}</div>`)
  }

  const installDisabled = busy || !catalog.modsDirReady
  const primaryBtn = isManual
    ? `<button type="button" class="btn primary" data-action="catalog-open" data-mod-id="${esc(item.id)}" data-releases="1">
        ${icons.download}<span>${esc(ar ? `فتح صفحة الإصدارات (${hostName})` : `Open Official Releases (${hostName})`)}</span>
      </button>`
    : `<button type="button" class="btn ${item.installed ? '' : 'primary'}" data-action="catalog-install" data-mod-id="${esc(item.id)}" ${installDisabled ? 'disabled' : ''}>
        ${icons.download}<span>${esc(
          activeProg
            ? `${activeProg.percent}%`
            : item.installed
              ? (ar ? 'تحديث / إعادة تثبيت' : 'Update / Reinstall')
              : (ar ? 'تثبيت مباشر' : 'Install Now'),
        )}</span>
      </button>`

  const rollbackBtn = item.canRollback
    ? `<button type="button" class="btn ghost" data-action="catalog-rollback" data-mod-id="${esc(item.id)}" ${busy ? 'disabled' : ''}>
        ${icons.revert}<span>${esc(ar ? 'إزالة / تراجع' : 'Uninstall / Rollback')}</span>
      </button>`
    : ''

  let inlineToggleHtml = ''
  if (item.installed && item.toggleKind) {
    let modChange: ModChange | null = null
    if (item.toggleKind === 'vise') modChange = { kind: 'vise' }
    else if (item.toggleKind === 'file' && item.toggleTarget) modChange = { kind: 'file', path: item.toggleTarget }
    else if ((item.toggleKind === 'plugin' || item.toggleKind === 'script') && item.toggleTarget) {
      modChange = { kind: item.toggleKind, name: item.toggleTarget }
    }
    if (modChange) {
      const enabled = item.toggleEnabled !== false
      const key = encodeURIComponent(JSON.stringify(modChange))
      inlineToggleHtml = `<label class="cat-inline-toggle">
        <span class="cat-inline-toggle-text">
          <strong>${esc(ar ? 'حالة المود في اللعبة' : 'Mod Active State')}</strong>
          <small>${esc(enabled ? (ar ? 'مفعّل — يعمل في التشغيل القادم' : 'Enabled — loads on next launch') : (ar ? 'متوقف مؤقتاً' : 'Disabled'))}</small>
        </span>
        ${renderSwitch('mod', key, item.name, enabled, busy)}
      </label>`
    }
  }

  const reqText = item.requires.length > 0
    ? item.requires.map(r => catalog.items.find(x => x.id === r)?.name ?? r).join(', ')
    : (ar ? 'مستقل (لا يوجد)' : 'None (Standalone)')

  const conflictText = item.conflictsWith.length > 0
    ? item.conflictsWith.map(c => catalog.items.find(x => x.id === c)?.name ?? c).join(', ')
    : (ar ? 'لا يوجد' : 'None known')

  return `<article class="cat-detail-card" data-detail-mod="${esc(item.id)}">
    <div class="cat-detail-head">
      <div class="cat-card-title-wrap">
        <h2 class="cat-detail-title"><bdi>${esc(item.name)}</bdi>${item.isNew ? renderNewBadge() : ''}</h2>
        <span class="cat-card-author" dir="ltr">${esc(item.author)} · ${esc(item.repo)}</span>
      </div>
      <div class="cat-detail-badges">
        ${statusBadge}
        <span class="cat-pill">${esc(hostName)}</span>
        ${item.pinnedSha256 ? '<span class="cat-pill cat-pill-ok">SHA-256</span>' : ''}
      </div>
    </div>

    ${alerts.join('')}
    ${activeProg ? renderProgressBar(activeProg) : ''}
    ${inlineToggleHtml}

    <div class="cat-detail-actions">
      ${primaryBtn}
      ${rollbackBtn}
      <button type="button" class="btn ghost" data-action="catalog-open" data-mod-id="${esc(item.id)}">
        <span>${esc(hostName)}</span>
      </button>
    </div>

    <div class="cat-detail-section">
      <h4>${esc(ar ? 'عن هذا المود' : 'About this Mod')}</h4>
      <p class="cat-detail-desc">${esc(details)}</p>
    </div>

    <div class="cat-detail-section">
      <h4>${esc(ar ? 'ماذا يحتوي المود' : 'What’s Included')}</h4>
      <ul class="cat-includes-list">
        ${includes.map(line => `<li>${esc(line)}</li>`).join('')}
      </ul>
    </div>

    <div class="cat-detail-specs">
      <div class="cat-spec">
        <span>${esc(ar ? 'التصنيف' : 'Category')}</span>
        <strong>${esc(categoryLabel(item.category, ar))}</strong>
      </div>
      <div class="cat-spec">
        <span>${esc(ar ? 'مسار التثبيت' : 'Install Target')}</span>
        <strong dir="ltr">${esc(targetLabel(item.targetKind, ar))}</strong>
      </div>
      <div class="cat-spec">
        <span>${esc(ar ? 'الحجم التقريبي' : 'Approx. Size')}</span>
        <strong dir="ltr">${esc(item.approxSize || '—')}</strong>
      </div>
      <div class="cat-spec">
        <span>${esc(ar ? 'الاختصارات' : 'Hotkeys')}</span>
        <strong dir="ltr">${esc(item.hotkeys)}</strong>
      </div>
      <div class="cat-spec">
        <span>${esc(ar ? 'المتطلبات' : 'Requirements')}</span>
        <strong>${esc(reqText)}</strong>
      </div>
      <div class="cat-spec">
        <span>${esc(ar ? 'التعارضات' : 'Conflicts')}</span>
        <strong>${esc(conflictText)}</strong>
      </div>
    </div>

    <div class="cat-detail-footer-meta">
      ${perfPill(item.perfImpact, ar)}
      <span class="cat-pill">${esc(isManual ? (ar ? 'مثبّت خارجي رسمي' : 'External Official Installer') : (ar ? 'تثبيت تلقائي آمن + تراجع' : 'Safe 1-Click + Rollback'))}</span>
    </div>

    <div class="cat-detail-notes">
      <strong>${esc(ar ? 'ملاحظات مهمة' : 'Notes & Compatibility')}</strong>
      <p>${esc(notes)}</p>
    </div>
  </article>`
}
