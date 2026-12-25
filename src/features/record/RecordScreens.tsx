import { api, SOURCE_LABEL } from '../../services/api'
import { errorMessage } from '../../services/messages'
import { platform } from '../../services/platform'
import type { Drive, ManualItem, ProgramItem, SettingItem } from '../../services/types'
import { PageHead } from '../../components/Layout'
import { CheckIcon, FileIcon, Spinner, WarningIcon } from '../../components/Icons'
import { SelectableTable, type TabDef } from '../../components/SelectableTable'
import type { RecordState } from './RecordFlow'

/* ---------------- 1. 스캔 ---------------- */
export function ScanScreen({ s, onNext, onRetry }: { s: RecordState; onNext: () => void; onRetry: () => void }) {
  const done = !!s.result
  const cats = api.scanCategories()
  const programs = s.result?.programs.length ?? 0
  const settings = s.result?.settings.length ?? 0
  if (s.scanError) {
    const { message, action } = errorMessage(s.scanError)
    return (
      <>
        <PageHead title="스캔하지 못했습니다" desc="이 컴퓨터는 바뀌지 않았습니다. 자세한 원인은 이번 작업 로그에 있습니다." />
        <div className="callout warn" role="alert"><WarningIcon size={20} /><span>{message}. {action}</span></div>
        <div className="actions"><button type="button" className="btn primary" onClick={onRetry}>다시 스캔</button></div>
      </>
    )
  }
  const warnings = s.result?.warnings ?? []
  return (
    <>
      <PageHead
        title={done ? '스캔을 마쳤습니다' : `이 ${platform.deviceObj} 스캔하고 있습니다`}
        desc={done
          ? `프로그램 ${programs}개와 설정 ${settings}개를 찾았습니다. 이제 저장할 항목을 고르세요.`
          : '직접 설치한 프로그램과 OS 설정을 찾는 중입니다. 끝나면 저장할 항목을 고를 수 있습니다.'}
      />
      <section className="card" aria-label="스캔 진행">
        <div className="card-head">
          <h2>{done ? '스캔 완료' : '스캔 중'}</h2>
          <span className="small muted">{done ? '100%' : '보통 30초 안에 끝납니다'}</span>
        </div>
        <div className={`bar ${done ? 'done' : ''}`} role="progressbar" aria-valuenow={s.scanPercent} aria-valuemin={0} aria-valuemax={100} aria-label="스캔 진행률">
          <div style={{ width: `${s.scanPercent}%` }} />
        </div>
        <div className="rows">
          {cats.map((c) => {
            const found = s.scanCounts[c.id]
            return (
              <div key={c.id}>
                <div className="row-label">
                  {!found ? <span className="tag run">진행 중</span>
                    : found.error ? <WarningIcon size={20} />
                    : <CheckIcon label="완료" />}
                  {c.label}
                </div>
                <div className="muted">{!found ? '읽는 중' : found.error ? '읽지 못함' : `${found.count}개 찾음`}</div>
              </div>
            )
          })}
        </div>
      </section>
      {warnings.map((w, i) => {
        const { message, action } = errorMessage(w)
        return <div key={i} className="callout warn" role="status"><WarningIcon size={20} /><span>{message}. {action}</span></div>
      })}
      <div className="actions">
        {done ? (
          <>
            <button type="button" className="btn primary" onClick={onNext}>항목 고르기</button>
            <span className="small muted" role="status">스캔이 끝났습니다</span>
          </>
        ) : (
          <span className="tip">
            <button type="button" className="btn" aria-disabled="true" aria-describedby="tip-next">
              <Spinner />스캔 중… {s.scanPercent}%
            </button>
            <span className="tipbox down" id="tip-next" role="tooltip">스캔이 끝나면 누를 수 있습니다.</span>
          </span>
        )}
      </div>
    </>
  )
}

/* ---------------- 2. 항목 선택 ---------------- */
type Row = { id: string; name: string } & Partial<ProgramItem & SettingItem & ManualItem>

