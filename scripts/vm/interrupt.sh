#!/usr/bin/env bash
# 복원하는 도중에 끊긴 상황을 서버에서 만들고, 그 뒤에 모두 복원되는지 본다. 고친 프로필과 예전 프로필도 열어 본다.
# 사용법: interrupt.sh <image.sh 폴더> <.deb를 넣은 gate 폴더> <결과 폴더>
# 끝난 값은 run.sh와 같다.
# shellcheck disable=SC2016  # 작은따옴표 안은 가상 머신에서 풀린다
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)

[ $# = 3 ] || { sed -n '2,4p' "$0" >&2; exit 2; }
mkdir -p "$3"
image=$(realpath "$1") gate=$(realpath "$2") out=$(realpath "$3")
# shellcheck source=scripts/vm/vm.sh
. "$here/vm.sh"

# 설명, 명령
expect() {
  local what=$1
  shift
  if "$@"; then echo "통과    $what"; else echo "실패    $what"; fi | tee -a "$out/summary.txt"
}
# 가상 머신 안에서 tui.sh의 함수를 쓴다. 앱은 tmux에서 돌므로 ssh를 끊어도 남는다.
tui() {
  in_vm "$vm" "cd gate && mkdir -p result/screens-$name && screens=result/screens-$name && asked=0 && . ./tui.sh
    password=$(cat "$vm/password") dir=\$HOME/gate profile=\$HOME/gate/$profile
    $1"
}
# 앱만 설치한 새 가상 머신: 이름
fresh() {
  name=$1
  say "== $name"
  start_vm "$name" "$image"
  in_vm "$vm" "tar -x" <"$work/gate.tar"
  as_root "snap wait system seed.loaded" || true
  as_root "sh -c 'apt-get update -qq && apt-get install -y -qq -o DPkg::Lock::Timeout=600 ./gate/program-memory-cli_*.deb'" \
    >"$out/$name-install.log" 2>&1 || not_ready "$name: 앱을 설치하지 못했습니다"
  in_vm "$vm" "cd gate && bash snapshot.sh b-before && sync" >/dev/null
}
link() { echo "set_link net0 $1" | socat - "UNIX-CONNECT:$vm/monitor" >/dev/null; }
begin() { tui 'tui_preview "$dir" "$profile" && tui_start && tui_until "설치하는 중" "$password" 300'; }
# 빠진 것 없이 모두 복원됐는지: 설명
all_restored() {
  in_vm "$vm" "cd gate && bash snapshot.sh b-after >/dev/null && bash compare.sh a b-before b-after" | tee "$out/$name-compare.txt"
  grep -q '복원율 100%' "$out/$name-compare.txt" && ! grep -q '^실패' "$out/$name-compare.txt" && return
  # 저장소에서 막혔을 때 까닭을 찾을 수 있게 남긴다.
  in_vm "$vm" "ls -l /etc/apt/sources.list.d; ls -l /var/lib/apt/lists | grep -v ubuntu.com; apt-cache policy nodejs; dpkg --audit" \
    2>&1 | tee "$out/debug-$name.txt"
  return 1
}
# D-95: 전원이 꺼질 때 apt의 저장소 목록이 빈 파일로 남아, 그 저장소의 nodejs만 빠진다.
# 까닭까지 똑같을 때만 알려진 문제로 친다. 앱을 고치면(PR 86) 이 함수와 부르는 곳을 지운다.
only_d95() {
  ! grep -q '^실패' "$out/$name-compare.txt" &&
    [ "$(grep -A99 '복원율' "$out/$name-compare.txt" | grep -E '^ +(apt|snap|flatpak) ' | xargs)" = "apt nodejs" ] &&
    in_vm "$vm" "find /var/lib/apt/lists -name '*nodesource*_Packages' -empty | grep -q ."
}
finish() {
  if [ "$name" = power ]; then
    if all_restored; then
      echo "통과    $1"
    elif only_d95; then
      echo "참고    전원이 꺼진 뒤 다시 복원하면 저장소의 nodejs가 빠짐 (D-95)"
    else
      echo "실패    $1"
    fi | tee -a "$out/summary.txt"
  else
    expect "$1" all_restored
  fi
  in_vm "$vm" "tar -c -C gate/result screens-$name" | tar -x -C "$out" || true
  stop_vm
}

start_vm a "$image"
tar -C "$gate/.." -c "$(basename "$gate")" | in_vm "$vm" "tar -x"
check a record
in_vm "$vm" "tar -c gate" >"$work/gate.tar"
profile=$(in_vm "$vm" "cd gate && ls *.pcprofile")
stop_vm

fresh stop
# 글자 하나만 바꾼다. 복원할 것은 같다.
in_vm "$vm" "cd gate && sed 's/\"nginx\"/\"nginy\"/' $profile >edited.pcprofile"
expect "고친 프로필을 열면 바뀌었다고 알림" \
  tui 'tui_preview "$dir" "$dir/edited.pcprofile" && keep_screen edited && screen | grep -F "프로필의 내용이 바뀌었습니다"'
expect "고치지 않은 프로필에서는 알리지 않음" \
  tui 'tui_preview "$dir" "$profile" && ! screen | grep -F "프로필의 내용이 바뀌었습니다"'
in_vm "$vm" "cat >gate/old.pcprofile" <"$here/../../schemas/examples/profile-v1.pcprofile"
expect "예전 버전에서 만든 프로필이 열림" tui 'tui_preview "$dir" "$dir/old.pcprofile" && keep_screen old'

begin || true
expect "복원하다가 멈추면 남은 것을 하지 않음으로 보여 줌" \
  tui 'press q Right Enter; tui_until "4/4 결과" "$password" 900 && keep_screen stopped && screen | grep "하지 않음 [1-9]"'
tui 'press r; sleep 3; tui_until "4/4 결과" "$password" && tui_save_result' || true
finish "멈춘 뒤 다시 시도해 모두 복원함"

fresh offline
begin || true
# 통신선을 뽑는다. ssh도 이 선을 쓰므로 다시 꽂은 뒤에 화면을 본다.
link off
sleep 120
link on
# 주소를 다시 받을 때까지 몇 초 걸린다.
sleep 10
wait_vm offline
expect "인터넷이 끊기면 그 프로그램은 실패로 남기고 계속함" \
  tui 'tui_until "4/4 결과" "$password" 900 && keep_screen offline && screen | grep "실패 [1-9]"'
tui 'press r; sleep 3; tui_until "4/4 결과" "$password" && tui_save_result' || true
finish "인터넷을 다시 연결하고 다시 시도해 모두 복원함"

fresh hangup
begin || true
sleep 5
tui 'tui_close'
for _ in $(seq 180); do in_vm "$vm" "pgrep -f 'program-memory-(cli|helper)'" >/dev/null || break; sleep 5; done
expect "접속이 끊기면 하던 것만 마치고 멈춤" in_vm "$vm" "! pgrep -f 'program-memory-(cli|helper)' && test -z \"\$(dpkg --audit)\""
tui 'tui_restore "$dir" "$profile" "$password"' || true
finish "접속이 끊긴 뒤 다시 하면 모두 복원함"

fresh power
begin || true
sleep 8
echo system_reset | socat - "UNIX-CONNECT:$vm/monitor" >/dev/null
sleep 10
wait_vm power
tui 'tui_restore "$dir" "$profile" "$password"' || true
finish "복원하다가 전원이 꺼져도, 켜서 다시 하면 모두 복원함"

! grep -q '^실패' "$out/summary.txt" || failed=1
exit "$failed"
