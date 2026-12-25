# 프로그램 기억 (가칭)

PC를 포맷하기 전에 직접 설치한 프로그램과 OS 설정을 프로필 파일로 기록하고,
포맷한 뒤 그 파일로 다시 설치·설정하는 데스크톱 앱입니다.

현재 단계: **스프린트 10, 첫 배포 준비** (계획: [docs/sprint10-plan.md](docs/sprint10-plan.md)). 스프린트 9의 계획은 [docs/sprint9-plan.md](docs/sprint9-plan.md)입니다. 지난 최종 검증 결과는 [docs/gate-result.md](docs/gate-result.md)에 있습니다.
Ubuntu에서는 실제로 스캔해 프로필을 저장하고, 그 프로필을 열어 미리 본 뒤 프로그램과 설정을 되돌립니다. 복원은 Ubuntu 24.04 가상 머신에서 검증했습니다. **문서와 사진 같은 개인 파일은 담지 않으니 포맷하기 전에 따로 옮기세요.** 개발 중에는 가상 머신에서만 복원하세요.
macOS와 브라우저에서는 예시 데이터로 화면만 보여 줍니다.

## 스택
- Tauri 2 (Rust) + React 19 + TypeScript + Vite
- 대상: Ubuntu 24.04 (첫 대상), macOS 11 이상 (지금은 UI만)
- 앱은 실행 중인 OS를 알아보고 그 OS에 맞는 예시 데이터와 문구를 보여 줍니다(`src/services/platform.ts`).

## 실행 (Ubuntu)
```bash
# 한 번만: Tauri가 쓰는 시스템 라이브러리
sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev librsvg2-dev
# Rust: https://rustup.rs

npm install
npm run tauri dev      # 데스크톱 앱으로 실행
npm run dev            # 브라우저에서 화면만 보기 (http://localhost:5173)
npm run build          # 타입 검사 + 프런트 빌드
npm run tauri build    # .deb / AppImage 만들기
```

## 실행 (macOS)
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

## 구조
```
src/
  App.tsx                  처음 화면 ↔ 기록 흐름 ↔ 복원 흐름 전환
  app/                     처음 화면, 앱 이름 설정(config.ts)
  components/              사이드바(단계 상태), 확인 창, 표, 아이콘
  features/record/         기록하기: 스캔 → 항목 선택 → 프로필 저장 → 저장 완료
  features/restore/        복원하기: 프로필 열기 → 미리보기 → 복원 진행 → 결과
  features/log/            작업 로그 화면 (기록/복원 공용)
  services/                데이터 타입, 목업 서비스, OS별 예시 데이터(platform.ts, mockData.ts)
src-tauri/                 Tauri(Rust) 앱
docs/architecture.md       앱 아키텍처 (FE, API, BE, 처리 과정)
docs/profile-schema.md     프로필 파일(.pcprofile) 형식
schemas/                   프로필 JSON 규격과 예시
docs/ui-plan.md            이번 스프린트 계획
docs/branch-strategy.md    브랜치 전략과 이름 규칙
docs/commit-convention.md  커밋 메시지 규칙
docs/pr-convention.md      PR 규칙
docs/release.md            버전 규칙과 배포 방법
docs/gnome-settings.md     기록하고 복원할 GNOME 설정 목록
docs/sprint2-plan.md       스프린트 2 계획 (실제 스캔)
docs/sprint3-plan.md       스프린트 3 계획 (프로필 저장)
docs/sprint4-plan.md       스프린트 4 계획 (프로필 찾기와 복원 미리보기)
docs/sprint5-plan.md       스프린트 5 계획 (실제 복원)
docs/sprint6-plan.md       스프린트 6 계획 (로그 저장과 최종 검증)
docs/gate-result.md        최종 검증 결과 (가상 머신)
```

## 다음 할 일
스프린트 10 계획대로 첫 배포를 준비합니다. 비개발자가 안내 없이 저장과 복원을 마칠 수 있는지 확인하는 일(T-03)은 테스터를 구한 뒤에 합니다. 새 기능은 구현하기 전에 계획 문서를 먼저 씁니다.

## 라이선스

[MIT](LICENSE). 설치 파일에는 앱에 들어간 라이브러리의 고지문이 함께 들어 있고, 설치하면 `/usr/share/doc/program-memory/copyright`에서 볼 수 있습니다. 빌드할 때 `scripts/notices.mjs`가 만듭니다.
