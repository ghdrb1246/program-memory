// 화면이 쓰는 서비스 인터페이스. 지금은 목업 구현이고,
// 다음 스프린트에서 같은 인터페이스를 Tauri `invoke`로 Rust 백엔드에 연결한다.
import { platform, scanCategories } from './platform'
import type {
  Drive, ProfileSummary, RestorePlan, RestoreTask, ScanResult, SystemInfo,
} from './types'
import { SOURCE_LABEL } from './types'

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

export interface Api {
  systemInfo(): SystemInfo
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

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms))

const D = platform.data

export const mockApi: Api = {
  systemInfo: () => ({ os: platform.osName, profileFormat: 'v1' }),

  scanCategories: () => scanCategories(),

  startScan(onProgress, onDone) {
    let percent = 0
    const id = setInterval(() => {
      percent = Math.min(100, percent + 4)
      const doneCategories = Math.floor((percent / 100) * scanCategories().length)
      onProgress({ percent, doneCategories })
      if (percent >= 100) {
        clearInterval(id)
        onDone({
          programs: D.programs,
          settings: D.settings,
          manual: D.manual,
          categories: scanCategories(),
        })
      }
    }, 120)
    return () => clearInterval(id)
  },

  async listDrives() {
    await wait(150)
    return D.drives
  },

  async saveProfile(fileName, dir) {
    await wait(500)
    return { fullPath: `${dir}/${fileName}` }
  },

  async copyInstaller(dir) {
    await wait(900)
    return { fullPath: `${dir}/${platform.installerFile}` }
  },

  async findProfiles() {
    await wait(600)
    return { profiles: D.profiles, searched: 'USB 1개, 드라이브 2개를 찾아봤습니다' }
  },

  async buildRestorePlan(profile) {
    await wait(300)
    const count = profile.programs
    const inProfile = D.programs.slice(0, count)
    if (!inProfile.some((p) => p.id === D.unavailableId)) inProfile[inProfile.length - 1] = D.programs.find((p) => p.id === D.unavailableId)!
    const already = inProfile.filter((p) => D.alreadyInstalledIds.includes(p.id))
    const toInstall = inProfile
      .filter((p) => !D.alreadyInstalledIds.includes(p.id))
      .map((p) => (p.id === D.unavailableId ? { ...p, unavailableReason: platform.unavailableReason } : p))
    return {
      toInstall,
      settings: D.settings.slice(0, profile.settings),
      alreadyInstalled: already,
      manual: D.manual.slice(0, profile.manual),
    }
  },

  startRestore(initial, onUpdate, onDone) {
    let tasks = initial.map((t) => ({ ...t }))
    let paused = false
    let index = 0
    const id = setInterval(() => {
      if (paused) return
      const cur = tasks[index]
      if (!cur) {
        clearInterval(id)
        onDone(tasks)
        return
      }
      if (cur.status === 'waiting') {
        tasks = tasks.map((t, i) => (i === index ? { ...t, status: 'running' } : t))
      } else {
        const fail = cur.id === D.failOnRestoreId ? { reason: '네트워크 시간 초과', action: 'retry' as const } : undefined
        tasks = tasks.map((t, i) =>
          i === index
            ? fail
              ? { ...t, status: 'failed', failReason: fail.reason, failAction: fail.action }
              : { ...t, status: 'done' }
            : t,
        )
        index += 1
      }
      onUpdate(tasks)
    }, 110)
    return {
      pause: () => { paused = true },
      resume: () => { paused = false },
      cancel: () => clearInterval(id),
    }
  },

  async retryTask(task) {
    await wait(1200)
    return { ...task, status: 'done', failReason: undefined, failAction: undefined }
  },
}

export const api: Api = mockApi

export { SOURCE_LABEL }
