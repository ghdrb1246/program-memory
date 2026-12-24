import { useEffect, useMemo, useState } from 'react'
import { api } from '../../services/api'
import { platform } from '../../services/platform'
import { errorMessage } from '../../services/messages'
import type { ApiError, Drive, LogEntry, ScanResult } from '../../services/types'
import { isOnSystemDisk } from '../../lib/drives'
import { nowDateTime, nowTime } from '../../lib/time'
import { FlowLayout, type StepDef } from '../../components/Layout'
import { ConfirmDialog } from '../../components/ConfirmDialog'
import { DrivePicker } from '../../components/DrivePicker'
import { LogScreen } from '../log/LogScreen'
import { ScanScreen, SelectScreen, SaveScreen, SavedScreen } from './RecordScreens'

type Screen = 'scan' | 'select' | 'save' | 'saved'

export interface RecordState {
  scanPercent: number
  /** 끝난 분류의 개수와 오류 */
  scanCounts: Record<string, { count: number; error?: ApiError }>
  scanError: ApiError | null
  result: ScanResult | null
  selected: Set<string>
  fileName: string
  dir: string
  drives: Drive[]
  saving: boolean
  savedPath: string
  savedOnSystemDisk: boolean
  copying: boolean
  installerPath: string
}

function today() {
  const d = new Date()
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
}


