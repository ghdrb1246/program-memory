#!/usr/bin/env bash
# 설치 파일 두 개를 만든다: 데스크톱용(program-memory)과 서버용(program-memory-cli)
# 사용법: scripts/deb.sh [시험 번호]    번호를 주면 버전 뒤에 +test.번호를 붙인다
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(cargo metadata --no-deps --format-version 1 --manifest-path src-tauri/Cargo.toml |
  jq -er '.packages[] | select(.name == "program-memory") | .version')
[ $# -eq 0 ] || version+="+test.$1"
export PROGRAM_MEMORY_VERSION=$version

# 도우미, 서버용 명령, 고지문도 이때 만들어진다 (tauri.linux.conf.json)
npm run tauri build -- --bundles deb --config "{\"version\":\"$version\"}" -- --locked

release=src-tauri/target/release
tree=$(mktemp -d)
trap 'rm -rf "$tree"' EXIT
chmod 755 "$tree"
install -Dm755 "$release/program-memory-cli" "$tree/usr/bin/program-memory-cli"
install -Dm755 "$release/program-memory-helper" "$tree/usr/libexec/program-memory-helper"
install -Dm644 src-tauri/target/copyright-cli "$tree/usr/share/doc/program-memory-cli/copyright"

# 빌드한 컴퓨터보다 오래된 Ubuntu에서는 설치되지 않게, 실제로 쓰는 glibc 버전을 적는다
glibc=$(objdump -T "$tree"/usr/bin/* "$tree"/usr/libexec/* | grep -o 'GLIBC_[0-9.]*' | sort -Vu | tail -1)
mkdir -m755 "$tree/DEBIAN"
cat >"$tree/DEBIAN/control" <<EOF
Package: program-memory-cli
Version: $version
Architecture: $(dpkg --print-architecture)
Installed-Size: $(du -k --apparent-size -s "$tree/usr" | cut -f1)
Maintainer: ghdrb1246
Priority: optional
Section: admin
Homepage: https://github.com/ghdrb1246/program-memory
Depends: libc6 (>= ${glibc#GLIBC_}), libgcc-s1
Conflicts: program-memory
Replaces: program-memory
Description: Record installed programs, restore them after a reinstall (for servers)
 Saves the list of programs you installed to a local file, so you can bring
 them back after reinstalling the system. Runs in a terminal without a desktop.
EOF
deb="$release/bundle/deb/program-memory-cli_${version}_$(dpkg --print-architecture).deb"
dpkg-deb --root-owner-group --build "$tree" "$deb"

# 가상 머신에서 시험할 때 쓰는 묶음 (docs/vm-check.md)
if [ $# -gt 0 ]; then
  mkdir "$tree/gate"
  cp scripts/gate/*.* "$release/bundle/deb/"*"_${version}_"*.deb "$tree/gate/"
  tar -C "$tree" --owner=0 --group=0 -czf "$release/bundle/program-memory-check_$version.tar.gz" gate
fi
echo "만든 파일:"
ls -l "$release/bundle/deb/"*"_${version}_"*.deb "$release/bundle/"*"_$version.tar.gz" 2>/dev/null || true
