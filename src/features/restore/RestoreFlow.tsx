import { useEffect, useMemo, useRef, useState } from 'react'
import { api } from '../../services/api'
import { platform } from '../../services/platform'
import { errorMessage } from '../../services/messages'
import { restoreLogEntry } from '../../services/restoreLog'
import type {
  ApiError, FoundProfiles, LogEntry, ProfileSummary, RestoreEvent, RestorePhase, RestorePlan, RestoreTask,
} from '../../services/types'
import { FlowLayout, type StepDef } from '../../components/Layout'
import { ConfirmDialog } from '../../components/ConfirmDialog'
import { LogScreen } from '../log/LogScreen'
import type { LogFile } from '../log/SaveLogButton'
import { dateTime, nowDateTime, nowTime } from '../../lib/time'
import { resultText } from './resultText'
import { OpenScreen, PreviewScreen, ProgressScreen, ReportScreen } from './RestoreScreens'

type Screen = 'open' | 'preview' | 'progress' | 'report'

const NOTHING: FoundProfiles = { profiles: [], unreadable: [], drives: 0, complete: true }

export interface RestoreState {
  searching: boolean
  found: FoundProfiles
  /** 찾기나 직접 열기가 실패한 이유 */
  openError: ApiError | null
  profile: ProfileSummary | null
  plan: RestorePlan | null
  /** 미리보기를 만드는 중 */
  planning: boolean
  /** 고른 프로그램과 설정. 저장소는 고른 프로그램에서 정해진다 */
  selected: Set<string>
  /** 시작하지 못한 이유 */
  startError: ApiError | null
  /** 하는 순서대로 */
  tasks: RestoreTask[]
  phase: RestorePhase | null
  running: boolean
  /** 멈추거나 그만두라고 했지만 아직 하던 항목이 있으면 paused가 거짓이다 */
  command: 'resume' | 'pause' | 'cancel'
  paused: boolean
  /** 결과 화면에서 다시 시도하는 항목. 비어 있으면 다시 시도하는 중이 아니다 */
  retrying: string[]
  reverting: boolean
  reverted: boolean
  /** 되돌리지 못한 설정의 수 */
  revertFailed: number
  notice: string
}