export function RecordFlow({ onExit }: { onExit: () => void }) {
  const [screen, setScreen] = useState<Screen>('scan')
  const [showLog, setShowLog] = useState(false)
  const [startedAt] = useState(nowDateTime)
  const [log, setLog] = useState<LogEntry[]>([])
  const [dialog, setDialog] = useState<'exit' | 'saveAnyway' | 'leaveNoCopy' | 'picker' | null>(null)
  const [s, setS] = useState<RecordState>({
    scanPercent: 0, scanCounts: {}, scanError: null, result: null, selected: new Set(),
    fileName: `${platform.profilePrefix}-${today()}.pcprofile`, dir: platform.defaultDir, drives: [],
    saving: false, savedPath: '', savedOnSystemDisk: false, copying: false, installerPath: '',
  })
  const patch = (p: Partial<RecordState>) => setS((prev) => ({ ...prev, ...p }))
  const addLog = (e: Omit<LogEntry, 'time'>) => setLog((l) => [...l, { ...e, time: nowTime() }])

  // 1. 스캔 (화면에 들어오면 바로 시작, scanTry를 올리면 다시 시작)
  const [scanTry, setScanTry] = useState(0)
  useEffect(() => {
    const stop = api.startScan({
      onEvent: (e) => {
        if (e.type === 'progress') patch({ scanPercent: e.percent })
        if (e.type === 'category') setS((prev) => ({ ...prev, scanCounts: { ...prev.scanCounts, [e.id]: e } }))
      },
      onError: (error) => {
        patch({ scanError: error })
        addLog({ step: '1. 스캔', level: 'error', ...errorMessage(error) })
      },
      onDone: (r) => {
        const selected = [...r.programs, ...r.settings, ...r.manual].filter((x) => x.selectedByDefault)
        patch({ result: r, selected: new Set(selected.map((x) => x.id)) })
        r.warnings.forEach((w) => addLog({ step: '1. 스캔', level: 'warning', ...errorMessage(w) }))
        addLog({ step: '1. 스캔', level: 'done', message: `프로그램 ${r.programs.length}개, 설정 ${r.settings.length}개 찾음` })
      },
    })
    api.listDrives().then((drives) => patch({ drives }))
    return stop
  }, [scanTry])

  const rescan = () => {
    patch({ scanPercent: 0, scanCounts: {}, scanError: null, result: null })
    setScanTry((n) => n + 1)
  }

  const scanning = !s.result && !s.scanError
  const dirWarn = s.drives.length > 0 && isOnSystemDisk(s.dir, s.drives)

  const steps: StepDef[] = useMemo(() => {
    const st = (i: number): StepDef['state'] => {
      const order: Screen[] = ['scan', 'select', 'save', 'saved']
      const cur = order.indexOf(screen)
      if (i === 0) return s.scanError ? 'error' : scanning ? 'running' : s.result?.warnings.length ? 'warning' : 'done'
      if (i === 2 && screen === 'saved') return s.savedOnSystemDisk ? 'warning' : 'done'
      if (i === 2 && screen === 'save' && dirWarn) return 'warning'
      if (i < cur) return 'done'
      if (i === cur) return 'current'
      return 'waiting'
    }
    const steps: StepDef[] = [
      { name: '스캔', state: st(0) },
      { name: '항목 선택', state: st(1) },
      { name: '프로필 저장', state: st(2) },
    ]
    if (steps[0].state === 'warning') steps[0].tip = '경고: 읽지 못한 것이 있습니다. 이번 작업 로그에서 확인하세요.'
    if (steps[2].state === 'warning') {
      steps[2].tip = screen === 'saved'
        ? '경고: 포맷할 디스크 안에 저장했습니다. 포맷 전에 USB로 옮기세요.'
        : '경고: 저장 위치가 포맷할 디스크 안에 있습니다. 다른 드라이브를 고르세요.'
    }
    return steps
  }, [screen, scanning, dirWarn, s.savedOnSystemDisk, s.scanError, s.result])

  const currentIndex = showLog ? -1 : { scan: 0, select: 1, save: 2, saved: 2 }[screen]

  const goHome = () => {
    if (screen === 'saved') {
      if (s.installerPath) onExit()
      else setDialog('leaveNoCopy')
    } else setDialog('exit')
  }

  const doSave = async () => {
    patch({ saving: true })
    const onSys = isOnSystemDisk(s.dir, s.drives)
    if (onSys) {
      addLog({
        step: '3. 프로필 저장', level: 'warning', message: '저장 위치가 포맷할 디스크 안에 있음',
        cause: '외부 드라이브가 아닌 같은 디스크 경로를 고름', action: '포맷 전에 USB로 옮기기',
      })
    }
    const { fullPath } = await api.saveProfile(s.fileName, s.dir)
    addLog({ step: '3. 프로필 저장', level: 'done', message: `프로필 저장함: ${fullPath}` })
    patch({ saving: false, savedPath: fullPath, savedOnSystemDisk: onSys })
    setShowLog(false)
    setScreen('saved')
  }

  const doCopy = async () => {
    patch({ copying: true })
    const { fullPath } = await api.copyInstaller(s.dir)
    addLog({ step: '저장 완료', level: 'done', message: `앱 설치 파일 복사함: ${fullPath}` })
    patch({ copying: false, installerPath: fullPath })
  }

  const warnCount = log.filter((e) => e.level === 'warning').length
  const errCount = log.filter((e) => e.level === 'error').length

  return (
    <FlowLayout
      flowName="기록하기"
      flowHint="포맷 전"
      steps={steps}
      currentIndex={currentIndex}
      homeLocked={scanning}
      homeLockReason="스캔이 끝날 때까지 처음 화면으로 갈 수 없습니다."
      onHome={goHome}
      logActive={showLog}
      logBadge={errCount ? { kind: 'err', text: `오류 ${errCount}` } : warnCount ? { kind: 'warn', text: `경고 ${warnCount}` } : undefined}
      onLog={() => setShowLog(true)}
    >
      {showLog ? (
        <LogScreen kind="record" entries={log} startedAt={startedAt} fileLabel="저장 파일" fileName={s.savedPath ? s.fileName : ''} onBack={() => setShowLog(false)} />
      ) : screen === 'scan' ? (
        <ScanScreen s={s} onNext={() => setScreen('select')} onRetry={rescan} />
      ) : screen === 'select' ? (
        <SelectScreen
          s={s}
          onToggle={(ids, on) => setS((prev) => {
            const sel = new Set(prev.selected)
            ids.forEach((id) => (on ? sel.add(id) : sel.delete(id)))
            return { ...prev, selected: sel }
          })}
          onNext={() => setScreen('save')}
        />
      ) : screen === 'save' ? (
        <SaveScreen
          s={s}
          dirWarn={dirWarn}
          onChange={patch}
          onBack={() => setScreen('select')}
          onSave={doSave}
          onSaveAnyway={() => setDialog('saveAnyway')}
          onBrowse={() => setDialog('picker')}
        />
      ) : (
        <SavedScreen s={s} onCopy={doCopy} onHome={goHome} />
      )}

      <ConfirmDialog
        open={dialog === 'exit'}
        title="기록을 그만둘까요?"
        body="고른 항목과 저장 위치는 남지 않습니다. 다시 기록하면 스캔부터 새로 합니다."
        confirmLabel="그만두고 처음 화면으로"
        cancelLabel="계속 기록하기"
        onConfirm={onExit}
        onCancel={() => setDialog(null)}
      />
      <ConfirmDialog
        open={dialog === 'saveAnyway'}
        title="포맷할 디스크에 저장할까요?"
        body="이 위치는 포맷하면 지워집니다. 저장한 뒤 포맷하기 전에 프로필 파일을 USB나 다른 드라이브로 꼭 옮기세요."
        confirmLabel="그래도 여기에 저장"
        cancelLabel="다른 드라이브 고르기"
        onConfirm={() => { setDialog(null); void doSave() }}
        onCancel={() => setDialog('picker')}
        onDismiss={() => setDialog(null)}
      />
      <DrivePicker
        open={dialog === 'picker'}
        drives={s.drives}
        current={s.dir}
        onPick={(dir) => { patch({ dir }); setDialog(null) }}
        onClose={() => setDialog(null)}
      />
      <ConfirmDialog
        open={dialog === 'leaveNoCopy'}
        title="설치 파일 없이 나갈까요?"
        body="포맷하면 이 앱도 지워져서, 포맷 후 앱을 다시 받아야 합니다. 설치 파일을 이미 다른 곳에 두었다면 그대로 나가도 됩니다."
        confirmLabel="그대로 처음 화면으로"
        cancelLabel="설치 파일 복사하기"
        onConfirm={onExit}
        onCancel={() => { setDialog(null); void doCopy() }}
        onDismiss={() => setDialog(null)}
      />
    </FlowLayout>
  )
}
