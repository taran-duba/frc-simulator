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
"$cli" validate-season --package "$tmp/package" > "$tmp/checked.json"
python3 - "$tmp" <<'PY'
import json,sys,pathlib
root=pathlib.Path(sys.argv[1])
report=json.loads((root/'checked.json').read_text())
assert report==json.loads((root/'package/validation.json').read_text())
assert report['inputs']['cad']['source']==json.loads((root/'package/manifest.json').read_text())['cad']['source']
assert report['valid'] and report['draft'] and report['human_review_required']
assert all(c['severity'] and c['source'] and c['impact'] for c in report['coverage'])
s=json.loads((root/'package/season.json').read_text())
s['coverage'][0].update(status='Unsupported',required=True)
(root/'unsupported.json').write_text(json.dumps(s))
PY
must_fail "$cli" validate-season --definition "$tmp/unsupported.json"
grep -q '"severity": "blocker"' "$tmp/out"
must_fail "$cli" import-season --definition "$tmp/unsupported.json" --tags work/tags.json --prepared work/prepared --out "$tmp/refused"
test ! -e "$tmp/refused"
mv "$tmp/package/validation.json" "$tmp/original-report"
must_fail "$cli" validate-season --package "$tmp/package"
printf '{}' > "$tmp/package/validation.json"
must_fail "$cli" validate-season --package "$tmp/package"
mv "$tmp/original-report" "$tmp/package/validation.json"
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
