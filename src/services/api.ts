// 화면이 쓰는 서비스 인터페이스와 구현 선택.
// Ubuntu 데스크톱 앱은 Rust 백엔드(tauriApi), 브라우저와 macOS는 예시 데이터(mockApi)를 쓴다.
import { isTauri } from '@tauri-apps/api/core'
import { mockApi } from './mockApi'
import { platform } from './platform'
import { tauriApi } from './tauriApi'
import type {
  Drive, ProfileSummary, RestorePlan, RestoreTask, ScanResult, SystemInfo,
} from './types'

export interface ScanProgress {
  percent: number
  /** 끝난 분류 수 (SCAN_CATEGORIES 순서) */
  doneCategories: number
}

export interface RestoreHandle {
  pause(): void
  resume(): void
  cancel(): void
}

/** 이 구현이 실제로 할 수 있는 일. 화면은 이 값으로 예시 표시와 잠금을 정한다. */
export interface Features {
  /** 예시 데이터를 보여 주는지 */
  demo: boolean
  save: boolean
  restore: boolean
}

export interface Api {
  features: Features
  systemInfo(): Promise<SystemInfo>
  scanCategories(): { id: string; label: string; count: number }[]
  startScan(onProgress: (p: ScanProgress) => void, onDone: (r: ScanResult) => void): () => void
  listDrives(): Promise<Drive[]>
  saveProfile(fileName: string, dir: string): Promise<{ fullPath: string }>
  copyInstaller(dir: string): Promise<{ fullPath: string }>
  findProfiles(): Promise<{ profiles: ProfileSummary[]; searched: string }>
  buildRestorePlan(profile: ProfileSummary): Promise<RestorePlan>
  startRestore(
    tasks: RestoreTask[],
    onUpdate: (tasks: RestoreTask[]) => void,
    onDone: (tasks: RestoreTask[]) => void,
  ): RestoreHandle
  retryTask(task: RestoreTask): Promise<RestoreTask>
}

export const api: Api = isTauri() && platform.id === 'ubuntu' ? tauriApi : mockApi

export { SOURCE_LABEL } from './types'
