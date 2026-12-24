#!/usr/bin/env bash
# 이 PC의 프로그램과 설정을 텍스트로 적는다. PC를 바꾸지 않고, 앱의 코드도 쓰지 않는다.
# 사용법: bash snapshot.sh <이름>   예: bash snapshot.sh a
set -eu
export LC_ALL=C

name=${1:-}
if [[ ! $name =~ ^[a-z0-9-]+$ ]]; then
  echo "사용법: bash snapshot.sh <이름>  (소문자, 숫자, -)" >&2
  exit 1
fi
here=$(cd "$(dirname "$0")" && pwd)
out=$here/result/$name
if [ -e "$out" ]; then
  echo "$out 이(가) 이미 있습니다. 다른 이름을 쓰거나 지운 뒤 다시 실행하세요." >&2
  exit 1
fi
mkdir -p "$out"

apt-mark showmanual | sort >"$out/manual.txt"
dpkg-query -W -f='${db:Status-Status} ${Package}\n' | sed -n 's/^installed //p' | sort -u >"$out/packages.txt"
# shellcheck disable=SC2016  # apt가 채우는 자리
apt-get indextargets --format '$(REPO_URI)' 2>/dev/null | sed 's:/*$::' | sort -u >"$out/sources.txt"
# 다른 snap이 끌어오는 부품은 뺀다.
{ snap list 2>/dev/null || true; } | awk 'NR > 1 && $NF !~ /base|core|snapd/ { print $1, ($NF ~ /classic/ ? "classic" : "-") }' |
  sort >"$out/snaps.txt"
{ flatpak list --app --columns=application,origin 2>/dev/null || true; } | awk 'NF { print $1, $2 }' | sort >"$out/flatpaks.txt"
while read -r id schema key; do
  value=$(gsettings get "$schema" "$key" 2>/dev/null || echo "(없음)")
  echo "$id $key ${value//"$HOME"/\~}"
done <"$here/keys.txt" >"$out/settings.txt"
# 비어 있어야 정상이다.
{
  dpkg --audit
  apt-get check -o Debug::NoLocking=1 2>&1 >/dev/null | grep '^E:' || true
} >"$out/problems.txt"

echo "적었습니다: $out"
echo "  직접 설치한 apt 패키지 $(wc -l <"$out/manual.txt"), snap $(wc -l <"$out/snaps.txt"), flatpak $(wc -l <"$out/flatpaks.txt")"
