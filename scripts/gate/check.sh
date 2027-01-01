#!/usr/bin/env bash
# 가상 머신 안에서 시험 버전을 설치하고, 기록하고, 복원하고, 비교한다. 가상 머신이 아니면 실행하지 않는다.
# 사용법: bash check.sh record [--manual]    새로 설치한 가상 머신 A에서. 끝나면 이 폴더를 통째로 B로 옮긴다
#         bash check.sh restore [--manual]   새로 설치한 가상 머신 B에서
#   --manual   앱은 직접 조작한다. 나머지만 대신 한다
# 시험할 .deb를 이 폴더에 함께 둔다. 데스크톱에서는 이 폴더를 USB에 두고 거기서 실행한다.
set -u

here=$(cd "$(dirname "$0")" && pwd)
cd "$here" || exit 2
what=${1:-} manual=${2:-}
if [[ ! $what =~ ^(record|restore)$ ]] || [[ ! $manual =~ ^(--manual)?$ ]]; then
  sed -n '2,7p' "$0" >&2
  exit 2
fi
if ! systemd-detect-virt --quiet --vm; then
  echo "가상 머신이 아니라서 멈춥니다. 이 스크립트는 프로그램을 실제로 설치합니다." >&2
  exit 2
fi
[ "$(id -u)" != 0 ] || { echo "sudo 없이 실행하세요." >&2; exit 2; }

# shellcheck source=scripts/gate/tui.sh
. "$here/tui.sh"

screens=$here/result/screens-$what
summary=$here/result/$what.txt
[ ! -e "$summary" ] || { echo "$summary 이(가) 이미 있습니다. 새로 설치한 가상 머신에서 새 폴더로 시작하세요." >&2; exit 2; }
mkdir -p "$screens"
: >"$summary"
failed=0
say() { echo "== $(date +%T) $*"; }
pass() { echo "통과    $1" | tee -a "$summary"; }
fail() { echo "실패    $1" | tee -a "$summary"; failed=1; }
# 이름, 명령: 끝난 결과를 적는다
check() {
  local name=$1
  shift
  if "$@"; then pass "$name"; else fail "$name"; fi
}
pack() {
  tar -C "$here" -czf "$HOME/check-$what.tar.gz" --exclude='*.deb' .
  echo "결과 묶음: $HOME/check-$what.tar.gz"
}
# 준비가 안 되면 앱을 시험할 수 없다. 앱의 실패와 다르게 3으로 끝낸다.
give_up() {
  echo "준비    $1" | tee -a "$summary"
  pack
  exit 3
}

if dpkg-query -W -f='${db:Status-Status}' gnome-shell 2>/dev/null | grep -qx installed; then
  package=program-memory
  # 로그인한 화면에 창을 띄운다. 화면의 글자를 읽으려면 접근성 기능이 켜져 있어야 한다.
  export XDG_RUNTIME_DIR=${XDG_RUNTIME_DIR:-/run/user/$(id -u)}
  export DBUS_SESSION_BUS_ADDRESS=${DBUS_SESSION_BUS_ADDRESS:-unix:path=$XDG_RUNTIME_DIR/bus}
  # Ubuntu가 바꿔 둔 기본값(배경 등)은 이 이름이 있어야 읽힌다.
  export XDG_CURRENT_DESKTOP=${XDG_CURRENT_DESKTOP:-ubuntu:GNOME}
  gsettings set org.gnome.desktop.interface toolkit-accessibility true
else
  package=program-memory-cli
