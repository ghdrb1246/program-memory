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
begin() { tui 'tui_preview "$dir" "$profile" && tui_start && tui_until "설치하는 중" "$password" 300'; }
# 결국 모두 복원됐는지: 설명
finish() {
  expect "$1" in_vm "$vm" "cd gate && bash snapshot.sh b-after >/dev/null && bash compare.sh a b-before b-after"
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
# 통신선을 뽑은 것처럼 밖으로 나가는 길을 없앤다. ssh로 들어온 길은 남는다.
as_root "sh -c 'ip route del default; ip route add unreachable 10.0.2.3'"
expect "인터넷이 끊기면 멈추지 않고 실패로 남김" \
  tui 'tui_until "4/4 결과" "$password" 900 && keep_screen offline && screen | grep "실패 [1-9]"'
as_root "sh -c 'ip route del unreachable 10.0.2.3; ip route add default via 10.0.2.2'"
tui 'press r; sleep 3; tui_until "4/4 결과" "$password" && tui_save_result' || true
finish "인터넷을 다시 연결하고 다시 시도해 모두 복원함"

fresh hangup
begin || true
sleep 5
tui 'tui_close'
for _ in $(seq 180); do in_vm "$vm" "pgrep -f 'program-memory-(cli|helper)'" >/dev/null || break; sleep 5; done
finish "복원하다가 접속이 끊겨도 끝까지 복원함"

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
