import { useEffect, useRef, useState } from 'react'
import { api, SOURCE_LABEL } from '../../services/api'
import { errorMessage } from '../../services/messages'
import { platform } from '../../services/platform'
import type { ProfileSummary, ProgramItem, SettingItem } from '../../services/types'
import { PageHead } from '../../components/Layout'
import { useSystemInfo } from '../../services/systemInfo'
import { CheckIcon, ErrorIcon, FileIcon, Spinner, UsbIcon, WarningIcon } from '../../components/Icons'
import { dateTime } from '../../lib/time'
import { SelectableTable, type TabDef } from '../../components/SelectableTable'
import type { RestoreState } from './RestoreFlow'

/* ---------------- 1. 프로필 열기 ---------------- */
export function OpenScreen({ s, onSearch, onPick, onBrowse, onDrop, onNext }: {
  s: RestoreState
  onSearch: () => void
  onPick: (p: ProfileSummary) => void
  onBrowse: () => void
  onDrop: (path: string) => void
  onNext: () => void
}) {
  const [over, setOver] = useState(false)
  const drop = useRef(onDrop)
  useEffect(() => { drop.current = onDrop })
  useEffect(() => api.watchFileDrop({ onOver: setOver, onDrop: (path) => drop.current(path) }), [])
  const thisOs = useSystemInfo().osName
  const { profiles, unreadable, drives, complete } = s.found
  const failure = s.openError && errorMessage(s.openError)

  const p = s.profile
  return (
    <>
      <PageHead title="복원할 프로필을 고르세요" desc="연결된 USB와 드라이브에서 찾은 프로필 중 하나를 고르세요. 고른 프로필의 내용을 먼저 보여 줍니다." />
      <section className="card" aria-labelledby="found-title">
        <div className="card-head">
          <div>
            <h2 id="found-title">연결된 드라이브에서 찾은 프로필</h2>
            <span className="small muted" role="status">
              {s.searching ? '드라이브를 살펴보는 중…' : drives === 0 ? '연결된 드라이브가 없습니다' : `드라이브 ${drives}개를 찾아봤습니다`}
            </span>
          </div>
          <button type="button" className="btn small" onClick={onSearch} disabled={s.searching}>
            {s.searching && <Spinner size={14} />}다시 찾기
          </button>
        </div>
        {profiles.length > 0 && (
          <div role="radiogroup" aria-label="찾은 프로필" style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
            {profiles.map((x, i) => (
              <label key={x.path} className="choice">
                <input type="radio" name="profile" checked={p?.path === x.path} onChange={() => onPick(x)} />
                <UsbIcon />
                <span style={{ display: 'flex', flexDirection: 'column', gap: 2, minWidth: 0 }}>
                  <span className="name">
                    {x.fileName} {i === 0 && <span className="tag run" style={{ marginLeft: 6 }}>가장 최근</span>}
                  </span>
                  <span className="meta">{dateTime(x.createdAt)} 기록 · {x.driveLabel} {x.dir}</span>
                  <span className="meta">{x.os} · 프로그램 {x.programs} · 설정 {x.settings}</span>
                </span>
              </label>
            ))}
          </div>
        )}
        {unreadable.length > 0 && (
          <div className="callout warn">
            <WarningIcon size={20} />
            <div style={{ minWidth: 0, wordBreak: 'break-all' }}>
              <b>열 수 없는 프로필 {unreadable.length}개</b>
              {unreadable.map(({ path, error }) => <div key={path}>{path}: {errorMessage(error).message}</div>)}
            </div>
          </div>
        )}
        <p className="note" style={{ margin: 0 }}>
          {!complete && '드라이브가 커서 끝까지 찾아보지 못했습니다. '}
          {profiles.length === 0 && !s.searching && '찾은 프로필이 없습니다. '}
          USB를 꽂았는데 목록에 없으면 "다시 찾기"를 누르거나, 파일을 직접 여세요.
        </p>
      </section>
      <section className={`drop ${over ? 'is-over' : ''}`} aria-label="프로필 파일 직접 열기">
        <FileIcon />
        <span>프로필 파일을 이 창에 끌어 놓으세요</span>
        <button type="button" className="btn small" onClick={onBrowse}>파일 선택</button>
      </section>
      {failure && (
        <div className="callout warn" role="alert">
          <WarningIcon size={20} />
          <span><b>{failure.message}.</b>{failure.action && <><br />{failure.action}</>}</span>
        </div>
      )}
      {p && (
        <section className="card" aria-labelledby="picked-title">
          <h2 id="picked-title">고른 프로필</h2>
          <dl className="kv">
            <dt>파일</dt><dd style={{ wordBreak: 'break-all' }}>{p.path}</dd>
            <dt>기록한 때</dt><dd>{dateTime(p.createdAt)}</dd>
            <dt>원본 OS</dt><dd>{p.os}</dd>
            <dt>지금 OS</dt>
            <dd>{thisOs} {p.sameOs
              ? <span className="tag ok">같은 버전</span>
              : <span className="tag warn">다름: 일부 항목은 복원되지 않을 수 있음</span>}</dd>
            <dt>담긴 항목</dt><dd>프로그램 {p.programs} · 설정 {p.settings} · 수동 설치 {p.manual}</dd>
          </dl>
          <div><button type="button" className="btn primary" onClick={onNext}>미리보기</button></div>
        </section>
      )}
    </>
  )
}

