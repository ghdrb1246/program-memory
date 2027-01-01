#!/usr/bin/env bash
# 새로 설치한 가상 머신 A에서 기록하고 B에서 복원한다. 가상 머신 안에서는 scripts/gate/check.sh가 돈다.
# 사용법: run.sh <A의 image.sh 폴더> <B의 image.sh 폴더> <.deb를 넣은 gate 폴더> <결과 폴더>
# 끝난 값: 0 통과, 1 앱이 통과하지 못함, 3 준비 과정이 실패함
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
# shellcheck source=scripts/vm/lib.sh
. "$here/lib.sh"

[ $# = 4 ] || { sed -n '2,4p' "$0" >&2; exit 2; }
mkdir -p "$4"
image_a=$(realpath "$1") image_b=$(realpath "$2") gate=$(realpath "$3") out=$(realpath "$4")
work=$(mktemp -d)
vm_pid=''
trap '[ -z "$vm_pid" ] || kill "$vm_pid" 2>/dev/null; rm -rf "$work"' EXIT

not_ready() { echo "준비    $*" | tee -a "$out/summary.txt"; exit 3; }

# 원본 디스크는 그대로 두고, 바뀐 것만 따로 쓴다: 이름 image.sh폴더
start_vm() {
  vm=$work/$1
  mkdir "$vm"
  cp "$2/key" "$2/password" "$vm/"
  echo 2222 >"$vm/port"
  qemu-img create -q -f qcow2 -b "$2/disk.qcow2" -F qcow2 "$vm/disk.qcow2"
  qemu-system-x86_64 "${QEMU[@]}" -name "$1" -drive "file=$vm/disk.qcow2,if=virtio,cache=unsafe" \
    -nic user,model=virtio-net-pci,hostfwd=tcp:127.0.0.1:2222-:22 \
    -monitor "unix:$vm/monitor,server,nowait" -serial "file:$out/$1-boot.log" &
  vm_pid=$!
  wait_vm "$1"
}
wait_vm() {
  for _ in $(seq 60); do
    in_vm "$vm" true && { say "$1: 켜짐"; return; }
    kill -0 "$vm_pid" 2>/dev/null || break
    sleep 5
  done
  screenshot "$vm/monitor" "$out/$1-stuck.ppm"
  not_ready "가상 머신 $1에 들어가지 못했습니다"
}
stop_vm() {
  kill "$vm_pid"
  wait "$vm_pid" 2>/dev/null || true
  vm_pid=''
  rm -rf "$vm"
}
# check.sh를 사람이 쓰는 것과 같은 터미널에서 돌린다: 이름 record|restore
check() {
  local code=0
  in_vm "$vm" -tt "CHECK_PASSWORD=$(cat "$vm/password") TERM=xterm-256color bash gate/check.sh $2" 2>&1 |
    tr -d '\r' | tee "$out/$2.log" || code=${PIPESTATUS[0]}
  mkdir -p "$out/$2"
  in_vm "$vm" "cat check-$2.tar.gz" | tar -C "$out/$2" -xz || true
  cat "$out/$2/result/$2.txt" >>"$out/summary.txt" 2>/dev/null || true
  [ "$code" = 0 ] || [ "$code" = 1 ] || exit 3
  [ "$code" = 0 ] || failed=1
}

: >"$out/summary.txt"
failed=0

start_vm a "$image_a"
tar -C "$gate/.." -c "$(basename "$gate")" | in_vm "$vm" "tar -x"
check a record
in_vm "$vm" "tar -c gate" >"$work/gate.tar"
stop_vm

start_vm b "$image_b"
in_vm "$vm" "tar -x" <"$work/gate.tar"
check b restore
say "b: 다시 시작"
in_vm "$vm" "echo '$(cat "$vm/password")' | sudo -S -p '' systemctl reboot" || true
sleep 15
wait_vm b
if in_vm "$vm" "echo '$(cat "$vm/password")' | sudo -S -p '' apt-get update -qq"; then
  echo "통과    다시 시작한 뒤 로그인되고 apt update가 됨"
else
  echo "실패    다시 시작한 뒤 apt update가 됨"
  failed=1
fi | tee -a "$out/summary.txt"
! grep -q '^실패' "$out/summary.txt" || failed=1
stop_vm
exit $failed
