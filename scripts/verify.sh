#!/usr/bin/env bash
# The gate. A ticket is done when this exits 0.
#
#   scripts/verify.sh              everything: fmt, clippy, tests, captures, budgets
#   scripts/verify.sh --fast       no captures, no budgets (the inner loop)
#   scripts/verify.sh --scenes a,b only these capture scenes
#
# No network, no display, no GPU beyond a software Vulkan driver. If a check needs
# any of those, it does not belong here — it belongs in a ticket that says so.
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

FAST=0
SCENES=""

while [ $# -gt 0 ]; do
  case "$1" in
    --fast) FAST=1; shift ;;
    --scenes) SCENES="${2:-}"; shift 2 ;;
    -h|--help) sed -n '2,9p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "verify: unknown flag $1" >&2; exit 64 ;;
  esac
done

FAILED=()
RAN=()
declare -a NAMES STATUS MS
START_ALL=$(date +%s%N)

step() { # name, then the command
  local name="$1"; shift
  local start end ms
  printf '\n\033[1m▶ %s\033[0m\n' "$name"
  start=$(date +%s%N)
  if "$@"; then
    end=$(date +%s%N); ms=$(( (end - start) / 1000000 ))
    NAMES+=("$name"); STATUS+=("ok");   MS+=("$ms")
    printf '\033[32m  ok\033[0m (%s ms)\n' "$ms"
  else
    end=$(date +%s%N); ms=$(( (end - start) / 1000000 ))
    NAMES+=("$name"); STATUS+=("FAIL"); MS+=("$ms")
    printf '\033[31m  FAILED\033[0m (%s ms)\n' "$ms"
    FAILED+=("$name")
  fi
}

skip() {
  NAMES+=("$1"); STATUS+=("skip"); MS+=("0")
  printf '\n\033[2m▶ %s — skipped: %s\033[0m\n' "$1" "$2"
}

have_crate() { [ -f Cargo.toml ]; }
have() { [ -x "$1" ]; }

# ---------------------------------------------------------------------------
# 1. The crate: format, lints, tests. Cheap, so always first.
# ---------------------------------------------------------------------------
if have_crate; then
  step "cargo fmt --check"           cargo fmt --all -- --check
  step "cargo clippy -D warnings"    cargo clippy --all-targets -- -D warnings
  step "cargo test"                  cargo test --all-targets
  # **The gate does not build the map feature**, and cannot: that is MapLibre's C++ and the gate may need
  # no compiler, no network and no GPU. The cost of the hole is real — `#[cfg(feature = "map")]` code can rot
  # without a red line here (#101: a rename of a `State` field left one `drag_pane` assigning the old one).
  # #152 is the second time it happened and the worse one: #138 moved `panes` from a field to a method, four
  # sites under `#[cfg(feature = "map")]` were left behind, and the map feature did not compile for five
  # merges while this gate was green.
  #
  # So the hole is **named**, it is closable locally (`VERIFY_WITH_MAP=1`, cheap when the engine's core is
  # already built), and the local closable check is **the whole standard**, not a weaker one: `cargo check`
  # tolerates warnings, and a warning in code nothing compiles is rot that has already started. CI's `map`
  # jobs run the same command on the two platforms that have a precompiled core.
  if [ "${VERIFY_WITH_MAP:-0}" = "1" ]; then
    # Both binaries that own a `map` feature, and `--no-deps`: the workspace made the vendored
    # `maplibre_native` a member, so `-p` no longer stops at our crates and `-D warnings` would police
    # MapLibre's own build script (#276). Dependencies are still built; they are just not linted.
    step "map feature, clippy -D warnings" \
      cargo clippy -p arcons-cc -p desk --features map --all-targets --no-deps -- -D warnings
  else
    skip "map feature compiles" "VERIFY_WITH_MAP=1 to check it here; CI's map jobs do"
  fi
else
  skip "rust checks" "no Cargo.toml yet (ticket #2 creates the crate)"
fi

# ---------------------------------------------------------------------------
# 2. Spec drift: the vendored contract still covers what we model.
#    Runs inside cargo test (tests/spec_drift.rs); guarded so a scaffold-era
#    repo does not fail for not having it yet.
# ---------------------------------------------------------------------------
if [ -f docs/spec/minos-api.yaml ]; then
  NAMES+=("spec snapshot present"); STATUS+=("ok"); MS+=("0")
else
  skip "spec snapshot" "docs/spec/minos-api.yaml missing"
fi

# ---------------------------------------------------------------------------
# 3. Captures and pixel assertions. A capture is a witness; the assertion is
#    the verification. Slow enough to be opt-out, cheap enough to run always.
# ---------------------------------------------------------------------------
if [ "$FAST" -eq 1 ]; then
  skip "captures" "--fast"
