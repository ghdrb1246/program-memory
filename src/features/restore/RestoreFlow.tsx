import { useEffect, useMemo, useRef, useState } from 'react'
import { api, type RestoreHandle } from '../../services/api'
import { platform } from '../../services/platform'
import { errorMessage, unavailableText } from '../../services/messages'
import type { ApiError, FoundProfiles, LogEntry, ProfileSummary, RestorePlan, RestoreTask } from '../../services/types'
import { SOURCE_LABEL } from '../../services/types'
import { FlowLayout, type StepDef } from '../../components/Layout'
import { ConfirmDialog } from '../../components/ConfirmDialog'
import { LogScreen } from '../log/LogScreen'
import { dateTime, nowDateTime, nowTime } from '../../lib/time'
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
  tasks: RestoreTask[]
  running: boolean
  paused: boolean
  retrying: Set<string>
  reverted: boolean
  notice: string
}

export function RestoreFlow({ onExit }: { onExit: () => void }) {
  const [screen, setScreen] = useState<Screen>('open')
  const [showLog, setShowLog] = useState(false)
  const [startedAt] = useState(nowDateTime)
  const [log, setLog] = useState<LogEntry[]>([])
  const [dialog, setDialog] = useState<'exit' | 'revert' | null>(null)
  const handle = useRef<RestoreHandle | null>(null)
  const [s, setS] = useState<RestoreState>({
    searching: true, found: NOTHING, openError: null, profile: null, plan: null, planning: false, selected: new Set(),
    tasks: [], running: false, paused: false, retrying: new Set(), reverted: false, notice: '',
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
      (openError: ApiError) => patch({ searching: false, openError }),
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
  useEffect(() => () => handle.current?.cancel(), [])

  const openPreview = async () => {
    if (!s.profile || s.planning) return
    patch({ planning: true, openError: null })
    try {
      const plan = await api.buildRestorePlan(s.profile)
      const pending = [...plan.programs, ...plan.settings].filter((x) => x.verdict === 'ready' || x.verdict === 'check-later')
      patch({ plan, planning: false, selected: new Set(pending.map((x) => x.id)) })
      addLog({ step: '1. 프로필 열기', level: 'done', message: `프로필 엶: ${s.profile.fileName}` })
      plan.warnings.forEach((w) => addLog({ step: '2. 미리보기', level: 'warning', ...errorMessage(w), action: '설치할 때 다시 확인합니다' }))
      setScreen('preview')
    } catch (e) {
      const openError = e as ApiError
      addLog({ step: '1. 프로필 열기', level: 'error', ...errorMessage(openError) })
      patch({ planning: false, openError })
    }
  }

  const startRestore = () => {
    const plan = s.plan!
    const present = plan.programs.filter((p) => p.verdict === 'present').length
    if (present) {
      addLog({ step: '2. 미리보기', level: 'info', message: `이미 설치된 프로그램 ${present}개 건너뜀`, cause: '새 OS에 이미 들어 있음' })
    }
    const unavailable: RestoreTask[] = plan.programs.filter((p) => p.reason).map((p) => ({
      id: p.id, label: p.name, detail: p.source ? SOURCE_LABEL[p.source] : '', status: 'failed',
      failReason: unavailableText(p.reason!), failAction: 'website',
    }))
    unavailable.forEach((t) => addLog({ step: '3. 복원 진행', level: 'error', message: `${t.label} (${t.detail}) 설치 실패`, cause: t.failReason, action: '공식 사이트 열기' }))
    const tasks: RestoreTask[] = [
      ...plan.programs.filter((p) => s.selected.has(p.id))
        .map((p) => ({ id: p.id, label: p.name, detail: p.source ? SOURCE_LABEL[p.source] : '', status: 'waiting' as const })),
      ...plan.settings.filter((x) => s.selected.has(x.id))
        .map((x) => ({ id: x.id, label: x.name, detail: platform.settingsLabel, status: 'waiting' as const })),
    ]
    patch({ tasks: [...tasks, ...unavailable], running: true, paused: false })
    setScreen('progress')
    handle.current = api.startRestore(
      tasks,
      (t) => setS((prev) => ({ ...prev, tasks: [...t, ...unavailable] })),
      (t) => {
        t.filter((x) => x.status === 'failed').forEach((x) =>
          addLog({ step: '3. 복원 진행', level: 'error', message: `${x.label} (${x.detail}) 설치 실패`, cause: x.failReason, action: '다시 시도' }))
        addLog({ step: '3. 복원 진행', level: 'done', message: `${t.filter((x) => x.status === 'done').length}개 작업 마침` })
        setS((prev) => ({ ...prev, tasks: [...t, ...unavailable], running: false }))
      },
    )
  }

  const togglePause = () => {
    if (s.paused) handle.current?.resume()
    else handle.current?.pause()
    patch({ paused: !s.paused })
  }

  const retry = async (ids: string[]) => {
    const targets = s.tasks.filter((t) => ids.includes(t.id) && t.failAction === 'retry')
    if (!targets.length) return
    setS((prev) => ({ ...prev, retrying: new Set([...prev.retrying, ...targets.map((t) => t.id)]) }))
    for (const t of targets) {
      const r = await api.retryTask(t)
      addLog({ step: '4. 결과', level: 'done', message: `${t.label} 다시 시도해 설치함` })
      setS((prev) => {
        const retrying = new Set(prev.retrying); retrying.delete(t.id)
        return { ...prev, retrying, tasks: prev.tasks.map((x) => (x.id === t.id ? r : x)) }
      })
    }
  }

  const failed = s.tasks.filter((t) => t.status === 'failed')
  const steps: StepDef[] = useMemo(() => {
    const order: Screen[] = ['open', 'preview', 'progress', 'report']
    const cur = order.indexOf(screen)
    const base = ['프로필 열기', '미리보기', '복원 진행', '결과']
    return base.map((name, i) => {
      if (i === 2 && screen === 'progress' && s.running) return { name, state: 'running' as const }
      if (i === 2 && cur >= 2 && !s.running && failed.length) {
        return { name, state: 'error' as const, tip: `오류: ${failed.length}개 항목이 실패했습니다. 결과에서 다시 시도할 수 있습니다.` }
      }
      if (i === 3 && screen === 'report') return { name, state: 'current' as const }
      if (i < cur || (i === 2 && cur === 2 && !s.running)) return { name, state: 'done' as const }
      if (i === cur) return { name, state: 'current' as const }
      return { name, state: 'waiting' as const }
    })
  }, [screen, s.running, failed.length])

  const currentIndex = showLog ? -1 : { open: 0, preview: 1, progress: 2, report: 3 }[screen]
  const goHome = () => (screen === 'report' ? onExit() : setDialog('exit'))
  const errCount = log.filter((e) => e.level === 'error').length
  const warnCount = log.filter((e) => e.level === 'warning').length

  return (
    <FlowLayout
      flowName="복원하기"
      flowHint="포맷 후"
      steps={steps}
      currentIndex={currentIndex}
      homeLocked={s.running}
      homeLockReason="복원이 끝날 때까지 처음 화면으로 갈 수 없습니다."
      onHome={goHome}
      logActive={showLog}
      logBadge={errCount ? { kind: 'err', text: `오류 ${errCount}` } : warnCount ? { kind: 'warn', text: `경고 ${warnCount}` } : undefined}
      onLog={() => setShowLog(true)}
    >
      {showLog ? (
        <LogScreen
          kind="restore" entries={log} startedAt={startedAt} fileLabel="프로필" fileName={s.profile?.fileName ?? ''}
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
          onStart={startRestore}
        />
      ) : screen === 'progress' ? (
        <ProgressScreen s={s} onTogglePause={togglePause} onNext={() => setScreen('report')} />
      ) : (
        <ReportScreen
          s={s}
          onRetry={retry}
          onWebsite={(name) => patch({ notice: `${name} 공식 사이트를 브라우저로 엽니다 (예시)` })}
          onRevert={() => setDialog('revert')}
          onSaveReport={() => patch({ notice: '~/restore-report.txt 로 리포트를 저장했습니다 (예시)' })}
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
        open={dialog === 'revert'}
        title="바꾼 설정을 되돌릴까요?"
        body={`복원하면서 바꾼 ${platform.settingsLabel}을 복원 전 값으로 되돌립니다. 설치한 프로그램은 그대로 둡니다.`}
        confirmLabel="설정 되돌리기"
        cancelLabel="그대로 두기"
        onConfirm={() => {
          setDialog(null)
          addLog({ step: '4. 결과', level: 'info', message: '바꾼 설정을 복원 전 값으로 되돌림' })
          patch({ reverted: true, notice: '바꾼 설정을 복원 전 값으로 되돌렸습니다.' })
        }}
        onCancel={() => setDialog(null)}
      />
    </FlowLayout>
  )
}
