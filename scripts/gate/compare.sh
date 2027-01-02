#!/usr/bin/env bash
# snapshot.sh로 적은 것을 비교해 통과 기준(docs/sprint6-plan.md 4장)과 맞춰 본다.
# 사용법: bash compare.sh <A> <복원 전 B> <복원 후 B> [앱에서 저장한 결과.txt]
# A에서 아무것도 설치하기 전에 snapshot.sh <A>-base를 실행했으면, 처음부터 있던 것을 빼고 센다.
#         bash compare.sh --revert <복원 전 B> <되돌린 B>
set -eu
export LC_ALL=C

here=$(cd "$(dirname "$0")" && pwd)
status=0
pass() { echo "통과    $1"; }
fail() { echo "실패    $1"; status=1; }
dir() {
  local path=$here/result/$1
  [ -d "$path" ] || { echo "$path 이(가) 없습니다. snapshot.sh $1 을(를) 먼저 실행하세요." >&2; exit 2; }
  echo "$path"
}
list() { while read -r line; do echo "          $line"; done <<<"$1"; }
count() { grep -c . <<<"$1" || true; }

if [ "${1:-}" = --revert ]; then
  [ $# = 3 ] || { sed -n '2,5p' "$0" >&2; exit 2; }
  before=$(dir "$2") after=$(dir "$3")
  if changed=$(diff "$before/settings.txt" "$after/settings.txt"); then
    pass "되돌린 뒤 설정이 복원 전과 같음"
  else
    fail "되돌린 뒤에도 다른 설정이 있음"
    list "$changed"
  fi
  exit $status
fi
[ $# = 3 ] || [ $# = 4 ] || { sed -n '2,5p' "$0" >&2; exit 2; }
a=$(dir "$1") before=$(dir "$2") after=$(dir "$3") report=${4:-}

# 프로그램: A에서 직접 설치했고, 복원 전 B에는 직접 설치한 것으로 되어 있지 않은 것.
# Ubuntu 버전이 다르면 A에 처음부터 있던 것도 B에 없을 수 있어 뺀다.
base=$here/result/$1-base
[ -d "$base" ] || echo "참고    $1-base가 없어, Ubuntu 버전이 다르면 처음부터 있던 것도 빠진 것으로 셉니다"
added() { comm -23 "$a/$1.txt" "$before/$1.txt" | if [ -d "$base" ]; then comm -23 - "$base/$1.txt"; else cat; fi; }
wanted=$(
  added manual | grep -vxE 'program-memory(-cli)?' | sed 's/^/apt /' || true
  added snaps | sed 's/^/snap /'
  added flatpaks | sed 's/^/flatpak /'
)
have=$(sed 's/^/apt /' "$after/packages.txt"; sed 's/^/snap /' "$after/snaps.txt"; sed 's/^/flatpak /' "$after/flatpaks.txt")
missing=$(comm -23 <(sort <<<"$wanted") <(sort <<<"$have"))
total=$(count "$wanted") lost=$(count "$missing")
[ "$total" -gt 0 ] || { echo "A에 비교할 프로그램이 없습니다." >&2; exit 2; }
text="프로그램 복원율 $(((total - lost) * 100 / total))% ($((total - lost))/$total, 기준 95%)"
if [ $(((total - lost) * 100)) -ge $((total * 95)) ]; then pass "$text"; else fail "$text"; fi
[ "$lost" = 0 ] || list "$missing"
[ "$total" -ge 20 ] || fail "프로그램이 20개보다 적어 검증으로 치지 않음"

# 되지 않은 것이 결과 파일에 있는지
if [ -n "$report" ]; then
  result=$(sed -n '/^\[결과\]/,/^\[로그\]/p' "$report")
  silent=$(while read -r kind id _; do
    # flatpak은 화면에 이름으로 나온다: com.example.App → App
    [ -z "$id" ] || grep -qF -e "$id" -e "${id##*.}" <<<"$result" || echo "$kind $id"
  done <<<"$missing")
  if [ -z "$silent" ]; then
    pass "되지 않은 프로그램이 모두 결과에 있음"
  else
    fail "결과에 나오지 않은 프로그램이 있음"
    list "$silent"
  fi
else
  echo "건너뜀  결과 파일을 주지 않아 실패 표시를 확인하지 않음"
fi

# 설정: 서버에는 GNOME 설정이 하나도 없다.
if ! grep -qv '(없음)$' "$a/settings.txt"; then
  echo "건너뜀  A에 데스크톱 설정이 없음"
else
  # A의 값이 복원 전 B와 다른 항목. 한 항목의 키가 모두 같아야 복원된 것이다.
  ids() { diff "$1/settings.txt" "$2/settings.txt" | sed -n 's/^[<>] \([^ ]*\) .*/\1/p' | sort -u; }
  changed=$(ids "$a" "$before")
  wrong=$(comm -12 <(echo "$changed") <(ids "$a" "$after"))
  total=$(count "$changed") lost=$(count "$wrong")
  [ "$total" -gt 0 ] || { echo "A에 바꾼 설정이 없습니다." >&2; exit 2; }
  text="설정 복원율 $(((total - lost) * 100 / total))% ($((total - lost))/$total, 기준 90%)"
  if [ $(((total - lost) * 100)) -ge $((total * 90)) ]; then pass "$text"; else fail "$text"; fi
  # 항목마다 A의 값(<)과 복원한 값(>)을 보여 준다.
  [ "$lost" = 0 ] || list "$(diff "$a/settings.txt" "$after/settings.txt" | grep -F "$(sed 's/$/ /' <<<"$wrong")")"
  [ "$total" -ge 10 ] || fail "바꾼 설정이 10개보다 적어 검증으로 치지 않음"
fi

# 원래 있던 것
removed=$(comm -23 "$before/packages.txt" "$after/packages.txt")
if [ -z "$removed" ]; then pass "원래 있던 패키지가 그대로 있음"; else fail "사라진 패키지가 있음"; list "$removed"; fi
if [ -s "$after/problems.txt" ]; then fail "패키지 상태에 문제가 있음"; list "$(cat "$after/problems.txt")"; else pass "패키지 상태가 정상"; fi

lost=$(comm -23 <(comm -23 "$a/sources.txt" "$before/sources.txt") "$after/sources.txt")
[ -z "$lost" ] || { echo "참고    A에는 있고 B에는 없는 저장소"; list "$lost"; }

echo
echo "사람이 확인할 것: 암호를 복원 한 번에 한 번만 물었는지, 다시 시작한 뒤 로그인되는지"
exit $status
