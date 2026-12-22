import { useState } from 'react'
import type { LogEntry, LogLevel } from '../../services/types'
import { PageHead } from '../../components/Layout'
import { CheckIcon, ErrorIcon, InfoIcon, WarningIcon } from '../../components/Icons'

const LEVEL_LABEL: Record<LogLevel, string> = { error: '오류', warning: '경고', info: '정보', done: '완료' }
const LEVEL_ORDER: LogLevel[] = ['error', 'warning', 'info', 'done']

function LevelCell({ level }: { level: LogLevel }) {
  const icon = level === 'error' ? <ErrorIcon size={16} /> : level === 'warning' ? <WarningIcon size={16} />
    : level === 'info' ? <InfoIcon size={16} /> : <CheckIcon size={16} />
  return <span className="row-label" style={{ gap: 6 }}>{icon}{LEVEL_LABEL[level]}</span>
}

function LogTable({ entries, caption }: { entries: LogEntry[]; caption: string }) {
  return (
    <div className="table-wrap">
      <table className="t">
        <caption className="sr">{caption}</caption>
        <thead><tr><th>시간</th><th>단계</th><th>상태</th><th>내용</th><th>원인</th><th>할 수 있는 일</th></tr></thead>
        <tbody>
          {entries.length === 0 && <tr><td colSpan={6} className="muted">아직 기록된 일이 없습니다.</td></tr>}
          {entries.map((e, i) => (
            <tr key={i}>
              <th scope="row">{e.time}</th>
              <td>{e.step}</td>
              <td><LevelCell level={e.level} /></td>
              <td>{e.message}</td>
              <td>{e.cause ?? ''}</td>
              <td>{e.action ?? '없음'}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  )
}

interface Props {
  kind: 'record' | 'restore'
  entries: LogEntry[]
  startedAt: string
  fileLabel: string
  fileName: string
  /** 복원 로그에서 함께 보여 줄, 프로필에 저장돼 있던 기록 로그 */
  recordedLog?: { date: string; entries: LogEntry[] }
  onBack: () => void
}

export function LogScreen({ kind, entries, startedAt, fileLabel, fileName, recordedLog, onBack }: Props) {
  const [filter, setFilter] = useState<LogLevel | 'all'>('all')
  const [savedMsg, setSavedMsg] = useState('')
  const sorted = [...entries].reverse() // 최근 항목이 위
  const levels = LEVEL_ORDER.filter((l) => entries.some((e) => e.level === l))
  const shown = filter === 'all' ? sorted : sorted.filter((e) => e.level === filter)
  const flow = kind === 'record' ? '기록' : '복원'

  return (
    <>
      <PageHead
        title={`이번 ${flow} 작업의 로그`}
        desc={kind === 'record'
          ? '이번 기록에서 생긴 경고와 오류의 원인, 할 수 있는 일입니다. 이 로그는 프로필 파일에도 함께 저장됩니다.'
          : '이번 복원에서 생긴 경고와 오류의 원인, 할 수 있는 일입니다. 최근 항목이 위에 있습니다.'}
      />
      <section className="card" aria-label="작업 정보" style={{ flexDirection: 'row', flexWrap: 'wrap', gap: 24 }}>
        <dl className="kv" style={{ gridTemplateColumns: 'auto 1fr' }}>
          <dt>작업</dt><dd>{flow}하기</dd>
          <dt>시작</dt><dd>{startedAt}</dd>
          <dt>{fileLabel}</dt><dd>{fileName || '아직 없음'}</dd>
        </dl>
      </section>
      <div className="toolbar">
        <div className="tabs" role="group" aria-label="상태로 거르기">
          <button type="button" aria-pressed={filter === 'all'} onClick={() => setFilter('all')}>전체<span className="n">{entries.length}</span></button>
          {levels.map((l) => (
            <button key={l} type="button" aria-pressed={filter === l} onClick={() => setFilter(l)}>
              {LEVEL_LABEL[l]}<span className="n">{entries.filter((e) => e.level === l).length}</span>
            </button>
          ))}
        </div>
        <div className="actions">
          {savedMsg && <span className="small muted" role="status">{savedMsg}</span>}
          <button type="button" className="btn small" onClick={() => setSavedMsg(`~/${kind}-log.txt 로 저장했습니다 (예시)`)}>로그 파일로 저장</button>
        </div>
      </div>
      <LogTable entries={shown} caption={`이번 ${flow} 작업 로그`} />
      {recordedLog && (
        <details className="card">
          <summary style={{ cursor: 'pointer', fontSize: 14 }}>
            이 프로필을 기록할 때({recordedLog.date}) 생긴 일 보기 · 경고 {recordedLog.entries.filter((e) => e.level === 'warning').length}
            <span className="muted"> (프로필 파일에 함께 저장된 기록 로그)</span>
          </summary>
          <LogTable entries={recordedLog.entries} caption="기록 로그" />
        </details>
      )}
      <div className="actions">
        <button type="button" className="btn" onClick={onBack}>작업 화면으로 돌아가기</button>
      </div>
    </>
  )
}
