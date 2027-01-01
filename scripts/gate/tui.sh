# shellcheck shell=bash
# 서버의 터미널 화면을 사람처럼 조작한다. tmux 안에서 앱을 켜고, 글쇠를 누르고, 화면의 글자를 읽는다.
# check.sh가 불러 쓰고, screens(화면을 남길 폴더)를 정해 준다. 화면의 문구는 src-tauri/crates/cli/shots/와 같다.

T=(tmux -L program-memory-check)

screen() { "${T[@]}" capture-pane -p; }
press() {
  for key in "$@"; do
    "${T[@]}" send-keys "$key"
    sleep 0.3
  done
}
type_text() { "${T[@]}" send-keys -l "$1"; sleep 0.3; }
# 화면을 결과에 남긴다: 이름
# shellcheck disable=SC2154
keep_screen() { screen >"$screens/$1.txt"; }
# 글자가 나올 때까지 기다린다: 글자 [초]
wait_for() {
  for _ in $(seq $((${2:-60} * 2))); do
    screen | grep -qF -e "$1" && return
    sleep 0.5
  done
  keep_screen "stuck"
  echo "화면에 \"$1\"이(가) 나오지 않았습니다. 마지막 화면:" >&2
  screen >&2
  return 1
}

tui_open() {
  tui_close
  LC_ALL=C.UTF-8 "${T[@]}" -f /dev/null new-session -d -x 110 -y 40 -c "$1" \
    "program-memory-cli --lang ko; echo '앱이 끝남'; sleep 60"
  wait_for "무엇을 할까요?"
}
tui_close() { "${T[@]}" kill-server 2>/dev/null || true; }

# 모두 고른 채로 저장한다: 폴더
tui_record() {
  tui_open "$1" || return
  press Enter
  wait_for "항목 선택" 120 || return
  keep_screen record-select
  press Enter
  wait_for "어디에 저장할까요?" || return
  for _ in $(seq 10); do press Down; done
  press Enter
  type_text "$1"
  press Enter
  sleep 1
  # 포맷할 디스크라는 경고
  if screen | grep -qF "그래도 여기에 저장"; then press Right Enter; fi
  wait_for "저장했습니다" || return
  keep_screen record-saved
  press q
  wait_for "앱이 끝남" || return
  tui_close
}

# 미리보기까지 연다: 폴더 프로필
tui_preview() {
  tui_open "$1" || return
  press Down Enter
  wait_for "어떤 프로필로 복원할까요?" || return
  sleep 2
  for _ in $(seq 10); do press Down; done
  press Enter
  type_text "$2"
  press Enter
  wait_for "2/4 미리보기" 120
}

# 미리보기에서 모두 고른 채로 시작한다
tui_start() {
  keep_screen restore-preview
  press Enter
  wait_for "시작하기" || return
  keep_screen restore-ask
  press Right Enter
}
# 글자가 나올 때까지 기다리면서 관리자 암호를 물으면 넣는다: 글자 암호 [초]. 물은 횟수를 asked에 더한다.
tui_until() {
  local waited=0
  until screen | grep -qF -e "$1"; do
    if screen | grep -v '^$' | tail -1 | grep -q '^\[sudo'; then
      asked=$((asked + 1))
      [ $asked -le 3 ] || { echo "암호를 계속 묻습니다" >&2; return 1; }
      type_text "$2"
      press Enter
      sleep 3
    fi
    sleep 1
    waited=$((waited + 1))
    # 프로그램을 내려받는 시간이 들어 넉넉히 기다린다.
    [ $waited -lt "${3:-2400}" ] || { wait_for "$1" 1; return; }
  done
}
# 결과를 지금 폴더에 저장하고 닫는다
tui_save_result() {
  keep_screen restore-result
  press s
  wait_for "저장했습니다" || return
  press q
  wait_for "앱이 끝남" || return
  tui_close
}

# 모두 복원하고 결과를 저장한다: 폴더 프로필 암호
tui_restore() {
  asked=0
  tui_preview "$1" "$2" && tui_start && tui_until "4/4 결과" "$3" && tui_save_result
}
