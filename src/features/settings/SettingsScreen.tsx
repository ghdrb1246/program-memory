import { APP_LICENSE, APP_REPOSITORY } from '../../app/config'
import { setTheme, useTheme, type Theme } from '../../app/theme'
import { PageHead } from '../../components/Layout'
import { platform } from '../../services/platform'
import { useSystemInfo } from '../../services/systemInfo'

const THEME_LABEL: Record<Theme, string> = { system: '시스템 설정 따르기', light: '밝게', dark: '어둡게' }

export function SettingsScreen({ onBack }: { onBack: () => void }) {
  const info = useSystemInfo()
  const theme = useTheme()
  return (
    <>
      <PageHead title="앱 설정" desc={`이 앱의 모습과 정보입니다. 이 ${platform.device}의 설정은 바꾸지 않습니다.`} />
      <section className="card" aria-labelledby="theme-title">
        <h2 id="theme-title">화면 스타일</h2>
        <div className="choices" role="radiogroup" aria-labelledby="theme-title">
          {(Object.keys(THEME_LABEL) as Theme[]).map((t) => (
            <label key={t} className="choice">
              <input type="radio" name="theme" checked={theme === t} onChange={() => setTheme(t)} />
              <span className="name">{THEME_LABEL[t]}</span>
            </label>
          ))}
        </div>
        <p className="note" style={{ margin: 0 }}>고르면 바로 바뀌고, 다음에 켤 때도 그대로입니다.</p>
      </section>
      <section className="card" aria-labelledby="version-title">
        <h2 id="version-title">버전</h2>
        <dl className="kv">
          <dt>앱 버전</dt><dd>{info.appVersion || '확인하지 못함'}</dd>
          <dt>프로필 형식</dt><dd>v{info.schemaVersion}</dd>
          <dt>지금 OS</dt><dd>{info.osName}</dd>
        </dl>
      </section>
      <section className="card" aria-labelledby="about-title">
        <h2 id="about-title">앱 정보</h2>
        <dl className="kv">
          <dt>하는 일</dt><dd>포맷 전에 직접 설치한 프로그램과 OS 설정을 기록하고, 포맷 후 복원합니다.</dd>
          <dt>저장하는 곳</dt><dd>프로필은 직접 고른 폴더에, 복원 기록은 이 {platform.device}에만 저장합니다. 인터넷으로 보내지 않습니다.</dd>
          <dt>소스 코드</dt><dd>{APP_REPOSITORY}</dd>
          <dt>라이선스</dt><dd>{APP_LICENSE}. 누구나 자유롭게 쓰고 고칠 수 있습니다.</dd>
        </dl>
      </section>
      <div className="actions">
        <button type="button" className="btn" onClick={onBack}>돌아가기</button>
      </div>
    </>
  )
}
