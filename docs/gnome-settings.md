# GNOME 설정 목록 (화이트리스트)

작성: 2026-12-23 · 작업 ID: D-02 · 범위: MVP(Ubuntu)

기록하고 복원할 GNOME 설정과 그 키를 정한다. 앱은 이 목록에 있는 키만 읽고 바꾼다. 코드 구현은 포함하지 않는다.
근거: [앱 아키텍처](architecture.md), 기획서 FR-03, FR-08, NFR-08.

목록의 원본은 데이터 파일 [`src-tauri/data/settings/ubuntu-gnome.json`](../src-tauri/data/settings/ubuntu-gnome.json)이고, 이 문서는 고른 이유와 규칙을 설명한다.

## 1. 목록 (15개)

기획서의 10개를 모두 넣고, 승인된 화면에 있던 5개를 더했다. 항목을 더해도 코드가 늘지 않고, 화면에서 본 항목이 실제 앱에서 사라지지 않는다.

| 설정 ID | 화면 이름 | 바꾸는 키 | 출처 |
|---|---|---|---|
| `appearance.darkMode` | 다크 모드와 강조 색 | `color-scheme`, `gtk-theme`, `icon-theme`, `accent-color` | 기획서 |
| `appearance.background` | 배경 화면 | `picture-uri`, `picture-uri-dark`, `picture-options` | 기획서 |
| `dock.position` | Dock 위치 | `dock-position` | 기획서 |
| `dock.iconSize` | Dock 아이콘 크기 | `dash-max-icon-size` | 기획서 |
| `mouse.speed` | 마우스 속도 | `speed` | 기획서 |
| `touchpad.speed` | 터치패드 속도 | `speed` | 기획서 |
| `keyboard.repeat` | 키 반복 | `repeat`, `delay`, `repeat-interval` | 기획서 |
| `input.sources` | 입력기 | `sources` | 기획서 |
| `display.nightLight` | 야간 조명 | `night-light-enabled`, 색온도, 예약 시간 | 기획서 |
| `files.showHidden` | 숨김 파일 보기 | `show-hidden` | 기획서 |
| `appearance.textScale` | 글꼴 크기 배율 | `text-scaling-factor` | 화면 |
| `topBar.weekday` | 시계에 요일 표시 | `clock-show-weekday` | 화면 |
| `topBar.batteryPercent` | 배터리 잔량 % 표시 | `show-battery-percentage` | 화면 |
| `desktop.hotCorner` | 핫 코너 | `enable-hot-corners` | 화면 |
| `dock.favorites` | 즐겨찾기 앱 | `favorite-apps` | 화면 |

## 2. 조심할 항목

| 항목 | 알아낸 것 | 정한 것 |
|---|---|---|
| 다크 모드 | Ubuntu 24.04는 강조 색을 테마 이름(`Yaru-blue-dark`)으로 나타낸다. 26.04에는 `accent-color` 키가 따로 있다 | 네 키를 한 항목으로 묶는다. `accent-color`는 없으면 건너뛰는 선택 키 |
| 숨김 파일 | 흔히 알려진 `org.gnome.nautilus.preferences show-hidden-files`는 24.04에서 **쓰이지 않는다**(키 설명에 "deprecated and ignored") | `org.gtk.gtk4.Settings.FileChooser show-hidden`을 쓴다 |
| 배경 화면 | 값은 사진이 아니라 파일 주소다. 직접 고른 사진은 포맷하면 지워진다 | 사진은 프로필에 담지 않는다(개인 파일은 범위 밖). `/usr/share/backgrounds/` 밖의 파일이면 기록할 때 기본으로 체크를 풀고 안내한다. 복원할 때 파일이 없으면 "복원 불가" |
| 입력기 | `ibus-hangul`은 24.04 기본 이미지에 없다. 없으면 한글 입력기를 지정해도 동작하지 않는다 | `ibus`의 `hangul`을 쓰는데 패키지가 없고 복원 목록에도 없으면 "복원 불가"로 알리고 이유를 보여 준다 |
| 즐겨찾기 앱 | 앱이 먼저 있어야 한다 | 설정은 설치 뒤에 바꾼다(아키텍처 6장). 설치되지 않은 앱은 목록에서 빼고 적용한다 |

## 3. 데이터 파일 형식

```json
{ "id": "dock.iconSize", "label": "Dock 아이콘 크기",
  "keys": [ { "field": "size", "schema": "org.gnome.shell.extensions.dash-to-dock",
              "key": "dash-max-icon-size", "type": "i", "min": 8, "max": 128 } ] }
```

| 칸 | 내용 |
|---|---|
| `id` | 프로필에 적히는 이름. **한번 배포하면 바꾸지 않는다** |
| `field` | 프로필 `values` 안의 칸 이름 |
| `schema`, `key` | gsettings 위치. 프로필에는 적지 않는다 |
| `type` | GVariant 종류: `b`, `i`, `u`, `d`, `s`, `as`, `a(ss)` |
| `enum`, `min`, `max`, `pattern` | 받아들일 값. 배열은 원소마다 검사한다 |
| `optional` | 이 OS 버전에 없어도 되는 키 |
| `localFile` | 파일 주소. 복원할 때 파일이 있는지 확인한다 |
| `desktopFiles` | 앱 목록. 복원할 때 설치되지 않은 앱은 뺀다 |

새 설정은 이 파일에 항목을 더하고 5장의 방법으로 확인한다. 특별한 처리가 필요 없으면 코드를 고치지 않는다.

## 4. 읽기와 쓰기 규칙

1. **읽기**: `gsettings get <스키마> <키>`. 필수 키가 하나라도 없으면 그 항목은 목록에서 빼고 로그에 남긴다.
2. **기본 선택**: 값이 Ubuntu 기본값과 다른 항목만 체크해 둔다. 기본값은 같은 명령을 `GSETTINGS_BACKEND=memory`로 실행하면 나온다. 기본값과 같은 항목도 목록에는 보인다.
3. **쓰기 전 검사**: 종류와 받아들일 값을 확인한다. 맞지 않으면 그 항목만 실패로 남긴다.
4. **쓰기**: 항목의 키를 모두 백업한 뒤 `gsettings set`으로 하나씩 쓴다. 중간에 실패하면 그 항목의 키를 백업 값으로 돌린다.
5. **확인**: 다시 읽어 비교한다. 소수는 `1.1`이 `1.1000000000000001`로 읽히므로 오차를 두고 비교한다.
6. 관리자 권한 도우미가 아니라 앱 본체가 로그인한 사용자로 실행한다.

## 5. 확인한 것

Ubuntu 24.04.4 데스크톱 설치 이미지와 26.04 패키지의 gsettings 스키마로, 모든 키의 존재, 기본값, 쓰고 다시 읽은 값을 확인했다.

| | 24.04 (GNOME 46) | 26.04 (GNOME 50) |
|---|---|---|
| 키 | 26개 중 25개 있음. `accent-color`만 없음(선택 키) | 26개 모두 있음 |
| 쓰고 다시 읽기 | 25개 모두 같음 | 26개 모두 같음 |

값을 저장하는 것까지만 확인했다. **화면이 실제로 바뀌는지는 GNOME이 도는 가상 머신(T-01)에서 확인해야 한다.**

예시 데이터(`mockData.ts`)는 핫 코너의 기본값을 "켬"으로 두었지만 실제 Ubuntu 기본값은 "끔"이다. 예시 데이터는 백엔드를 붙일 때(D-07) 함께 고친다.
