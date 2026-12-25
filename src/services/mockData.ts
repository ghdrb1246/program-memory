// 화면 설계 캔버스와 같은 예시 데이터 (OS별). 실제 스캔이 붙으면 이 파일은 테스트용으로만 남긴다.
import type { Drive, LogEntry, ManualItem, ProfileSummary, ProgramItem, SettingItem, Source } from './types'

type Example<T> = Omit<T, 'selectedByDefault'>

export interface MockData {
  programs: ProgramItem[]
  settings: (SettingItem & { currentValue: string })[]
  manual: ManualItem[]
  drives: Drive[]
  profiles: ProfileSummary[]
  recordLog: LogEntry[]
  /** 새 OS에 이미 들어 있어 복원에서 건너뛰는 항목 */
  alreadyInstalledIds: string[]
  /** 이 OS 버전에서 복원할 수 없는 예시 항목 */
  unavailableId: string
  /** 복원 중 일부러 실패시키는 예시 항목 (다시 시도하면 성공) */
  failOnRestoreId: string
}

const fill = (names: string[], source: Source, category: string): Example<ProgramItem>[] =>
  names.map((n) => ({ id: n, name: n, source, category }))

/** 기록할 때 `off`만 체크를 풀어 둔다 (화면 설계: 42개 중 38개 선택) */
function select<T extends { id: string; selectedByDefault: boolean }>(items: Example<T>[], off: string[] = []): T[] {
  return items.map((x) => ({ ...x, selectedByDefault: !off.includes((x as T).id) }) as T)
}

/* ======================= Ubuntu ======================= */
const UBUNTU_PROGRAMS = select<ProgramItem>(([
  { id: 'chrome', name: 'Google Chrome', source: 'apt-external', category: '웹 브라우저' },
  { id: 'vscode', name: 'Visual Studio Code', source: 'snap', category: '코드 편집기' },
  { id: 'git', name: 'Git', source: 'apt', category: '개발 도구' },
  { id: 'docker', name: 'Docker Engine', source: 'apt-ppa', category: '개발 도구' },
  { id: 'spotify', name: 'Spotify', source: 'snap', category: '음악' },
  { id: 'gimp', name: 'GIMP', source: 'flatpak', category: '이미지 편집' },
  { id: 'obsidian', name: 'Obsidian', source: 'flatpak', category: '메모' },
  { id: 'htop', name: 'htop', source: 'apt', category: '시스템 도구' },
  { id: 'obs', name: 'obs-studio', source: 'apt-ppa', category: '방송·녹화' },
  ...fill([
    'curl', 'vim', 'tmux', 'build-essential', 'python3-pip', 'nodejs', 'ffmpeg', 'vlc', 'neofetch',
    'tree', 'jq', 'ripgrep', 'fzf', 'zsh', 'gnome-tweaks', 'net-tools', 'openssh-server', 'unzip',
    'p7zip-full', 'gparted', 'timeshift', 'filezilla', 'git-lfs', 'cmake',
  ], 'apt', '도구'),
  ...fill(['slack', 'postman', 'discord'], 'snap', '앱'),
  ...fill(['Flatseal', 'Bottles', 'Thunderbird'], 'flatpak', '앱'),
  ...fill(['fish'], 'apt-ppa', '셸'),
  ...fill(['Brave Browser', 'Signal Desktop'], 'apt-external', '앱'),
] satisfies Example<ProgramItem>[]).slice(0, 42), ['htop', 'neofetch', 'cmake', 'git-lfs'])

const UBUNTU_SETTINGS = select<SettingItem & { currentValue: string }>([
  { id: 'dark', name: '다크 모드', value: '어둡게', currentValue: '밝게' },
  { id: 'dock-pos', name: 'Dock 위치', value: '아래', currentValue: '왼쪽' },
  { id: 'dock-size', name: 'Dock 아이콘 크기', value: '36', currentValue: '48' },
  { id: 'font-scale', name: '글꼴 크기 배율', value: '1.1', currentValue: '1.0' },
  { id: 'input', name: '입력기', value: '한국어(Hangul)', currentValue: '영어(US)' },
  { id: 'night', name: '야간 모드', value: '켬', currentValue: '끔' },
  { id: 'clock', name: '시계에 요일 표시', value: '켬', currentValue: '끔' },
  { id: 'battery', name: '배터리 잔량 % 표시', value: '켬', currentValue: '끔' },
  { id: 'hot-corner', name: '핫 코너', value: '켬', currentValue: '끔' },
  { id: 'favorites', name: '즐겨찾기 앱', value: 'Chrome, Code, 파일, 터미널', currentValue: 'Firefox, 파일' },
])