/* ---------------- 2. 미리보기 ---------------- */
type Row = { id: string; name: string } & Partial<ProgramItem & SettingItem & { unavailableReason: string }>

export function PreviewScreen({ s, onToggle, onBack, onStart }: {
  s: RestoreState
  onToggle: (ids: string[], on: boolean) => void
  onBack: () => void
  onStart: () => void
}) {
  const plan = s.plan!
  const unavailable = plan.toInstall.filter((p) => p.unavailableReason).length
  const installSel = plan.toInstall.filter((p) => !p.unavailableReason && s.selected.has(p.id)).length
  const removed = plan.toInstall.length - unavailable - installSel
  const settingSel = plan.settings.filter((x) => s.selected.has(x.id)).length

  const tabs: TabDef<Row>[] = [
    {
      id: 'install', label: '새로 설치', rows: plan.toInstall,
      columns: [
        { header: '이름', cell: (x) => x.name },
        { header: '설치 출처', cell: (x) => (x.source ? SOURCE_LABEL[x.source] : '') },
        { header: '분류', cell: (x) => x.category && platform.categoryName(x.category) },
      ],
    },
    {
      id: 'settings', label: '설정 변경', rows: plan.settings,
      footNote: '바꾸기 전 값을 백업합니다',
      columns: [
        { header: '이름', cell: (x) => x.name },
        { header: '지금 값', cell: (x) => x.currentValue },
        { header: '바꿀 값', cell: (x) => <b>{x.value}</b> },
      ],
    },
    {
      id: 'already', label: '이미 설치됨', rows: plan.alreadyInstalled, readOnly: true,
      footNote: '건너뜁니다',
      columns: [
        { header: '이름', cell: (x) => x.name },
        { header: '설치 출처', cell: (x) => (x.source ? SOURCE_LABEL[x.source] : '') },
      ],
    },
  ]
  const nothing = installSel + settingSel === 0

  return (
    <>
      <PageHead title="복원하기 전에 확인하세요" desc="아직 아무것도 바뀌지 않았습니다. 빼고 싶은 항목은 체크를 풀면 됩니다." />
      <div className="stats">
        <div className="stat"><b>{installSel}</b><span className="lbl">새로 설치</span>
          <span className="small muted">{plan.toInstall.length}개 중 {removed}개 뺌 · {unavailable}개 복원 불가</span></div>
        <div className="stat"><b>{settingSel}</b><span className="lbl">설정 변경</span><span className="small muted">바꾸기 전 값을 백업합니다</span></div>
        <div className="stat"><b>{plan.alreadyInstalled.length}</b><span className="lbl">이미 설치됨</span><span className="small muted">건너뜁니다</span></div>
      </div>
      <div className="with-aside">
        <div style={{ display: 'flex', flexDirection: 'column', gap: 12, minWidth: 0 }}>
          <SelectableTable tabs={tabs} selected={s.selected} onToggle={onToggle} verb="복원" disabledReason={(r) => r.unavailableReason} />
        </div>
        <aside className="card summary" aria-label="복원할 항목">
          <h2>복원할 항목</h2>
          <dl>
            <dt>프로그램</dt><dd>{installSel} / {plan.toInstall.length}</dd>
            <dt>설정</dt><dd>{settingSel} / {plan.settings.length}</dd>
            <dt>건너뜀 (이미 설치됨)</dt><dd>{plan.alreadyInstalled.length}</dd>
          </dl>
          <p className="note">설치에 관리자 암호가 필요합니다. 시작할 때 한 번만 묻습니다.</p>
          <div className="actions">
            <button type="button" className="btn" onClick={onBack}>이전</button>
            {nothing ? (
              <span className="tip">
                <button type="button" className="btn" aria-disabled="true" aria-describedby="tip-start">복원 시작</button>
                <span className="tipbox down" id="tip-start" role="tooltip">복원할 항목을 하나 이상 고르세요.</span>
              </span>
            ) : (
              <button type="button" className="btn primary" onClick={onStart}>복원 시작</button>
            )}
          </div>
        </aside>
      </div>
    </>
  )
}

