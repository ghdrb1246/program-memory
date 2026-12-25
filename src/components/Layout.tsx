import type { ReactNode } from 'react'
import { api } from '../services/api'
import { APP_NAME } from '../app/config'
import { SettingsLink } from './SettingsLink'
import { SystemFoot } from './SystemFoot'
import { SettingsScreen } from '../features/settings/SettingsScreen'
import { useSettings } from '../features/settings/useSettings'
import { CheckIcon, ChevronLeft, ErrorIcon, ListIcon, LogoIcon, WarningIcon } from './Icons'

export type StepState = 'waiting' | 'current' | 'running' | 'done' | 'warning' | 'error'

export interface StepDef {
  name: string
  state: StepState
  /** 마우스를 올리면 보이는 안내 */
  tip?: string
}

const STATE_TEXT: Record<StepState, string> = {
  waiting: '아직 시작하지 않았습니다',
  current: '지금 할 차례입니다',
  running: '컴퓨터가 처리하고 있습니다',
  done: '끝났습니다',
  warning: '경고가 있습니다',
  error: '오류가 있습니다',
}
const SR_TEXT: Record<StepState, string> = {
  waiting: '대기', current: '진행 중', running: '처리 중', done: '완료', warning: '경고 있음', error: '오류 있음',
}

function StepIcon({ index, state }: { index: number; state: StepState }) {
  if (state === 'done') return <span className="step-icon done"><CheckIcon size={14} /></span>
  if (state === 'warning') return <span className="step-icon"><WarningIcon size={24} /></span>
  if (state === 'error') return <span className="step-icon"><ErrorIcon size={22} /></span>
  if (state === 'running') {
    return (
      <span className="step-icon running">
        {index}
        <svg className="spin ring" width="28" height="28" viewBox="0 0 28 28" fill="none" aria-hidden="true">
          <circle cx="14" cy="14" r="12.5" stroke="var(--border)" strokeWidth="2.5" />
          <path d="M14 1.5a12.5 12.5 0 0 1 12.5 12.5" stroke="var(--primary)" strokeWidth="2.5" strokeLinecap="round" />
        </svg>
      </span>
    )
  }
  return <span className={`step-icon ${state}`}>{index}</span>
}

interface SidebarProps {
  flowName: string
  flowHint: string
  steps: StepDef[]
  /** 현재 화면이 몇 번째 단계인지 (0부터). 로그 화면이면 -1 */
  currentIndex: number
  homeLocked: boolean
  homeLockReason: string
  onHome: () => void
  logActive: boolean
  logBadge?: { kind: 'warn' | 'err'; text: string }
  onLog: () => void
  settingsActive: boolean
  onSettings: () => void
}

function Sidebar(p: SidebarProps) {
  return (
    <nav className="side" aria-label="진행 상태">
      <div className="brand"><LogoIcon />{APP_NAME}</div>
      <div className="flow-title">
        <span className="tip">
          <button
            type="button"
            className="home-link"
            aria-disabled={p.homeLocked}
            aria-describedby={p.homeLocked ? 'tip-home' : undefined}
            onClick={() => { if (!p.homeLocked) p.onHome() }}
          >
            <ChevronLeft />처음 화면
          </button>
          {p.homeLocked && <span className="tipbox down" id="tip-home" role="tooltip">{p.homeLockReason}</span>}
        </span>
        <div className="flow-title-row"><strong>{p.flowName}</strong><span>{p.flowHint}</span></div>
      </div>
      <div>
        <div className="steps-label">진행 상태</div>
        <ol className="steps">
          {p.steps.map((s, i) => {
            const isCurrent = i === p.currentIndex
            const cls = isCurrent ? 'is-current' : s.state === 'done' || s.state === 'warning' || s.state === 'error' ? 'is-done' : ''
            const tipId = `tip-step-${i}`
            return (
              <li key={s.name} className={`step ${cls}`} aria-current={isCurrent ? 'step' : undefined}>
                <span className="tip" tabIndex={0} aria-describedby={tipId} style={{ borderRadius: 12 }}>
                  <StepIcon index={i + 1} state={s.state} />
                  <span className="tipbox" id={tipId} role="tooltip">{s.tip ?? `${s.name}: ${STATE_TEXT[s.state]}`}</span>
                </span>
                <span className="step-name">{s.name}</span>
                <span className="sr">{SR_TEXT[s.state]}</span>
              </li>
            )
          })}
        </ol>
      </div>
      <button type="button" className={`log-link side-spacer ${p.logActive ? 'is-active' : ''}`} onClick={p.onLog} aria-current={p.logActive ? 'page' : undefined}>
        <ListIcon />
        <span style={{ flex: 1 }}>이번 작업 로그</span>
        {p.logBadge && <span className={p.logBadge.kind === 'warn' ? 'count-warn' : 'count-err'}>{p.logBadge.text}</span>}
      </button>
      <SettingsLink active={p.settingsActive} onClick={p.onSettings} />
      <SystemFoot />
    </nav>
  )
}

interface FlowLayoutProps extends Omit<SidebarProps, 'settingsActive' | 'onSettings'> {
  /** 확인 창은 작업 화면에 있으므로, 뜨는 동안에는 앱 설정 대신 작업 화면을 보인다 */
  dialogOpen: boolean
  children: ReactNode
}

export function FlowLayout({ children, dialogOpen, ...side }: FlowLayoutProps) {
  const settings = useSettings()
  const showSettings = settings.open && !dialogOpen
  return (
    <div className="shell">
      <Sidebar
        {...side}
        currentIndex={showSettings ? -1 : side.currentIndex}
        logActive={side.logActive && !showSettings}
        onLog={() => { settings.hide(); side.onLog() }}
        settingsActive={showSettings}
        onSettings={settings.show}
      />
      <main className="main">
        {showSettings && <SettingsScreen onBack={settings.hide} />}
        {/* 내리지 않고 가려 두어야 고른 탭과 검색어, 진행 상태가 그대로 남는다. */}
        <div style={{ display: showSettings ? 'none' : 'contents' }}>{children}</div>
      </main>
    </div>
  )
}

export function PageHead({ title, desc }: { title: string; desc: string }) {
  return (
    <header className="page-head">
      <div className="title-row">
        <h1>{title}</h1>
        {api.features.demo && <span className="pill">예시 데이터</span>}
      </div>
      <p>{desc}</p>
    </header>
  )
}
