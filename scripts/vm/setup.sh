#!/usr/bin/env bash
# GitHub의 컴퓨터에서 가상 머신을 켤 수 있게 준비한다.
set -euo pipefail

echo 'KERNEL=="kvm", GROUP="kvm", MODE="0666", OPTIONS+="static_node=kvm"' | sudo tee /etc/udev/rules.d/99-kvm.rules >/dev/null
sudo udevadm control --reload-rules
sudo udevadm trigger --name-match=kvm
sudo apt-get update -qq
sudo apt-get install -y -qq --no-install-recommends \
  qemu-system-x86 qemu-utils cloud-image-utils socat imagemagick mtools dosfstools >/dev/null
udevadm settle
[ -w /dev/kvm ] || { echo "::error::이 컴퓨터에서는 KVM을 쓸 수 없습니다"; exit 1; }
df -h /
