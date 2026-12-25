// 지금 앱이 돌고 있는 OS와, 그 OS에 맞는 화면 문구·예시 데이터.
// 화면 코드에는 "Ubuntu", "GNOME", "apt" 같은 OS 고유 단어를 직접 쓰지 않고 여기서 가져온다.
import { MAC_DATA, UBUNTU_DATA, type MockData } from './mockData'
import type { ScanCategory, Source } from './types'

export type PlatformId = 'ubuntu' | 'mac'

export interface Platform {
  id: PlatformId
  /** 사이드바 아래와 프로필 비교에 쓰는 OS 이름 (예시) */
  osName: string
  /** 버전 없는 이름 */
  shortName: string
  /** 화면에서 이 컴퓨터를 부르는 말: "PC" / "Mac" */
  device: string
  /** 조사가 붙은 꼴: PC를/Mac을, PC는/Mac은 */
  deviceObj: string
  deviceTopic: string
  /** "GNOME 설정" / "macOS 설정" */
  settingsLabel: string
  profilePrefix: string
  installerFile: string
  /** 앱에서 설치 파일을 만들 수 없는 이유 */
  installerUnavailable: string
  /** 새 OS에서 USB에 담긴 설치 파일을 여는 법 */
  installerOpen: string
  /** 이 버전에서 받을 수 없는 이유 */
  notInRelease: string
  /** 스캔 화면의 분류 (설치 출처 묶음) */
  sourceGroups: { id: string; label: string; short: string; sources: Source[] }[]
  /** 분류가 아닌 백엔드 출처 이름도 화면 이름으로 바꾼다 */
  sourceName: (id: string) => string
  /** 패키지 관리자의 분류 값을 한국어로. 모르는 값은 그대로 보여 준다 */
  categoryName: (category: string) => string
  data: MockData
}

const APT_SECTIONS: Record<string, string> = {
  admin: '시스템 관리', database: '데이터베이스', devel: '개발', doc: '문서', editors: '편집기', education: '교육',
  electronics: '전자', fonts: '글꼴', games: '게임', gnome: 'GNOME', graphics: '그래픽', interpreters: '프로그래밍 언어',
  java: 'Java', javascript: 'JavaScript', kde: 'KDE', libdevel: '개발 라이브러리', libs: '라이브러리', localization: '언어',
  mail: '메일', oldlibs: '호환용', math: '수학', metapackages: '묶음', misc: '기타', net: '네트워크', perl: 'Perl', php: 'PHP', python: 'Python',
  ruby: 'Ruby', rust: 'Rust', science: '과학', shells: '셸', sound: '소리', text: '텍스트', utils: '도구', vcs: '버전 관리',
  video: '동영상', web: '웹', x11: '데스크톱',
}

const UBUNTU: Platform = {
  id: 'ubuntu',
  osName: 'Ubuntu 24.04 LTS',
  shortName: 'Ubuntu',
  device: 'PC',
  deviceObj: 'PC를',
  deviceTopic: 'PC는',
  settingsLabel: 'GNOME 설정',
  profilePrefix: 'my-ubuntu',
  installerFile: 'program-memory-installer.deb',
  installerUnavailable: '.deb로 설치한 앱에서만 설치 파일을 만들 수 있음',
  installerOpen: '파일 앱에서 USB를 열고 program-memory-installer.deb를 두 번 눌러 설치합니다. 열리지 않으면 오른쪽 단추를 눌러 "앱 센터로 열기"를 고르세요.',
  notInRelease: '이 Ubuntu 버전의 저장소에 없음',
  sourceGroups: [
    { id: 'apt', label: 'apt 직접 설치한 패키지', short: 'apt', sources: ['apt', 'apt-external'] },
    { id: 'ppa', label: '추가한 저장소(PPA)', short: 'PPA', sources: ['apt-ppa'] },
    { id: 'snap', label: 'snap 앱', short: 'snap', sources: ['snap'] },
    { id: 'flatpak', label: 'flatpak 앱', short: 'flatpak', sources: ['flatpak'] },
  ],
  sourceName: (id) => ({ apt: 'apt', snap: 'snap', flatpak: 'flatpak', settings: 'GNOME 설정' })[id] ?? id,
  categoryName: (c) => APT_SECTIONS[c] ?? c,
  data: UBUNTU_DATA,
}

const MAC: Platform = {
  id: 'mac',
  osName: 'macOS 26 Tahoe',
  shortName: 'macOS',
  device: 'Mac',
  deviceObj: 'Mac을',
  deviceTopic: 'Mac은',
  settingsLabel: 'macOS 설정',
  profilePrefix: 'my-mac',
  installerFile: 'program-memory-installer.dmg',
  installerUnavailable: '.dmg로 설치한 앱에서만 설치 파일을 만들 수 있음',
  installerOpen: 'Finder에서 USB를 열고 program-memory-installer.dmg를 두 번 눌러 설치합니다.',
  notInRelease: '이 Mac(Apple 칩)용 버전이 없음',
  sourceGroups: [
    { id: 'brew', label: 'Homebrew 패키지', short: 'Homebrew', sources: ['brew'] },
    { id: 'cask', label: 'Homebrew Cask 앱', short: 'Cask', sources: ['brew-cask'] },
    { id: 'mas', label: 'App Store 앱', short: 'App Store', sources: ['mas'] },
  ],
  sourceName: (id) => id,
  categoryName: (c) => c,
  data: MAC_DATA,
}

/**
 * OS 감지. 데스크톱 앱 안에서는 웹뷰의 User-Agent로 판단한다(macOS WKWebView는 "Macintosh").
 * 브라우저로 화면만 볼 때는 주소 뒤에 ?os=mac 또는 ?os=ubuntu 를 붙여 바꿀 수 있다.
 * Windows는 아직 대상이 아니라 Ubuntu 화면을 보여 준다.
 */
function detect(): PlatformId {
  const q = new URLSearchParams(window.location.search).get('os')
  if (q === 'mac' || q === 'ubuntu') return q
  return /Macintosh|Mac OS X/i.test(navigator.userAgent) ? 'mac' : 'ubuntu'
}

export const platform: Platform = detect() === 'mac' ? MAC : UBUNTU

/** 스캔 화면에 보여 줄 분류 (설치 출처 묶음 + 설정) */
export function scanCategories(): ScanCategory[] {
  return [
    ...platform.sourceGroups.map(({ id, label }) => ({ id, label })),
    { id: 'settings', label: platform.settingsLabel },
  ]
}
