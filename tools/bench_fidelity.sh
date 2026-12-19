#!/usr/bin/env bash
# Simulation speed benchmark for the fidelity extension (docs/fidelity/sim-polish.md).
#
# Measures, on this machine, single-thread engine speed (whole unattended matches, seed 42,
# median of FIELDLAB_BENCH_RUNS runs) for every bundled season, seasons/arena.json and the
# SYNTHETIC full-fidelity arena variant built in tests/fidelity_polish.rs, then the wall time of
# `frc-sim experiment compare` on the arena (10 seeds, 20 matches) at 1 and 3 worker threads.
#
# Usage: tools/bench_fidelity.sh [runs]        (default 5; compare runs use min(runs, 3))
# Run it on an otherwise idle machine; the load average is printed before and after.
set -euo pipefail
cd "$(dirname "$0")/.."
runs="${1:-5}"
compare_runs=$(( runs < 3 ? runs : 3 ))
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

echo "## Machine"
if [ -r /proc/cpuinfo ]; then
  echo "cpu: $(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2- | sed 's/^ //')"
else
  echo "cpu: $(sysctl -n machdep.cpu.brand_string 2>/dev/null)"
fi
echo "logical cores: $(nproc 2>/dev/null || sysctl -n hw.ncpu)"
echo "os: $(uname -srm)"
echo "rustc: $(rustc --version)"
echo "commit: $(git rev-parse --short HEAD)$(git diff --quiet HEAD -- src || echo ' (src modified)')"
echo "load before: $(uptime | sed -E 's/.*load averages?: //')"

cargo build --release --locked -p frc-sim -j 3 >/dev/null 2>&1
cargo test --release --locked -p frc-sim -j 3 --test fidelity_polish --no-run >/dev/null 2>&1

echo
echo "## Engine speed, one thread, median of $runs matches"
FIELDLAB_BENCH_RUNS="$runs" FIELDLAB_BENCH_OUT="$work" \
  cargo test --release --locked -p frc-sim --test fidelity_polish -- \
  --ignored --nocapture --test-threads 1 bench_simulation_speed 2>/dev/null | grep '^|'

median() { sort -n | awk '{a[NR]=$1} END {print (NR % 2) ? a[(NR+1)/2] : (a[NR/2] + a[NR/2+1]) / 2}'; }
# Wall clock in seconds with sub-second resolution. `date +%s.%N` is GNU only (BSD date on
# macOS prints a literal N), so use Perl's Time::HiRes, which ships with macOS and Linux.
now() { perl -MTime::HiRes=time -e 'printf "%.6f\n", time'; }
# Wall seconds of one command; prints FAILED (which aborts the table row) if it fails.
seconds() {
  local t0 t1
  t0=$(now)
  if ! "$@" >/dev/null 2>"$work/stderr"; then echo FAILED; cat "$work/stderr" >&2; return; fi
  t1=$(now)
  awk -v a="$t0" -v b="$t1" 'BEGIN {printf "%.3f\n", b - a}'
}

echo
echo "## experiment compare: slot 0 speed 3.4 -> 3.8 m/s, seeds 1-10 (20 matches), median of $compare_runs"
echo "| Definition | Threads | Median wall s | Matches/s | Simulated s per wall s |"
echo "|---|---|---|---|---|"
for def in seasons/arena.json "$work/arena-full-fidelity.json"; do
  ticks=$(python3 -c "import json,sys; print(sum(p['ticks'] for p in json.load(open(sys.argv[1]))['phases']))" "$def")
  for threads in 1 3; do
    times=$(for n in $(seq "$compare_runs"); do
      seconds target/release/frc-sim experiment compare --definition "$def" --slot 0 \
        --parameter speed --value 3.8 --seeds 10 --threads "$threads" \
        --out "$work/record-$threads-$n-$(basename "$def")"
    done)
    if grep -q FAILED <<<"$times"; then echo "experiment compare failed" >&2; exit 1; fi
    wall=$(median <<<"$times")
    name=$([ "$def" = seasons/arena.json ] && echo "arena (legacy)" || echo "arena full fidelity (synthetic)")
    awk -v n="$name" -v t="$threads" -v w="$wall" -v k="$ticks" \
      'BEGIN {printf "| %s | %d | %.2f | %.2f | %.0f |\n", n, t, w, 20 / w, 20 * k * 0.01 / w}'
  done
done
echo
echo "load after: $(uptime | sed -E 's/.*load averages?: //')"
