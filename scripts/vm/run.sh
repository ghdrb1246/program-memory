#!/usr/bin/env bash
# 새로 설치한 가상 머신 A에서 기록하고 B에서 복원한다. 가상 머신 안에서는 scripts/gate/check.sh가 돈다.
# 사용법: run.sh <A의 image.sh 폴더> <B의 image.sh 폴더> <.deb를 넣은 gate 폴더> <결과 폴더>
# 데스크톱이면 gate 폴더를 가상 USB에 넣어 꽂고, 서버면 ssh로 옮긴다.
# 끝난 값: 0 통과, 1 앱이 통과하지 못함, 3 준비 과정이 실패함
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
# shellcheck source=scripts/vm/lib.sh
. "$here/lib.sh"

[ $# = 4 ] || { sed -n '2,5p' "$0" >&2; exit 2; }
mkdir -p "$4"
image_a=$(realpath "$1") image_b=$(realpath "$2") gate=$(realpath "$3") out=$(realpath "$4")
work=$(mktemp -d)
USB_NAME=PMUSB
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
  local usb=()
  # shellcheck disable=SC2054  # 쉼표는 QEMU의 문법
  [ ! -e "$work/usb.img" ] || usb=(-device qemu-xhci -drive "if=none,id=usb,format=raw,file=$work/usb.img"
    -device usb-storage,drive=usb,removable=on)
  qemu-system-x86_64 "${QEMU[@]}" "${usb[@]}" -name "$1" -drive "file=$vm/disk.qcow2,if=virtio,cache=unsafe" \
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
as_root() { in_vm "$vm" "echo '$(cat "$vm/password")' | sudo -S -p '' $1"; }
# 사람이 로그인해 둔 것처럼 바탕 화면까지 띄운다.
log_in() {
  in_vm "$vm" "mkdir -p .config; echo yes >.config/gnome-initial-setup-done
    gsettings set org.gnome.desktop.session idle-delay 0
    gsettings set org.gnome.desktop.interface toolkit-accessibility true"
  # ssh는 확인하려고 더한 것이라, 사용자가 설치한 것으로 치지 않는다.
  as_root "apt-mark auto openssh-server" >/dev/null
  as_root "sed -i 's/^\[daemon\]/&\nAutomaticLoginEnable=true\nAutomaticLogin=$VM_USER/' /etc/gdm3/custom.conf"
  restart_vm "$1"
  for _ in $(seq 60); do
    in_vm "$vm" "ls -d /media/$VM_USER/*/gate" >/dev/null 2>&1 && return
    sleep 3
  done
  screenshot "$vm/monitor" "$out/$1-stuck.ppm"
  not_ready "$1: 바탕 화면이나 USB가 나타나지 않습니다"
}
restart_vm() {
  as_root "systemctl reboot" || true
  sleep 15
  wait_vm "$1"
}
stop_vm() {
  # USB에 쓴 것이 남게 정상으로 끈다.
  as_root "systemctl poweroff" || true
  for _ in $(seq 60); do kill -0 "$vm_pid" 2>/dev/null || break; sleep 1; done
  kill "$vm_pid" 2>/dev/null || true
  wait "$vm_pid" 2>/dev/null || true
  vm_pid=''
  rm -rf "$vm"
}
# check.sh를 사람이 쓰는 것과 같은 터미널에서 돌린다: 이름 record|restore
check() {
  local code=0 folder=gate
  [ ! -e "$work/usb.img" ] || folder="/media/$VM_USER/$USB_NAME/gate"
  in_vm "$vm" -tt "CHECK_PASSWORD=$(cat "$vm/password") TERM=xterm-256color bash $folder/check.sh $2" 2>&1 |
    tr -d '\r' | tee "$out/$2.log" || code=${PIPESTATUS[0]}
  mkdir -p "$out/$2"
  in_vm "$vm" "cat check-$2.tar.gz" | tar -C "$out/$2" -xz || true
  cat "$out/$2/result/$2.txt" >>"$out/summary.txt" 2>/dev/null || true
  [ "$code" = 0 ] || [ "$code" = 1 ] || exit 3
  [ "$code" = 0 ] || failed=1
}

: >"$out/summary.txt"
failed=0

if [ -e "$image_a/desktop" ]; then
  truncate -s 2G "$work/usb.img"
  mkfs.vfat -F 32 -n "$USB_NAME" "$work/usb.img" >/dev/null
  mcopy -s -i "$work/usb.img" "$gate" ::gate
fi

start_vm a "$image_a"
if [ -e "$work/usb.img" ]; then log_in a; else tar -C "$gate/.." -c "$(basename "$gate")" | in_vm "$vm" "tar -x"; fi
check a record
[ -e "$work/usb.img" ] || in_vm "$vm" "tar -c gate" >"$work/gate.tar"
screenshot "$vm/monitor" "$out/a-end.ppm"
stop_vm

start_vm b "$image_b"
if [ -e "$work/usb.img" ]; then log_in b; else in_vm "$vm" "tar -x" <"$work/gate.tar"; fi
check b restore
screenshot "$vm/monitor" "$out/b-end.ppm"
say "b: 다시 시작"
restart_vm b
if as_root "apt-get update -qq"; then
  echo "통과    다시 시작한 뒤 로그인되고 apt update가 됨"
else
  echo "실패    다시 시작한 뒤 apt update가 됨"
  failed=1
fi | tee -a "$out/summary.txt"
! grep -q '^실패' "$out/summary.txt" || failed=1
stop_vm
exit $failed
