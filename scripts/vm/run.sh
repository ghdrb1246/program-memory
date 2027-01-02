#!/usr/bin/env bash
# 새로 설치한 가상 머신 A에서 기록하고 B에서 복원한다. 가상 머신 안에서는 scripts/gate/check.sh가 돈다.
# 사용법: run.sh <A의 image.sh 폴더> <B의 image.sh 폴더> <.deb를 넣은 gate 폴더> <결과 폴더>
# 데스크톱이면 gate 폴더를 가상 USB에 넣어 꽂고, 서버면 ssh로 옮긴다.
# 끝난 값: 0 통과, 1 앱이 통과하지 못함, 3 준비 과정이 실패함
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
[ $# = 4 ] || { sed -n '2,5p' "$0" >&2; exit 2; }
mkdir -p "$4"
image_a=$(realpath "$1") image_b=$(realpath "$2") gate=$(realpath "$3") out=$(realpath "$4")
# shellcheck source=scripts/vm/vm.sh
. "$here/vm.sh"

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