export function SelectScreen({ s, onToggle, onNext }: {
  s: RecordState
  onToggle: (ids: string[], on: boolean) => void
  onNext: () => void
}) {
  const r = s.result!
  const count = (items: { id: string }[]) => items.filter((i) => s.selected.has(i.id)).length
  const tabs: TabDef<Row>[] = [
    {
      id: 'programs', label: '프로그램', rows: r.programs,
      columns: [
        { header: '이름', cell: (x) => x.name },
        { header: '설치 출처', cell: (x) => <>{x.source && SOURCE_LABEL[x.source]}{x.repositoryLabel && <span className="sub muted">{x.repositoryLabel}</span>}</> },
        { header: '분류', cell: (x) => x.category && platform.categoryName(x.category) },
      ],
    },
    {
      id: 'settings', label: '설정', rows: r.settings,
      footNote: r.settings.some((x) => !x.selectedByDefault)
        ? '처음 값 그대로이거나 직접 고른 사진을 쓰는 설정은 처음에 체크가 풀려 있습니다' : undefined,
      columns: [{ header: '이름', cell: (x) => x.name }, { header: '지금 값', cell: (x) => x.value }],
    },
    {
      id: 'manual', label: '수동 설치', rows: r.manual,
      footNote: '앱이 대신 설치할 수 없는 프로그램은 목록과 받는 곳만 저장합니다',
      columns: [{ header: '이름', cell: (x) => x.name }, { header: '받는 곳', cell: (x) => x.url ?? '직접 찾아 주세요' }],
    },
  ]
  const total = s.selected.size
  return (
    <>
      <PageHead title="저장할 항목을 고르세요" desc="처음부터 깔려 있던 프로그램은 빼고, 직접 설치한 것만 보여 줍니다. 체크를 풀면 프로필에서 빠집니다." />
      <div className="with-aside">
        <div style={{ display: 'flex', flexDirection: 'column', gap: 12, minWidth: 0 }}>
          <SelectableTable tabs={tabs} selected={s.selected} onToggle={onToggle} verb="선택" />
        </div>
        <aside className="card summary" aria-label="선택한 항목">
          <h2>선택한 항목</h2>
          <dl>
            <dt>프로그램</dt><dd>{count(r.programs)} / {r.programs.length}</dd>
            <dt>설정</dt><dd>{count(r.settings)} / {r.settings.length}</dd>
            <dt>수동 설치 목록</dt><dd>{count(r.manual)} / {r.manual.length}</dd>
          </dl>
          <p className="note">SSH 키, 비밀번호, 토큰은 저장하지 않습니다.</p>
          {total === 0 ? (
            <span className="tip">
              <button type="button" className="btn" aria-disabled="true" aria-describedby="tip-sel">다음: 저장</button>
              <span className="tipbox down" id="tip-sel" role="tooltip">저장할 항목을 하나 이상 고르세요.</span>
            </span>
          ) : (
            <button type="button" className="btn primary" onClick={onNext}>다음: 저장</button>
          )}
        </aside>
      </div>
    </>
  )
}

/* ---------------- 3. 프로필 저장 ---------------- */
/** 폴더가 들어 있는 드라이브. 겹치면 가장 안쪽을 고른다 */
const driveOf = (drives: Drive[], dir: string) =>
  drives.filter((d) => dir === d.path || dir.startsWith(`${d.path.replace(/\/$/, '')}/`)).sort((a, b) => b.path.length - a.path.length)[0]

function dirProblem(s: RecordState) {
  if (!s.dir) return `USB나 다른 드라이브를 ${platform.device}에 꽂고 '찾아보기'를 누르세요.`
  if (!s.dirCheck) return ''
  if (!s.dirCheck.writable) return '이 위치에는 저장할 수 없습니다. 폴더가 있는지, 쓸 수 있는 드라이브인지 확인하세요.'
  return {
    safe: '',
    'system-disk': '저장 위치가 포맷할 디스크 안에 있습니다. 다른 드라이브를 고르세요.',
    memory: `${platform.deviceObj} 끄면 지워지는 폴더입니다. 다른 드라이브를 고르세요.`,
    unknown: '포맷할 디스크 안인지 확인하지 못했습니다. USB나 다른 드라이브를 고르세요.',
  }[s.dirCheck.place]
}