const COMMON_MANUAL = select<ManualItem>([
  { id: 'm1', name: 'JetBrains Toolbox', url: 'https://www.jetbrains.com/toolbox-app/' },
  { id: 'm2', name: 'Zoom', url: 'https://zoom.us/download' },
  { id: 'm3', name: 'Steam', url: 'https://store.steampowered.com/about/' },
  { id: 'm4', name: 'Android Studio', url: 'https://developer.android.com/studio' },
])

const COMMON_LOG: LogEntry[] = [
  { time: '19:40', step: '1. 스캔', level: 'done', message: '프로그램 42개, 설정 10개 찾음' },
  { time: '19:41', step: '3. 프로필 저장', level: 'warning', message: '포맷할 디스크 안에 저장함' },
]

export const UBUNTU_DATA: MockData = {
  programs: UBUNTU_PROGRAMS,
  settings: UBUNTU_SETTINGS,
  manual: COMMON_MANUAL,
  drives: [
    { path: '/media/usb', label: 'USB (SanDisk)', place: 'safe' },
    { path: '/mnt/data', label: '데이터 드라이브', place: 'safe' },
    { path: '/home/user/문서', label: '이 PC (포맷할 디스크)', place: 'system-disk' },
  ],
  profiles: [
    { path: '/media/usb/my-ubuntu-2026-12-14.pcprofile', dir: '/media/usb', fileName: 'my-ubuntu-2026-12-14.pcprofile', driveLabel: 'USB (SanDisk)', createdAt: '2026-12-14T19:41:00+09:00', os: 'Ubuntu 24.04 LTS', sameOs: true, programs: 38, settings: 10, manual: 4 },
    { path: '/media/usb/my-ubuntu-2026-11-02.pcprofile', dir: '/media/usb', fileName: 'my-ubuntu-2026-11-02.pcprofile', driveLabel: 'USB (SanDisk)', createdAt: '2026-11-02T19:41:00+09:00', os: 'Ubuntu 24.04 LTS', sameOs: true, programs: 35, settings: 9, manual: 4 },
    { path: '/mnt/data/work-laptop-2026-09-20.pcprofile', dir: '/mnt/data', fileName: 'work-laptop-2026-09-20.pcprofile', driveLabel: '데이터 드라이브', createdAt: '2026-09-20T19:41:00+09:00', os: 'Ubuntu 22.04 LTS', sameOs: false, programs: 21, settings: 7, manual: 2 },
  ],
  recordLog: COMMON_LOG,
  alreadyInstalledIds: ['git', 'curl', 'vim', 'unzip', 'net-tools', 'tree', 'python3-pip', 'openssh-server'],
  unavailableId: 'obs',
  failOnRestoreId: 'spotify',
}

