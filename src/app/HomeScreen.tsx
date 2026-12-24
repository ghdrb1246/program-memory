import { api } from '../services/api'
import { APP_NAME } from './config'
import { LogoIcon } from '../components/Icons'
import { PageHead } from '../components/Layout'
import { SystemFoot } from '../components/SystemFoot'

export function HomeScreen({ onRecord, onRestore }: { onRecord: () => void; onRestore: () => void }) {
  return (
    <div className="shell">
      <nav className="side" aria-label="앱 정보">
        <div className="brand"><LogoIcon />{APP_NAME}</div>
        <div className="side-note">기록과 복원은 따로 합니다. 오른쪽에서 할 일을 고르세요.</div>
        <div className="side-spacer" />
        <SystemFoot />
      </nav>
      <main className="main">
        <PageHead title="무엇을 할까요?" desc="포맷 전이라면 기록하기, 포맷한 뒤라면 복원하기를 고르세요. 하나를 마치면 이 화면으로 돌아옵니다." />
        <div className="choose">
          <section className="card">
            <div className="eyebrow">포맷 전</div>
            <h2>기록하기</h2>
            <p>직접 설치한 프로그램과 OS 설정을 찾아 프로필 파일 하나로 저장합니다.</p>
            <div><button type="button" className="btn primary" onClick={onRecord}>기록 시작</button></div>
          </section>
          <section className="card">
            <div className="eyebrow">포맷 후</div>
            <h2>복원하기</h2>
            <p>저장해 둔 프로필 파일을 열고, 미리 본 뒤 골라서 복원합니다.</p>
            {api.features.restore ? (
              <div><button type="button" className="btn primary" onClick={onRestore}>복원 시작</button></div>
            ) : (
              <>
                <div><button type="button" className="btn" disabled>복원 시작</button></div>
                <p className="note">복원 기능은 아직 준비 중입니다.</p>
              </>
            )}
          </section>
        </div>
      </main>
    </div>
  )
}
