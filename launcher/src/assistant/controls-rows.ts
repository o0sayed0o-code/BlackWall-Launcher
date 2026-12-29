import { flashSaved } from '../feedback'
import { saveConfig } from '../persistence'
import { state } from '../state'
import { esc } from '../ui'
import { aiEsc, aiStr } from './copy'
import { ensureAssistantConfig } from './store'

function switchMarkup(key: string, checked: boolean, aria: string): string {
  return `<span class="switch">
    <input type="checkbox" role="switch" id="assistant-pref-${esc(key)}" data-assistant-pref="${esc(key)}"
      aria-label="${esc(aria)}"${checked ? ' checked' : ''}>
    <span class="switch-track" aria-hidden="true"></span>
  </span>`
}

export function renderAssistantLauncherSection(): string {
  const cfg = ensureAssistantConfig(state.config)
  return `
    <div class="adv-section">
      <h3 class="adv-section-title">${aiEsc('launcherSectionTitle')}</h3>
      <div class="flat-rows">
        <div class="setting-row" data-row-key="assistantEnabled">
          <div class="setting-info">
            <div class="setting-label-row">
              <label class="setting-label" for="assistant-pref-enabled">${aiEsc('enableAssistantLabel')}</label>
            </div>
            <p class="setting-desc">${aiEsc('enableAssistantDesc')}</p>
          </div>
          <div class="setting-control-cell">
            <button type="button" class="btn sm" data-action="open-assistant">✦ ${aiEsc('openAssistantBtn')}</button>
            ${switchMarkup('enabled', cfg.enabled, aiStr('enableAssistantLabel'))}
          </div>
        </div>
        <div class="setting-row" data-row-key="assistantLiveMonitoring">
          <div class="setting-info">
            <div class="setting-label-row">
              <label class="setting-label" for="assistant-pref-liveMonitoring">${aiEsc('liveMonitorLabel')}</label>
            </div>
            <p class="setting-desc">${aiEsc('liveMonitorDesc')}</p>
          </div>
          <div class="setting-control-cell">
            ${switchMarkup('liveMonitoring', cfg.liveMonitoring, aiStr('liveMonitorLabel'))}
          </div>
        </div>
        <div class="setting-row" data-row-key="assistantPostPopup">
          <div class="setting-info">
            <div class="setting-label-row">
              <label class="setting-label" for="assistant-pref-postSessionPopup">${aiEsc('postPopupLabel')}</label>
            </div>
            <p class="setting-desc">${aiEsc('postPopupDesc')}</p>
          </div>
          <div class="setting-control-cell">
            ${switchMarkup('postSessionPopup', cfg.postSessionPopup, aiStr('postPopupLabel'))}
          </div>
        </div>
        <div class="setting-row" data-row-key="assistantInGameNotices">
          <div class="setting-info">
            <div class="setting-label-row">
              <label class="setting-label" for="assistant-pref-inGameNotices">${aiEsc('inGameNoticesLabel')}</label>
            </div>
            <p class="setting-desc">${aiEsc('inGameNoticesDesc')}</p>
          </div>
          <div class="setting-control-cell">
            ${switchMarkup('inGameNotices', cfg.inGameNotices, aiStr('inGameNoticesLabel'))}
          </div>
        </div>
      </div>
    </div>`
}

export async function updateAssistantPref(
  key: 'enabled' | 'liveMonitoring' | 'postSessionPopup' | 'inGameNotices',
  checked: boolean,
  onSynced: () => void,
): Promise<void> {
  const cfg = ensureAssistantConfig(state.config)
  cfg[key] = checked
  onSynced()
  await saveConfig().catch(() => undefined)
  flashSaved(aiStr('assistantName'))
}
