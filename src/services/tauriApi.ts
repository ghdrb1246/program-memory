// Rust 백엔드를 부르는 구현. invoke는 이 파일에서만 쓴다.
import { Channel, invoke } from '@tauri-apps/api/core'
import type { Api } from './api'
import { mockApi } from './mockApi'
import { scanCategories } from './platform'
import type { ApiError, ScanEvent, ScanResult, SystemInfo } from './types'

/** 백엔드가 읽을 수 있는 분류 */
const READY = ['apt', 'ppa', 'snap', 'flatpak']

/** 명령이 우리 형식이 아닌 오류를 내도(권한, 인자 오류) 화면은 같은 모양으로 다룬다. */
function toApiError(e: unknown): ApiError {
  return typeof e === 'object' && e !== null && 'code' in e ? (e as ApiError) : { code: 'INTERNAL', detail: String(e) }
}

export const tauriApi: Api = {
  ...mockApi, // 아직 백엔드가 없는 부분. 저장과 복원은 features로 막는다
  features: { demo: false, save: false, restore: false },

  systemInfo: () => invoke<SystemInfo>('system_info'),

  scanCategories: () => scanCategories().filter((c) => READY.includes(c.id)),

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
      invoke<Omit<ScanResult, 'settings'>>('start_scan', { onEvent: channel }).then(
        (r) => { if (!stopped) onDone({ ...r, settings: [] }) },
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
