// 화면이 쓰는 서비스 인터페이스와 구현 선택.
// Ubuntu 데스크톱 앱은 Rust 백엔드(tauriApi), 브라우저와 macOS는 예시 데이터(mockApi)를 쓴다.
import { isTauri } from '@tauri-apps/api/core'
import { mockApi } from './mockApi'
import { platform } from './platform'
import { tauriApi } from './tauriApi'
import type {
  ApiError, Drive, FoundProfiles, ProfileSummary, RestorePlan, RestoreTask, SaveDir, SavedInstaller, SavedProfile, SaveRequest,
  ScanCategory, ScanEvent, ScanResult, SystemInfo,
} from './types'

export interface ScanHandlers {
  onEvent(event: ScanEvent): void
  onDone(result: ScanResult): void
  onError(error: ApiError): void
}

export interface FileDropHandlers {
  onOver(over: boolean): void
  onDrop(path: string): void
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
  /** 미리보기 뒤의 실제 복원. 안 되면 포맷하지 말라고 안내한다 */
  restore: boolean
}

export interface Api {
  features: Features
  systemInfo(): Promise<SystemInfo>
  /** 스캔 화면에 보여 줄 분류 */
  scanCategories(): ScanCategory[]
  /** 돌려주는 함수를 부르면 스캔을 멈춘다 */
  startScan(handlers: ScanHandlers): () => void
  listDrives(): Promise<Drive[]>
  checkSaveDir(dir: string): Promise<SaveDir>
  /** 시스템의 폴더 선택 창. start는 처음 보여 줄 폴더. 취소하면 null */
  pickSaveDir(title: string, start?: string): Promise<string | null>
  /** 실패하면 ApiError로 거절한다 */
  saveProfile(request: SaveRequest): Promise<SavedProfile>
  /** 앱 설치 파일을 폴더에 저장한다 */
  copyInstaller(dir: string): Promise<SavedInstaller>
  findProfiles(): Promise<FoundProfiles>
  /** 시스템의 파일 선택 창. 취소하면 null */
  pickProfile(): Promise<ProfileSummary | null>
  openProfile(path: string): Promise<ProfileSummary>
  /** 창에 파일을 끌어 놓는지 지켜본다. 돌려주는 함수를 부르면 그만둔다 */
  watchFileDrop(handlers: FileDropHandlers): () => void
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
