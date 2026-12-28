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
# What each robot did, and the names a season still lacks for people.
"$cli" smoke --definition seasons/arena.json --runs "$tmp/runs" >/dev/null
"$cli" validate-season --definition seasons/arena.json > "$tmp/names.json"
python3 - "$tmp" <<'PY'
import sys,json
runs=json.load(open(sys.argv[1]+'/runs'))
assert len(runs)==6 and any(r['cycles'] for r in runs) and all('power' not in r for r in runs), runs
assert json.load(open(sys.argv[1]+'/names.json'))['missing_names']
PY
must_fail "$cli" smoke --definition seasons/range.json --runs "$tmp/runs" | grep E_EXISTS
"$cli" seeds --definition seasons/range.json --seeds 1-2,1 --events "$tmp/seeds" > "$tmp/seeds.json"
python3 - "$tmp" <<'PY'
import sys,json,os
out=json.load(open(sys.argv[1]+'/seeds.json'))
s=out['summary']
assert s['seeds']==[1,2,1] and s['repeated_seeds']==[1] and s['repeats_identical'], s
assert len(out['matches'])==3 and out['matches'][0]['ledger']==out['matches'][2]['ledger']
assert out['matches'][0]['robots'][0]['shots']>=1
assert sorted(os.listdir(sys.argv[1]+'/seeds'))==['ledger-1.json','ledger-2.json']
PY
# A foul's points go to the other alliance, so the robot that committed it does not get them.
python3 - "$tmp" <<'PY'
import sys,json
s=json.load(open('seasons/arena.json'))
f=s['field']; f=f['size'] if isinstance(f,dict) else f
s['rules']=(s.get('rules') or [])+[{'id':'over','source':'A8 Contact count','on':'RobotEnter','when':{'All':[{'Side':0},
    {'Overlaps':{'min':[f[0]/2,0,0],'max':[f[0],f[1],10]}}]},'effects':[{'OpponentAward':15}]}]
json.dump(s,open(sys.argv[1]+'/foul.json','w'))
PY
"$cli" seeds --definition "$tmp/foul.json" --seeds 1 --events "$tmp/foul" > "$tmp/fouls.json"
python3 - "$tmp" <<'PY'
import sys,json
match=json.load(open(sys.argv[1]+'/fouls.json'))['matches'][0]
events=json.load(open(sys.argv[1]+'/foul/ledger-1.json'))
assert any(e['kind'].startswith('Rule over') and e['robot'] is not None and e['side']==1 for e in events)
sides=[r['side'] for r in json.load(open(sys.argv[1]+'/foul.json'))['robots']]
for i,r in enumerate(match['robots']):
    assert r['points']==sum(e['delta'] for e in events if e['robot']==i and e['side']==sides[i]), r
PY
must_fail "$cli" seeds --definition seasons/range.json --seeds 5-1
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
# Robot CAD: no source asks for keys it does not need, and none is ever printed.
unset ONSHAPE_ACCESS_KEY ONSHAPE_SECRET_KEY
onshape=https://cad.onshape.com/documents/0123456789abcdef01234567/w/0123456789abcdef01234567/e/0123456789abcdef01234567
must_fail "$cli" robot import --out "$tmp/none"
must_fail "$cli" robot import --step "$tmp/wrong.stp" --bundle "$tmp/x.fieldlab-robot" --out "$tmp/none"
must_fail "$cli" robot import --step "$tmp/wrong.stp" --keep --out "$tmp/none"
must_fail "$cli" robot import --onshape "$onshape" --out "$tmp/deep/none"
grep -q 'E_ONSHAPE_KEYS' "$tmp/error"
if ONSHAPE_ACCESS_KEY=ACCESSaccess0123 ONSHAPE_SECRET_KEY='SECRET secret' "$cli" robot import --pack "$tmp/wrong.stp" --out "$tmp/deep/none" > "$tmp/out" 2>&1; then exit 1; fi
if grep -q 'ACCESSaccess0123\|SECRET secret' "$tmp/out"; then exit 1; fi
if ONSHAPE_ACCESS_KEY=ACCESSaccess0123 ONSHAPE_SECRET_KEY=SECRETsecret4567 "$cli" robot import --onshape https://example.com/documents/a --out "$tmp/deep/none" > "$tmp/out" 2>&1; then exit 1; fi
if grep -q 'ACCESSaccess0123\|SECRETsecret4567' "$tmp/out"; then exit 1; fi
test ! -e "$tmp/deep"
mkdir "$tmp/robot"
work/venv/bin/python tests/robot_step.py --write "$tmp/robot" > /dev/null
"$cli" robot import --step "$tmp/robot/robot.step" --out "$tmp/new/folder/robot" > "$tmp/robot.json"
"$cli" robot inspect --cad "$tmp/new/folder/robot" | cmp - "$tmp/robot.json"
must_fail "$cli" robot import --step "$tmp/robot/robot.step" --out "$tmp/new/folder/robot"
grep -q 'E_EXISTS' "$tmp/error"
echo "CLI integration passed"