elif have scripts/capture.sh; then
  run_scenes() {
    local ok=0
    # The captures run the binary, not a test harness: build it here so `capture.sh` in CI and on a
    # laptop runs the same file.
    cargo build -q -p arcons-cc || return 1
    # **The scenes come from the binary, not from a list in this script.** `photo` was added in #41 and
    # never rendered by the gate, because this line named four scenes by hand — and it spent ten days
    # drawing the NATO symbol over a golden that had been regenerated blind (`#54`). A scene that exists is
    # a scene the gate renders; adding one without a golden is a red gate, which is the correct moment to
    # make a human look at it.
    local wall
    wall="$(scripts/bin-path.sh arcons-cc arcons-cc)" || return 1
    local scenes="${SCENES:-$("$wall" --scenes | paste -sd, -)}"
    [ -n "$scenes" ] || { echo "  the binary listed no scenes"; return 1; }
    for scene in ${scenes//,/ }; do
      scripts/capture.sh "$scene" || ok=1
      if have scripts/assert.sh; then
        scripts/assert.sh "out/$scene.png" || ok=1
      else
        echo "  (no scripts/assert.sh yet: $scene rendered, nothing asserted)"
      fi
    done
    return $ok
  }
  step "captures + assertions" run_scenes
else
  skip "captures" "scripts/capture.sh missing (ticket #9)"
fi

# The desk's scenes are rendered and compared too (#276). It is a separate step because they are a
# separate binary with its own scene list, and because `capture.sh` is the wall's harness down to its
# flags. `capture-desk.sh` proves every desk scene renders, that two runs agree, and that the capture
# matches `fixtures/golden/desk/` within the bounds `desk::scene::bounds` states — through the same
# `arcons_cc::verify::compare` the wall uses, never a second comparison. The desk's scenes have not
# been measured on CI yet, so today they take the defaults, and the numbers are printed every run so
# the first real measurement is a number in the log rather than a guess in a table.
if [ "$FAST" -eq 1 ]; then
  skip "desk captures" "--fast"
elif have scripts/capture-desk.sh; then
  run_desk_scenes() {
    local ok=0
    cargo build -q -p desk || return 1
    local desk
    desk="$(scripts/bin-path.sh desk desk)" || return 1
    local scenes="${DESK_SCENES:-$("$desk" --scenes | paste -sd, -)}"
    [ -n "$scenes" ] || { echo "  the desk listed no scenes"; return 1; }
    for scene in ${scenes//,/ }; do
      scripts/capture-desk.sh "$scene" || ok=1
    done
    return $ok
  }
  step "desk captures" run_desk_scenes
else
  skip "desk captures" "scripts/capture-desk.sh missing"
fi

# The operations app's scenes (#348). The same claim as the desk's: every scene renders, two runs
# agree byte for byte, and the capture matches fixtures/golden/ops/ within the bounds `ops::scene`
# states. It is a separate step because the binary is separate and its scene list is its own.
if [ "$FAST" -eq 1 ]; then
  skip "ops captures" "--fast"
elif have scripts/capture-ops.sh; then
  run_ops_scenes() {
    local ok=0
    cargo build -q -p ops || return 1
    local ops
    ops="$(scripts/bin-path.sh ops ops)" || return 1
    local scenes="${OPS_SCENES:-$("$ops" --scenes | paste -sd, -)}"
    [ -n "$scenes" ] || { echo "  the ops app listed no scenes"; return 1; }
    for scene in ${scenes//,/ }; do
      scripts/capture-ops.sh "$scene" || ok=1
    done
    return $ok
  }
  step "ops captures" run_ops_scenes
else
  skip "ops captures" "scripts/capture-ops.sh missing"
fi

# ---------------------------------------------------------------------------
# 4. Budgets. Numbers, not vibes. Named as tests that print the measured value — and `--nocapture` puts
# that number in CI's log, because a budget whose measurement is only visible on failure cannot be audited
# (`#48`).
# ---------------------------------------------------------------------------
if [ "$FAST" -eq 1 ]; then
  skip "budgets" "--fast"
elif have_crate; then
  step "budgets (frame CPU, memory)" cargo test -p arcons-cc --all-targets -- --include-ignored --nocapture budget
else
  skip "budgets" "no crate yet"
fi

# ---------------------------------------------------------------------------
# Summary
# ---------------------------------------------------------------------------
END_ALL=$(date +%s%N)
TOTAL_MS=$(( (END_ALL - START_ALL) / 1000000 ))

printf '\n%s\n' "────────────────────────────────────────────────────────"
for i in "${!NAMES[@]}"; do
  printf '  %-8s %-32s %6s ms\n' "${STATUS[$i]}" "${NAMES[$i]}" "${MS[$i]}"
done
printf '  %-8s %-32s %6s ms\n' "" "total" "$TOTAL_MS"
printf '%s\n' "────────────────────────────────────────────────────────"

if [ ${#FAILED[@]} -gt 0 ]; then
  printf '\033[31mverify FAILED\033[0m: %s\n' "${FAILED[*]}"
  exit 1
fi
printf '\033[32mverify PASSED\033[0m\n'
