# 프로그램 기억

PC를 포맷하기 전에 직접 설치한 프로그램과 OS 설정을 파일 하나로 기록하고, 포맷한 뒤 그 파일로 되돌리는 앱입니다. Ubuntu 데스크톱에서는 창으로, 서버에서는 터미널로 씁니다.

![처음 화면. 포맷 전에는 기록하기, 포맷 후에는 복원하기를 고른다](docs/images/guide-home.png)

- **기록하기:** apt, 추가한 저장소, snap, flatpak으로 설치한 프로그램과 GNOME 설정(데스크톱)을 찾아 프로필 파일로 저장합니다.
- **복원하기:** 새 Ubuntu에서 프로필을 열어 바뀔 내용을 먼저 보고, 고른 것만 다시 설치하고 설정합니다.
- **내 PC에만:** 프로필은 고른 폴더에만 저장하고 인터넷으로 보내지 않습니다. 비밀번호, SSH 키, 토큰은 담지 않습니다.

> [!IMPORTANT]
> 사진과 문서 같은 개인 파일은 담지 않습니다. 포맷하기 전에 따로 옮기세요.

## 내려받기

Ubuntu 24.04와 26.04(amd64)용 `.deb`를 [릴리스 페이지](https://github.com/ghdrb1246/program-memory/releases)에서 받습니다.

| 어디에 | 받을 파일 | 설명서 |
|---|---|---|
| 데스크톱 | `program-memory_버전_amd64.deb` | [사용 설명서](docs/user-guide.md) |
| 서버(화면 없음) | `program-memory-cli_버전_amd64.deb` | [서버 사용 설명서](docs/server-guide.md) |

버전마다 바뀐 점은 [변경 기록](CHANGELOG.md)을 보세요.

복원은 Ubuntu 24.04와 26.04 가상 머신에서 확인했습니다([최종 검증](docs/gate-result.md), [공개 전 검증](docs/release-check.md)). macOS에서는 아직 예시 데이터로 화면만 보여 주고, Windows는 아직 지원하지 않습니다.

## 개발

현재 단계는 **스프린트 15, 1.0.1 준비**([계획](docs/sprint15-plan.md))입니다. 새 기능은 구현하기 전에 계획 문서를 먼저 씁니다. 개발 중에는 가상 머신에서만 복원하세요.

### 스택
- Tauri 2 (Rust) + React 19 + TypeScript + Vite
- 대상: Ubuntu 24.04, 26.04 (첫 대상), macOS 11 이상 (지금은 UI만)
- 앱은 실행 중인 OS를 알아보고 그 OS에 맞는 예시 데이터와 문구를 보여 줍니다(`src/services/platform.ts`).

### 실행 (Ubuntu)
```bash
# 한 번만: Tauri가 쓰는 시스템 라이브러리
sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev librsvg2-dev
# Rust: https://rustup.rs

npm install
npm run tauri dev      # 데스크톱 앱으로 실행
npm run dev            # 브라우저에서 화면만 보기 (http://localhost:5173)
npm run build          # 타입 검사 + 프런트 빌드
bash scripts/deb.sh            # 데스크톱용과 서버용 .deb 만들기
cd src-tauri && cargo run -p program-memory-cli   # 터미널 화면 실행
```

### 실행 (macOS)
```bash
# 한 번만: Xcode 명령줄 도구와 Rust, Node.js 20 이상
xcode-select --install
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
brew install node        # Homebrew가 없으면 https://nodejs.org 에서 설치

npm install
npm run tauri dev        # 데스크톱 앱으로 실행
npm run tauri build      # .app / .dmg 만들기 (src-tauri/target/release/bundle/)
```
- 직접 만든 .app은 서명이 없어서 처음 열 때 "확인되지 않은 개발자" 경고가 뜰 수 있습니다. Finder에서 앱을 우클릭 → 열기로 여세요.
- 브라우저에서 macOS 화면만 보려면 `npm run dev` 후 http://localhost:5173/?os=mac 을 여세요(`?os=ubuntu`로 되돌림).

### 구조
```
src/
  App.tsx                  처음 화면 ↔ 기록 흐름 ↔ 복원 흐름 전환
  app/                     처음 화면, 앱 이름 설정(config.ts)
  components/              사이드바(단계 상태), 확인 창, 표, 아이콘
  features/record/         기록하기: 스캔 → 항목 선택 → 프로필 저장 → 저장 완료
  features/restore/        복원하기: 프로필 열기 → 미리보기 → 복원 진행 → 결과
  features/log/            작업 로그 화면 (기록/복원 공용)
  services/                데이터 타입, 목업 서비스, OS별 예시 데이터(platform.ts, mockData.ts)
src-tauri/                 Tauri(Rust) 앱. crates/에 코어, 관리자 권한 도우미, 터미널 앱
docs/user-guide.md         사용 설명서
docs/server-guide.md       서버 사용 설명서
docs/architecture.md       앱 아키텍처 (FE, API, BE, 처리 과정)
docs/profile-schema.md     프로필 파일(.pcprofile) 형식
schemas/                   프로필 JSON 규격과 예시
docs/ui-plan.md            첫 화면 구현 계획
docs/branch-strategy.md    브랜치 전략과 이름 규칙
docs/commit-convention.md  커밋 메시지 규칙
docs/pr-convention.md      PR 규칙
docs/release.md            버전 규칙과 배포 방법
docs/gnome-settings.md     기록하고 복원할 GNOME 설정 목록
docs/sprint*-plan.md       스프린트별 계획
docs/vm-check.md           가상 머신에서 자동으로 확인하는 방법
docs/gate-result.md        최종 검증 결과 (가상 머신)
```

## 보안 문제 알리기

[SECURITY.md](SECURITY.md)를 봐 주세요. 공개 이슈로 올리지 마세요.

## 라이선스

[MIT](LICENSE). 설치 파일에는 앱에 들어간 라이브러리의 고지문이 함께 들어 있고, 설치하면 `/usr/share/doc/program-memory/copyright`에서 볼 수 있습니다. 빌드할 때 `scripts/notices.mjs`가 만듭니다.
