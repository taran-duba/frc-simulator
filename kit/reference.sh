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
python3 kit/rebuilt.py
if [ ! -e work/draft5 ]; then
 "$cli" import-season --definition work/rebuilt.json --prepared work/prepared --tags work/tags.json --out work/draft5
fi
cmp work/draft5/season.json work/rebuilt.json
"$cli" validate-season --package work/draft5
"$cli" smoke --package work/draft5 --seed 42
