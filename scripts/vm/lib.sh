# shellcheck shell=bash
# image.sh와 run.sh가 함께 쓰는 것

# 앱이 저장한 파일에 남았는지 찾아야 하므로(secrets.sh) 다른 데 나오지 않는 이름을 쓴다.
VM_USER=vmtester
# shellcheck disable=SC2034
VM_REALNAME=Gildong VM_HOST=vmcheckpc

# shellcheck disable=SC2034
QEMU=(-machine "q35,accel=kvm" -cpu host -smp "$(nproc)" -m "${VM_MEMORY:-8G}" -vga virtio -display none)

say() { echo "[$(date +%T)] $*"; }
screenshot() { echo "screendump $2" | socat - "UNIX-CONNECT:$1" >/dev/null 2>&1 || true; }
# 사용법: in_vm <폴더> <명령>...
in_vm() {
  local dir=$1
  shift
  ssh -q -i "$dir/key" -p "$(cat "$dir/port")" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null \
    -o ConnectTimeout=5 -o ServerAliveInterval=10 "$VM_USER@127.0.0.1" "$@"
}