/* ---------------- 3. 복원 진행 ---------------- */
const TASK_TAG = {
  waiting: <span className="tag wait">대기</span>,
  running: <span className="tag run">설치 중</span>,
  done: <span className="tag ok">완료</span>,
  failed: <span className="tag fail">실패</span>,
}

export function ProgressScreen({ s, onTogglePause, onNext }: { s: RestoreState; onTogglePause: () => void; onNext: () => void }) {
  const total = s.tasks.length
  const processed = s.tasks.filter((t) => t.status === 'done' || t.status === 'failed').length
  const ok = s.tasks.filter((t) => t.status === 'done').length
  const fail = s.tasks.filter((t) => t.status === 'failed').length
  const pct = total ? Math.round((processed / total) * 100) : 0
  const current = s.tasks.find((t) => t.status === 'running')
  const done = !s.running

  return (
    <>
      <PageHead
        title={done ? '복원이 끝났습니다' : s.paused ? '복원을 잠시 멈췄습니다' : '복원하고 있습니다'}
        desc={done
          ? `${total}개 작업 중 ${ok}개를 마쳤고 ${fail}개는 실패했습니다. 결과에서 실패한 항목을 다시 시도할 수 있습니다.`
          : '창을 닫아도 계속됩니다. 끝나면 결과를 보여 드립니다.'}
      />
      <section className="card" aria-label="복원 진행">
        <div className="card-head">
          <h2>{done ? `${total}개 작업 모두 처리함` : `${total}개 작업 중 ${processed}개 완료`}</h2>
          <span className="small muted">{pct}%</span>
        </div>
        <div className={`bar ${done ? 'done' : ''}`} role="progressbar" aria-valuenow={pct} aria-valuemin={0} aria-valuemax={100} aria-label="복원 진행률">
          <div style={{ width: `${pct}%` }} />
        </div>
        <div className="small muted" role="status">
          {done ? `성공 ${ok} · 실패 ${fail}` : current ? `지금: ${current.label} 설치 중 (${current.detail})` : s.paused ? '일시 정지됨' : '준비 중'}
        </div>
        <ul className="rows" style={{ listStyle: 'none', margin: 0, padding: 0, maxHeight: 360, overflowY: 'auto' }}>
          {s.tasks.map((t) => (
            <li key={t.id} style={{ display: 'flex', justifyContent: 'space-between', gap: 12, padding: '10px 0', borderBottom: '1px solid var(--border)', fontSize: 14 }}>
              <span>{t.label} <span className="muted">· {t.detail}</span></span>
              {TASK_TAG[t.status]}
            </li>
          ))}
        </ul>
      </section>
      <div className="actions">
        {done ? (
          <>
            <button type="button" className="btn primary" onClick={onNext}>결과 보기</button>
            <span className="small muted">복원이 끝났습니다</span>
          </>
        ) : (
          <>
            <button type="button" className="btn" onClick={onTogglePause}>{s.paused ? '다시 시작' : '일시 정지'}</button>
            <span className="tip">
              <button type="button" className="btn" aria-disabled="true" aria-describedby="tip-res">
                {!s.paused && <Spinner />}복원 중… {pct}%
              </button>
              <span className="tipbox down" id="tip-res" role="tooltip">복원이 끝나면 결과를 볼 수 있습니다.</span>
            </span>
          </>
        )}
      </div>
    </>
  )
}