export function RestoreFlow({ onExit }: { onExit: () => void }) {
  const [screen, setScreen] = useState<Screen>('open')
  const [showLog, setShowLog] = useState(false)
  const [startedAt] = useState(nowDateTime)
  const [log, setLog] = useState<LogEntry[]>([])
  const [dialog, setDialog] = useState<'exit' | 'stop' | 'revert' | null>(null)
  /** 끝날 때까지 바뀌지 않으므로 화면에 보이지 않는 값 */
  const restoreId = useRef('')
  const [s, setS] = useState<RestoreState>({
    searching: true, found: NOTHING, openError: null, profile: null, plan: null, planning: false, selected: new Set(),
    startError: null, tasks: [], phase: null, running: false, command: 'resume', paused: false, retrying: [], reverting: false,
    reverted: false, revertFailed: 0, notice: '',
  })
  const patch = (p: Partial<RestoreState>) => setS((prev) => ({ ...prev, ...p }))
  const addLog = (e: Omit<LogEntry, 'time'>) => setLog((l) => [...l, { ...e, time: nowTime() }])

  // 1. 연결된 드라이브에서 프로필 찾기
  const load = () =>
    api.findProfiles().then(
      (found) => setS((prev) => {
        // 직접 연 파일은 그대로 두고, 목록에서 고른 것은 드라이브가 빠졌으면 버린다.
        const kept = prev.profile && (!prev.profile.driveLabel || found.profiles.some((p) => p.path === prev.profile!.path))
        return { ...prev, searching: false, found, profile: kept ? prev.profile : (found.profiles[0] ?? null) }
      }),
      (openError: ApiError) => {
        addLog({ step: '1. 프로필 열기', level: 'error', ...errorMessage(openError) })
        patch({ searching: false, openError })
      },
    )
  const search = () => { patch({ searching: true, openError: null }); void load() }

  /** 드라이브 목록에 없는 파일을 직접 연다 */
  const open = async (request: Promise<ProfileSummary | null>) => {
    try {
      const profile = await request
      if (profile) patch({ profile, openError: null })
    } catch (e) {
      const openError = e as ApiError
      addLog({ step: '1. 프로필 열기', level: 'error', ...errorMessage(openError) })
      patch({ openError })
    }
  }
  useEffect(() => { void load() }, [])
  // 화면을 떠나면 관리자 권한도 내려놓는다.
  useEffect(() => () => { if (restoreId.current) api.endRestore(restoreId.current) }, [])

  const openPreview = async () => {
    if (!s.profile || s.planning) return
    patch({ planning: true, openError: null })
    try {
      const plan = await api.buildRestorePlan(s.profile)
      const pending = [...plan.programs, ...plan.settings].filter((x) => x.verdict === 'ready' || x.verdict === 'check-later')
      patch({ plan, planning: false, startError: null, selected: new Set(pending.map((x) => x.id)) })
      addLog({ step: '1. 프로필 열기', level: 'done', message: `프로필 엶: ${s.profile.fileName}` })
      plan.warnings.forEach((w) => addLog({ step: '2. 미리보기', level: 'warning', ...errorMessage(w), action: '설치할 때 다시 확인합니다' }))
      setScreen('preview')
    } catch (e) {
      const openError = e as ApiError
      addLog({ step: '1. 프로필 열기', level: 'error', ...errorMessage(openError) })
      patch({ planning: false, openError })
    }
  }

  const names = useMemo(
    () => new Map([...(s.plan?.programs ?? []), ...(s.plan?.settings ?? [])].map((x) => [x.id, x.name])),
    [s.plan],
  )

  const onEvent = (step: string) => (event: RestoreEvent) => {
    switch (event.type) {
      case 'started':
        restoreId.current = event.restoreId
        return patch({ tasks: event.tasks })
      case 'phase':
        return patch({ phase: event.phase })
      case 'paused':
        return patch({ paused: true })
      case 'task':
        return setS((prev) => ({ ...prev, tasks: prev.tasks.map((t) => (t.id === event.task.id ? event.task : t)) }))
      case 'log': {
        const entry = restoreLogEntry(event.entry, step, (id) => names.get(id) ?? id)
        return setLog((l) => [...l, entry])
      }
    }
  }

  const startRestore = async () => {
    const step = '3. 복원 진행'
    patch({ tasks: [], phase: null, running: true, command: 'resume', paused: false, startError: null })
    setScreen('progress')
    try {
      await api.startRestore(s.plan!.planId, [...s.selected], onEvent(step))
      patch({ running: false })
    } catch (e) {
      const startError = e as ApiError
      restoreId.current = ''
      addLog({ step, level: 'warning', ...errorMessage(startError) })
      patch({ running: false, startError })
      setScreen('preview')
    }
  }

  const control = (command: RestoreState['command']) => {
    api.controlRestore(restoreId.current, command)
    patch({ command, paused: false })
  }

  const retry = async (ids: string[]) => {
    if (s.retrying.length) return
    const step = '4. 결과'
    const before = s.tasks
    const again = s.plan!.settings.some((x) => ids.includes(x.id))
    patch({ retrying: ids, phase: null, notice: '', ...(again && { reverted: false, revertFailed: 0 }) })
    try {
      await api.retryTasks(restoreId.current, ids, onEvent(step))
      setS((prev) => {
        const ok = prev.tasks.filter((t) => ids.includes(t.id) && t.status === 'done').length
        return { ...prev, retrying: [], notice: `다시 시도한 ${ids.length}개 중 ${ok}개를 마쳤습니다.` }
      })
    } catch (e) {
      const { message } = errorMessage(e as ApiError)
      addLog({ step, level: 'warning', ...errorMessage(e as ApiError) })
      patch({ retrying: [], tasks: before, notice: `${message}.` })
    }
  }

  const revert = async () => {
    const step = '4. 결과'
    patch({ reverting: true, notice: '' })
    try {
      const { reverted, failed } = await api.revertSettings(restoreId.current)
      if (reverted.length) addLog({ step, level: 'done', message: `설정 ${reverted.length}개를 복원 전 값으로 되돌림` })
      failed.forEach((id) => addLog({ step, level: 'error', message: `${names.get(id) ?? id} 되돌리기 실패`, action: '다시 되돌리기' }))
      patch({
        reverting: false, reverted: failed.length === 0, revertFailed: failed.length,
        notice: failed.length ? `설정 ${failed.length}개를 되돌리지 못했습니다. 다시 눌러 보세요.` : `설정 ${reverted.length}개를 복원 전 값으로 되돌렸습니다.`,
      })
    } catch (e) {
      patch({ reverting: false, notice: `${errorMessage(e as ApiError).message}.` })
    }
  }

  const failed = s.tasks.filter((t) => t.status === 'failed')
  const locked = s.running || s.retrying.length > 0 || s.reverting
  const steps: StepDef[] = useMemo(() => {
    const order: Screen[] = ['open', 'preview', 'progress', 'report']
    const cur = order.indexOf(screen)
    const base = ['프로필 열기', '미리보기', '복원 진행', '결과']
    return base.map((name, i) => {
      if (i === 2 && screen === 'progress' && s.running) return { name, state: 'running' as const }
      if (i === 2 && cur >= 2 && !s.running && failed.length) {
        const all = failed.length === s.tasks.length
        return {
          name, state: all ? 'error' as const : 'warning' as const,
          tip: `${all ? '오류: 모든 항목이' : `경고: ${failed.length}개 항목이`} 실패했습니다. 결과에서 다시 시도할 수 있습니다.`,
        }
      }
      if (i === 3 && s.retrying.length) return { name, state: 'running' as const }
      if (i === 3 && screen === 'report') return { name, state: 'current' as const }
      if (i < cur || (i === 2 && cur === 2 && !s.running)) return { name, state: 'done' as const }
      if (i === cur) return { name, state: 'current' as const }
      return { name, state: 'waiting' as const }
    })
  }, [screen, s.running, s.retrying.length, failed.length, s.tasks.length])

  const logFile: LogFile = {
    kind: 'restore', entries: log, startedAt, fileLabel: '프로필', fileName: s.profile?.fileName ?? '',
    result: s.plan && s.tasks.length ? resultText(s.plan, s.tasks) : undefined,
  }
  const currentIndex = showLog ? -1 : { open: 0, preview: 1, progress: 2, report: 3 }[screen]
  // 복원이 끝난 뒤에는 이미 바뀐 것이 있으므로 묻지 않는다.
  const goHome = () => (screen === 'report' || screen === 'progress' ? onExit() : setDialog('exit'))
  // 로그에 쌓인 수가 아니라 지금 남아 있는 실패의 수. 다시 시도해 해결하면 사라진다.
  const errCount = failed.length + s.revertFailed + Number(!!s.openError)
  const warnCount = log.filter((e) => e.level === 'warning').length

  return (
    <FlowLayout
      flowName="복원하기"
      flowHint="포맷 후"
      steps={steps}
      currentIndex={currentIndex}
      homeLocked={locked}
      homeLockReason="복원이 끝날 때까지 처음 화면으로 갈 수 없습니다."
      onHome={goHome}
      logActive={showLog}
      logBadge={errCount ? { kind: 'err', text: `오류 ${errCount}` } : warnCount ? { kind: 'warn', text: `경고 ${warnCount}` } : undefined}
      onLog={() => setShowLog(true)}
      dialogOpen={dialog !== null}
    >
      {showLog ? (
        <LogScreen
          file={logFile}
          recordedLog={s.plan && s.profile ? { date: dateTime(s.profile.createdAt), entries: s.plan.recordLog } : undefined}
          onBack={() => setShowLog(false)}
        />
      ) : screen === 'open' ? (
        <OpenScreen
          s={s}
          onSearch={search}
          onPick={(profile) => patch({ profile, openError: null })}
          onBrowse={() => void open(api.pickProfile())}
          onDrop={(path) => void open(api.openProfile(path))}
          onNext={openPreview}
        />
      ) : screen === 'preview' ? (
        <PreviewScreen
          s={s}
          onToggle={(ids, on) => setS((prev) => {
            const sel = new Set(prev.selected)
            ids.forEach((id) => (on ? sel.add(id) : sel.delete(id)))
            return { ...prev, selected: sel }
          })}
          onBack={() => setScreen('open')}
          onStart={() => void startRestore()}
        />
      ) : screen === 'progress' ? (
        <ProgressScreen s={s} onControl={control} onStop={() => setDialog('stop')} onNext={() => setScreen('report')} />
      ) : (
        <ReportScreen
          s={s}
          logFile={logFile}
          onRetry={(ids) => void retry(ids)}
          onWebsite={(name) => patch({ notice: `${name} 공식 사이트를 브라우저로 엽니다 (예시)` })}
          onRevert={() => setDialog('revert')}
          onHome={onExit}
        />
      )}

      <ConfirmDialog
        open={dialog === 'exit'}
        title="복원을 그만둘까요?"
        body={`고른 프로필과 미리보기에서 뺀 항목은 남지 않습니다. 이 ${platform.deviceTopic} 아직 아무것도 바뀌지 않았습니다.`}
        confirmLabel="그만두고 처음 화면으로"
        cancelLabel="계속 복원하기"
        onConfirm={onExit}
        onCancel={() => setDialog(null)}
      />
      <ConfirmDialog
        open={dialog === 'stop' && s.running}
        title="남은 복원을 그만둘까요?"
        body="하던 항목까지 마치고 멈춥니다. 이미 설치하거나 바꾼 것은 그대로 남습니다."
        confirmLabel="그만두기"
        cancelLabel="계속 복원하기"
        onConfirm={() => {
          setDialog(null)
          control('cancel')
        }}
        onCancel={() => setDialog(null)}
      />
      <ConfirmDialog
        open={dialog === 'revert'}
        title="설정을 복원 전으로 되돌릴까요?"
        body={`복원하면서 바꾼 ${platform.settingsLabel}을 복원 전 값으로 되돌립니다. 설치한 프로그램은 그대로 둡니다.`}
        confirmLabel="복원 전으로 되돌리기"
        cancelLabel="그대로 두기"
        onConfirm={() => {
          setDialog(null)
          void revert()
        }}
        onCancel={() => setDialog(null)}
      />
    </FlowLayout>
  )
}
