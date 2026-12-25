import { useEffect, useMemo, useState } from 'react'
import { api } from '../../services/api'
import { platform } from '../../services/platform'
import { errorMessage } from '../../services/messages'
import type { ApiError, Drive, LogEntry, Place, SaveDir, SavedInstaller, SavedProfile, ScanResult } from '../../services/types'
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
  /** 고른 폴더를 확인한 결과. 확인하는 중이면 null */
  dirCheck: SaveDir | null
  saving: boolean
  saveError: ApiError | null
  saved: SavedProfile | null
  copying: boolean
  installer: SavedInstaller | null
  copyError: ApiError | null
}

function today() {
  const d = new Date()
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
}

const PLACE_LOG: Record<Exclude<Place, 'safe'>, Pick<LogEntry, 'message' | 'cause' | 'action'>> = {
  'system-disk': {
    message: '저장 위치가 포맷할 디스크 안에 있음',
    cause: '외부 드라이브가 아닌 같은 디스크 경로를 고름', action: '포맷 전에 USB로 옮기기',
  },
  memory: { message: '저장 위치가 끄면 지워지는 곳임', cause: '메모리에 있는 임시 폴더를 고름', action: '끄기 전에 USB로 옮기기' },
  unknown: { message: '저장 위치가 안전한지 확인하지 못함', action: '포맷 전에 USB에 있는지 확인하기' },
}