/* ---------------- 4. 결과 ---------------- */
export function ReportScreen({ s, onRetry, onWebsite, onRevert, onSaveReport, onHome }: {
  s: RestoreState
  onRetry: (ids: string[]) => void
  onWebsite: (name: string) => void
  onRevert: () => void
  onSaveReport: () => void
  onHome: () => void
}) {
  const plan = s.plan!
  const ok = s.tasks.filter((t) => t.status === 'done')
  const failed = s.tasks.filter((t) => t.status === 'failed')
  const settingIds = new Set(plan.settings.map((x) => x.id))
  const okSettings = ok.filter((t) => settingIds.has(t.id)).length
  const retryable = failed.filter((t) => t.failAction === 'retry').map((t) => t.id)

  return (
    <>
      <PageHead title="복원을 마쳤습니다" desc="실패한 항목만 다시 시도하거나, 바꾼 설정을 원래대로 되돌릴 수 있습니다." />
      {s.notice && <div className="callout info" role="status">{s.notice}</div>}
      <div className="stats">
        <div className="stat ok"><b>{ok.length}</b><span className="lbl">성공</span><span className="small muted">프로그램 {ok.length - okSettings} · 설정 {okSettings}</span></div>
        <div className="stat"><b>{plan.alreadyInstalled.length}</b><span className="lbl">건너뜀</span><span className="small muted">이미 설치되어 있었음</span></div>
        <div className={`stat ${failed.length ? 'fail' : ''}`}><b>{failed.length}</b><span className="lbl">실패</span><span className="small muted">{failed.length ? '아래에서 다시 시도' : '없음'}</span></div>
      </div>
      <section className="card" aria-labelledby="fail-title">
        <h2 id="fail-title">실패한 항목</h2>
        {failed.length === 0 ? (
          <div className="row-label small"><CheckIcon />실패한 항목이 없습니다.</div>
        ) : (
          <div className="table-wrap">
            <table className="t">
              <thead><tr><th>항목</th><th>이유</th><th>할 수 있는 일</th></tr></thead>
              <tbody>
                {failed.map((t) => (
                  <tr key={t.id}>
                    <th scope="row"><span className="row-label" style={{ gap: 6 }}><ErrorIcon size={16} />{t.label} ({t.detail})</span></th>
                    <td>{t.failReason}</td>
                    <td>
                      {t.failAction === 'retry' ? (
                        s.retrying.has(t.id)
                          ? <span className="row-label small"><Spinner size={14} />다시 시도하는 중…</span>
                          : <button type="button" className="btn small" onClick={() => onRetry([t.id])}>다시 시도</button>
                      ) : (
                        <button type="button" className="btn small" onClick={() => onWebsite(t.label)}>공식 사이트 열기</button>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>
      <section className="card" aria-labelledby="manual-title">
        <h2 id="manual-title">직접 설치할 프로그램</h2>
        <div className="table-wrap">
          <table className="t">
            <thead><tr><th>프로그램</th><th>받는 곳</th></tr></thead>
            <tbody>
              {plan.manual.map((m) => (
                <tr key={m.id}><th scope="row">{m.name}</th><td>{m.url && <a href={m.url} target="_blank" rel="noreferrer">{m.url}</a>}</td></tr>
              ))}
            </tbody>
          </table>
        </div>
        <div className="table-foot">패키지 관리자로 설치하지 않은 프로그램 {plan.manual.length}개</div>
      </section>
      <div className="actions">
        {retryable.length > 0 && <button type="button" className="btn primary" onClick={() => onRetry(retryable)}>실패한 항목 다시 시도</button>}
        <button type="button" className="btn" onClick={onRevert} disabled={s.reverted}>{s.reverted ? '설정을 되돌렸음' : '설정 되돌리기'}</button>
        <button type="button" className="btn" onClick={onSaveReport}>리포트 저장</button>
        <button type="button" className={retryable.length ? 'btn' : 'btn primary'} onClick={onHome}>처음 화면으로</button>
      </div>
    </>
  )
}