/* ======================= macOS ======================= */
const MAC_PROGRAMS = select<ProgramItem>(([
  { id: 'chrome', name: 'Google Chrome', source: 'brew-cask', category: '웹 브라우저' },
  { id: 'vscode', name: 'Visual Studio Code', source: 'brew-cask', category: '코드 편집기' },
  { id: 'git', name: 'Git', source: 'brew', category: '개발 도구' },
  { id: 'docker', name: 'Docker Desktop', source: 'brew-cask', category: '개발 도구' },
  { id: 'spotify', name: 'Spotify', source: 'brew-cask', category: '음악' },
  { id: 'kakaotalk', name: 'KakaoTalk', source: 'mas', category: '메신저' },
  { id: 'obsidian', name: 'Obsidian', source: 'brew-cask', category: '메모' },
  { id: 'htop', name: 'htop', source: 'brew', category: '시스템 도구' },
  { id: 'virtualbox', name: 'VirtualBox', source: 'brew-cask', category: '가상 머신' },
  ...fill([
    'wget', 'node', 'python@3.13', 'ffmpeg', 'tmux', 'tree', 'jq', 'ripgrep', 'fzf', 'gh', 'neovim',
    'pnpm', 'openssl@3', 'sqlite', 'zsh-completions', 'bat', 'eza', 'fd', 'cmake', 'git-lfs',
  ], 'brew', '도구'),
  ...fill(['iTerm2', 'Rectangle', 'Slack', 'Notion', 'Discord', 'Figma', 'Postman', 'Raycast'], 'brew-cask', '앱'),
  ...fill(['Magnet', 'Amphetamine', 'Xcode', 'Things 3', 'Keynote'], 'mas', 'App Store 앱'),
] satisfies Example<ProgramItem>[]).slice(0, 42), ['htop', 'cmake', 'git-lfs', 'fd'])

const MAC_SETTINGS = select<SettingItem & { currentValue: string }>([
  { id: 'dark', name: '다크 모드', value: '어둡게', currentValue: '밝게' },
  { id: 'dock-pos', name: 'Dock 위치', value: '왼쪽', currentValue: '아래' },
  { id: 'dock-hide', name: 'Dock 자동으로 숨기기', value: '켬', currentValue: '끔' },
  { id: 'dock-size', name: 'Dock 아이콘 크기', value: '40', currentValue: '64' },
  { id: 'tap-click', name: '트랙패드 탭하여 클릭하기', value: '켬', currentValue: '끔' },
  { id: 'key-repeat', name: '키 반복 속도', value: '빠르게', currentValue: '보통' },
  { id: 'ext', name: 'Finder에서 모든 파일 확장자 보기', value: '켬', currentValue: '끔' },
  { id: 'shot-dir', name: '스크린샷 저장 위치', value: '~/Pictures/Screenshots', currentValue: '~/Desktop' },
  { id: 'battery', name: '메뉴 막대에 배터리 % 표시', value: '켬', currentValue: '끔' },
  { id: 'input', name: '입력 소스', value: '한국어 2벌식, ABC', currentValue: 'ABC' },
])

export const MAC_DATA: MockData = {
  programs: MAC_PROGRAMS,
  settings: MAC_SETTINGS,
  manual: COMMON_MANUAL,
  drives: [
    { path: '/Volumes/USB', label: 'USB (SanDisk)', place: 'safe' },
    { path: '/Volumes/Data', label: '외장 SSD', place: 'safe' },
    { path: '/Users/me/Documents', label: '이 Mac (포맷할 디스크)', place: 'system-disk' },
  ],
  profiles: [
    { path: '/Volumes/USB/my-mac-2026-12-14.pcprofile', dir: '/Volumes/USB', fileName: 'my-mac-2026-12-14.pcprofile', driveLabel: 'USB (SanDisk)', createdAt: '2026-12-14T19:41:00+09:00', os: 'macOS 26 Tahoe', sameOs: true, programs: 38, settings: 10, manual: 4 },
    { path: '/Volumes/USB/my-mac-2026-11-02.pcprofile', dir: '/Volumes/USB', fileName: 'my-mac-2026-11-02.pcprofile', driveLabel: 'USB (SanDisk)', createdAt: '2026-11-02T19:41:00+09:00', os: 'macOS 26 Tahoe', sameOs: true, programs: 35, settings: 9, manual: 4 },
    { path: '/Volumes/Data/old-macbook-2026-09-20.pcprofile', dir: '/Volumes/Data', fileName: 'old-macbook-2026-09-20.pcprofile', driveLabel: '외장 SSD', createdAt: '2026-09-20T19:41:00+09:00', os: 'macOS 15 Sequoia', sameOs: false, programs: 21, settings: 7, manual: 2 },
  ],
  recordLog: COMMON_LOG,
  alreadyInstalledIds: ['git', 'Keynote', 'openssl@3', 'sqlite', 'tree', 'wget', 'zsh-completions', 'python@3.13'],
  unavailableId: 'virtualbox',
  failOnRestoreId: 'spotify',
}
