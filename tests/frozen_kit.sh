#!/bin/sh
# Stage an isolated authoring workspace. Keep the trust anchor outside it.
set -eu
case "$#" in
  0) ;;
  *) echo 'Set APP to the app path if needed. Supply the manual, STEP, layout and any updates after staging.' >&2; exit 2 ;;
esac
app=${APP:-"$PWD/target/release/bundle/macos/Fieldlab FRC.app"}
root="$app/Contents/Resources"
run=$(mktemp -d "$HOME/Fieldlab-kickoff.XXXXXXXX")
mkdir -p "$run/input" "$run/work" "$run/resources/kit" "$run/home"
cp "$root/frc-sim" "$root/field-converter" "$run/resources/"
cp "$root/kit/AGENT_PROMPT.md" "$root/kit/MECHANICS.md" "$root/kit/season.schema.json" "$run/resources/kit/"
mkdir "$run/resources/seasons"
for file in range slots sorting stack relay; do
  cp "$root/seasons/$file.json" "$run/resources/seasons/"
done
cd "$run"
resources/frc-sim schema >work/schema.json
cmp resources/kit/season.schema.json work/schema.json
chmod -R a-w resources
find resources -type f -exec shasum -a 256 {} + | LC_ALL=C sort >work/build.txt
printf 'Workspace = %s\nKIT_ROOT = %s/resources\n' "$run" "$run"
