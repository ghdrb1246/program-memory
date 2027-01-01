import { useEffect, useRef, useState, type ReactNode } from 'react'
import { api, SOURCE_LABEL } from '../../services/api'
import { errorMessage, unavailableText } from '../../services/messages'
import { platform } from '../../services/platform'
import { planWarning } from './resultText'
import type { PlanProgram, PlanSetting, ProfileSummary, RestorePhase, RestoreTask, Verdict } from '../../services/types'
import { PageHead } from '../../components/Layout'
import { useSystemInfo } from '../../services/systemInfo'
import { CheckIcon, ErrorIcon, FileIcon, Spinner, UsbIcon, WarningIcon } from '../../components/Icons'
import { dateTime } from '../../lib/time'
import { SaveLogButton, type LogFile } from '../log/SaveLogButton'
import { SelectableTable, type TabDef } from '../../components/SelectableTable'
import type { RestoreState } from './RestoreFlow'
import { describe } from './resultText'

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
          <div><button type="button" className="btn primary" onClick={onNext} disabled={s.planning}>{s.planning && <Spinner size={14} />}미리보기</button></div>
        </section>
      )}
    </>
  )
}

/* ---------------- 2. 미리보기 ---------------- */
type Row = Partial<Omit<PlanProgram, 'id' | 'name'> & Omit<PlanSetting, 'id' | 'name'>> & {
  id: string
  name: string
  /** 저장소 탭에서만 쓴다 */
  uris?: string[]
  programs?: PlanProgram[]
}