fi
debs=("$here/$package"_*.deb)
{ [ ${#debs[@]} = 1 ] && [ -f "${debs[0]}" ]; } || give_up "$package .deb가 이 폴더에 하나만 있어야 합니다"

# 암호는 처음에 한 번 받아 준비에 쓰고, 앱이 물으면 대신 넣는다. 어디에도 적지 않는다.
password=${CHECK_PASSWORD:-}
unset CHECK_PASSWORD
[ -n "$password" ] || { read -rsp "$(id -un)의 암호: " password; echo; }
sudo -k
sudo -S -p '' -v <<<"$password" 2>/dev/null || give_up "관리자 암호가 맞지 않습니다"
while sleep 50; do sudo -n -v 2>/dev/null || exit; done &
trap 'kill $! 2>/dev/null; tui_close' EXIT

# 켠 직후에는 Ubuntu가 스스로 업데이트하느라 apt를 잠근다.
apt_is_free() { ! systemctl is-active apt-daily.service apt-daily-upgrade.service | grep -q activating; }
wait_for_apt() { for _ in $(seq 180); do apt_is_free && return; sleep 5; done; }

install_app() {
  wait_for_apt
  sudo snap wait system seed.loaded
  sudo apt-get update -qq || give_up "저장소 목록을 받지 못했습니다"
  # shellcheck disable=SC2024  # 로그는 내 권한으로 쓴다
  if sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -o DPkg::Lock::Timeout=600 "${debs[0]}" >"$screens/install.log" 2>&1; then
    pass "설치 파일로 설치됨: $(basename "${debs[0]}")"
  else
    fail "설치 파일로 설치됨: $(basename "${debs[0]}")"
    tail -5 "$screens/install.log"
    pack
    exit 1
  fi
}
by_hand() {
  echo
  read -rp ">> $1 끝나면 Enter를 누르세요. "
}
one_file() {
  local found
  found=$(find "$here" -path "$here/result/old" -prune -o -name "$1" -print)
  [ "$(grep -c . <<<"$found")" = 1 ] || { echo "$1 파일이 하나만 있어야 합니다: ${found:-없음}" >&2; return 1; }
  echo "$found"
}
has_desktop() { [ "$package" = program-memory ]; }
app_record() {
  if has_desktop; then python3 gui.py record "$here" "$screens"; else tui_record "$here"; fi
}
# 암호를 물은 횟수를 asked에 남긴다: 프로필
app_restore() {
  asked=0
  has_desktop || { tui_restore "$here" "$1" "$password"; return; }
  local said code=0
  said=$(python3 gui.py restore "$(basename "$1")" "$here" "$screens" <<<"$password") || code=1
  echo "$said"
  asked=$(sed -n 's/^암호 창 \([0-9]*\)번$/\1/p' <<<"$said")
  return "$code"
}
app_has_nothing_left() {
  if has_desktop; then
    python3 gui.py again "$(basename "$1")" "$screens"
  else
    tui_preview "$here" "$1" && keep_screen restore-again && screen | grep -qF "설치할 것이 없습니다"
  fi
}
# 서버를 설치할 때 고른 OpenSSH는 사용자가 고른 것이라 나와도 된다 (docs/sprint12-plan.md).
nothing_to_record() {
  local scan=$screens/fresh-scan.txt
  program-memory-cli --lang ko scan >"$scan" 2>&1
  grep -q '직접 설치한 프로그램이 없습니다' "$scan" && return
  grep -q '직접 설치한 프로그램 1개' "$scan" && grep -q '^ *openssh-server ' "$scan" && return
  # 한국어로 설치한 데스크톱에서는 설치 프로그램이 더한 언어 패키지가 섞인다. 알려진 문제라 따로 알린다 (D-94).
  local rest
  rest=$(grep '^  ' "$scan" | grep -vE '^  (fonts-noto-cjk-extra|gnome-user-docs-ko|hunspell-ko|ibus-hangul) |^  입력기$' || true)
  if [ -z "$rest" ]; then
    echo "참고    막 설치한 한국어 데스크톱에서 언어 패키지가 기록됨 (D-94)" | tee -a "$summary"
    return
  fi
  cat "$scan"
  return 1
}

record() {
  say "아무것도 설치하지 않은 상태 적기"
  bash snapshot.sh a-base || give_up "상태를 적지 못했습니다"
  say "앱 설치"
  install_app
  check "막 설치한 PC에서는 기록할 것이 없음" nothing_to_record
  say "시험용 프로그램 설치 (몇 분 걸립니다)"
  wait_for_apt
  bash prepare.sh >"$here/result/prepare.log" 2>&1 || { tail -20 "$here/result/prepare.log"; give_up "시험용 프로그램을 설치하지 못했습니다"; }
  bash snapshot.sh a || give_up "상태를 적지 못했습니다"
  say "기록하기"
  if [ -n "$manual" ]; then
    by_hand "앱에서 모두 고른 채로 기록하고 $here 에 저장하세요."
  else
    check "화면을 조작해 기록하고 저장함" app_record
  fi
  local profile
  profile=$(one_file '*.pcprofile') || { fail "프로필이 만들어짐"; return; }
  check "프로필에 비밀 값이 없음" bash secrets.sh "$profile"
}

restore() {
  local profile result
  profile=$(one_file '*.pcprofile') || give_up "가상 머신 A에서 만든 폴더를 그대로 옮겨야 합니다"
  say "앱 설치"
  install_app
  bash snapshot.sh b-before || give_up "상태를 적지 못했습니다"
  say "복원하기 (몇 분 걸립니다)"
  if [ -n "$manual" ]; then
    by_hand "앱에서 $(basename "$profile")(으)로 모두 복원하고, 결과를 $here 에 저장하세요."
  else
    check "화면을 조작해 복원하고 결과를 저장함" app_restore "$profile"
    check "관리자 암호를 한 번만 물음 (${asked}번)" [ "$asked" = 1 ]
  fi
  bash snapshot.sh b-after || give_up "상태를 적지 못했습니다"
  if result=$(one_file 'program-memory-*.txt'); then
    bash compare.sh a b-before b-after "$result" | tee "$here/result/compare.txt"
    [ "${PIPESTATUS[0]}" = 0 ] || failed=1
    grep -E '^(통과|실패|건너뜀|  )' "$here/result/compare.txt" >>"$summary"
    check "결과 파일에 비밀 값이 없음" bash secrets.sh "$result"
    no_failures() { ! grep -qE '실패 [1-9]' <(sed -n '/^\[결과\]/,/^\[로그\]/p' "$result"); }
    check "앱의 결과에 실패가 없음" no_failures
  else
    fail "결과 파일이 만들어짐"
  fi
  if [ -z "$manual" ]; then
    say "다시 열기"
    check "다시 열면 할 일이 없음" app_has_nothing_left "$profile"
  fi
}

say "$what 시작: $(. /etc/os-release; echo "$PRETTY_NAME")"
case $what in
  record) record ;;
  restore) restore ;;
esac
echo
# 실패하면 까닭을 찾을 때 쓸 것도 남긴다.
if [ "$failed" != 0 ]; then
  {
    diff result/a/settings.txt result/b-after/settings.txt
    loginctl list-sessions --no-pager
    journalctl -b -p warning --no-pager -n 300
    journalctl -b --user --no-pager -n 300
  } >"$here/result/debug-$what.txt" 2>&1
fi
echo "===== 결과 ($what) ====="
cat "$summary"
pack
exit "$failed"
