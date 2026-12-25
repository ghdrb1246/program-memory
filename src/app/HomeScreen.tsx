import { api } from '../services/api'
import { APP_NAME } from './config'
import { LogoIcon } from '../components/Icons'
import { PageHead } from '../components/Layout'
import { SettingsLink } from '../components/SettingsLink'
import { SystemFoot } from '../components/SystemFoot'
import { SettingsScreen } from '../features/settings/SettingsScreen'
import { useSettings } from '../features/settings/useSettings'

export function HomeScreen({ onRecord, onRestore }: { onRecord: () => void; onRestore: () => void }) {
  const settings = useSettings()
  return (
    <div className="shell">
      <nav className="side" aria-label="앱 정보">
        <div className="brand"><LogoIcon />{APP_NAME}</div>
        <div className="side-note">기록과 복원은 따로 합니다. 오른쪽에서 할 일을 고르세요.</div>
        <div className="side-spacer" />
        <SettingsLink active={settings.open} onClick={settings.show} />
        <SystemFoot />
      </nav>
      {settings.open ? <main className="main"><SettingsScreen onBack={settings.hide} /></main> : <main className="main">
        <PageHead title="무엇을 할까요?" desc="포맷 전이라면 기록하기, 포맷한 뒤라면 복원하기를 고르세요. 하나를 마치면 이 화면으로 돌아옵니다." />
        <div className="choose">
          <section className="card">
            <div className="eyebrow">포맷 전</div>
            <h2>기록하기</h2>
            <p>직접 설치한 프로그램과 OS 설정의 목록을 파일 하나(프로필)로 저장합니다.</p>
            <p className="note">사진과 문서, 로그인 정보, 프로그램 안의 자료는 담지 않습니다. 따로 옮겨 두세요.</p>
            <div><button type="button" className="btn primary" onClick={onRecord}>기록 시작</button></div>
          </section>
          <section className="card">
            <div className="eyebrow">포맷 후</div>
            <h2>복원하기</h2>
            <p>저장해 둔 프로필을 열고, 미리 본 뒤 골라서 다시 설치하고 설정합니다.</p>
            <p className="note">프로그램을 내려받으므로 인터넷 연결이 필요합니다.</p>
            <div><button type="button" className="btn primary" onClick={onRestore}>복원 시작</button></div>
            {!api.features.formatReady && <p className="note">복원은 시험하는 중입니다. 이 앱만 믿고 포맷하지 마세요.</p>}
          </section>
        </div>
      </main>}
    </div>
  )
}