export function RecordFlow({ onExit }: { onExit: () => void }) {
  const [screen, setScreen] = useState<Screen>('scan')
  const [showLog, setShowLog] = useState(false)
  const [startedAt] = useState(nowDateTime)
  const [log, setLog] = useState<LogEntry[]>([])
  const [dialog, setDialog] = useState<'exit' | 'saveAnyway' | 'leaveNoCopy' | 'picker' | 'overwrite' | null>(null)
  const [s, setS] = useState<RecordState>({
    scanPercent: 0, scanCounts: {}, scanError: null, result: null, selected: new Set(),
    fileName: `${platform.profilePrefix}-${today()}.pcprofile`, dir: '', drives: [], dirCheck: null,
    saving: false, saveError: null, saved: null, copying: false, installer: null, copyError: null,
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
    return stop
  }, [scanTry])

  // 처음 저장 위치는 안전한 첫 번째 드라이브. 없으면 비워 두고 고르게 한다.
  const loadDrives = async () => {
    const drives = await api.listDrives().catch((e: ApiError) => {
      addLog({ step: '3. 프로필 저장', level: 'warning', ...errorMessage(e) })
      return []
    })
    setS((prev) => ({ ...prev, drives, dir: prev.dir || (drives.find((d) => d.place === 'safe')?.path ?? '') }))
  }

  useEffect(() => {
    if (!s.dir) return
    let stale = false
    const unknown: SaveDir = { place: 'unknown', writable: true }
    // 경로를 적는 동안 글자마다 확인하지 않는다.
    const timer = setTimeout(() => {
      api.checkSaveDir(s.dir).catch(() => unknown).then((dirCheck) => { if (!stale) patch({ dirCheck }) })
    }, 200)
    return () => {
      stale = true
      clearTimeout(timer)
    }
  }, [s.dir])

  const openPicker = async () => {
    await loadDrives()
    setDialog('picker')
  }

  const browse = async () => {
    setDialog(null)
    const dir = await api.pickSaveDir('프로필을 저장할 폴더를 고르세요', s.dir || undefined).catch(() => null)
    if (dir) changeDir(dir)
  }

  const changeDir = (dir: string) => patch(dir === s.dir ? {} : { dir, dirCheck: null, saveError: null })

  /** 저장한 뒤 저장 화면으로 돌아간다. 위험한 곳에 저장했으면 안전한 드라이브를 새로 찾아 채운다 */
  const backToSave = () => {
    if (savedUnsafe) patch({ dir: '', dirCheck: null })
    void loadDrives()
    setScreen('save')
  }

  const rescan = () => {
    patch({ scanPercent: 0, scanCounts: {}, scanError: null, result: null })
    setScanTry((n) => n + 1)
  }

  const scanning = !s.result && !s.scanError
  const dirWarn = !!s.dirCheck?.writable && s.dirCheck.place !== 'safe'
  const savedUnsafe = !!s.saved && s.saved.place !== 'safe'
  const installerUnsafe = !!s.installer && s.installer.place !== 'safe'

  const steps: StepDef[] = useMemo(() => {
    const st = (i: number): StepDef['state'] => {
      const order: Screen[] = ['scan', 'select', 'save', 'saved']
      const cur = order.indexOf(screen)
      if (i === 0) return s.scanError ? 'error' : scanning ? 'running' : s.result?.warnings.length ? 'warning' : 'done'
      if (i === 2 && screen === 'saved') return savedUnsafe || installerUnsafe ? 'warning' : 'done'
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
        ? '경고: 안전하지 않은 위치에 저장했습니다. 포맷 전에 USB로 옮기세요.'
        : '경고: 안전하지 않은 저장 위치입니다. 다른 드라이브를 고르세요.'
    }
    return steps
  }, [screen, scanning, dirWarn, savedUnsafe, installerUnsafe, s.scanError, s.result])

  const currentIndex = showLog ? -1 : { scan: 0, select: 1, save: 2, saved: 2 }[screen]

  const goHome = () => {
    if (screen === 'saved') {
      if (s.installer?.place === 'safe' || !api.features.formatReady) onExit()
      else setDialog('leaveNoCopy')
    } else setDialog('exit')
  }

  const doSave = async (overwrite = false) => {
    patch({ saving: true, saveError: null })
    try {
      const saved = await api.saveProfile({
        scanId: s.result!.scanId, ids: [...s.selected], dir: s.dir, fileName: s.fileName, overwrite,
      })
      if (saved.place !== 'safe') addLog({ step: '3. 프로필 저장', level: 'warning', ...PLACE_LOG[saved.place] })
      addLog({ step: '3. 프로필 저장', level: 'done', message: `프로필 저장함: ${saved.dir}/${saved.fileName}` })
      patch({ saving: false, saved })
      setShowLog(false)
      setScreen('saved')
    } catch (e) {
      const error = e as ApiError
      patch({ saving: false })
      if (error.code === 'FILE_EXISTS') {
        setDialog('overwrite')
        return
      }
      addLog({ step: '3. 프로필 저장', level: 'error', ...errorMessage(error) })
      patch({ saveError: error })
    }
  }

  const doCopy = async () => {
    try {
      const dir = await api.pickSaveDir('앱 설치 파일을 저장할 폴더를 고르세요', s.saved!.dir)
      if (!dir) return
      patch({ copying: true, copyError: null })
      const installer = await api.copyInstaller(dir)
      addLog(installer.place === 'safe'
        ? { step: '저장 완료', level: 'done', message: `앱 설치 파일 저장함: ${installer.path}` }
        : { step: '저장 완료', level: 'warning', ...PLACE_LOG[installer.place], message: `앱 설치 파일을 안전하지 않은 위치에 저장함: ${installer.path}` })
      patch({ copying: false, installer })
    } catch (e) {
      const copyError = e as ApiError
      addLog({ step: '저장 완료', level: 'error', ...errorMessage(copyError) })
      patch({ copying: false, copyError })
    }
  }

  // 로그에 쌓인 수가 아니라 지금 남아 있는 문제의 수. 다시 저장해 해결하면 사라진다.
  const warnCount = (s.result?.warnings.length ?? 0) + Number(savedUnsafe) + Number(installerUnsafe)
  const errCount = [s.scanError, s.saveError, s.copyError].filter(Boolean).length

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
      dialogOpen={dialog !== null}
    >
      {showLog ? (
        <LogScreen
          file={{ kind: 'record', entries: log, startedAt, fileLabel: '저장 파일', fileName: s.saved?.fileName ?? '' }}
          onBack={() => setShowLog(false)}
        />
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
          onNext={() => { void loadDrives(); setScreen('save') }}
        />
      ) : screen === 'save' ? (
        <SaveScreen
          s={s}
          dirWarn={dirWarn}
          onName={(fileName) => patch({ fileName, saveError: null })}
          onDir={changeDir}
          onBack={() => setScreen('select')}
          onSave={() => void doSave()}
          onSaveAnyway={() => setDialog('saveAnyway')}
          onBrowse={() => void openPicker()}
        />
      ) : (
        <SavedScreen s={s} onCopy={doCopy} onBack={backToSave} onHome={goHome} />
      )}

      <ConfirmDialog
        open={dialog === 'exit'}
        title="기록을 그만둘까요?"
        body={s.saved
          ? `이미 저장한 파일(${s.saved.dir}/${s.saved.fileName})은 그대로 남습니다. 다시 기록하면 스캔부터 새로 합니다.`
          : '고른 항목과 저장 위치는 남지 않습니다. 다시 기록하면 스캔부터 새로 합니다.'}
        confirmLabel="그만두고 처음 화면으로"
        cancelLabel="계속 기록하기"
        onConfirm={onExit}
        onCancel={() => setDialog(null)}
      />
      <ConfirmDialog
        open={dialog === 'saveAnyway'}
        title={s.dirCheck?.place === 'system-disk' ? '포맷할 디스크에 저장할까요?' : '이 위치에 저장할까요?'}
        body={`${s.dirCheck?.place === 'unknown' ? '이 위치는 포맷하면 지워질 수 있습니다.' : s.dirCheck?.place === 'memory' ? `이 위치는 ${platform.deviceObj} 끄면 지워집니다.` : '이 위치는 포맷하면 지워집니다.'} 저장한 뒤 포맷하기 전에 프로필 파일을 USB나 다른 드라이브로 꼭 옮기세요.`}
        confirmLabel="그래도 여기에 저장"
        cancelLabel="다른 드라이브 고르기"
        onConfirm={() => { setDialog(null); void doSave() }}
        onCancel={() => void openPicker()}
        onDismiss={() => setDialog(null)}
      />
      <ConfirmDialog
        open={dialog === 'overwrite'}
        title="같은 이름의 파일이 있습니다"
        body={`${s.dir}에 있는 기존 파일을 지금 고른 내용으로 바꿉니다. 기존 파일의 내용은 되돌릴 수 없습니다.`}
        confirmLabel="덮어쓰기"
        cancelLabel="다른 이름 적기"
        onConfirm={() => { setDialog(null); void doSave(true) }}
        onCancel={() => setDialog(null)}
      />
      <DrivePicker
        open={dialog === 'picker'}
        drives={s.drives}
        current={s.dir}
        onPick={(dir) => { changeDir(dir); setDialog(null) }}
        onBrowse={() => void browse()}
        onClose={() => setDialog(null)}
      />
      <ConfirmDialog
        open={dialog === 'leaveNoCopy'}
        title={s.installer ? '설치 파일을 그대로 두고 나갈까요?' : '설치 파일 없이 나갈까요?'}
        body={s.installer
          ? '지금 위치에 두면 포맷할 때 설치 파일도 지워질 수 있습니다. USB나 다른 드라이브로 직접 옮겼다면 그대로 나가도 됩니다.'
          : '포맷하면 이 앱도 지워져서, 포맷 후 앱을 다시 받아야 합니다. 설치 파일을 이미 다른 곳에 두었다면 그대로 나가도 됩니다.'}
        confirmLabel="그대로 처음 화면으로"
        cancelLabel={s.installer ? '다른 곳에 다시 저장' : '설치 파일 복사하기'}
        onConfirm={onExit}
        onCancel={() => { setDialog(null); void doCopy() }}
        onDismiss={() => setDialog(null)}
      />
    </FlowLayout>
  )
}
