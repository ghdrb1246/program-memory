#!/usr/bin/env bash
# 가상 머신 안에서 시험 버전을 설치하고, 기록하고, 복원하고, 비교한다. 가상 머신이 아니면 실행하지 않는다.
# 사용법: bash check.sh record [--manual]    새로 설치한 가상 머신 A에서. 끝나면 이 폴더를 통째로 B로 옮긴다
#         bash check.sh restore [--manual]   새로 설치한 가상 머신 B에서
#   --manual   앱은 직접 조작한다. 나머지만 대신 한다
# 시험할 .deb를 이 폴더에 함께 둔다.
set -u

here=$(cd "$(dirname "$0")" && pwd)
cd "$here" || exit 2
what=${1:-} manual=${2:-}
if [[ ! $what =~ ^(record|restore)$ ]] || [[ ! $manual =~ ^(--manual)?$ ]]; then
  sed -n '2,6p' "$0" >&2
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
# 준비가 안 되면 앱을 시험할 수 없다. 앱의 실패와 다르게 3으로 끝낸다.
give_up() {
  echo "준비    $1" | tee -a "$summary"
  exit 3
}

if dpkg-query -W -f='${db:Status-Status}' gnome-shell 2>/dev/null | grep -qx installed; then
  package=program-memory
  [ -n "$manual" ] || { echo "데스크톱은 아직 --manual로만 확인합니다." >&2; exit 2; }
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
  sudo apt-get update -qq || give_up "저장소 목록을 받지 못했습니다"
  check "설치 파일로 설치됨: $(basename "${debs[0]}")" \
    sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -qq -o DPkg::Lock::Timeout=600 "${debs[0]}"
  [ "$failed" = 0 ] || exit 1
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
nothing_to_record() { program-memory-cli --lang ko scan | tee "$screens/fresh-scan.txt" | grep -q '직접 설치한 프로그램이 없습니다'; }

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
    check "화면을 조작해 기록하고 저장함" tui_record "$here"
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
    check "화면을 조작해 복원하고 결과를 저장함" tui_restore "$here" "$profile" "$password"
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
    nothing_left() { tui_preview "$here" "$profile" && keep_screen restore-again && screen | grep -qF "설치할 것이 없습니다"; }
    check "다시 열면 설치할 것이 없음" nothing_left
  fi
}

say "$what 시작: $(. /etc/os-release; echo "$PRETTY_NAME")"
case $what in
  record) record ;;
  restore) restore ;;
esac
echo
echo "===== 결과 ($what) ====="
cat "$summary"
tar -C "$here" -czf "$HOME/check-$what.tar.gz" --exclude='*.deb' .
echo "결과 묶음: $HOME/check-$what.tar.gz"
exit "$failed"
