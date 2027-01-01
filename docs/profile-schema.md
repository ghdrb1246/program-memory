# 프로필 파일 형식 (v1)

작성: 2026-12-23 · 작업 ID: D-01 · 범위: MVP(Ubuntu), macOS와 Windows로 넓힐 수 있게

기록하기가 만들고 복원하기가 읽는 `.pcprofile` 파일의 모양을 정한다. 코드 구현은 포함하지 않는다.
근거: [앱 아키텍처](architecture.md), [기획서](https://claude.ai/artifact/PyjUXyrDBHKgGgfoyrbddd)의 FR-05, FR-17, NFR-01, NFR-03, NFR-06.

- 규격: [`schemas/profile-v1.schema.json`](../schemas/profile-v1.schema.json) (JSON Schema 2020-12)
- 예시: [`schemas/examples/profile-v1.pcprofile`](../schemas/examples/profile-v1.pcprofile). Rust 테스트도 이 파일을 읽고 쓴다.

## 1. 정한 것

| 항목 | 결정 | 이유 |
|---|---|---|
| 파일 | **JSON 파일 하나**, UTF-8, 들여쓰기 2칸, 확장자 `.pcprofile` | 저장 화면이 "텍스트 편집기로 열어 볼 수 있다"고 안내하고, MVP에는 묶을 파일이 없다. 앱 설정 파일(D-20)을 넣을 때 zip을 다시 본다 |
| 버전 | 정수 하나(`schemaVersion`) | 읽을 수 있는지만 판단하면 된다 |
| 항목 | 고른 것만 담는다 | 체크를 푼 항목이 남으면 사용자가 뺀 뜻과 다르다 |
| 명령 | 담는 칸이 없다 | NFR-01 |
| 컴퓨터 이름, 사용자 이름 | 담지 않는다 | 복원에 쓰지 않는다 (NFR-03). 설계 문서 예시의 `hostname`을 뺐다 |
| 설정 값 | 앱의 설정 ID와 값만. gsettings 스키마와 키는 담지 않는다 | 프로필이 화이트리스트 밖의 키를 바꾸게 할 수 없다 |

## 2. 전체 구조

| 칸 | 내용 |
|---|---|
| `format` | 항상 `program-memory-profile`. 이름만 바꾼 다른 JSON을 걸러 낸다 |
| `schemaVersion` | `1` |
| `appVersion` | 프로필을 만든 앱 버전 |
| `createdAt` | 만든 시각 (RFC 3339, 시간대 포함) |
| `source` | 원본 OS: `os`, `version`, `name`, `codename`, `arch`, `desktop` |
| `repositories` | 추가한 저장소. 고른 패키지가 쓰는 것만 |
| `packages` | 패키지 관리자로 설치한 프로그램 |
| `settings` | OS 설정 |
| `manual` | 직접 설치할 프로그램(이름, 받는 곳은 선택). MVP에서는 저장소 없이 `.deb` 파일로 설치한 패키지의 이름만 담고, 나머지는 D-19에서 채운다 |
| `recordLog` | 기록 로그. 저장 직전까지 (FR-17) |

| `checksum` | 나머지 내용의 확인 값(`sha256:` 뒤에 16진수 64자). 1.0.0부터 저장할 때 넣는다. 없어도 된다 |

`checksum` 말고는 비어 있어도 모두 적는다.

확인 값은 옮기는 동안 글자가 바뀐 것을 알아채기 위한 것이고, 누가 만들었는지 보증하지는 않는다. 다르면 미리보기에서 경고하고 막지는 않는다. 계산하는 방법은 `crates/core/src/profile/checksum.rs`에 있다.

### `packages`

| 칸 | 내용 |
|---|---|
| `id` | 파일 안에서 겹치지 않는 ID. 화면이 고르기에 쓰는 ID와 같다 |
| `manager` | `apt`, `snap`, `flatpak`. 나중에 `brew`, `brew-cask`, `mas`, `winget` |
| `name` | 패키지 관리자가 쓰는 이름 |
| `label` | 화면에 보이는 이름. apt와 snap은 `name`과 같다. flatpak은 앱이 스스로 적은 이름이라 미리보기에서 `name`을 함께 보여 준다 |
| `category` | 분류 원본 값(apt의 Section 등). 화면이 한국어로 바꾼다. 선택 |
| `version` | 참고용. 복원은 **최신 버전**을 설치한다. 선택 |
| `repository` | 추가한 저장소의 `id`. 없으면 OS 기본 저장소. flatpak은 필수 |

| 출처 | ID | 더 담는 칸 |
|---|---|---|
| apt | `apt:<이름>` | 없음 |
| snap | `snap:<이름>` | `channel`, `classic`. classic 앱은 이 값이 있어야 설치된다 |
| flatpak | `flatpak:<범위>/<앱 ID>/<브랜치>` | `branch`, `scope`(`system`, `user`) |

화면의 출처 구분(apt, PPA, 외부 저장소)은 `manager`와 저장소의 `kind`로 만든다. 같은 사실을 두 곳에 적지 않는다.

### `repositories`

| `kind` | ID | 칸 |
|---|---|---|
| `ppa` | `ppa:<소유자>/<이름>` | 아래와 같음 |
| `apt` | `apt:<파일 이름>` | `types`, `uris`, `suites`, `components`, `architectures`(선택), `signingKey` |
| `flatpak` | `flatpak:<범위>/<원격 이름>` | `remote`, `url`, `signingKey` |

- `label`은 파일을 직접 열어 보는 사람을 위한 것이다. 남이 고쳤을 수 있어 화면은 주소에서 만든 이름을 쓴다.
- 서명 키는 파일 경로가 아니라 **내용**을 담는다. 포맷하면 키 파일도 지워지기 때문이다. apt 키는 텍스트(ASCII armor)로, 바이너리 키는 바꿔서 담는다. flatpak 키는 base64다.
- 키를 찾지 못하면 `signingKey`를 `null`로 두고 경고를 남긴다. 복원할 때 그 저장소와 패키지는 "복원 불가"다. **서명 검사를 끄고 추가하지 않는다.**
- 주소는 `http`, `https`만 담는다. 주소에 아이디와 암호가 있으면 그 저장소를 담지 않고 경고한다.
- `suites`에 원본 `codename`(`noble` 등)이 있으면, 다른 Ubuntu 버전으로 복원할 때 새 버전 이름으로 바꿔 있는지 확인한다. 없으면 "복원 불가"다. `stable` 같은 값은 그대로 쓴다.

### `settings`

```json
{ "id": "appearance.darkMode", "label": "다크 모드",
  "values": { "colorScheme": "prefer-dark", "gtkTheme": "Yaru-dark" } }
```

- `id`는 OS와 관계없는 이름이고, `values`의 칸 이름과 종류는 앱의 설정 목록(D-02)이 정한다. 설정 하나가 키 여러 개를 함께 바꿔야 할 때가 있어 `values`를 묶음으로 둔다.
- `label`은 파일을 직접 열어 보는 사람을 위한 것이다. 화면은 앱의 이름을 쓴다.
- 값에 들어 있는 홈 폴더는 `~`로 바꿔 담는다. 예: `file:///home/<이름>/사진.png`는 `file://~/사진.png`, `/media/<이름>/…`은 `/media/~/…`. 복원할 때 새 이름으로 바꾼다.

### `recordLog`

`time`, `step`(`scan`, `select`, `save`), `level`(`error`, `warning`, `info`, `done`), `code`, `params`, `detail`.
문장이 아니라 코드를 담고 화면이 문장으로 바꾼다. `detail`에는 명령이 남긴 원문만 넣고, 홈 폴더 경로는 `~`로 줄인다.
경고의 코드는 앱의 오류 코드와 같고, 나머지는 `SCAN_DONE`(스캔 끝), `ITEMS_SELECTED`(고른 개수), `SAVE_DIR_ON_SYSTEM_DISK`(포맷할 디스크에 저장함), `SAVE_DIR_IN_MEMORY`(끄면 지워지는 곳에 저장함), `SAVE_DIR_UNKNOWN`(포맷할 디스크인지 확인하지 못함)이다.

## 3. 읽기 규칙

1. 32MB보다 크거나, JSON이 아니거나, `format`이 다르면 `BAD_PROFILE`.
2. `schemaVersion`이 앱이 아는 것보다 크면 `NEWER_PROFILE`. 작으면 메모리에서 새 모양으로 바꿔 읽고 원본 파일은 고치지 않는다.
3. 필수 칸이 없거나 종류가 다르면 `BAD_PROFILE`.
4. **모르는 칸**은 무시한다.
5. **모르는 `manager`나 설정 `id`**는 그 항목만 "복원 불가"로 보여 주고 나머지는 계속한다.
6. 이름, 주소, 키의 글자가 규격에 맞지 않으면 손으로 고쳤거나 악의적인 파일일 수 있으므로 파일 전체를 `BAD_PROFILE`로 거절한다. 화면에 보이는 이름에 보이지 않는 문자나 글자 순서를 뒤집는 문자가 있어도 거절한다.
7. `id`가 겹치거나 `repository`가 가리키는 저장소가 없으면 `BAD_PROFILE`. JSON Schema로는 검사할 수 없어 코드로 한다.

규격 검사를 통과해도 도우미는 이름과 주소를 다시 검사한다(아키텍처 4장).

## 4. 버전 규칙

| 바뀌는 것 | `schemaVersion` |
|---|---|
| 선택 칸, `manager` 종류, 설정 ID 추가 | 그대로 |
| 필수 칸 추가, 칸의 이름이나 뜻 변경, 파일을 zip으로 변경 | 1 올림 |

버전을 올릴 때 이전 버전의 규격과 예시 파일은 지우지 않는다. 새 앱이 옛 예시를 읽는 테스트로 하위 호환(NFR-06)을 지킨다.

## 5. 화면 계약(`types.ts`)에서 바뀔 것

지금 화면 타입은 예시 데이터에 맞춰져 있다. 백엔드를 붙이는 작업에서 Rust 구조체와 함께 고친다.

| 타입 | 바꿀 것 |
|---|---|
| `ProgramItem` | `id`를 위 규칙으로. `source`는 BE가 `manager`와 저장소 `kind`로 계산해 보냄 |
| `SettingItem` | `value`는 BE가 원본 값을 보내고 FE가 "어둡게" 같은 문구로 바꿈 |
| `LogEntry` | `message`, `cause`, `action` 문장 대신 `code`, `params`, `detail` |
| `ProfileSummary` | `createdAt`은 날짜가 아니라 시각. 개수는 배열 길이로 계산 |
| `SystemInfo` | `profileFormat: 'v1'` 대신 숫자 `schemaVersion` |

## 6. 확인한 것

- 예시 파일이 규격을 통과한다.
- 옵션처럼 보이는 이름(`--…`), 셸 문자, 줄바꿈으로 저장소 설정을 끼워 넣는 값, 암호가 든 주소, `file://` 주소는 거절되고, 모르는 칸과 모르는 `manager`는 통과한다.
- 실제로 스캔한 패키지, 저장소, 설정으로 만든 프로필이 규격을 통과한다(D-08).
