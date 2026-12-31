// 예시 데이터로 도는 구현. 브라우저와 macOS에서 화면을 확인할 때 쓴다.
import type { Api } from './api'
import { platform, scanCategories } from './platform'
import type { PlanProgram, RestoreEvent, RestoreTask, Source } from './types'

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms))

const D = platform.data

const placeOf = (dir: string) =>
  D.drives.find((d) => dir === d.path || dir.startsWith(`${d.path}/`))?.place ?? 'system-disk'

type Command = Parameters<Api['controlRestore']>[1]

let tasks: RestoreTask[] = []
let command: Command = 'resume'
const isLast = (c: Command) => command === c

/** flatpak 앱의 실제 이름 */
const FLATPAK_ID: Record<string, string> = { gimp: 'org.gimp.GIMP', obsidian: 'md.obsidian.Obsidian' }

export const mockApi: Api = {
  features: { demo: true, formatReady: true },

  systemInfo: async () => ({ osName: platform.osName, schemaVersion: 1, appVersion: '0.1.0 예시' }),

  scanCategories: () => scanCategories(),

  // 저장 창 대신 브라우저의 내려받기를 쓴다.
  async exportLog(name, text) {
    const link = document.createElement('a')
    link.href = URL.createObjectURL(new Blob([text], { type: 'text/plain' }))
    link.download = name
    link.click()
    URL.revokeObjectURL(link.href)
    return name
  },

  startScan({ onEvent, onDone }) {
    const categories = scanCategories()
    const count = (id: string) => {
      const group = platform.sourceGroups.find((g) => g.id === id)
      return group ? D.programs.filter((p) => group.sources.includes(p.source)).length : D.settings.length
    }
    let percent = 0
    let done = 0
    const timer = setInterval(() => {
      percent = Math.min(100, percent + 4)
      onEvent({ type: 'progress', percent })
      while (done < Math.floor((percent / 100) * categories.length)) {
        const { id } = categories[done++]
        onEvent({ type: 'category', id, count: count(id) })
      }
      if (percent >= 100) {
        clearInterval(timer)
        onDone({ scanId: 'mock', programs: D.programs, settings: D.settings, manual: D.manual, warnings: [] })
      }
    }, 120)
    return () => clearInterval(timer)
  },

  async listDrives() {
    await wait(150)
    return D.drives
  },

  checkSaveDir: async (dir) => ({ place: placeOf(dir), writable: dir.startsWith('/') }),

  pickSaveDir: async () => D.drives.find((d) => d.place === 'system-disk')?.path ?? null,

  async saveProfile({ dir, fileName }) {
    await wait(500)
    return { dir, fileName, place: placeOf(dir) }
  },

  async copyInstaller(dir) {
    await wait(900)
    return { path: `${dir}/${platform.installerFile}`, place: placeOf(dir) }
  },

  async findProfiles() {
    await wait(600)
    return { profiles: D.profiles, unreadable: [], drives: 2, complete: true }
  },

  pickProfile: async () => D.profiles[D.profiles.length - 1],
  openProfile: async (fileName) => ({ ...D.profiles[0], path: fileName, dir: '', fileName, driveLabel: undefined }),

  watchFileDrop({ onOver, onDrop }) {
    const over = (e: DragEvent) => { e.preventDefault(); onOver(true) }
    const leave = () => onOver(false)
    const drop = (e: DragEvent) => {
      e.preventDefault()
      onOver(false)
      const file = e.dataTransfer?.files[0]
      if (file) onDrop(file.name)
    }
    window.addEventListener('dragover', over)
    window.addEventListener('dragleave', leave)
    window.addEventListener('drop', drop)
    return () => {
      window.removeEventListener('dragover', over)
      window.removeEventListener('dragleave', leave)
      window.removeEventListener('drop', drop)
    }
  },

  async buildRestorePlan(profile) {
    await wait(300)
    const inProfile = D.programs.slice(0, profile.programs)
    if (!inProfile.some((p) => p.id === D.unavailableId)) inProfile[inProfile.length - 1] = D.programs.find((p) => p.id === D.unavailableId)!
    const added: Source[] = ['apt-ppa', 'apt-external']
    const programs = inProfile.map(({ id, name, source, category }): PlanProgram => {
      const base = { id, name, source, category, package: FLATPAK_ID[id], classic: id === 'vscode' }
      if (id === D.unavailableId) return { ...base, verdict: 'unavailable', reason: 'NOT_IN_RELEASE' }
      if (D.alreadyInstalledIds.includes(id)) return { ...base, verdict: 'present' }
      if (source === 'apt') return { ...base, verdict: 'ready' }
      return { ...base, verdict: 'check-later', replaces: id === 'docker' || undefined, needsRepository: added.includes(source) ? `repo:${id}` : undefined }
    })
    return {
      planId: 'mock',
      programs,
      settings: D.settings.slice(0, profile.settings).map(({ id, name, value, currentValue }) => ({ id, name, value, currentValue, verdict: 'ready' })),
      repositories: programs.filter((p) => p.needsRepository)
        .map((p) => ({ id: p.needsRepository!, name: p.name, uris: [`https://${p.id.toLowerCase().replace(/ /g, '-')}.example.com/apt`] })),
      manual: D.manual.slice(0, profile.manual),
      recordLog: D.recordLog,
      warnings: [],
    }
  },

  async startRestore(_planId, ids, onEvent) {
    tasks = ids.map((id) => ({ id, status: 'waiting' }))
    return runTasks(onEvent, D.failOnRestoreId)
  },

  controlRestore(_restoreId, next) {
    if (!isLast('cancel')) command = next
  },

  async retryTasks(_restoreId, ids, onEvent) {
    tasks = tasks.map((t) => (ids.includes(t.id) ? { id: t.id, status: 'waiting' } : t))
    return runTasks(onEvent)
  },

  async revertSettings() {
    await wait(300)
    const settings = new Set(D.settings.map((x) => x.id))
    return { reverted: tasks.filter((t) => t.status === 'done' && settings.has(t.id)).map((t) => t.id), failed: [] }
  },

  endRestore: () => { tasks = [] },
}

/** 기다리는 항목을 하나씩 처리하는 척한다 */
async function runTasks(onEvent: (event: RestoreEvent) => void, failId?: string) {
  command = 'resume'
  const set = (task: RestoreTask) => {
    tasks = tasks.map((t) => (t.id === task.id ? task : t))
    onEvent({ type: 'task', task })
  }
  onEvent({ type: 'started', restoreId: 'mock', tasks })
  onEvent({ type: 'phase', phase: 'sources' })
  await wait(400)
  onEvent({ type: 'phase', phase: 'install' })
  for (const { id } of tasks.filter((t) => t.status === 'waiting')) {
    if (isLast('pause')) onEvent({ type: 'paused' })
    while (isLast('pause')) await wait(50)
    if (isLast('cancel')) {
      set({ id, status: 'skipped' })
      continue
    }
    set({ id, status: 'running' })
    await wait(200)
    const failed = id === failId
    set(failed ? { id, status: 'failed', error: { code: 'NETWORK' } } : { id, status: 'done' })
    onEvent({ type: 'log', entry: {
      time: new Date().toISOString(), step: 'restore', level: failed ? 'error' : 'done',
      code: failed ? 'ITEM_FAILED' : 'ITEM_DONE', params: failed ? { id, reason: 'NETWORK' } : { id },
    } })
  }
  const count = (status: string) => tasks.filter((t) => t.status === status).length
  return { done: count('done'), failed: count('failed'), skipped: count('skipped') }
}
