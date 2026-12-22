# UI 구현 계획 (스프린트 1: 실제 앱 UI)

작성: 2026-12-20 · 단계: MVP 승인 후 → 개발

## 목표
승인된 화면 설계 캔버스(16개 아트보드)를 Tauri 2 + React/TypeScript 앱의 실제 화면으로 옮긴다.
실제 스캔·설치·저장 로직은 이번 범위가 아니며, **목업 서비스**가 같은 모양의 데이터를 돌려준다.

## 범위
| 포함 | 제외 (다음 스프린트) |
|---|---|
| 처음 화면, 기록 흐름 4화면 + 기록 로그 | 실제 apt/snap/flatpak/dconf 스캔 |
| 복원 흐름 4화면 + 복원 로그 | 실제 설치·설정 적용, 관리자 권한 |
| 확인 창 3종 (기록 그만두기, 복원 그만두기, 설치 파일 없이 나가기, 그래도 여기에 저장) | 실제 파일 저장/열기 대화상자 |
| 진행 중 잠금(처음 화면 링크, 다음 버튼), 단계 상태 아이콘과 툴팁 | Windows/macOS 어댑터 |
| Tauri 2 프로젝트 설정(src-tauri) | 앱 이름 확정, 아이콘 디자인 |

## 화면 흐름
```
처음 화면 ─┬─ 기록하기: 1 스캔 → 2 항목 선택 → 3 프로필 저장 → 저장 완료 → 처음 화면
           │             (언제든) 이번 작업 로그
           └─ 복원하기: 1 프로필 열기 → 2 미리보기 → 3 복원 진행 → 4 결과 → 처음 화면
                         (언제든) 이번 작업 로그
```
- 두 흐름은 완전히 분리. 흐름 안에서만 상태를 갖고, 처음 화면으로 돌아오면 버린다.
- 스캔·복원 진행 중에는 "처음 화면" 링크와 "다음" 버튼을 잠그고 이유를 툴팁으로 보여 준다.
- 진행 중이 아닌 단계에서 처음 화면으로 가면 확인 창을 띄운다.
- 저장 완료 화면에서 설치 파일을 복사하지 않고 나가면 확인 창을 띄운다.
- 저장 위치가 포맷할 디스크 안이면 경고, "다른 드라이브 고르기" / "그래도 여기에 저장"(확인 창).

## 구조
```
src/
  app/App.tsx              처음 화면 ↔ 기록 흐름 ↔ 복원 흐름 전환
  services/types.ts        프로필·항목·로그 타입 (백엔드와 맞출 계약)
  services/api.ts          서비스 인터페이스 + 목업 구현 (나중에 Tauri invoke로 교체)
  services/mockData.ts     예시 데이터 (화면 설계와 같은 값)
  components/              Layout, Sidebar(단계 목록), Button, Dialog, Tabs, Tooltip, ProgressBar, Icons
  features/record/         RecordFlow + Scan/Select/Save/Saved 화면
  features/restore/        RestoreFlow + Open/Preview/Progress/Report 화면
  features/log/LogScreen   기록/복원 공용 작업 로그 화면
  styles/global.css        화면 설계의 색·간격 토큰
```
- 라우터 없이 흐름별 `useReducer` 상태 기계로 화면을 바꾼다(데스크톱 마법사형 앱에 맞음).
- 글꼴은 오프라인(포맷 직후)에서도 되도록 웹 폰트 대신 시스템의 Noto Sans CJK KR을 쓴다.
- 목업 서비스는 타이머로 진행률을 흉내 내고, 복원에서 Spotify는 실패, obs-studio는 복원 불가로 둔다.

## 완료 기준
- `npm run build` (타입 검사 포함) 통과
- 브라우저에서 두 흐름을 처음부터 끝까지 클릭해 지나가고, 캔버스와 화면 구성이 같음
- `src-tauri` 설정이 있어 Ubuntu에서 `npm run tauri dev`로 띄울 수 있음

## 남은 결정
- 앱 이름: 임시로 "프로그램 기억" (설정 한 곳에서 바꿈)

---

# 스프린트 1.1: macOS에서도 UI 실행 (2026-12-21)

## 목표
같은 UI를 macOS에서 데스크톱 앱(.app, .dmg)으로 실행한다. **UI만**이며, 실제 Homebrew 스캔·설치는 범위 밖이다.

## 할 일
1. **OS 감지**: 웹뷰의 User-Agent로 macOS인지 판단(Rust 플러그인 없이). 브라우저에서 보려면 주소 뒤에 `?os=mac` 또는 `?os=ubuntu`.
2. **OS별 예시 데이터와 문구** (`src/services/platform.ts`)
   | | Ubuntu | macOS |
   |---|---|---|
   | 설치 출처 | apt, PPA, snap, flatpak | Homebrew, Homebrew Cask, App Store |
   | 설정 | GNOME 설정(dconf) | macOS 설정(defaults) |
   | 드라이브 | /media/usb, /mnt/data | /Volumes/USB, /Volumes/Data |
   | 앱 설치 파일 | .deb | .dmg |
   | 복원 불가 예시 | 이 Ubuntu 버전용 저장소가 없음 | 이 Mac(Apple 칩)용 버전이 없음 |
   화면 코드에 "Ubuntu", "GNOME", "apt" 같은 글자를 직접 쓰지 않고 이 파일에서 가져온다.
3. **Tauri 설정**: 번들 대상에 macOS(.app, .dmg) 추가, 최소 macOS 버전 지정.
4. **README**: Mac에서 실행하는 방법(Xcode 명령줄 도구, Rust, Node).

## 확인 방법
- 이 작업 환경은 Linux라서 macOS 빌드는 직접 못 한다. 브라우저에서 `?os=mac` 화면으로 두 흐름을 끝까지 점검하고, Mac 빌드는 사용자의 Mac에서 `npm run tauri dev`로 확인한다.
