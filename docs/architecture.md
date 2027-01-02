# 앱 아키텍처

작성: 2026-12-23 · 작업 ID: D-33 · 상태: 확정 (PR 4 병합) · 범위: MVP(Ubuntu)

화면(FE), 연결 계약(API), 실제 처리(BE)를 어떻게 나누고, 기록하기와 복원하기가 그 사이를 어떻게 지나가는지 정한다.
[설계 문서](https://claude.ai/artifact/4tR98QqFgsV6NSagMj65oj)의 "UI, 코어, OS 어댑터" 3계층을 지금 UI 코드에 맞춰 구체화한 것이며, 코드 구현은 포함하지 않는다.
FR, NFR 번호는 [기획서](https://claude.ai/artifact/PyjUXyrDBHKgGgfoyrbddd)의 요구사항, D 번호는 작업 현황판의 ID다.

## 1. 한눈에 보기

이 앱에는 서버가 없다. 세 부분이 모두 사용자의 PC 안에서 돈다.

| 부분 | 이 앱에서 뜻하는 것 | 기술 | 맡는 일 |
|---|---|---|---|
| **FE** | 웹뷰 안의 화면 | React, TypeScript | 보여 주기, 고르기, 화면 순서 |
| **API** | FE와 BE 사이의 약속 (HTTP가 아님) | Tauri 명령과 채널 | 요청, 응답, 진행 상황의 모양 |
| **BE** | 앱 안의 Rust 코드 | Rust | 스캔, 파일 읽기와 쓰기, 설치, 설정 변경 |
| **OS** | 이미 있는 패키지 관리자와 설정 도구 | apt, snap, flatpak, gsettings | 실제 설치와 설정 저장 |

```mermaid
flowchart TB
  subgraph FE["FE · 웹뷰 (일반 권한)"]
    UI["화면<br/>기록 / 복원"] --> SVC["services/api.ts<br/>Api 인터페이스"]
  end
  subgraph BE["BE · Rust 앱 (일반 권한)"]
    CMD["명령 계층<br/>commands"] --> CORE["코어<br/>스캔 · 프로필 · 계획 · 복원 · 로그"]
    CORE --> ADP["OS 어댑터<br/>Ubuntu → macOS → Windows"]
  end
  SVC -- "invoke (요청과 응답)" --> CMD
  CMD -. "Channel (진행 상황)" .-> SVC
  ADP -- "읽기, 설정 변경" --> OS["apt-mark · snap · flatpak · gsettings"]
  ADP -- "정해진 작업만" --> HELPER["권한 도우미<br/>관리자 권한"]
  HELPER -- "저장소 추가, 설치" --> ROOT["apt · snap · flatpak"]
  CORE <--> FILE[("프로필 .pcprofile<br/>작업 로그 · 설정 백업")]
```

### 지키는 원칙

1. **화면은 판단하지 않는다.** 설치할 수 있는지, 위험한 저장 위치인지는 BE가 판단하고 화면은 결과를 보여 준다.
2. **명령은 BE만 만든다.** FE와 프로필은 데이터만 넘긴다. 실행할 프로그램과 인자는 어댑터 코드에 고정한다. (NFR-01)
3. **관리자 권한은 가장 작은 부분만 가진다.** 화면과 앱 본체는 일반 권한으로 돌고, 설치만 별도 도우미가 맡는다. (NFR-02)
4. **OS 차이는 두 곳에만 둔다.** BE는 어댑터, FE는 `src/services/platform.ts`다. (NFR-08)
5. **한 항목이 실패해도 나머지는 계속한다.** 실패는 모두 결과와 로그에 남긴다. (FR-09)

## 2. FE

지금 있는 구조를 유지한다. 라우터나 전역 상태 라이브러리는 넣지 않는다.

```
src/
  App.tsx            처음 화면 ↔ 기록 ↔ 복원 전환
  features/record/   RecordFlow(상태와 순서) + RecordScreens(화면)
  features/restore/  RestoreFlow(상태와 순서) + RestoreScreens(화면)
  features/log/      작업 로그 화면
  components/        공용 부품
  services/
    types.ts         BE와 맞추는 데이터 계약
    api.ts           Api 인터페이스와 구현 선택
    mockApi.ts       (새로) 지금의 목업. 브라우저 확인용으로 남긴다
    tauriApi.ts      (새로) invoke를 부르는 유일한 파일
    messages.ts      (새로) 오류 코드와 로그 코드를 한국어 문구로 바꿈
    platform.ts      OS별 화면 문구
```

| 항목 | 규칙 |
|---|---|
| 상태 | 흐름별 컴포넌트가 가진다. 처음 화면으로 돌아가면 버린다 |
| 데이터 | `Api` 인터페이스로만 얻는다 |
| 구현 선택 | `isTauri()`가 참이면 `tauriApi`, 브라우저(`npm run dev`)면 `mockApi` |
| 원본 보관 | 스캔 결과와 복원 계획의 원본은 BE가 갖고, FE는 표시용 데이터와 고른 ID만 다룬다 |
| 문구 | BE는 코드를 보내고 FE가 문장으로 바꾼다. 영어 화면(D-27)을 넣을 때 BE를 고치지 않아도 된다 |

FE가 원본을 돌려보내지 않으므로, 화면 쪽 오류가 있어도 스캔하지 않은 항목이 프로필에 들어가거나 계획에 없는 패키지가 설치되지 않는다.

## 3. API

### 통신 방식

- **명령(`invoke`)**: 한 번 묻고 한 번 답을 받는다. 오래 걸리는 명령은 `async`로 만들어 화면이 멈추지 않게 한다.
- **채널(`Channel`)**: 스캔과 복원의 진행 상황처럼 여러 번 보내는 데이터에 쓴다. Tauri는 순서가 지켜지는 스트리밍 용도로 이벤트보다 채널을 권한다. ([Tauri 문서](https://v2.tauri.app/develop/calling-frontend/#channels))
- 이벤트(`emit`)는 쓰지 않는다. 앱 전체에 퍼지므로 어느 작업의 진행 상황인지 다시 가려야 한다.

### 명령 목록

이름은 Rust 기준이고, FE에서는 `camelCase` 함수로 감싼다. "지금"은 현재 `Api` 인터페이스와의 차이다.

| 명령 | 입력 | 결과 | 지금 |
|---|---|---|---|
| `system_info` | 없음 | OS 이름과 버전, 프로필 형식 버전, 앱 버전 | 동기 → 비동기 |
| `start_scan` | 채널 | `scanId`, 찾은 항목. 채널로 진행률과 분류별 개수 | `scanId` 추가 |
| `cancel_scan` | `scanId` | 없음 | 반환 함수 → 명령 |
| `list_drives` | 없음 | 드라이브 목록 | 같음 |
| `check_save_dir` | 폴더 | 쓸 수 있는지, 포맷할 디스크 안인지 | 새로 (`lib/drives.ts` 대신) |
| `pick_save_dir` | 창 제목, 처음 보여 줄 폴더 | 고른 폴더 또는 없음(취소) | 새로 |
| `save_profile` | `scanId`, 고른 ID, 폴더, 파일 이름, 덮어쓰기 여부 | 저장한 경로 | **고른 항목을 넘기지 않고 있음** |
| `copy_installer` | 폴더 | 만든 설치 파일의 경로, 포맷할 디스크 안인지 | 위치 판단 추가 |
| `find_profiles` | 없음 | 프로필 요약 목록, 읽지 못한 파일과 이유, 찾아본 드라이브 수 | 안내 문장 → 숫자, 못 읽은 파일 추가 |
| `pick_profile` | 없음 | 고른 파일의 프로필 요약 또는 없음(취소) | 새로 |
| `open_profile` | 창에 끌어 놓은 파일 경로 | 프로필 요약 | 새로 |
| `build_restore_plan` | 프로필 경로 | `planId`, 복원 계획(프로그램, 설정, 추가할 저장소), 기록 당시 로그 | `planId`, 저장소, 로그 추가 |
| `start_restore` | `planId`, 고른 ID, 채널 | 끝나면 완료, 실패, 하지 않음 수. 채널로 `restoreId`와 항목별 상태 | 작업 목록 대신 ID를 넘김 |
| `control_restore` | `restoreId`, `pause` / `resume` / `cancel` | 없음 | 반환 객체 → 명령 |
| `retry_tasks` | `restoreId`, 항목 ID들, 채널 | `start_restore`와 같음 | 하나씩 → 여러 개 |
| `revert_settings` | `restoreId` | 되돌린 설정과 실패한 설정의 ID | 새로 |
| `end_restore` | `restoreId` | 없음. 권한 도우미를 끝냄 | 새로 |
| `export_log` | 처음 적어 둘 파일 이름, 화면이 만든 글 | 저장한 경로 또는 없음(취소) | 새로 |
| `open_external` | 종류와 항목 ID | 없음. 받는 곳 또는 파일 위치 열기 | 새로 (지금은 예시 문구) |

폴더와 파일 선택은 Tauri의 dialog 플러그인을 Rust에서만 부른다. 화면에는 플러그인 권한을 주지 않는다. 파일 끌어 놓기는 Tauri의 `onDragDropEvent`로 바꾼다. 지금 쓰는 HTML 파일 입력은 이름만 주고 실제 경로를 주지 않기 때문이다.

### 진행 상황 메시지

```ts
type ScanEvent =
  | { type: 'started'; scanId: string }   // 끝나기 전에 멈출 수 있도록 먼저 보낸다
  | { type: 'progress'; percent: number }
  | { type: 'category'; id: string; count: number; error?: ApiError }

type RestoreEvent =
  | { type: 'started'; restoreId: string; tasks: RestoreTask[] }  // 끝나기 전에 멈출 수 있도록 먼저 보낸다
  | { type: 'phase'; phase: 'auth' | 'sources' | 'install' | 'settings' }
  | { type: 'task'; task: RestoreTask }   // 바뀐 항목 하나만 보낸다
  | { type: 'paused' }                    // 하던 항목을 마치고 멈춤
  | { type: 'log'; entry: RawLogEntry }
```

### 오류

모든 명령은 실패하면 같은 모양을 돌려준다.

```ts
interface ApiError {
  code: ErrorCode                       // 화면 문구를 고르는 기준
  params?: Record<string, string>       // 문구에 넣을 값 (경로, 이름)
  detail?: string                       // 명령이 남긴 원문. 로그에서만 보여 준다
}
```

| 코드 | 언제 | 화면에서 할 일 |
|---|---|---|
| `BUSY` | 다른 스캔이나 복원이 진행 중 | 기다리라고 안내 |
| `STALE_ID` | 지난 스캔이나 계획의 ID | 처음부터 다시 |
| `FILE_EXISTS` | 같은 이름의 프로필이 있음 | 덮어쓸지 확인 |
| `NO_SPACE`, `NOT_WRITABLE` | 저장할 수 없음 | 다른 드라이브 고르기 |
| `BAD_FILE_NAME` | 파일 이름에 쓸 수 없는 글자가 있음 | 이름 고치기 |
| `VERIFY_FAILED` | 저장하고 다시 읽은 내용이 다름 | 다른 드라이브 고르기 |
| `BAD_INSTALLER` | 만든 설치 파일이 깨짐 | 다시 시도 |
| `INSTALLER_UNAVAILABLE` | 앱이 `.deb`로 설치되지 않아 설치 파일을 만들 수 없음 | 받아 둔 파일을 직접 옮기라고 안내 |
| `BAD_PROFILE` | 프로필이 깨졌거나 형식이 다름 | 다른 파일 고르기 |
| `NEWER_PROFILE` | 더 새로운 앱이 만든 프로필 | 앱 업데이트 안내 |
| `AUTH_CANCELLED` | 암호 창을 닫음 | 미리보기로 돌아감. 바뀐 것 없음 |
| `NOT_AUTHORIZED` | 암호가 틀렸거나 관리자 계정이 아님 | 미리보기로 돌아가 이유를 알림. 바뀐 것 없음 |
| `NETWORK`, `NOT_FOUND`, `PKG_LOCKED`, `INSTALL_FAILED`, `SOURCE_REJECTED`, `WOULD_REMOVE`, `BAD_VALUE`, `BACKUP_FAILED` | 항목 하나가 실패 | 결과에 표시하고 다시 시도 |
| `INTERNAL` | 그 밖의 오류 | 로그 저장 안내 |

항목 하나의 실패는 명령 전체의 오류로 만들지 않고 `RestoreTask`의 실패 이유로 보낸다.

### 데이터 계약

`src/services/types.ts`와 Rust 구조체를 같은 PR에서 함께 고친다. 같은 예시 JSON을 Rust 테스트로 읽고 써서 어긋남을 찾는다. 자동 생성 도구는 타입이 늘어 손으로 맞추기 어려워지면 넣는다.

## 4. BE

### 구조

```
src-tauri/
  src/                 앱 껍데기
    lib.rs             명령 등록, 창 닫기 처리
    commands/          system, record, restore. 입력 확인 후 코어를 부름
    state.rs           진행 중인 스캔, 계획, 복원
  crates/core/         Tauri를 모르는 라이브러리 (새로)
    model.rs           프로필, 항목, 로그 타입
    scan.rs            출처별 스캔을 모음
    profile.rs         프로필 읽기, 쓰기, 버전 확인
    plan.rs            설치할 것 / 이미 있음 / 못 하는 것 판정
    restore/           순서, 일시 정지, 다시 시도, 도우미와의 대화, 복원 기록
    journal.rs         작업 로그
    log_file.rs        로그를 텍스트 파일로 저장
    runner.rs          외부 명령 실행 (시험할 때 가짜로 바꿈)
    platform/ubuntu/   apt, snap, flatpak, gnome, drives
  crates/helper/       관리자 권한으로 도는 작은 프로그램 (새로)
  crates/cli/          화면이 없는 서버에서 쓰는 터미널 앱. 코어를 바로 부른다. 데스크톱용 .deb에도 들어간다
    src/flow.rs        기록과 복원의 단계. 출력하지 않는다
    src/commands/      명령마다 하나. 묻고 보여 준다
    src/tui/           방향키로 고르는 화면. 화면마다 하나, 모양은 shots/에 저장해 시험한다
    src/messages.rs    한국어와 영어 문구. 코어는 코드만 돌려준다
  data/settings/       설정 화이트리스트 (D-02)
```

코어를 Tauri에서 떼어 두는 이유는 두 가지다. 화면 없이 `cargo test`로 시험할 수 있고, 나중에 CLI(D-21)가 같은 코드를 쓴다. 분리 후에는 `cargo test --workspace`로 전체를 시험한다.

### OS 어댑터

```rust
trait PackageSource {              // apt, snap, flatpak, 나중에 brew, winget
    fn scan(&self) -> Result<Vec<Package>>;
    fn check(&self, pkg: &Package) -> Availability;     // 설치 가능 / 이미 있음 / 불가
    fn install_op(&self, pkg: &Package) -> Result<InstallOp>;   // 명령이 아니라 작업
}

trait SettingStore {               // gsettings, 나중에 defaults, 레지스트리
    fn read(&self, key: &SettingKey) -> Result<Option<Value>>;
    fn write(&self, key: &SettingKey, value: &Value) -> Result<()>;
}
```

| Ubuntu 출처 | 스캔 | 복원 | 권한 |
|---|---|---|---|
| apt | `apt-mark showmanual`에서 기본 설치분을 뺌 | `apt-get install` | 관리자 |
| PPA, 외부 저장소 | `/etc/apt/sources.list.d/`의 `.sources`, `.list`와 서명 키 | 저장소 파일을 만들고 `apt-get update` | 관리자 |
| snap | `snap list`. 채널과 classic 여부 포함 | `snap install` | 관리자 |
| flatpak (시스템) | `flatpak list --app`. 원격 저장소와 설치 범위 포함 | `flatpak install --system` | 관리자 |
| flatpak (사용자) | 위와 같음 | `flatpak install --user` | 일반 |
| GNOME 설정 | `gsettings get`, 화이트리스트 키만 | `gsettings set` | **일반** |

- GNOME 설정은 로그인한 사용자의 것이므로 반드시 앱 본체가 바꾼다. 관리자 권한 도우미가 바꾸면 root 계정의 설정이 바뀐다.
- Ubuntu 23.10부터 `add-apt-repository`로 추가한 PPA는 `.sources` 파일이고 서명 키가 그 안에 들어 있다. ([Ubuntu 공지](https://lists.ubuntu.com/archives/ubuntu-devel/2023-May/042573.html)) 직접 추가한 외부 저장소는 키가 다른 파일에 있을 수 있어 둘 다 읽는다.
- 처음부터 있던 패키지라도 설치된 판이 추가한 저장소에서만 오면 기록한다. apt가 이런 것을 "자동 설치됨"으로 남겨 두기 때문이다. 그 저장소의 다른 패키지를 따라온 것은 뺀다. 복원할 때는 저장소의 판이 이 PC의 것보다 높을 때만 바꾸고, 미리보기에 "새 판으로 바꿈"으로 보여 준다.
- apt의 기본 설치 목록은 설치 이미지에서 뽑아 `src-tauri/data/baseline/`에 버전마다 둔다. 데스크톱은 이미지의 모든 패키지를, 서버(`ubuntu-server`나 `ubuntu-server-minimal`이 있음)는 "직접 설치함"으로 표시된 것만 적는다.
- GNOME 설정이 하나도 없으면 서버로 보고 경고하지 않는다.

### 관리자 권한

`pkexec`를 설치 명령마다 부르면 암호를 여러 번 물을 수 있다. 그래서 복원을 시작할 때 **도우미를 한 번만 띄우고** 끝날 때까지 표준 입출력으로 작업을 보낸다.

- 도우미는 `/usr/libexec/program-memory-helper`에 root 소유로 설치되고, 암호 창의 문구와 권한은 polkit 정책 파일(`src-tauri/linux/`)에 있다. 명령줄 인자는 받지 않는다.
- 도우미가 받는 작업은 `AddSource`, `UpdateIndex`, `InstallApt`, `InstallSnap`, `AddRemote`, `InstallFlatpak`뿐이다. 명령 문자열을 받는 작업은 만들지 않는다.
- 도우미는 받은 이름과 주소를 스스로 다시 검사한다. `-`로 시작하는 이름처럼 옵션으로 읽힐 수 있는 값은 거절한다.
- 셸을 거치지 않고 프로그램과 인자를 나눠 실행한다.
- 앞선 설치가 전원이나 디스크 공간 때문에 끊겼으면 `apt`가 아무것도 설치하지 않는다. 도우미는 이때만 `dpkg --configure -a`로 마무리하고, 풀다가 만 패키지와 빠진 패키지를 다시 받은 뒤 이어서 설치한다. 다른 프로그램을 지워야 하면 하지 않는다.
- apt는 먼저 받기만 하고(`--download-only`), 받은 파일로 설치한다(`--no-download`). 설치는 끊지 않지만 받기는 끊어도 안전하다. 60초 동안 받은 양이 그대로면 인터넷이 막힌 것으로 보고 그 프로그램을 실패로 남긴다. 그 뒤로는 다시 받아질 때까지 15초만 기다린다. 저장소 목록을 받을 때도 같다. snap과 flatpak은 각자의 프로그램에 맡긴다.
- 이미 있는 저장소 파일은 고치지 않는다. 새로 만든 저장소를 쓸 수 없으면 그 파일을 지우고 실패로 답한다.
- 결과 화면의 "다시 시도"도 암호를 다시 묻지 않도록, 도우미는 결과 화면을 떠날 때(`end_restore`) 끝낸다. 앱이 꺼지거나 10분 동안 할 일이 없어도 스스로 끝난다. 그 뒤에 다시 시도하면 암호를 한 번 더 묻는다.
- `pkexec`는 자기를 띄운 스레드가 끝나면 도우미도 죽게 해 둔다. 도우미는 켜지자마자 이것을 끄고, 입력이 닫히면 하던 설치를 마친 뒤 끝난다.
- 사용자가 암호 창을 닫으면 `pkexec`는 126, 권한을 얻지 못하면 127로 끝난다. ([pkexec 문서](https://www.freedesktop.org/software/polkit/docs/0.106/pkexec.1.html)) 이 둘을 구분해 안내한다.
- 터미널에서는 `sudo`로 같은 도우미를 띄운다(`restore/link.rs`의 `sudo`). `sudo -v`가 먼저 암호를 받고, 도우미는 다른 프로세스 그룹에서 `sudo -n`으로 띄운다. 그래야 `Ctrl+C`나 끊긴 접속이 설치하고 있는 `apt`를 죽이지 않는다. 암호 없이 `sudo`를 쓰는 클라우드 서버에서는 묻지 않고, root로 로그인했으면 도우미를 바로 띄운다.

### 파일

| 파일 | 위치 | 내용 |
|---|---|---|
| 프로필 | 사용자가 고른 드라이브 | 고른 항목, 원본 OS, 기록 로그 |
| 복원 기록 | 앱 데이터 폴더 `restores/<restoreId>/` | 항목별 상태와 로그. 한 줄씩 덧붙임 |
| 설정 백업 | 위와 같은 폴더 | 바꾸기 전 값. **바꾸기 전에** 먼저 저장 |
| 저장한 로그 | 사용자가 저장 창에서 고른 곳 | 작업 정보, 결과, 로그를 화면의 문장 그대로 담은 `.txt`. 사용자 이름이 든 경로는 `~`로 가림 |

프로필은 임시 파일에 다 쓴 뒤 이름을 바꿔 저장한다. 도중에 USB가 빠져도 반쪽짜리 프로필이 정상 파일처럼 남지 않는다. 저장이 끝나면 다시 읽어 확인한다.

### 동시에 하는 일

- 스캔이나 복원은 한 번에 하나만 돈다. 진행 중에 또 시작하면 `BUSY`다.
- 스캔은 출처별로 동시에 읽어 30초 목표(NFR-04)를 맞춘다. 한 출처가 실패해도 나머지 결과는 보여 준다.
- 설치는 하나씩 순서대로 한다. apt는 동시에 돌 수 없고, 하나씩 해야 항목별 성공과 실패를 알 수 있다.

## 5. 처리 과정: 기록하기

```mermaid
sequenceDiagram
  actor U as 사용자
  participant F as FE
  participant B as BE
  participant O as OS와 파일
  U->>F: 기록하기
  F->>B: start_scan(채널)
  par 출처별로 동시에
    B->>O: apt, 저장소, snap, flatpak 읽기
  and
    B->>O: 화이트리스트 설정 읽기
  end
  B-->>F: 분류별 개수, 진행률
  B-->>F: scanId, 찾은 항목
  U->>F: 항목 선택
  U->>F: 저장 위치 선택
  F->>B: check_save_dir(폴더)
  B-->>F: 안전 / 포맷할 디스크 안
  U->>F: 저장
  F->>B: save_profile(scanId, 고른 ID, 폴더, 이름)
  B->>O: 임시 파일에 쓰고 이름 바꾸기
  B->>O: 다시 읽어 확인
  B-->>F: 저장한 경로
  U->>F: 설치 파일을 저장할 폴더 선택
  F->>B: copy_installer(폴더)
  B->>O: 설치된 앱의 파일을 .deb로 묶어 저장
  B-->>F: 저장한 경로
```

| 단계 | FE | BE | 잘못되면 |
|---|---|---|---|
| 1. 스캔 | 진행률 표시, 이동 잠금 | 출처별로 읽고 원본을 `scanId`로 보관 | 실패한 출처만 경고로 남기고 계속 |
| 2. 선택 | 고른 ID 관리 | 하는 일 없음 | 하나도 안 고르면 다음 단계 잠금 |
| 3. 저장 | 위치 경고, 이름 입력 | 고른 항목과 기록 로그를 프로필로 저장 | 다른 드라이브를 고르게 하고 선택은 유지 |
| 저장 완료 | 포맷해도 되는지 안내 | 설치 파일 만들기 | 프로필은 이미 안전함. 설치 파일만 다시 |

기록 로그는 프로필 안에 들어가므로 저장 직전까지의 내용만 담긴다. (FR-17)

## 6. 처리 과정: 복원하기

```mermaid
sequenceDiagram
  actor U as 사용자
  participant F as FE
  participant B as BE
  participant H as 권한 도우미
  participant O as OS와 파일
  U->>F: 복원하기
  F->>B: find_profiles()
  B->>O: 연결된 드라이브에서 .pcprofile 찾기
  B-->>F: 프로필 요약 목록
  U->>F: 프로필 선택
  F->>B: build_restore_plan(경로)
  B->>O: 지금 설치된 것, 설정 값 읽기
  B-->>F: planId, 복원 계획
  U->>F: 항목 확인 후 복원 시작
  F->>B: start_restore(planId, 고른 ID, 채널)
  B->>H: pkexec로 한 번 실행 (암호 1번)
  B->>H: 저장소 추가, 목록 갱신
  loop 프로그램마다
    B->>H: 설치 작업
    H->>O: apt, snap, flatpak
    H-->>B: 성공 또는 실패
    B-->>F: 항목 상태
  end
  B->>O: 설정의 원래 값 백업
  loop 설정마다
    B->>O: gsettings로 값 바꾸고 확인
    B-->>F: 항목 상태
  end
  B-->>F: 끝 (성공 수, 실패 수)
  opt 결과 화면에서
    U->>F: 다시 시도 / 설정 되돌리기
    F->>B: retry_tasks / revert_settings
  end
  F->>B: end_restore
  B->>H: 종료
```

| 단계 | FE | BE | 잘못되면 |
|---|---|---|---|
| 1. 열기 | 목록, 파일 직접 열기 | 프로필을 찾고 형식과 버전 확인 | 못 읽는 파일은 이유와 함께 알림 |
| 2. 미리보기 | 세 묶음으로 표시, 고르기 | 항목마다 설치 가능 / 이미 있음 / 불가 판정 | 확인하지 못한 항목은 설치 때 다시 판정 |
| 3. 진행 | 항목별 상태, 일시 정지 | 정해진 순서로 하나씩 실행 | 그 항목만 실패로 남기고 다음으로 |
| 4. 결과 | 실패 이유, 다시 시도와 그 진행 상태 | 실패분 재실행, 설정 되돌리기 | 남은 실패는 리포트에 표시 |

### 실행 순서

1. 저장소(PPA, 외부)를 추가하고 목록을 한 번 갱신한다.
2. apt 패키지를 설치한다. flatpak 항목이 있는데 flatpak이 없으면 flatpak도 여기서 설치한다. Ubuntu에는 기본으로 들어 있지 않다.
3. snap, flatpak 앱을 설치한다.
4. 설정을 바꾼다. 앱이 있어야 의미가 있는 설정(즐겨찾기 앱)이 있어서 마지막에 한다. 앱을 설치하지 못해 즐겨찾기에서 뺐으면, 다시 시도해 설치된 뒤에 마저 넣는다. 그 사이 사용자가 즐겨찾기를 바꿨거나 되돌렸으면 그대로 둔다.

저장소 하나를 추가하지 못하면 그 저장소에서 오는 프로그램만 실패로 두고 나머지는 계속한다.

### 항목 상태

```mermaid
stateDiagram-v2
  [*] --> 대기
  대기 --> 진행중: 차례가 됨
  진행중 --> 완료: 설치 또는 적용 확인
  진행중 --> 실패: 오류
  대기 --> 하지않음: 그만둠
  실패 --> 진행중: 다시 시도
  완료 --> [*]
```

- **일시 정지와 취소**는 지금 항목을 끝낸 뒤에 한다. 설치 도중에 끊으면 패키지 상태가 깨질 수 있다.
- **완료**는 명령이 성공했다는 뜻만이 아니라, 설치 여부나 설정 값을 다시 읽어 확인한 상태다.
- **되돌리기**는 설정만 백업 값으로 돌리고 설치한 프로그램은 그대로 둔다. (FR-08)
- 진행 중에 **창을 닫으면** 창만 숨기고 복원을 계속한다. 화면 문구("창을 닫아도 계속됩니다")와 맞추기 위해서다. 앱을 다시 실행하면 새로 띄우지 않고 그 창을 보여 준다.
- 복원이 **강제로 끊기면**(전원 등) 이어서 하지 않고 프로필을 다시 연다. 이미 설치된 것은 미리보기에서 건너뛴다. 설정 백업은 파일로 남는다.

## 7. 보안

| 위험 | 막는 곳 |
|---|---|
| 프로필에 명령을 숨겨 둠 | 프로필 형식에 명령 칸이 없다. 이름은 어댑터와 도우미가 각각 검사한다 |
| **프로필에 적힌 저장소가 악성** | 완전히 막을 수 없다. 저장소를 추가하면 그곳의 패키지가 관리자 권한으로 설치되기 때문이다. 미리보기에 추가할 저장소 주소를 보여 주고 사용자가 뺄 수 있게 한다 |
| 프로필이 화면의 이름을 속임 | 미리보기의 프로그램과 저장소 이름은 프로필의 `label`이 아니라 실제 패키지 이름과 주소에서 만든다. 글자 순서를 뒤집는 문자는 거절하고, 권한 제한 없이 도는 snap(classic)은 표시한다 |
| 화면 코드가 시스템을 직접 만짐 | shell, fs 플러그인을 넣지 않는다. FE는 3장의 명령만 부른다 |
| 등록한 명령이 모두 열림 | Tauri는 등록한 명령을 기본으로 모든 창에 허용한다. `build.rs`의 `AppManifest::commands`로 목록을 정하고 `main` 창에만 허용한다 ([Tauri 문서](https://v2.tauri.app/security/capabilities/)) |
| 민감 정보가 프로필에 들어감 | 화이트리스트에 있는 설정만 읽는다. 주소에 아이디와 암호가 든 저장소는 기록하지 않고 경고한다 |

`tauri.conf.json`의 CSP는 외부 주소를 막고, 명령을 부르는 `ipc:`와 `http://ipc.localhost`만 연다. ([Tauri 문서](https://v2.tauri.app/security/csp/))

## 8. 시험

| 대상 | 방법 |
|---|---|
| 스캔 결과 해석, 계획 판정 | 실제 명령 출력을 파일로 저장해 두고 Rust 단위 테스트 (T-05) |
| 복원 순서, 실패 처리 | `runner`를 가짜로 바꿔 네트워크 없이 테스트 |
| 데이터 계약 | 같은 예시 JSON을 Rust에서 읽고 쓰기 |
| 화면 | 브라우저에서 `mockApi`로 확인 |
| 실제 설치와 설정 | 가상 머신에서만 (T-01, T-02) |

## 9. 기존 문서, 코드와 달라지는 점

### 설계 문서와 다른 점

| 설계 문서 | 이 문서 | 이유 |
|---|---|---|
| Tauri shell 플러그인의 허용 목록으로 명령 제한 | shell 플러그인 없이 Rust가 직접 실행 | FE에 실행 권한을 아예 주지 않는 쪽이 더 좁다 |
| 프로필은 JSON과 설정 파일을 묶은 zip | MVP는 JSON 파일 하나 | 저장 화면이 "텍스트 편집기로 열어 볼 수 있다"고 안내하고, MVP에는 묶을 설정 파일이 없다. 앱 설정 파일(D-20)을 넣을 때 다시 본다. D-01에서 [확정](profile-schema.md) |
| 권한이 필요한 작업을 묶어 한 번에 승격 | 도우미 하나를 띄워 두고 작업을 보냄 | 묶으면 항목별 진행과 다시 시도가 어렵다 |

### 지금 UI 코드에서 바꿀 곳

`api.ts`만 바꾸면 되는 것은 아니다. 백엔드를 붙일 때(D-07) 아래도 함께 고친다.

| 위치 | 지금 | 바꿀 것 |
|---|---|---|
| `RecordFlow.tsx` `doSave` | 파일 이름과 폴더만 넘김 | `scanId`와 고른 ID도 넘김 |
| `RecordScreens.tsx` `ScanScreen` | 분류별 개수를 미리 알고 있음 | 채널로 받은 개수 표시 |
| `RecordFlow.tsx`, `RestoreFlow.tsx` `DEFAULT_OFF` | 예시 데이터의 ID로 체크를 풀어 둠 | BE가 항목별 기본 선택 여부를 줌 |
| `RestoreScreens.tsx` `openFile` | 이름만 받아 예시 값으로 채움 | `pick_profile`과 `open_profile`로 실제 요약을 읽음 |
| `RestoreScreens.tsx` `PreviewScreen` | 추가할 저장소를 보여 주지 않음 | 저장소 주소를 보여 주고 뺄 수 있게 함 (7장) |
| `RestoreFlow.tsx` `RECORDED_LOG` | 고정된 예시 로그 | 프로필 안의 로그 |
| 두 흐름 전체 | 명령이 실패하는 경우가 없음 | 3장의 오류 처리 추가 |

## 10. 정해야 할 것

| 항목 | 제안 | 정하는 곳 |
|---|---|---|
| 프로필 형식의 세부 (칸 이름, 버전 규칙, 로그 모양) | [프로필 파일 형식](profile-schema.md)으로 정함 | D-01 (완료) |
| 설정 키와 표시 이름 | 데이터 파일로 정의 | D-02 |
| 스캔 구현 범위와 apt 기본 설치 목록 비교 방법 | 실제 24.04에서 확인 | D-03 |
| `copy_installer`가 저장할 설치 파일을 어디서 얻는가 | 설치된 앱의 파일을 dpkg의 기록대로 다시 `.deb`로 묶는다. 사용자는 저장할 폴더만 고른다. AppImage는 D-24에서 정한다 | D-08, D-38 (완료) |
| AppImage에서 관리자 권한 도우미가 도는가 | AppImage는 사용자 권한으로 마운트되어 root가 도우미를 읽지 못할 수 있다. 확인 전까지 MVP는 .deb 기준 | D-10, D-24 |
| "포맷할 디스크"의 기준 | `/`와 같은 물리 디스크면 다른 파티션이라도 경고. 메모리 폴더이거나 알아내지 못해도 경고 | D-08 (완료) |

## 11. 구현 순서

한 번에 다 만들지 않고, 얇게 끝까지 이은 뒤 넓힌다.

1. **계약 확정** (D-01, D-02, D-03): 프로필 형식, 설정 목록, 스프린트 계획
2. **첫 연결** (D-04, D-07 일부): 코어 분리, `system_info`와 apt 스캔만 실제 데이터로
3. **기록 완성** (D-05, D-06, D-08): 나머지 출처, 설정, 저장
4. **복원 준비** (D-09, D-12): 프로필 찾기, 미리보기. 여기까지는 PC를 바꾸지 않는다
5. **복원 실행** (D-10, D-13, D-14): 권한 도우미, 설치, 백업과 되돌리기, 결과
6. **검증** (T-02): 가상 머신 A에서 기록하고 B에서 복원

안전장치(D-11)와 로그(D-15)는 단계마다 함께 넣는다.
