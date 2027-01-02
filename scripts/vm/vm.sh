# shellcheck shell=bash
# run.sh와 interrupt.sh가 함께 쓰는 것: 가상 머신을 켜고, 끄고, 그 안에서 check.sh를 돌린다.
# 부르기 전에 out(결과 폴더)을 정한다.
# shellcheck disable=SC2154,SC2034  # out은 부르는 쪽이 정하고, failed는 부르는 쪽이 읽는다
# shellcheck source=scripts/vm/lib.sh
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

work=$(mktemp -d)
USB_NAME=PMUSB
# 가상 머신 안의 gate 폴더
folder=gate
vm_pid=''
failed=0
: >"$out/summary.txt"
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
    -nic user,id=net0,model=virtio-net-pci,hostfwd=tcp:127.0.0.1:2222-:22 \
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
  # 새 Ubuntu로 올리라는 창이 앞에 뜨지 않게 한다.
  as_root "sed -i 's/^Prompt=.*/Prompt=never/' /etc/update-manager/release-upgrades"
  restart_vm "$1"
  for _ in $(seq 60); do
    folder=$(in_vm "$vm" "findmnt -rno TARGET -S LABEL=$USB_NAME" 2>/dev/null || true)/gate
    [ "$folder" = /gate ] || return 0
    sleep 3
  done
  screenshot "$vm/monitor" "$out/$1-stuck.ppm"
  in_vm "$vm" "loginctl list-sessions; lsblk -f; grep -v '^#' /etc/gdm3/custom.conf; systemctl status gdm --no-pager; journalctl --user -b --no-pager | grep -iE 'udisks|volume|gvfs|mount' | tail -20" || true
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
  local code=0
  in_vm "$vm" -tt "CHECK_PASSWORD=$(cat "$vm/password") TERM=xterm-256color bash '$folder/check.sh' $2" 2>&1 |
    tr -d '\r' | tee "$out/$2.log" || code=${PIPESTATUS[0]}
  mkdir -p "$out/$2"
  in_vm "$vm" "cat check-$2.tar.gz" | tar -C "$out/$2" -xz || true
  cat "$out/$2/result/$2.txt" >>"$out/summary.txt" 2>/dev/null || true
  [ "$code" = 0 ] || [ "$code" = 1 ] || exit 3
  [ "$code" = 0 ] || failed=1
}
