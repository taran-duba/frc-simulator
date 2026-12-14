#!/bin/sh
set -eu
cli=${CLI:-target/release/frc-sim}
tmp=$(mktemp -d "work/check é.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT
must_fail(){
 if "$@" >"$tmp/out" 2>"$tmp/error"; then echo "Unexpected success $*"; exit 1; fi
 cat "$tmp/error"
}
"$cli" schema >"$tmp/schema"
cmp kit/season.schema.json "$tmp/schema"
"$cli" validate-season --definition seasons/range.json
"$cli" smoke --definition seasons/range.json --events "$tmp/events"
python3 - "$tmp/events" <<'PY'
import sys,json
events=json.load(open(sys.argv[1]))
assert [e['kind'] for e in events]==['Pickup','Release','Entry basket']
assert sum(e['delta'] for e in events)==3
PY
printf '{"version":7}' > "$tmp/bad.json"
must_fail "$cli" validate-season --definition "$tmp/bad.json"
"$cli" import-season --definition work/rebuilt.json --tags work/tags.json --prepared work/prepared --out "$tmp/package"
"$cli" validate-season --package "$tmp/package"
must_fail "$cli" import-season --definition work/rebuilt.json --tags work/tags.json --prepared work/prepared --out "$tmp/package"
printf ' ' >> "$tmp/package/season.json"
must_fail "$cli" validate-season --package "$tmp/package"
cp work/rebuilt.json "$tmp/package/season.json"
printf '!' >> "$tmp/package/assets/indices.bin"
must_fail "$cli" validate-season --package "$tmp/package"
printf 'bad' > "$tmp/wrong.stp"
must_fail "$cli" prepare-field --step "$tmp/wrong.stp" --out work/prepared
must_fail "$cli" prepare-field --step "$tmp/wrong.stp" --out "$tmp/corrupt"
test ! -e "$tmp/corrupt"
echo "CLI integration passed"