export function SaveScreen({ s, dirWarn, onName, onDir, onBack, onSave, onSaveAnyway, onBrowse }: {
  s: RecordState
  dirWarn: boolean
  onName: (name: string) => void
  onDir: (dir: string) => void
  onBack: () => void
  onSave: () => void
  onSaveAnyway: () => void
  onBrowse: () => void
}) {
  const r = s.result!
  const progs = r.programs.filter((p) => s.selected.has(p.id))
  const by = (src: string[]) => progs.filter((p) => src.includes(p.source)).length
  const settings = r.settings.filter((x) => s.selected.has(x.id)).length
  const manual = r.manual.filter((x) => s.selected.has(x.id)).length
  const nameOk = s.fileName.trim().length > 0
  const problem = dirProblem(s)
  const drive = driveOf(s.drives, s.dir)
  const error = s.saveError && errorMessage(s.saveError)
  return (
    <>
      <PageHead title="프로필 파일로 저장하세요" desc={`포맷하면 이 ${platform.device}의 파일은 지워집니다. USB나 다른 드라이브에 저장하세요.`} />
      <div className="with-aside">
        <section className="card" aria-label="저장 설정">
          <div className="field">
            <label htmlFor="fname">파일 이름</label>
            <input id="fname" value={s.fileName} onChange={(e) => onName(e.target.value)} />
          </div>
          <div className="field">
            <label htmlFor="fdir">저장 위치</label>
            <div className="field-row">
              <input id="fdir" value={s.dir} onChange={(e) => onDir(e.target.value)} aria-describedby={problem ? 'dir-warn' : undefined} />
              <button type="button" className="btn" onClick={onBrowse}>찾아보기</button>
            </div>
          </div>
          {!problem && drive && <p className="note" style={{ margin: 0 }}>{drive.label}에 저장합니다.</p>}
          {problem && (
            <div className="callout warn" id="dir-warn" role="alert">
              <WarningIcon size={20} />
              <span>{problem}</span>
            </div>
          )}
          {error && (
            <div className="callout warn" role="alert">
              <WarningIcon size={20} />
              <span><b>저장하지 못했습니다. {error.message}.</b><br />{[error.cause, error.action].filter(Boolean).join('. ')}</span>
            </div>
          )}
          <div className="actions">
            <button type="button" className="btn" onClick={onBack}>이전</button>
            {s.saving ? (
              <button type="button" className="btn" aria-disabled="true"><Spinner />저장 중…</button>
            ) : dirWarn ? (
              <>
                <button type="button" className="btn primary" onClick={onBrowse}>다른 드라이브 고르기</button>
                <button type="button" className="btn warn" onClick={onSaveAnyway} disabled={!nameOk}>그래도 여기에 저장</button>
              </>
            ) : (
              <button type="button" className="btn primary" onClick={onSave} disabled={!nameOk || !s.dirCheck?.writable}>저장</button>
            )}
          </div>
          {dirWarn && <p className="note" style={{ margin: 0 }}>'그래도 여기에 저장'을 누르면 한 번 더 확인합니다. 안전한 위치를 고르면 '저장' 버튼으로 바뀝니다.</p>}
        </section>
        <aside className="card summary" aria-label="프로필에 담기는 것">
          <h2>프로필에 담기는 것</h2>
          <dl>
            <dt>프로그램</dt><dd>{progs.length}개</dd>
          </dl>
          <div className="small muted">{platform.sourceGroups.map((g) => `${g.short} ${by(g.sources)}`).join(' · ')}</div>
          <dl>
            <dt>{platform.settingsLabel}</dt><dd>{settings}개</dd>
            <dt>수동 설치 목록</dt><dd>{manual}개</dd>
          </dl>
          <p className="note">글자로 된 파일이라 텍스트 편집기로 열어 볼 수 있습니다.</p>
        </aside>
      </div>
    </>
  )
}

