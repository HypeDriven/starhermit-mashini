#!/bin/sh
# Runs native render checks (tests/*.play, or the named ones) with the engine's checker, inside the k3s job.
#   sh tools/play-checks.sh [name…]      PNGs land in out/play
set -u
fail=0; mkdir -p out/play
[ $# -eq 0 ] && set -- $(ls tests/*.play | sed 's|tests/||; s|\.play$||' | grep -v cpu-bench)
for n in "$@"; do
  echo "== $n"
  STARHERMIT_RENDER_CHECK_PNG=out/play "$STARHERMIT" . --render-check --guest --script "tests/$n.play" 2>&1 | grep -v "^image \|^upscaler" | tail -3
  [ "${PIPESTATUS:-0}" = 0 ] || fail=1
done
exit $fail
