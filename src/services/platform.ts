// 지금 앱이 돌고 있는 OS와, 그 OS에 맞는 화면 문구·예시 데이터.
// 화면 코드에는 "Ubuntu", "GNOME", "apt" 같은 OS 고유 단어를 직접 쓰지 않고 여기서 가져온다.
import { MAC_DATA, UBUNTU_DATA, type MockData } from './mockData'
import type { ProgramItem, ScanCategory, Source } from './types'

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
  defaultDir: string
  installerFile: string
  /** 미리보기 표에 붙는 복원 불가 이유 */
  unavailableReason: string
  /** 결과·로그에 쓰는 짧은 실패 이유 */
  unavailableShort: string
  /** 스캔 화면의 분류 (설치 출처 묶음) */
  sourceGroups: { id: string; label: string; short: string; sources: Source[] }[]
  data: MockData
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
  defaultDir: '/media/usb',
  installerFile: 'program-memory-installer.deb',
  unavailableReason: '이 Ubuntu 버전용 저장소가 없어 복원할 수 없음',
  unavailableShort: '이 Ubuntu 버전용 저장소가 없음',
  sourceGroups: [
    { id: 'apt', label: 'apt 직접 설치한 패키지', short: 'apt', sources: ['apt', 'apt-external'] },
    { id: 'ppa', label: '추가한 저장소(PPA)', short: 'PPA', sources: ['apt-ppa'] },
    { id: 'snap', label: 'snap 앱', short: 'snap', sources: ['snap'] },
    { id: 'flatpak', label: 'flatpak 앱', short: 'flatpak', sources: ['flatpak'] },
  ],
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
  defaultDir: '/Volumes/USB',
  installerFile: 'program-memory-installer.dmg',
  unavailableReason: '이 Mac(Apple 칩)용 버전이 없어 복원할 수 없음',
  unavailableShort: '이 Mac(Apple 칩)용 버전이 없음',
  sourceGroups: [
    { id: 'brew', label: 'Homebrew 패키지', short: 'Homebrew', sources: ['brew'] },
    { id: 'cask', label: 'Homebrew Cask 앱', short: 'Cask', sources: ['brew-cask'] },
    { id: 'mas', label: 'App Store 앱', short: 'App Store', sources: ['mas'] },
  ],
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

/** 스캔 화면에 보여 줄 분류와 개수 (설치 출처 묶음 + 설정) */
export function scanCategories(programs: ProgramItem[] = platform.data.programs): ScanCategory[] {
  return [
    ...platform.sourceGroups.map((g) => ({
      id: g.id, label: g.label, count: programs.filter((p) => g.sources.includes(p.source)).length,
    })),
    { id: 'settings', label: platform.settingsLabel, count: platform.data.settings.length },
  ]
}
