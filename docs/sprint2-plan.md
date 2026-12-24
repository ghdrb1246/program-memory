# 스프린트 2 계획: 실제 스캔

작성: 2026-12-23 · 작업 ID: D-03 · 상태: 승인(2026-12-23), 구현 병합됨. 실제 Ubuntu 데스크톱 확인 대기

## 목표

**Ubuntu 24.04에서 앱을 켜고 "기록하기"를 누르면 이 PC에 실제로 설치된 프로그램과 설정이 화면에 나온다.**

이번에는 PC를 읽기만 한다. 저장, 설치, 설정 변경은 하지 않는다.
기준 문서: [앱 아키텍처](architecture.md) 11장의 2단계와 3단계 일부, 프로필 파일 형식(D-01, `docs/profile-schema.md`), GNOME 설정 목록(D-02, `docs/gnome-settings.md`).

## 범위

| 포함 | 제외 (다음 스프린트) |
|---|---|
| Rust 코어 분리, 명령 연결 (D-34) | 프로필 저장 (D-08) |
| apt 직접 설치 패키지 (D-04) | 프로필 찾기, 미리보기 (D-09, D-12) |
| snap, flatpak, PPA와 외부 저장소 (D-05) | 설치, 설정 변경, 관리자 권한 (D-10, D-13) |
| GNOME 설정 읽기 (D-06) | 다운로드 링크가 붙은 수동 설치 목록 (D-19) |
| 스캔과 항목 선택 화면을 실제 데이터로 (D-07 일부) | macOS, Windows 스캔 (D-22, D-23) |
| PR마다 자동 검사 (D-35) | |

스토리 포인트는 US-02(3), US-03(3), US-09(5)를 합해 **11점**이다. 끝나면 이 값으로 속도를 정하고 남은 MVP 일정을 다시 계산한다.

## 화면에서 달라지는 것

| 상황 | 동작 |
|---|---|
| Ubuntu의 데스크톱 앱 | 스캔과 항목 선택은 실제 데이터. "예시 데이터" 표시를 뺀다 |
| 같은 앱의 저장 단계와 복원하기 | **막고 "아직 준비 중"이라고 안내한다.** 예시 저장이 "저장했습니다"라고 나오면 믿고 포맷할 수 있기 때문이다 |
| macOS 앱, 브라우저(`npm run dev`) | 지금처럼 예시 데이터로 모든 화면을 볼 수 있다 |
| 수동 설치 탭 | 저장소 없이 `.deb` 파일로 설치한 패키지의 이름만 보여 준다. 없으면 빈 목록 안내 |

## 스캔 방법

| 출처 | 읽는 방법 | 빼는 것 |
|---|---|---|
| apt | `apt-mark showmanual`, `dpkg-query`(분류, 버전), `apt-cache policy`(어느 저장소에서 왔는지) | 아래 "apt 기본 설치분" |
| 저장소 | `/etc/apt/sources.list.d/`의 `.sources`, `.list`와 서명 키 | Ubuntu 기본 저장소, 꺼 둔 저장소, 고른 패키지가 쓰지 않는 저장소 |
| snap | `snap list` | `/var/lib/snapd/seed/seed.yaml`에 있는 기본 snap, `base`와 `snapd` 종류 |
| flatpak | `flatpak list --app`, `flatpak remotes`. 시스템과 사용자 범위 모두 | 런타임 |
| GNOME 설정 | `gsettings get`, D-02의 목록만 | 없는 키 |

- 명령은 셸 없이 프로그램과 인자로 나눠 실행하고, 출력이 번역되지 않도록 `LC_ALL=C.UTF-8`을 준다. 명령마다 시간 제한 20초를 둔다.
- 출처마다 동시에 읽는다. 하나가 실패하거나 설치되어 있지 않아도 나머지는 보여 준다. snap이나 flatpak이 없는 것은 오류가 아니라 0개다.

### apt 기본 설치분

`apt-mark showmanual`에는 사용자가 설치하지 않은 패키지도 들어 있다. Ubuntu 24.04.4 설치 이미지를 열어 확인한 수는 다음과 같다.

| 설치 종류 | 이미지의 전체 패키지 | 그중 "직접 설치"로 표시된 것 |
|---|---|---|
| 기본 설치 (`minimal`) | 1,491개 | 76개 |
| 확장 설치 (`standard`) | 1,713개 | 136개 |

그래서 이미지의 패키지 이름을 데이터 파일(`src-tauri/data/baseline/ubuntu-24.04.json`, 약 26KB)로 넣고 다음 순서로 뺀다.

1. `minimal` 이미지에 있는 패키지를 뺀다.
2. `ubuntu-desktop`이 설치되어 있으면 `standard` 이미지에만 있는 222개도 뺀다. 기본 설치를 한 사람이 직접 깐 LibreOffice가 사라지지 않게 하기 위해서다.
3. 설치 프로그램이 PC에 맞춰 넣는 것을 뺀다: 커널(`linux-*`), 부트로더(`grub-*`, `shim-signed`), 언어 팩(`language-pack-*`), 그래픽 드라이버(`nvidia-*`, 기획서의 범위 밖).
4. 어느 저장소에도 없는 패키지는 `.deb` 파일로 설치한 것이므로 수동 설치 목록으로 옮긴다.

