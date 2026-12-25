// Rust 백엔드를 부르는 구현. invoke는 이 파일에서만 쓴다.
import { Channel, invoke } from '@tauri-apps/api/core'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import type { Api } from './api'
import { scanCategories } from './platform'
import { recordLogEntry } from './recordLog'
import { settingText } from './settingText'
import type {
  ApiError, Drive, FoundProfiles, PlanSetting, ProfileSummary, RawLogEntry, RestoreEvent, RestorePlan, RestoreSummary, RevertedSettings,
  SaveDir, SavedInstaller, SavedProfile, ScanEvent, ScanResult, SettingItem, SystemInfo,
} from './types'

/** 설정은 원래 값으로 받아 여기서 문구를 붙인다 */
type RawScanResult = Omit<ScanResult, 'settings'> & {
  settings: (Omit<SettingItem, 'value'> & { values: Record<string, unknown> })[]
}

const withText = (r: RawScanResult): ScanResult => ({
  ...r,
  settings: r.settings.map(({ values, ...item }) => ({ ...item, value: settingText(item.id, values) })),
})

type Values = Record<string, unknown>
type RawPlan = Omit<RestorePlan, 'settings' | 'recordLog'> & {
  settings: (Omit<PlanSetting, 'value' | 'currentValue'> & { values: Values; currentValues?: Values })[]
  recordLog: RawLogEntry[]
}

const planWithText = (p: RawPlan): RestorePlan => ({
  ...p,
  settings: p.settings.map(({ values, currentValues, ...item }) => ({
    ...item, value: settingText(item.id, values), currentValue: currentValues && settingText(item.id, currentValues),
  })),
  recordLog: p.recordLog.map(recordLogEntry),
})

/** 명령이 우리 형식이 아닌 오류를 내도(권한, 인자 오류) 화면은 같은 모양으로 다룬다. */
function toApiError(e: unknown): ApiError {
  return typeof e === 'object' && e !== null && 'code' in e ? (e as ApiError) : { code: 'INTERNAL', detail: String(e) }
}

const call = <T>(command: string, args?: Record<string, unknown>) =>
  invoke<T>(command, args).catch((e) => { throw toApiError(e) })

export const tauriApi: Api = {
  // 새로 설치한 Ubuntu에서 끝까지 확인했다(docs/gate-result.md).
  features: { demo: false, formatReady: true },

  scanCategories: () => scanCategories(),

  systemInfo: () => invoke<SystemInfo>('system_info'),
  exportLog: (name, text) => call<string | null>('export_log', { name, text }),

  listDrives: () => call<Drive[]>('list_drives'),
  checkSaveDir: (dir) => call<SaveDir>('check_save_dir', { dir }),
  pickSaveDir: (title, start) => call<string | null>('pick_save_dir', { title, start }),
  saveProfile: (request) => call<SavedProfile>('save_profile', { request }),

  copyInstaller: (dir) => call<SavedInstaller>('copy_installer', { dir }),

  findProfiles: () => call<FoundProfiles>('find_profiles'),
  pickProfile: () => call<ProfileSummary | null>('pick_profile'),
  openProfile: (path) => call<ProfileSummary>('open_profile', { path }),

  buildRestorePlan: (profile) => call<RawPlan>('build_restore_plan', { path: profile.path }).then(planWithText),

  startRestore: (planId, ids, onEvent) =>
    call<RestoreSummary>('start_restore', { planId, ids, onEvent: new Channel<RestoreEvent>(onEvent) }),
  controlRestore: (restoreId, command) => { void call('control_restore', { restoreId, command }) },
  retryTasks: (restoreId, ids, onEvent) =>
    call<RestoreSummary>('retry_tasks', { restoreId, ids, onEvent: new Channel<RestoreEvent>(onEvent) }),
  revertSettings: (restoreId) => call<RevertedSettings>('revert_settings', { restoreId }),
  endRestore: (restoreId) => { void call('end_restore', { restoreId }) },

  // 웹뷰의 끌어 놓기는 경로를 주지 않아 Tauri의 것을 쓴다.
  watchFileDrop({ onOver, onDrop }) {
    const stop = getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (payload.type === 'enter') onOver(true)
      if (payload.type === 'leave' || payload.type === 'drop') onOver(false)
      if (payload.type === 'drop' && payload.paths[0]) onDrop(payload.paths[0])
    })
    return () => { void stop.then((unlisten) => unlisten()) }
  },

  startScan({ onEvent, onDone, onError }) {
    let stopped = false
    let scanId = ''
    const cancel = () => { void invoke('cancel_scan', { scanId }) }
    const channel = new Channel<ScanEvent>((event) => {
      if (event.type === 'started') {
        scanId = event.scanId
        if (stopped) cancel()
      }
      if (!stopped) onEvent(event)
    })
    // 화면이 바로 사라지면(개발 중 StrictMode) 시작하지 않는다.
    const timer = setTimeout(() => {
      invoke<RawScanResult>('start_scan', { onEvent: channel }).then(
        (r) => { if (!stopped) onDone(withText(r)) },
        (e) => { if (!stopped) onError(toApiError(e)) },
      )
    })
    return () => {
      stopped = true
      clearTimeout(timer)
      if (scanId) cancel()
    }
  },
}