/* ---------------- 저장 완료 ---------------- */
export function SavedScreen({ s, onCopy, onBack, onHome }: {
  s: RecordState
  onCopy: () => void
  onBack: () => void
  onHome: () => void
}) {
  const r = s.result!
  const n = (items: { id: string }[]) => items.filter((i) => s.selected.has(i.id)).length
  const { installer } = s
  const saved = s.saved!
  const unsafe = saved.place !== 'safe'
  const driveLabel = driveOf(s.drives, saved.dir)?.label
  const installerUnsafe = !!installer && installer.place !== 'safe'
  // 복원을 끝까지 확인하기 전에는 포맷해도 된다고 말하지 않는다.
  const safeToFormat = installer?.place === 'safe' && !unsafe && api.features.formatReady
  const guide = unsafe && installerUnsafe ? '프로필과 설치 파일을 모두 USB나 다른 드라이브에 다시 저장하세요.'
    : unsafe && !installer ? '프로필을 USB나 다른 드라이브에 다시 저장하고, 앱 설치 파일도 저장하세요.'
    : unsafe ? '프로필을 USB나 다른 드라이브에 다시 저장하세요. 설치 파일은 안전한 곳에 있습니다.'
    : installerUnsafe ? '앱 설치 파일을 USB나 다른 드라이브에 다시 저장하세요. 프로필은 안전한 곳에 있습니다.'
    : '포맷하기 전에 하나만 더 하세요. 앱 설치 파일을 USB에 넣어 두어야 포맷 후 바로 복원할 수 있습니다.'
  return (
    <>
      <PageHead
        title={safeToFormat ? '포맷할 준비가 됐습니다'
          : api.features.formatReady && (unsafe || installerUnsafe) ? '아직 포맷하지 마세요' : '프로필을 저장했습니다'}
        desc={!api.features.formatReady
          ? `고른 항목을 파일에 담았습니다. 복원은 아직 시험하는 중이니 이 ${platform.deviceObj} 포맷하지 마세요.`
          : safeToFormat
          ? '프로필과 앱 설치 파일을 모두 USB에 넣었습니다. 포맷 후에는 아래 순서로 복원하세요.'
          : guide}
      />
      {!api.features.formatReady && (
        <div className="callout warn" role="alert">
          <WarningIcon size={20} />
          <span><b>아직 포맷하지 마세요.</b> 복원이 끝까지 되는지 아직 확인하고 있습니다.</span>
        </div>
      )}
      {unsafe && (
        <div className="callout warn" role="alert">
          <WarningIcon size={20} />
          <span><b>프로필을 안전하지 않은 위치에 저장했습니다.</b> 포맷하면 지워질 수 있으니 USB나 다른 드라이브에 다시 저장하세요.<br />{saved.dir}/{saved.fileName}</span>
          <button type="button" className="btn small" style={{ marginLeft: 'auto', flexShrink: 0 }} disabled={s.copying} onClick={onBack}>저장 위치 바꾸기</button>
        </div>
      )}
      {api.features.formatReady && (
        <div className="callout warn" role="note">
          <WarningIcon size={20} />
          <span><b>사진과 문서, 로그인 정보, 프로그램 안의 자료는 담지 않았습니다.</b> 포맷하면 지워지니 필요한 것은 USB나 다른 드라이브로 따로 옮기세요.</span>
        </div>
      )}
      {installer && (installer.place === 'safe' ? (
        <section className="callout ok" aria-label="설치 파일 저장함">
          <CheckIcon size={20} />
          <span><b>앱 설치 파일을 저장했습니다</b><br />{installer.path}</span>
        </section>
      ) : (
        <div className="callout warn" role="alert">
          <WarningIcon size={20} />
          <span><b>앱 설치 파일을 안전하지 않은 위치에 저장했습니다.</b> 포맷하면 지워질 수 있으니 USB나 다른 드라이브에 다시 저장하세요.<br />{installer.path}</span>
        </div>
      ))}
      {installer?.place !== 'safe' && (
        <section className="card" style={{ borderColor: 'var(--primary)' }}>
          <div className="small" style={{ color: 'var(--primary)', fontWeight: 600 }}>{api.features.formatReady ? '포맷 전 마지막 할 일' : '나중에 복원할 때 필요합니다'}</div>
          <h2>앱 설치 파일을 USB에 저장하세요</h2>
          <p className="muted" style={{ margin: 0, fontSize: 14, lineHeight: 1.6 }}>
            포맷하면 이 앱도 지워집니다. USB에 설치 파일을 넣어 두면 새 {platform.shortName}에서 이 앱을 바로 설치할 수 있습니다. 저장할 폴더만 고르면 {platform.installerFile} 파일을 만들어 넣습니다.
          </p>
          {s.copyError && (
            <div className="callout warn" role="alert">
              <WarningIcon size={20} />
              <span><b>저장하지 못했습니다. {errorMessage(s.copyError).message}.</b><br />{errorMessage(s.copyError).action}</span>
            </div>
          )}
          <div>
            {s.copying
              ? <button type="button" className="btn" aria-disabled="true"><Spinner />저장 중…</button>
              : <button type="button" className="btn primary" onClick={onCopy}>폴더를 골라 설치 파일 저장</button>}
          </div>
        </section>
      )}
      <section className="card">
        <div className="file-line">
          <div className="row-label">
            <FileIcon />
            <span><b>{saved.fileName}</b><br /><span className="small muted">{driveLabel && `${driveLabel} · `}{saved.dir} · 프로그램 {n(r.programs)} · 설정 {n(r.settings)} · 수동 설치 {n(r.manual)}</span></span>
          </div>
          {api.features.demo && <button type="button" className="btn small">파일 위치 열기</button>}
        </div>
      </section>
      {api.features.formatReady && <section className="card">
        <h2>포맷 후 할 일</h2>
        <ol className="steps-list">
          <li><span className="num">1</span>새 OS를 설치하고 인터넷에 연결한 뒤 USB를 꽂습니다.</li>
          <li><span className="num">2</span>{platform.installerOpen}</li>
          <li><span className="num">3</span>앱을 켜고 처음 화면에서 '복원하기'를 고르면 USB에서 이 파일을 찾아 보여 줍니다.</li>
        </ol>
      </section>}
      <div className="actions">
        <button type="button" className="btn" disabled={s.copying} onClick={onBack}>이전</button>
        <button type="button" className={safeToFormat || !api.features.formatReady ? 'btn primary' : 'btn'} onClick={onHome}>처음 화면으로</button>
        {safeToFormat && <span className="small muted">사진과 문서 같은 개인 자료를 옮겼으면 포맷해도 됩니다.</span>}
      </div>
    </>
  )
}