목록이 없는 Ubuntu 버전에서는 `ubuntu-desktop-minimal` 등 기본 묶음의 의존성을 따라가 빼고, 결과가 덜 정확하다고 경고를 남긴다.

**아직 모르는 것**: 3번은 이미지에 없고 설치 과정에서 들어가는 것이라 설치를 마친 PC에서만 정확히 확인할 수 있다. 갓 설치한 24.04에서 결과가 0개에 가까운지 가상 머신(T-01)으로 확인하고 규칙을 고친다.

## 명령과 데이터

이번에 만드는 명령은 `system_info`, `start_scan`, `cancel_scan` 셋이다. 모양은 아키텍처 3장을 따른다.

```ts
interface ScanItem {
  id: string                 // 프로필 형식의 ID (apt:git, snap:code)
  selectedByDefault: boolean // 설정은 기본값과 다를 때만 true
}
interface ProgramItem extends ScanItem { name: string; source: Source; category?: string; repositoryLabel?: string }
interface SettingItem extends ScanItem { values: Record<string, SettingValue> } // 이름과 문구는 화면이 붙인다
interface ManualItem  extends ScanItem { name: string; url?: string }
interface ScanResult { scanId: string; programs: ProgramItem[]; settings: SettingItem[]; manual: ManualItem[]; warnings: ApiError[] }
```

서명 키 같은 원본은 Rust가 `scanId`로 갖고 있고 화면에 보내지 않는다. 다음 스프린트의 저장이 이 원본을 쓴다.

## 작업 순서와 PR

한 줄이 PR 하나다. 위에서부터 차례로 올린다.

| 순서 | 작업 | 내용 | 완료 기준 |
|---|---|---|---|
| 1 | D-35 | GitHub Actions: 빌드, lint, Rust 테스트 | PR에서 자동으로 돌고 통과한다 |
| 2 | D-34 | `crates/core` 분리, `system_info`, `mockApi`와 `tauriApi` 나누기, 명령 허용 목록과 CSP | 앱 왼쪽 아래에 실제 OS 버전이 나온다. 저장 단계와 복원하기가 막힌다. macOS와 브라우저 화면은 그대로다 |
| 3 | D-04 | apt 스캔, `start_scan`과 `cancel_scan`, 스캔 화면 연결 | 아래 US-02 |
| 4 | D-05 | snap, flatpak, 저장소 스캔 | 아래 US-03 |
| 5 | D-06 | GNOME 설정 읽기 | 아래 US-09 |

단위 테스트(T-05), 안전장치(D-11), 스캔 로그(D-15)는 해당 PR에 함께 넣는다.

### 수용 기준

**US-02 (apt)**
- 직접 설치한 패키지(예: `git`, `htop`)가 목록에 있고 `ubuntu-desktop-minimal`, `bsdutils` 같은 기본 패키지는 없다.
- 저장소 없이 `.deb`로 설치한 패키지는 수동 설치 탭에 있다.
- 스캔 중 처음 화면으로 갈 수 없고, 스캔 중 앱을 꺼도 남는 프로세스가 없다.

**US-03 (snap, flatpak, 저장소)**
- 추가한 PPA의 패키지는 "apt (PPA)", 외부 저장소의 패키지는 "apt (외부 저장소)"로 나온다.
- Firefox처럼 기본으로 깔린 snap은 나오지 않고, classic snap과 flatpak 앱은 나온다.
- 주소에 아이디와 암호가 든 저장소는 원본에 담기지 않고 경고가 남는다. 암호는 로그에도 남지 않는다.
- snap과 flatpak이 없는 PC에서도 스캔이 끝난다.

**US-09 (설정)**
- D-02의 설정이 사람이 읽는 이름과 값("다크 모드", "어둡게")으로 나온다.
- 기본값에서 바꾼 설정만 체크되어 있다.

## 시험

| 무엇을 | 어디서 |
|---|---|
| 명령 출력 해석, 기본 설치분 빼기 | 실제 출력을 파일로 저장해 `cargo test --workspace`. CI에서도 실행 |
| 데이터 계약 | 같은 예시 JSON을 Rust와 화면에서 읽기 |
| 예시 데이터 화면 | 브라우저에서 두 흐름 끝까지 |
| 실제 스캔 | 설치를 마친 Ubuntu 24.04 (T-01). 스캔 시간(목표 30초)도 잰다 |

작업 환경은 데스크톱이 없는 컨테이너라 snap과 실제 GNOME 설정을 확인할 수 없다. **마지막 확인은 사용자의 Ubuntu 24.04 PC나 가상 머신이 필요하다.** 확인 전까지 현황판에서 Test 상태로 둔다.

## 스프린트 완료 기준

- 위 수용 기준을 실제 Ubuntu 24.04에서 모두 확인했다.
- `npm run build`, `npm run lint`, `cargo test --workspace`가 통과한다.
- 스캔이 PC의 패키지와 설정을 바꾸지 않는다. 읽기 명령만 허용 목록에 있다.
