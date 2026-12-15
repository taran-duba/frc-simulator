#!/bin/sh
set -eu
cli=${CLI:-target/release/frc-sim}
"$cli" prepare-field --step work/field.step --out work/prepared
python3 kit/rebuilt.py --draft4
if [ ! -e work/draft4 ]; then
 "$cli" import-season --definition work/legacy.json --prepared work/prepared --tags work/tags.json --out work/draft4
fi
cmp work/draft4/season.json work/legacy.json
"$cli" validate-season --package work/draft4
python3 kit/rebuilt.py --draft5
if [ ! -e work/draft5 ]; then
 "$cli" import-season --definition work/chutes.json --prepared work/prepared --tags work/tags.json --out work/draft5
fi
cmp work/draft5/season.json work/chutes.json
"$cli" validate-season --package work/draft5
python3 kit/rebuilt.py --draft7
if [ ! -e work/draft7 ]; then
 "$cli" import-season --definition work/previous.json --prepared work/prepared --tags work/tags.json --out work/draft7
fi
cmp work/draft7/season.json work/previous.json
"$cli" validate-season --package work/draft7
python3 kit/rebuilt.py --draft8
if [ ! -e work/draft8 ]; then
 "$cli" import-season --definition work/assessed.json --prepared work/prepared --tags work/tags.json --out work/draft8
fi
cmp work/draft8/season.json work/assessed.json
"$cli" validate-season --package work/draft8
python3 kit/rebuilt.py --draft9
if [ ! -e work/draft9 ]; then
 "$cli" import-season --definition work/policies.json --prepared work/prepared --tags work/tags.json --out work/draft9
fi
cmp work/draft9/season.json work/policies.json
"$cli" validate-season --package work/draft9
python3 kit/rebuilt.py --draft10
if [ ! -e work/draft10 ]; then
 "$cli" import-season --definition work/contacts.json --prepared work/prepared --tags work/tags.json --out work/draft10
fi
cmp work/draft10/season.json work/contacts.json
"$cli" validate-season --package work/draft10
python3 kit/rebuilt.py --draft11
if [ ! -e work/draft11 ]; then
 "$cli" import-season --definition work/protected.json --prepared work/prepared --tags work/tags.json --out work/draft11
fi
cmp work/draft11/season.json work/protected.json
"$cli" validate-season --package work/draft11
python3 kit/rebuilt.py --draft12
if [ ! -e work/draft12 ]; then
 "$cli" import-season --definition work/deadlines.json --prepared work/prepared --tags work/tags.json --out work/draft12
fi
cmp work/draft12/season.json work/deadlines.json
"$cli" validate-season --package work/draft12
python3 kit/rebuilt.py
if [ ! -e work/draft13 ]; then
 "$cli" import-season --definition work/rebuilt.json --prepared work/prepared --tags work/tags.json --out work/draft13
fi
cmp work/draft13/season.json work/rebuilt.json
"$cli" validate-season --package work/draft13
"$cli" check-registration --definition work/rebuilt.json --tags work/tags.json --prepared work/prepared
"$cli" smoke --package work/draft13 --seed 42
python3 kit/rebuilt.py --draft14
if [ ! -e work/draft14 ]; then
 "$cli" import-season --definition work/delivery.json --prepared work/prepared --tags work/tags.json --out work/draft14
fi
cmp work/draft14/season.json work/delivery.json
"$cli" validate-season --package work/draft14
