// Rust 백엔드를 부르는 구현. invoke는 이 파일에서만 쓴다.
import { invoke } from '@tauri-apps/api/core'
import type { Api } from './api'
import { mockApi } from './mockApi'
import type { SystemInfo } from './types'

export const tauriApi: Api = {
  ...mockApi, // 아직 백엔드가 없는 부분
  features: { demo: true, save: false, restore: false },

  systemInfo: () => invoke<SystemInfo>('system_info'),
}
