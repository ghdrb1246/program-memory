#!/usr/bin/env bash
# 막 설치한 Ubuntu의 디스크를 만든다. 실제 설치 프로그램에 답을 미리 적어 주고(autoinstall) 기다린다.
# 사용법: image.sh <24.04|26.04> <server|desktop> <만들 폴더>
#         image.sh --key <24.04|26.04> <server|desktop>   같은 디스크를 다시 쓸 수 있는지 가리는 이름
# 만들어지는 것: disk.qcow2, 접속 키(key), 사용자 암호(password), install.log
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
# shellcheck source=scripts/vm/lib.sh
. "$here/lib.sh"

[ $# = 3 ] || { sed -n '2,5p' "$0" >&2; exit 2; }
only_key=''
if [ "$1" = --key ]; then
  only_key=1
  shift
fi
version=$1 edition=$2 out=${3:-}

case $edition in
  server) pattern=live-server locale=en_US.UTF-8 ;;
  desktop) pattern=desktop locale=ko_KR.UTF-8 ;;
  *) echo "server와 desktop 가운데 하나여야 합니다: $edition" >&2; exit 2 ;;
esac

site=https://releases.ubuntu.com/$version
read -r sum iso < <(curl -fsS --retry 3 "$site/SHA256SUMS" | tr -d '*' |
  grep -E " ubuntu-[0-9.]+-$pattern-amd64\.iso$" | sort -Vk2 | tail -1)
if [ -n "$only_key" ]; then
  echo "vm-${iso%.iso}-$(echo "$sum" | cat - "$here/image.sh" "$here/lib.sh" | sha256sum | cut -c1-12)"
  exit
fi
mkdir -p "$out"
cd "$out"
say "설치 파일 받기: $iso"
curl -fsS --retry 3 -o "$iso" "$site/$iso"
sha256sum --check --quiet <<<"$sum  $iso"

# 이 가상 머신에서만 쓰는 암호와 키. 돌릴 때마다 새로 만든다.
openssl rand -hex 8 >password
ssh-keygen -q -t ed25519 -N '' -C vm-check -f key

# 처음부터 깔린 것이 달라지지 않게, 답하지 않아도 되는 것은 설치 프로그램의 기본값을 쓴다.
cat >user-data <<EOF
#cloud-config
autoinstall:
  version: 1
  locale: $locale
  timezone: Asia/Seoul
  identity:
    realname: $VM_REALNAME
    hostname: $VM_HOST
    username: $VM_USER
    password: "$(openssl passwd -6 -stdin <password)"
  ssh:
    install-server: true
    authorized-keys: ["$(cat key.pub)"]
  storage:
    layout:
      name: direct
  # 지운 자리를 비워 디스크 파일을 작게 한다. 설치된 것은 바뀌지 않는다.
  late-commands: ["fstrim /target || true"]
  shutdown: poweroff
EOF
: >meta-data
cloud-localds seed.iso user-data meta-data

mkdir -p iso
sudo mount -o loop,ro "$iso" iso
cp iso/casper/vmlinuz iso/casper/initrd .
sudo umount iso

qemu-img create -q -f qcow2 disk.qcow2 40G
say "설치 시작"
# 끝나면 스스로 꺼진다. 화면은 막혔을 때 볼 수 있게 찍어 둔다.
timeout 50m qemu-system-x86_64 "${QEMU[@]}" -no-reboot \
  -drive file=disk.qcow2,if=virtio,cache=unsafe,discard=unmap \
  -drive file="$iso",media=cdrom,readonly=on \
  -drive file=seed.iso,media=cdrom,readonly=on \
  -nic user,model=virtio-net-pci \
  -kernel vmlinuz -initrd initrd -append "autoinstall console=tty0 console=ttyS0" \
  -serial file:install.log -monitor unix:monitor,server,nowait &
pid=$!
while kill -0 $pid 2>/dev/null; do
  sleep 20
  screenshot monitor install.ppm
done
wait $pid || { echo "설치가 끝나지 않았습니다" >&2; exit 1; }
rm -f "$iso" seed.iso vmlinuz initrd
[ "$edition" != desktop ] || touch desktop
say "설치 끝: $(du -h disk.qcow2 | cut -f1)"
