// Rust 백엔드를 부르는 구현. invoke는 이 파일에서만 쓴다.
import { Channel, invoke } from '@tauri-apps/api/core'
import type { Api } from './api'
import { mockApi } from './mockApi'
import { settingText } from './settingText'
import type { ApiError, Drive, SaveDir, SavedProfile, ScanEvent, ScanResult, SettingItem, SystemInfo } from './types'

/** 설정은 원래 값으로 받아 여기서 문구를 붙인다 */
type RawScanResult = Omit<ScanResult, 'settings'> & {
  settings: (Omit<SettingItem, 'value'> & { values: Record<string, unknown> })[]
}

const withText = (r: RawScanResult): ScanResult => ({
  ...r,
  settings: r.settings.map(({ values, ...item }) => ({ ...item, value: settingText(item.id, values) })),
})

/** 명령이 우리 형식이 아닌 오류를 내도(권한, 인자 오류) 화면은 같은 모양으로 다룬다. */
function toApiError(e: unknown): ApiError {
  return typeof e === 'object' && e !== null && 'code' in e ? (e as ApiError) : { code: 'INTERNAL', detail: String(e) }
}

const call = <T>(command: string, args?: Record<string, unknown>) =>
  invoke<T>(command, args).catch((e) => { throw toApiError(e) })

export const tauriApi: Api = {
  ...mockApi, // 아직 백엔드가 없는 부분. 복원은 features로 막는다
  features: { demo: false, restore: false },

  systemInfo: () => invoke<SystemInfo>('system_info'),

  listDrives: () => call<Drive[]>('list_drives'),
  checkSaveDir: (dir) => call<SaveDir>('check_save_dir', { dir }),
  pickSaveDir: () => call<string | null>('pick_save_dir'),
  saveProfile: (request) => call<SavedProfile>('save_profile', { request }),

  copyInstaller: (dir) => call<string | null>('copy_installer', { dir }),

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
