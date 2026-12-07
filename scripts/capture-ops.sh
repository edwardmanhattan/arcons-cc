#!/usr/bin/env bash
# Render one ops scene headlessly: out/ops-<scene>.png.
#
#   scripts/capture-ops.sh register           # render, prove two runs match, compare the golden
#   scripts/capture-ops.sh --update-goldens   # every scene, and rewrite fixtures/golden/ops/
#
# The scenes are the ops binary's own; `--scenes` is the list. The harness is the desk's because the
# two are the same problem: no display, no network, a deterministic frame, and the wall's comparison
# function — never a second one.
#
# A missing golden is red, with the command that writes one. `--update-goldens` rewrites it; the
# pictures are reviewed by a human before they land, like the wall's and the desk's.
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

cargo build -q -p ops || exit 1
OPS="$(scripts/bin-path.sh ops ops)" || exit 1
mapfile -t SCENES_ALL < <("$OPS" --scenes)
[ ${#SCENES_ALL[@]} -gt 0 ] || { echo "capture-ops: the ops app listed no scenes" >&2; exit 1; }

UPDATE=0
SCENES=()

for arg in "$@"; do
  case "$arg" in
    --update-goldens) UPDATE=1 ;;
    -h|--help) sed -n '2,15p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    -*) echo "capture-ops: unknown flag $arg" >&2; exit 64 ;;
    *) SCENES+=("$arg") ;;
  esac
done
[ ${#SCENES[@]} -eq 0 ] && SCENES=("${SCENES_ALL[@]}")

mkdir -p out fixtures/golden/ops

status=0
for scene in "${SCENES[@]}"; do
  printf '\n\033[1m▶ ops capture %s\033[0m\n' "$scene"
  png="out/ops-$scene.png"
  if ! "$OPS" \
      --scene "$scene" \
      --at 2 \
      --fps 60 \
      --size 1440x900 \
      --scale 1 \
      --snap "$png" > "out/ops-$scene.log" 2>&1; then
    echo "  FAILED to render $scene — see out/ops-$scene.log" >&2
    tail -3 "out/ops-$scene.log" >&2
    status=1
    continue
  fi
  printf '  rendered %s (%s bytes)\n' "$png" "$(stat -c %s "$png" 2>/dev/null || echo '?')"

  # Determinism: the same scene twice must be the same bytes, or no golden means anything.
  cp "$png" "out/ops-$scene.first.png"
  "$OPS" --scene "$scene" --at 2 --fps 60 --size 1440x900 --scale 1 \
    --snap "$png" > "out/ops-$scene.log" 2>&1
  if cmp -s "out/ops-$scene.first.png" "$png"; then
    echo "  two runs identical"
  else
    printf '  \033[31mTWO RUNS DIFFER\033[0m — nondeterminism in the render, which no golden can fix\n' >&2
    status=1
    continue
  fi

  if [ "$UPDATE" -eq 1 ]; then
    cp "$png" "fixtures/golden/ops/$scene.png"
    printf '  \033[33mupdated\033[0m fixtures/golden/ops/%s.png — this is the line a human asked for\n' "$scene"
    continue
  fi

  golden="fixtures/golden/ops/$scene.png"
  compare_args=(--compare "$golden" --image "$png")
  if [ "${ARCONS_GOLDENS:-on}" = "exact" ]; then
    compare_args+=(--tolerance 0 --budget 0 --rounding 0)
  else
    [ -n "${ARCONS_TOLERANCE:-}" ] && compare_args+=(--tolerance "$ARCONS_TOLERANCE")
    [ -n "${ARCONS_BUDGET:-}" ] && compare_args+=(--budget "$ARCONS_BUDGET")
    [ -n "${ARCONS_ROUNDING:-}" ] && compare_args+=(--rounding "$ARCONS_ROUNDING")
  fi
  if [ ! -f "$golden" ]; then
    echo "  no golden at $golden: run scripts/capture-ops.sh --update-goldens $scene" >&2
    status=1
  elif "$OPS" "${compare_args[@]}"; then
    :
  else
    status=1
  fi
done

exit $status
