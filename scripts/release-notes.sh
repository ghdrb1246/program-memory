#!/usr/bin/env bash
# CHANGELOG.md에서 한 버전의 내용만 꺼낸다. 사용법: scripts/release-notes.sh 0.2.0
set -euo pipefail

version=${1:?버전을 적어 주세요}
notes=$(awk -v head="## $version" '
  /^## / { inside = ($0 == head || index($0, head " ") == 1); next }
  inside
' "$(dirname "$0")/../CHANGELOG.md")

if [ -z "${notes//[[:space:]]/}" ]; then
  echo "CHANGELOG.md에 $version 내용이 없습니다" >&2
  exit 1
fi
printf '%s\n' "$notes"
