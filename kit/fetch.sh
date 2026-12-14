#!/bin/sh
# Explicit online acquisition only. Run from a clean workspace root.
set -eu
mkdir -p work
fetch(){
  if [ ! -e "work/$1" ]; then
    tmp=$(mktemp work/download.XXXXXXXX)
    curl -fLsS "$2" -o "$tmp" && mv -n "$tmp" "work/$1"
  fi
}
fetch field.step https://firstfrc.blob.core.windows.net/frc2026/FieldAssets/FE-2026-rev-rebuilt-playing-field.step
fetch manual.html https://firstfrc.blob.core.windows.net/frc2026/Manual/HTML/2026GameManual.htm
fetch tags.json https://raw.githubusercontent.com/wpilibsuite/allwpilib/v2026.2.2/apriltag/src/main/native/resources/edu/wpi/first/apriltag/2026-rebuilt-welded.json
shasum -a 256 work/field.step work/manual.html work/tags.json
