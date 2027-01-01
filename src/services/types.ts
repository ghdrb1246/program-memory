// 프런트엔드와 (나중의) Rust 백엔드가 맞출 데이터 계약.

export type Source =
  | 'apt' | 'apt-ppa' | 'apt-external' | 'snap' | 'flatpak' // Ubuntu
  | 'brew' | 'brew-cask' | 'mas' // macOS (mas = Mac App Store)

/** 스캔에서 찾은 항목이 함께 갖는 값 */
interface Scanned {
  id: string
  /** 항목 선택 화면에서 처음부터 체크해 둘지 */
  selectedByDefault: boolean
}

export interface ProgramItem extends Scanned {
  name: string
  source: Source
  category?: string
  /** 추가한 저장소의 이름 */
  repositoryLabel?: string
}

export interface SettingItem extends Scanned {
  name: string
  /** 기록 시점 값 */
  value: string
}

export interface ManualItem extends Scanned {
  name: string
  url?: string
}

/** Rust의 ErrorCode와 같은 값 */
export type ErrorCode =
  | 'BUSY' | 'CANCELLED' | 'SOURCE_FAILED' | 'REPOSITORY_HAS_CREDENTIALS' | 'REPOSITORY_KEY_MISSING'
  | 'REPOSITORY_NOT_SUPPORTED' | 'SETTINGS_MISSING' | 'APT_LISTS_MISSING' | 'BASELINE_MISSING'
  | 'STALE_ID' | 'BAD_FILE_NAME' | 'FILE_EXISTS' | 'NO_SPACE' | 'NOT_WRITABLE' | 'VERIFY_FAILED'
  | 'NOT_READABLE' | 'BAD_INSTALLER' | 'INSTALLER_UNAVAILABLE' | 'BAD_PROFILE' | 'PROFILE_CHANGED' | 'NEWER_PROFILE'
  | 'NETWORK' | 'NOT_FOUND' | 'PKG_LOCKED' | 'INSTALL_FAILED' | 'SOURCE_REJECTED' | 'WOULD_REMOVE' | 'BAD_VALUE'
  | 'BACKUP_FAILED' | 'AUTH_CANCELLED' | 'NOT_AUTHORIZED' | 'INTERNAL'

export interface ApiError {
  code: ErrorCode
  /** 문구에 넣을 값 */
  params?: Record<string, string>
  /** 명령이 남긴 원문 */
  detail?: string
}

export interface ScanCategory {
  id: string
  label: string
}

export type ScanEvent =
  | { type: 'started'; scanId: string }
  | { type: 'progress'; percent: number }
  | { type: 'category'; id: string; count: number; error?: ApiError }

export interface ScanResult {
  scanId: string
  programs: ProgramItem[]
  settings: SettingItem[]
  manual: ManualItem[]
  warnings: ApiError[]
}

/** 포맷하거나 껐을 때 파일이 남는지: 안전, 포맷할 디스크, 끄면 지워지는 메모리, 확인하지 못함 */
export type Place = 'safe' | 'system-disk' | 'memory' | 'unknown'

export interface Drive {
  path: string
  label: string
  /** 예: "57.3G" */
  size?: string
  place: Place
}

export interface SaveDir {
  place: Place
  writable: boolean
}

export interface SaveRequest {
  scanId: string
  /** 고른 항목 */
  ids: string[]
  dir: string
  fileName: string
  overwrite: boolean
}

export interface SavedProfile {
  dir: string
  fileName: string
  place: Place
}

export interface SavedInstaller {
  path: string
  place: Place
}

export interface ProfileSummary {
  /** 파일의 전체 경로 */
  path: string
  dir: string
  fileName: string
  /** 직접 연 파일에는 없다 */
  driveLabel?: string
  /** RFC 3339 */
  createdAt: string
  os: string
  /** 지금 PC와 OS 버전이 같은지 */
  sameOs: boolean
  programs: number
  settings: number
  manual: number
}

export interface FoundProfiles {
  /** 최근에 기록한 것부터 */
  profiles: ProfileSummary[]
  /** 확장자는 프로필이지만 열 수 없는 파일 */
  unreadable: { path: string; error: ApiError }[]
  /** 살펴본 드라이브 수 */
  drives: number
  /** 모든 드라이브를 끝까지 봤는지 */
  complete: boolean
}