export function PreviewScreen({ s, onToggle, onBack, onStart }: {
  s: RestoreState
  onToggle: (ids: string[], on: boolean) => void
  onBack: () => void
  onStart: () => void
}) {
  const plan = s.plan!
  const usable = (x: { verdict: Verdict }) => x.verdict === 'ready' || x.verdict === 'check-later'
  const programs = plan.programs.filter(usable)
  const settings = plan.settings.filter(usable)
  const unavailable: Row[] = [...plan.programs, ...plan.settings].filter((x) => x.verdict === 'unavailable')
  const present: Row[] = [...plan.programs, ...plan.settings].filter((x) => x.verdict === 'present')
  const presentPrograms = plan.programs.filter((p) => p.verdict === 'present').length
  // 저장소는 거기서 오는 프로그램을 하나라도 고르면 추가한다.
  const repositories = plan.repositories.map((r) => ({ ...r, programs: programs.filter((p) => p.needsRepository === r.id) }))
  const added = repositories.filter((r) => r.programs.some((p) => s.selected.has(p.id)))

  const installSel = programs.filter((p) => s.selected.has(p.id)).length
  const removed = programs.length - installSel
  const settingSel = settings.filter((x) => s.selected.has(x.id)).length

  const toggle = (ids: string[], on: boolean) =>
    onToggle(ids.flatMap((id) => repositories.find((r) => r.id === id)?.programs.map((p) => p.id) ?? [id]), on)

  const name = {
    header: '이름',
    cell: (x: Row) => (
      <>
        {x.name}{x.classic && <> <span className="tag warn">제한 없이 실행</span></>}{x.replaces && <> <span className="tag wait">새 판으로 바꿈</span></>}
        {x.package && <div className="small muted" style={{ wordBreak: 'break-all' }}>{x.package}</div>}
      </>
    ),
  }
  const source = { header: '설치 출처', cell: (x: Row) => x.repositoryLabel ?? (x.source ? SOURCE_LABEL[x.source] : '') }
  const kind = { header: '종류', cell: (x: Row) => (x.source ? SOURCE_LABEL[x.source] : platform.settingsLabel) }
  const tabs: TabDef<Row>[] = [
    {
      id: 'install', label: '새로 설치', rows: programs,
      footNote: '"설치할 때 확인"은 인터넷에 접속해야 알 수 있는 항목입니다'
        + (programs.some((p) => p.classic) ? `. "제한 없이 실행"은 이 ${platform.device}의 모든 파일에 접근할 수 있는 프로그램입니다` : ''),
      columns: [
        name,
        source,
        { header: '분류', cell: (x) => x.category && platform.categoryName(x.category) },
        { header: '상태', cell: (x) => x.verdict === 'ready' ? <span className="tag ok">설치 가능</span> : <span className="tag wait">설치할 때 확인</span> },
      ],
    },
    {
      id: 'settings', label: '설정 변경', rows: settings,
      footNote: '바꾸기 전 값을 백업합니다',
      columns: [
        { header: '이름', cell: (x) => <span className="row-label">{x.name}</span> },
        { header: '지금 값', cell: (x) => x.currentValue },
        { header: '바꿀 값', cell: (x) => <b>{x.value}</b> },
      ],
    },
    {
      id: 'repositories', label: '추가할 저장소', rows: repositories,
      footNote: '여기서 받은 프로그램은 관리자 권한으로 설치됩니다. 모르는 주소는 체크를 푸세요',
      columns: [
        name,
        { header: '주소', cell: (x) => x.uris?.map((uri) => (
          <div key={uri} style={{ wordBreak: 'break-all' }}>
            {uri} {!uri.startsWith('https://') && <span className="tag warn">암호화되지 않은 주소</span>}
          </div>
        )) },
        { header: '여기서 오는 프로그램', cell: (x) => x.programs?.map((p) => p.package ? `${p.name} (${p.package})` : p.name).join(', ') },
      ],
    },
    {
      id: 'present', label: '이미 있음', rows: present, readOnly: true,
      footNote: '건너뜁니다',
      columns: [name, kind],
    },
    ...(unavailable.length ? [{
      id: 'unavailable', label: '복원 불가', rows: unavailable, readOnly: true,
      footNote: '복원할 방법이 없어 시도하지 않습니다',
      columns: [name, kind, { header: '이유', cell: (x: Row) => x.reason && unavailableText(x.reason) }],
    }] : []),
  ]
  const nothing = installSel + settingSel === 0
  const blocked = nothing ? '복원할 항목을 하나 이상 고르세요.' : ''

  return (
    <>
      <PageHead title="복원하기 전에 확인하세요" desc="아직 아무것도 바뀌지 않았습니다. 빼고 싶은 항목은 체크를 풀면 됩니다. 프로필을 모두 읽었으니 이제 USB를 빼도 됩니다." />
      {s.startError && (
        <div className="callout warn" role="alert">
          <WarningIcon size={20} />
          <span><b>복원을 시작하지 못했습니다. {errorMessage(s.startError).message}.</b><br />바뀐 것은 없습니다. {errorMessage(s.startError).action}</span>
        </div>
      )}
      {programs.length + settings.length + unavailable.length === 0 && (
        <div className="callout ok" role="status">
          <CheckIcon size={20} />
          <span>프로필에 담긴 프로그램과 설정이 이 {platform.device}에 모두 있습니다.</span>
        </div>
      )}
      {plan.warnings.length > 0 && (
        <div className="callout warn" role="alert">
          <WarningIcon size={20} />
          <div>{plan.warnings.map((w, i) => <div key={i}>{planWarning(w).message}. {planWarning(w).action}.</div>)}</div>
        </div>
      )}
      <div className="stats">
        <div className="stat"><b>{installSel}</b><span className="lbl">새로 설치</span>
          <span className="small muted">{removed ? `${programs.length}개 중 ${removed}개 뺌` : programs.length ? '모두 고름' : '해당 없음'}{unavailable.length > 0 && ` · 복원 불가 ${unavailable.length}개`}</span></div>
        <div className="stat"><b>{settingSel}</b><span className="lbl">설정 변경</span><span className="small muted">바꾸기 전 값을 백업합니다</span></div>
        <div className="stat"><b>{present.length}</b><span className="lbl">이미 있음</span>
          <span className="small muted">프로그램 {presentPrograms} · 설정 {present.length - presentPrograms}</span></div>
      </div>
      <div className="with-aside">
        <div style={{ display: 'flex', flexDirection: 'column', gap: 12, minWidth: 0 }}>
          <SelectableTable
            tabs={tabs} selected={new Set([...s.selected, ...added.map((r) => r.id)])} onToggle={toggle} verb="복원"
          />
        </div>
        <aside className="card summary" aria-label="복원할 항목">
          <h2>복원할 항목</h2>
          <dl>
            <dt>프로그램</dt><dd>{installSel} / {programs.length}</dd>
            <dt>설정</dt><dd>{settingSel} / {settings.length}</dd>
            <dt>추가할 저장소</dt><dd>{added.length} / {repositories.length}</dd>
            <dt>건너뜀 (이미 있음)</dt><dd>{present.length}</dd>
            {unavailable.length > 0 && <><dt>복원 불가</dt><dd>{unavailable.length}</dd></>}
          </dl>
          <p className="note">{blocked || (installSel ? '설치에 관리자 암호가 필요합니다. 시작할 때 한 번만 묻습니다.' : '설정만 바꾸므로 관리자 암호를 묻지 않습니다.')}</p>
          <div className="actions">
            <button type="button" className="btn" onClick={onBack}>이전</button>
            {blocked ? (
              <span className="tip">
                <button type="button" className="btn" aria-disabled="true" aria-describedby="tip-start">복원 시작</button>
                <span className="tipbox down" id="tip-start" role="tooltip">{blocked}</span>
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
  running: <span className="tag run">하는 중</span>,
  done: <span className="tag ok">완료</span>,
  failed: <span className="tag fail">실패</span>,
  skipped: <span className="tag wait">하지 않음</span>,
}

const TASK_ICON = {
  waiting: <span style={{ width: 16 }} />,
  running: <Spinner size={16} />,
  done: <CheckIcon size={16} />,
  failed: <ErrorIcon size={16} />,
  skipped: <WarningIcon size={16} />,
}

const PHASE_TEXT: Record<RestorePhase, string> = {
  auth: '관리자 암호를 기다리는 중',
  sources: '저장소를 추가하고 목록을 받는 중',
  install: '프로그램을 설치하는 중',
  settings: '설정을 바꾸는 중',
}

/** 지금 하는 일 */
function nowText(s: RestoreState) {
  const current = s.tasks.find((t) => t.status === 'running')
  if (!current) return s.phase ? PHASE_TEXT[s.phase] : '준비 중'
  const { label, detail } = describe(s.plan!, current.id)
  return `지금: ${label} (${detail})`
}

/** 항목 몇 개를 처리했는지와 진행률 */
function RunProgress({ tasks, done, title, children }: { tasks: RestoreTask[]; done: boolean; title: string; children: ReactNode }) {
  const processed = tasks.filter((t) => t.status === 'done' || t.status === 'failed').length
  const skipped = tasks.filter((t) => t.status === 'skipped').length
  const pct = tasks.length ? Math.round(((processed + skipped) / tasks.length) * 100) : 0
  return (
    <>
      <div className="card-head">
        <h2>{tasks.length}개 중 {processed}개 처리함</h2>
        <span className="small muted">{pct}%</span>
      </div>
      <div className={`bar ${done ? 'done' : ''}`} role="progressbar" aria-valuenow={pct} aria-valuemin={0} aria-valuemax={100} aria-label={title}>
        <div style={{ width: `${pct}%` }} />
      </div>
      <div className="small muted" role="status">{children}</div>
    </>
  )
}

export function ProgressScreen({ s, onControl, onStop, onNext }: {
  s: RestoreState
  onControl: (command: 'pause' | 'resume') => void
  onStop: () => void
  onNext: () => void
}) {
  const count = (status: string) => s.tasks.filter((t) => t.status === status).length
  const total = s.tasks.length
  const [ok, fail, skipped] = [count('done'), count('failed'), count('skipped')]
  const done = !s.running
  const waitingForPassword = s.phase === 'auth' || !s.phase

  const status = done ? `완료 ${ok} · 실패 ${fail} · 하지 않음 ${skipped}`
    : s.paused ? '일시 정지됨'
    : nowText(s)
  const stopping = !done && !s.paused && s.command !== 'resume'

  return (
    <>
      <PageHead
        title={done ? (skipped ? '복원을 그만두었습니다' : '복원이 끝났습니다') : s.paused ? '복원을 잠시 멈췄습니다' : '복원하고 있습니다'}
        desc={done
          ? `${total}개 중 ${ok}개를 마쳤습니다.${fail ? ` 실패한 ${fail}개는 결과에서 이유를 보고 다시 시도할 수 있습니다.` : ''}`
          : waitingForPassword ? '암호 창이 뜨면 관리자 암호를 입력하세요. 아직 아무것도 바뀌지 않았습니다.'
          : '창을 닫아도 계속됩니다. 끝나면 결과를 보여 드립니다.'}
      />
      <section className="card" aria-label="복원 진행">
        <RunProgress tasks={s.tasks} done={done} title="복원 진행률">
          {status}{stopping && ' · 하던 일을 마치면 멈춥니다'}
        </RunProgress>
        <ul className="rows" tabIndex={0} aria-label="복원할 항목" style={{ listStyle: 'none', margin: 0, padding: 0, maxHeight: 360, overflowY: 'auto' }}>
          {s.tasks.map((t) => {
            const { label, detail } = describe(s.plan!, t.id)
            return (
              <li key={t.id} style={{ display: 'flex', justifyContent: 'space-between', gap: 12, padding: '10px 0', borderBottom: '1px solid var(--border)', fontSize: 14 }}>
                <span>{label} <span className="muted">· {detail}</span></span>
                {TASK_TAG[t.status]}
              </li>
            )
          })}
        </ul>
      </section>
      <div className="actions">
        {done ? (
          <button type="button" className="btn primary" onClick={onNext}>결과 보기</button>
        ) : (
          <>
            <button type="button" className="btn" disabled={waitingForPassword || s.command === 'cancel'} onClick={() => onControl(s.command === 'pause' ? 'resume' : 'pause')}>
              {s.command === 'pause' ? '이어서 하기' : '일시 정지'}
            </button>
            <button type="button" className="btn" disabled={waitingForPassword || s.command === 'cancel'} onClick={onStop}>그만두기</button>
            {!s.paused && <Spinner />}
          </>
        )}
      </div>
    </>
  )
}

/* ---------------- 4. 결과 ---------------- */
export function ReportScreen({ s, logFile, onRetry, onWebsite, onRevert, onHome }: {
  s: RestoreState
  logFile: LogFile
  onRetry: (ids: string[]) => void
  onWebsite: (name: string) => void
  onRevert: () => void
  onHome: () => void
}) {
  const plan = s.plan!
  const ok = s.tasks.filter((t) => t.status === 'done')
  const failed = s.tasks.filter((t) => t.status === 'failed')
  const skipped = s.tasks.filter((t) => t.status === 'skipped').length
  const unavailable = [...plan.programs, ...plan.settings].filter((x) => x.verdict === 'unavailable')
  const settingIds = new Set(plan.settings.map((x) => x.id))
  const okSettings = ok.filter((t) => settingIds.has(t.id)).length
  const present = [...plan.programs, ...plan.settings].filter((x) => x.verdict === 'present').length
  // 다시 시도하는 동안에는 마친 항목도 남겨 두어 어디까지 했는지 보이게 한다.
  const retrying = s.tasks.filter((t) => s.retrying.includes(t.id))
  const rows = s.tasks.filter((t) => failed.includes(t) || retrying.includes(t))
  const busy = retrying.length > 0 || s.reverting
  const next = [
    failed.length > 0 && '실패한 항목만 다시 시도할 수 있습니다.',
    okSettings > 0 && !s.reverted && '복원한 설정이 마음에 들지 않으면 복원 전으로 되돌릴 수 있습니다.',
  ].filter(Boolean).join(' ')

  return (
    <>
      <PageHead
        title={retrying.length ? '실패한 항목을 다시 시도하고 있습니다' : skipped ? '복원을 그만두었습니다' : '복원을 마쳤습니다'}
        desc={retrying.length ? '창을 닫아도 계속됩니다. 끝나면 결과를 보여 드립니다.' : next || '결과를 파일로 저장해 둘 수 있습니다.'}
      />
      {retrying.length > 0 && (
        <section className="card pinned" aria-label="다시 시도 진행">
          <RunProgress tasks={retrying} done={false} title="다시 시도 진행률">{nowText(s)}</RunProgress>
        </section>
      )}
      {s.notice && <div className="callout info" role="status">{s.notice}</div>}
      <div className="stats">
        <div className="stat ok"><b>{ok.length}</b><span className="lbl">완료</span><span className="small muted">프로그램 {ok.length - okSettings} · 설정 {okSettings}</span></div>
        <div className={`stat ${failed.length ? 'fail' : ''}`}><b>{failed.length}</b><span className="lbl">실패</span><span className="small muted">{retrying.length ? '다시 시도하는 중' : failed.length ? '아래에서 다시 시도' : '없음'}</span></div>
        <div className="stat"><b>{skipped + present + unavailable.length}</b><span className="lbl">하지 않음</span><span className="small muted">이미 있음 {present} · 복원 불가 {unavailable.length} · 그만둠 {skipped}</span></div>
      </div>
      <section className="card" aria-labelledby="fail-title">
        <h2 id="fail-title">실패한 항목</h2>
        {rows.length === 0 ? (
          <div className="row-label small"><CheckIcon />실패한 항목이 없습니다.</div>
        ) : (
          <div className="table-wrap">
            <table className="t">
              <thead><tr><th>항목</th><th>이유</th><th>{retrying.length ? '상태' : '할 수 있는 일'}</th></tr></thead>
              <tbody>
                {rows.map((t) => {
                  const { label, detail } = describe(plan, t.id)
                  return (
                    <tr key={t.id}>
                      <th scope="row"><span className="row-label" style={{ gap: 6 }}>{TASK_ICON[t.status]}{label} ({detail})</span></th>
                      <td>{t.error && errorMessage(t.error).message}</td>
                      <td>
                        {retrying.includes(t)
                          ? TASK_TAG[t.status]
                          : <button type="button" className="btn small" disabled={busy} onClick={() => onRetry([t.id])}>다시 시도</button>}
                      </td>
                    </tr>
                  )
                })}
              </tbody>
            </table>
          </div>
        )}
        {failed.length > 0 && <div className="table-foot">명령이 남긴 자세한 원인은 이번 작업 로그에 있습니다</div>}
      </section>
      {unavailable.length > 0 && <section className="card" aria-labelledby="unavailable-title">
        <h2 id="unavailable-title">복원할 수 없는 항목</h2>
        <div className="table-wrap">
          <table className="t">
            <thead><tr><th>항목</th><th>이유</th><th>할 수 있는 일</th></tr></thead>
            <tbody>
              {unavailable.map((p) => (
                <tr key={p.id}>
                  <th scope="row"><span className="row-label" style={{ gap: 6 }}><WarningIcon size={16} />{p.name}</span></th>
                  <td>{p.reason && unavailableText(p.reason)}</td>
                  <td>{settingIds.has(p.id) ? '필요하면 시스템 설정에서 직접 바꾸세요' : api.features.demo
                    ? <button type="button" className="btn small" onClick={() => onWebsite(p.name)}>공식 사이트 열기</button>
                    : '공식 사이트에서 직접 설치하세요'}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        <div className="table-foot">이 {platform.device}에서는 복원할 방법이 없어 시도하지 않았습니다</div>
      </section>}
      {plan.manual.length > 0 && <section className="card" aria-labelledby="manual-title">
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
        <div className="table-foot">앱이 대신 설치할 수 없는 프로그램 {plan.manual.length}개</div>
      </section>}
      <div className="actions">
        {(failed.length > 0 || retrying.length > 0) && <button type="button" className="btn primary" disabled={busy} onClick={() => {
          // 진행률과 항목별 상태가 위에 있다.
          window.scrollTo({ top: 0 })
          onRetry(failed.map((t) => t.id))
        }}>실패한 항목 다시 시도</button>}
        {(okSettings > 0 || s.reverted) && (
          <button type="button" className="btn" onClick={onRevert} disabled={busy || s.reverted}>
            {s.reverting && <Spinner size={14} />}{s.reverted ? '설정을 복원 전으로 되돌렸음' : '설정을 복원 전으로 되돌리기'}
          </button>
        )}
        <SaveLogButton className="btn" disabled={busy} file={logFile}>결과 저장</SaveLogButton>
        <button type="button" className={failed.length || retrying.length ? 'btn' : 'btn primary'} disabled={busy} onClick={onHome}>처음 화면으로</button>
      </div>
    </>
  )
}
