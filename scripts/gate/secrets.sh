#!/usr/bin/env bash
# 앱이 저장한 파일(프로필, 로그, 결과)에 비밀 값이나 개인 정보가 있는지 찾는다. 파일을 만든 PC에서 실행한다.
# 사용법: bash secrets.sh <파일>...
set -eu
export LC_ALL=C.UTF-8

[ $# -gt 0 ] || { sed -n '2,3p' "$0" >&2; exit 2; }
status=0
look() {
  local what=$1 file=$2
  shift 2
  local found
  # 시험용 버전(0.3.0+test.2)의 "test"를 사용자 이름으로 잘못 보지 않는다.
  found=$(sed -E 's/[0-9]+(\.[0-9]+)+\+test\.[0-9]+/(시험용 버전)/g' "$file" | grep -n "$@" | cut -c1-160) || true
  [ -n "$found" ] || return 0
  echo "실패    $(basename "$file"): $what"
  while read -r line; do echo "          $line"; done <<<"$found"
  failed=1
}
# 이름이 "ubuntu"면 저장소 주소와 OS 이름에 늘 나오므로 찾지 않는다.
name() {
  if [ "$3" = ubuntu ]; then
    echo "참고    $1이(가) ubuntu라 확인하지 못함"
  elif [ -n "$3" ]; then
    look "$1" "$2" -wF -e "$3"
  fi
}

user=$(id -un)
full=$(getent passwd "$user" | cut -d: -f5 | cut -d, -f1)
for file in "$@"; do
  [ -s "$file" ] || { echo "$file 이(가) 없거나 비어 있습니다." >&2; exit 2; }
  failed=0
  look "홈 폴더 경로" "$file" -E "/home/[^/~\"' ]+"
  name "사용자 이름" "$file" "$user"
  [ "$full" = "$user" ] || name "사용자의 실제 이름" "$file" "$full"
  name "컴퓨터 이름" "$file" "$(uname -n)"
  look "개인 키" "$file" -E 'BEGIN [A-Z ]*PRIVATE KEY'
  look "암호가 든 주소" "$file" -E '://[^/@" ]+:[^/@" ]+@'
  # 서명 키(base64) 가운데 우연히 같은 글자가 나온 것은 빼려고, 낱말의 처음일 때만 본다.
  look "토큰" "$file" -E '(^|[^A-Za-z0-9+])(ghp|gho|github_pat|glpat|xox[bp]|sk|AKIA)[-_A-Za-z0-9]{16,}'
  [ $failed = 0 ] && echo "통과    $(basename "$file")" || status=1
done
exit $status