/** 설치할 수 있음, 설치할 때 확인, 이미 있음, 복원 불가 */
export type Verdict = 'ready' | 'check-later' | 'present' | 'unavailable'

export type UnavailableReason =
  | 'NO_SIGNING_KEY' | 'WRONG_ARCH' | 'NOT_IN_RELEASE' | 'UNKNOWN_ITEM' | 'OTHER_OS' | 'SETTING_MISSING' | 'FILE_MISSING'

interface Judged {
  id: string
  name: string
  verdict: Verdict
  /** 복원 불가일 때만 있다 */
  reason?: UnavailableReason
}

export interface PlanProgram extends Judged {
  /** 앱이 모르는 출처면 없다 */
  source?: Source
  category?: string
  /** 실제로 설치할 이름. name이 이와 다를 때만 있다 */
  package?: string
  /** 권한 제한 없이 도는 프로그램 */
  classic?: boolean
  repositoryLabel?: string
  /** 이미 있는 것을 프로필의 저장소에서 받은 새 판으로 바꿈 */
  replaces?: boolean
  /** 먼저 추가해야 하는 저장소의 ID */
  needsRepository?: string
}

export interface PlanSetting extends Judged {
  /** 프로필에 담긴 값 */
  value: string
  /** 지금 값. 이 PC에 없는 설정이면 없다 */
  currentValue?: string
}

/** 추가할 저장소 */
export interface PlanRepository {
  id: string
  name: string
  uris: string[]
}

export interface RestorePlan {
  planId: string
  programs: PlanProgram[]
  settings: PlanSetting[]
  repositories: PlanRepository[]
  manual: { id: string; name: string; url?: string }[]
  /** 프로필을 기록할 때 생긴 일 */
  recordLog: LogEntry[]
  warnings: ApiError[]
}

/** 기다림, 하는 중, 확인까지 마침, 실패, 그만두어 하지 않음 */
export type TaskStatus = 'waiting' | 'running' | 'done' | 'failed' | 'skipped'

export interface RestoreTask {
  id: string
  status: TaskStatus
  error?: ApiError
}

/** 암호 기다리기, 저장소 추가와 목록 받기, 설치, 설정 바꾸기 */
export type RestorePhase = 'auth' | 'sources' | 'install' | 'settings'

export type RestoreEvent =
  /** 항목은 하는 순서대로 온다 */
  | { type: 'started'; restoreId: string; tasks: RestoreTask[] }
  | { type: 'phase'; phase: RestorePhase }
  /** 바뀐 항목 하나 */
  | { type: 'task'; task: RestoreTask }
  /** 하던 항목을 마치고 멈춤 */
  | { type: 'paused' }
  | { type: 'log'; entry: RawLogEntry }

export interface RestoreSummary {
  done: number
  failed: number
  skipped: number
}

/** 설정의 ID로 답한다 */
export interface RevertedSettings {
  reverted: string[]
  failed: string[]
}

export type LogLevel = 'error' | 'warning' | 'info' | 'done'

/** 백엔드가 남긴 로그. 문구는 화면이 고른다 */
export interface RawLogEntry {
  /** RFC 3339 */
  time: string
  step: 'scan' | 'select' | 'save' | 'restore'
  level: LogLevel
  code: string
  params?: Record<string, string>
  detail?: string
}

export interface LogEntry {
  time: string
  step: string
  level: LogLevel
  message: string
  /** 오류와 경고의 원인. 다른 상태에서는 파일의 위치처럼 덧붙일 내용 */
  cause?: string
  action?: string
}

export interface SystemInfo {
  osName: string
  schemaVersion: number
  /** 앱의 버전 */
  appVersion: string
}

export const SOURCE_LABEL: Record<Source, string> = {
  apt: 'apt',
  'apt-ppa': 'apt (PPA)',
  'apt-external': 'apt (외부 저장소)',
  snap: 'snap',
  flatpak: 'flatpak',
  brew: 'Homebrew',
  'brew-cask': 'Homebrew Cask',
  mas: 'App Store',
}
