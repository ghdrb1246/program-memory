// 프런트엔드와 (나중의) Rust 백엔드가 맞출 데이터 계약.

export type Source =
  | 'apt' | 'apt-ppa' | 'apt-external' | 'snap' | 'flatpak' // Ubuntu
  | 'brew' | 'brew-cask' | 'mas' // macOS (mas = Mac App Store)

export interface ProgramItem {
  id: string
  name: string
  source: Source
  category: string
}

export interface SettingItem {
  id: string
  name: string
  /** 기록 시점 값 */
  value: string
  /** 복원 미리보기: 지금 PC의 값 */
  currentValue?: string
}

export interface ManualItem {
  id: string
  name: string
  url?: string
}

export interface ScanCategory {
  id: string
  label: string
  count: number
}

export interface ScanResult {
  programs: ProgramItem[]
  settings: SettingItem[]
  manual: ManualItem[]
  categories: ScanCategory[]
}

export interface Drive {
  path: string
  label: string
  /** 포맷할 디스크 안에 있는지 */
  onSystemDisk: boolean
}

export interface ProfileSummary {
  fileName: string
  path: string
  driveLabel: string
  createdAt: string
  os: string
  programs: number
  settings: number
  manual: number
}

export interface RestorePlan {
  toInstall: (ProgramItem & { unavailableReason?: string })[]
  settings: SettingItem[]
  alreadyInstalled: ProgramItem[]
  manual: ManualItem[]
}

export type TaskStatus = 'waiting' | 'running' | 'done' | 'failed'

export interface RestoreTask {
  id: string
  label: string
  detail: string
  status: TaskStatus
  failReason?: string
  failAction?: 'retry' | 'website'
}

export type LogLevel = 'error' | 'warning' | 'info' | 'done'

export interface LogEntry {
  time: string
  step: string
  level: LogLevel
  message: string
  cause?: string
  action?: string
}

export interface SystemInfo {
  osName: string
  schemaVersion: number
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
