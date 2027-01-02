# 프로그램 기억

포맷 전에 설치한 프로그램과 OS 설정을 프로필 파일(`.pcprofile`)로 기록하고, 포맷 후 그 파일로 복원하는 데스크톱 앱.
Tauri 2(Rust) + React + TypeScript + Vite. 첫 대상은 Ubuntu, 다음은 macOS, Windows.

사용자와의 대화, 문서, 커밋 메시지, 화면 문구는 한국어로 쓴다.

## 명령어

```bash
npm install
npm run tauri dev    # 데스크톱 앱 실행
npm run dev          # 브라우저에서 화면만 확인. 주소 뒤 ?os=mac, ?os=ubuntu로 OS 전환
npm run build        # 타입 검사 + 프런트 빌드
npm run lint         # oxlint
cd src-tauri && cargo test --workspace   # Rust 코드를 바꿨을 때
cd src-tauri && cargo run -p program-memory-cli   # 서버용 터미널 화면
bash scripts/deb.sh 1   # 시험용 .deb 두 개. 숫자는 건넬 때마다 올린다
```

복원이나 기록을 바꾸면 PR에 `vm-test` 라벨을 붙여 가상 머신에서 확인한다(`docs/vm-check.md`).

OS별 사전 설치 항목은 README.md에 있다. 프런트 테스트 도구는 아직 없다.

## 작업 순서

1. **기획이 먼저다.** 새 기능은 `docs/`에 계획 문서(범위, 구조, 완료 기준)를 쓰고 사용자 승인을 받은 뒤 구현한다. 형식은 `docs/ui-plan.md`를 따른다.
2. 작업 현황판에 있는 작업만 한다. 작업 중 찾은 다른 문제는 바로 고치지 말고 사용자에게 알려 먼저 등록한다. 현황판은 저장소 밖(Claude 프로젝트 파일 `todo/ToDo_리스트.md`)에 있으므로, 볼 수 없으면 사용자에게 작업 ID를 묻는다.
3. 완료는 실제로 실행해 확인한 것을 뜻한다. 확인하지 못한 것은 못 했다고 말한다.

## Git

- 최신 `develop`에서 작업 브랜치를 만든다: `<타입>/<범위>-<내용>-<작업ID>` (예: `feat/be-apt-scan-d04`)
- 커밋 제목과 PR 제목은 둘 다 `type: 작업 내용` (예: `feat: apt 수동 설치 패키지 스캔 추가`)
- PR은 `develop`으로 올리고 본문은 `.github/pull_request_template.md`를 채운다.
- `main`과 `develop`에 직접 푸시하지 않는다. **PR 병합은 사용자가 직접 한다.** 1인 개발이므로 리뷰를 요청하지 않는다.

커밋, 브랜치, PR을 만들기 전에 해당 규칙을 읽는다: `docs/commit-convention.md`, `docs/branch-strategy.md`, `docs/pr-convention.md`

## 구조에서 지킬 것

- 화면은 `src/services/api.ts`의 `Api` 인터페이스로만 데이터를 얻는다. 지금은 `mockApi`이고, 실제 기능은 Tauri `invoke`로 구현하며, 이때 인터페이스와 화면 코드도 `docs/architecture.md` 9장대로 함께 고친다. 화면 코드에서 `invoke`를 직접 부르지 않는다.
- `src/services/types.ts`는 프런트와 Rust가 함께 맞추는 데이터 계약이다. 바꾸면 양쪽을 같이 고친다.
- "Ubuntu", "GNOME", "apt" 같은 OS 고유 문구는 화면 코드에 직접 쓰지 않고 `src/services/platform.ts`에서 가져온다.
- 앱 이름은 "프로그램 기억"(`program-memory`)이다. 화면 코드에서는 `src/app/config.ts`의 `APP_NAME`을 쓴다.
- 기록하기와 복원하기는 완전히 분리된 흐름이다. 처음 화면에서 하나를 골라 끝나면 처음 화면으로 돌아온다. 탭이나 공용 메뉴로 합치지 않는다.
- 포맷 직후 인터넷 없이도 화면이 떠야 하므로 웹 폰트나 CDN을 쓰지 않는다.

## 안전 규칙

- 프로필에는 데이터만 담는다. 프로필에 적힌 명령을 실행하지 않고, 앱의 허용 목록에 있는 명령만 실행한다.
- 프로필은 로컬 파일로만 저장하고 네트워크로 보내지 않는다. SSH 키, 토큰 같은 민감 파일은 기록에서 제외한다.
- 개발 중 이 PC의 패키지나 설정을 실제로 바꾸는 복원 코드는 가상 머신에서만 시험한다.
- 공개 저장소이므로 비밀 값과 개인 정보를 커밋하지 않는다.
