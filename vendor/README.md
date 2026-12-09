# vendor/ — dependencies we patched, and why

A vendored copy is a debt with a reason attached. Every directory here records **what upstream does
wrong, what we changed, and when to drop it**. If the reason stops being true, delete the copy.

Nothing in this directory is re-exported as our API: the code is upstream's, the patch is ours.

**The Rune copies are the rev's list, not ours.** `scripts/vendor-patches.sh` reads `[patch.crates-io]` from the
manifest at the pinned rev and copies every crate it names — two when `#185` started this, six at `d0eaf332`, six at
`2899b3d3`, eight at `4918969f` (`naga` and `accesskit_atspi_common` joined), nine at `1bded156` (`accesskit_unix`
joined), nine at `f283329b`, and **nine at `f22ab04c`**. A crate
listed there that this file does not have a `[patch.crates-io]` line for is a run that fails with the lines to add; a
crate we carry that the rev has stopped patching is a run that fails with the three things to delete. The alternative,
a `CRATES` array in the script, is what let the `#185` bump carry two of that rev's four patches without anything going
red (#247).

## `tokio-centrifuge` — 0.2.6, patched

Copied from `~/Work/Crossnet/tfg/vendor/tokio-centrifuge` (byte-identical), applied through
`[patch.crates-io]` in the root `Cargo.toml`. Pinned `=0.2.6`; the pin and the copy move together.

**Why.** Minos reads the wall's credential from the **connect frame's `data`**, as
`{"token": "…"}` — not from an `Authorization` header, and not from the frame's `token` field. That
is literal in the pinned spec (`docs/spec/realtime-protocol.md`), and it is what the vendored
`CentrifugeConfig::with_connect_data` / `Client::set_connect_data` exist to do. Upstream 0.2.6
builds the connect command without a place to put it.

The same copy also surfaces **handshake refusal codes** (101/103/107/109) through `on_disconnected`.
Upstream drops them, which would leave `INV-07` — every refusal maps to exactly one action, no
catch-all — unenforceable: the actor would see "disconnected" and could not tell "wrong password"
from "the network blinked", so it could not stop where it must stop.

**Drop it when** upstream can set connect data and reports refusal codes. Until then, the copy is the
only reason #4 can be written correctly.

## `maplibre_native` — 0.9.3, patched (#5)

Copied from `~/Work/Crossnet/tfg/vendor/maplibre_native` (source only — its `target/` is a 2.9 GB
build cache, not source), and depended on **by path** rather than through `[patch.crates-io]`: a
version requirement cannot select a patched copy whose own version is older than the registry's, and
Cargo silently resolved 0.9.4 instead. A path dependency says what we mean.

**Why.** Two bugs in how upstream manages its own cached MapLibre checkout:

- it resolves `MLN_COMMIT` as a ref after a `--depth 1` fetch, which leaves no local ref, so every
  build believes the checkout is wrong and re-clones ~2 GB;
- it judges a cached checkout stale by looking for `CMakeLists.txt` and then **deletes the tree** —
  so two overlapping builds (an editor's `cargo check` and a terminal's `cargo run`, normal here)
  race, and one restarts a 39-submodule clone underneath the other.

`mln_checkout.rs` takes a lock, waits for a concurrent build instead of racing it, and reads the
expected commit from the tag's own name.

**Drop it when** upstream ships both fixes.

**Building it (measured, ADR-0001):** `MLN_PRECOMPILE=1` downloads the prebuilt 378 MB amalgam and
needs no C++ compile (~46 s for the whole crate); `MLN_LOCAL_REPOSITORY=<path>/maplibre-native`
compiles from an existing checkout (~4.5 min here, via this machine's `~/.cargo/config.toml`). The
map feature is off in the gate, so neither is on `scripts/verify.sh`'s path.

## `rune` — planned before release (#9 or the release ticket)

Rune is a git dependency pinned by rev today. Vendoring it makes an offline build possible and is
recorded on `THIRD-PARTY-NOTICES.md` as MIT © 2026 Anomaly; the trigger is "before v0.1 ships", not
"when it is inconvenient".

## `maplibre_native` — the link name of a precompiled core (#46)

`bundle_precompiled` derived the link name with `replacen("lib", "", 1).replace(".a", "")`. That is right for
the Linux and macOS cores, which are `libmaplibre-native-core-amalgam-<os>-<arch>-<api>.a`, and wrong for
upstream's Windows cores, which are `maplibre-native-core-windows-x64-<api>.lib`: the first "lib" is inside
"maplibre", so the directive named a file (`mapre-native-core-windows-x64-vulkan.lib`) that cannot exist. It
is now a prefix strip plus a suffix strip for `.a` or `.lib`, which is equivalent on Linux and macOS and
correct on Windows.

Nothing else about Windows is patched. The build script still refuses the target before it reaches this
prefix fix, so the CI probe was removed with the Windows map job (#228) — a job that can only ever be red
is noise, not a tripwire. `tests/doc_claims.rs` now reads the engine's refusal and the CI matrix together,
so the job comes back the day the engine learns Windows; `docs/research/portability.md` says what is left
before the wall can draw there.

## `winit` — Rune's copy, because a dependency's patch cannot reach us (#185)

Copied from Rune's own `vendor/winit` at the rev `Cargo.toml` pins (`f283329b`): winit 0.30.13 as published, plus
Rune's `vendor/winit.patch` — 105 files, 8,563 lines (sixteen files, 617 lines at `d0eaf332`; 43 files, 2,652 lines at
`4918969f`; 98 files, 7,860 at `1bded156`; 100 files, 8,028 at `f283329b`). It is applied through `[patch.crates-io]` in **our** root `Cargo.toml`, and re-made by
`scripts/vendor-patches.sh`, which takes the copy and the patch from the pinned rev.

**Why.** From `#791` on, `rune`'s macOS path calls `winit::platform::macos::{set_ime_text, take_ime_clauses,
take_ime_replacement}` — Rune's additions to winit's `NSTextInputClient`, so a composition's clauses and a
reconversion reach the app. Those functions exist only in Rune's patched winit, and a dependency's `[patch.crates-io]`
applies to the workspace root alone: depending on Rune by rev got published winit, and `check (macos-latest)` failed
with three `cannot find function`s. The wall is a workspace root, so the wall carries the patch. Since `#1188` the same
copy also carries `WindowExtWayland::content_corner_radius`, which the Wayland frame's rounded bottom corners need.

**What we changed.** Nothing. The copy is Rune's, byte for byte, and `vendor/winit.patch` is Rune's file, committed so
the change is readable here rather than only in their history. Pinned to rune's rev, not to winit's: when the section
below says "drop it", it goes with the pin it came from.

**What it costs.** 3.2 MB, 222 files, and a copy re-made on **every** winit bump. The patch is applied when the copy is
made, so a patch that no longer applies fails at `scripts/vendor-patches.sh` rather than rotting into a build nobody can
reproduce — which is the whole reason the script exists instead of a copied directory.

**Drop it when** upstream `winit` publishes those three functions in a release (Rune stops patching winit, and its
`vendor/winit` disappears with one `scripts/vendor-patches.sh` run failing loudly), or Rune gates the IME extensions
behind a feature this wall can leave off. Delete `vendor/winit`, `vendor/winit.patch` and the `[patch.crates-io]` line
together.

## `wgpu-hal` — Rune's copy, for the same reason as `winit` (#185)

Copied from Rune's `vendor/wgpu-hal` at the rev `Cargo.toml` pins: wgpu-hal 30.0.1 as published, plus Rune's
`vendor/wgpu-hal.patch` — 24 files, 5,768 lines (eight files, 440 lines at `d0eaf332`; 19 files, 2,884 at
`4918969f`; 21 files, 3,784 at `1bded156`; 22 files, 5,264 at `f283329b`).
Applied through our own `[patch.crates-io]`, re-made by `scripts/vendor-patches.sh`.

**Why.** Rune's DX12 backend calls `Surface::set_present_rects` — `Present1`'s dirty rectangles on a sequential
flip-model swap chain, which is how `render::damaged` reaches the screen on Windows — and the method is Rune's
addition. Published wgpu-hal 30.0.1 has no such method, so `check (windows-latest)` failed with

```
error[E0599]: no method named `set_present_rects` found for opaque type `impl Deref<Target = <Dx12 as Api>::Surface>`
   --> rune/src/window/draw.rs:433
```

The same patch also picks one adapter through DXGI without making a device on the others, loads FXC before the first
compile instead of with the instance (Rune's uber shader is precompiled), reads a removed D3D12 device as lost instead
of as a hang (`#1207`), and loads the Windows system DLLs it needs through `LOAD_LIBRARY_SEARCH_SYSTEM32` (`#1250`).

**What we changed.** Nothing — the copy and the patch are Rune's, and the patch file is committed so the change is
readable here.

**What it costs.** 2.5 MB, 86 files, re-made on every `wgpu` bump. Linux and macOS never execute the added code, so the
gate's pictures are unaffected (`scripts/verify.sh` proves that per bump, since the copy is what they build against).

**Drop it when** upstream `wgpu-hal` gains those entry points, or Rune stops patching it. Delete `vendor/wgpu-hal`,
`vendor/wgpu-hal.patch` and the `[patch.crates-io]` line together; `scripts/vendor-patches.sh` fails loudly, naming all
three, when the rev stops listing a crate it carries.

## `naga` — Rune's copy, for constant-folded emit ranges (`#296`)

Copied from Rune's `vendor/naga` at the rev `Cargo.toml` pins: naga 30.0.1 as published, plus Rune's
`vendor/naga.patch` — one file, 157 lines. Applied through our own `[patch.crates-io]`, re-made by
`scripts/vendor-patches.sh`. New in the `1f1d68c4` rev's patch list.

**Why.** naga's pipeline-constants pass rewrites each WGSL function's expressions and then remaps every
`Statement::Emit` range by looking up its first and last handle in `new_pos`. When a constant expression folds onto a
handle that already exists, several old handles map to one new one, and the Emit range stretches across expressions
the original did not emit — or inverts. Rune compiles its interface shaders through naga at runtime with
pipeline-overridable constants, so a malformed range is a shader that fails validation rather than a picture. The
patch records the range of expressions each old handle produced and rebuilds the Emit as the contiguous span from
the first old handle's start to the last one's end, which is exact even when a fold appends nothing.

**What we changed.** Nothing — the copy and the patch are Rune's, byte for byte.

**What it costs.** 4.9 MB, 162 files, by far the largest copy here, and it is in the gate's Linux build through
`wgpu` → `naga`. The patch is in the shader compiler, not in its output: a shader that compiled before compiles to
the same program, and one that would have failed now compiles. The gate's pictures are the proof it did not alter
valid shaders.

**Drop it when** naga publishes the fix and Rune stops patching it. Delete `vendor/naga`, `vendor/naga.patch` and the
`[patch.crates-io]` line together.

## `sctk-adwaita` — Rune's copy, for the Wayland frame's rounded corners (#247)

Copied from Rune's `vendor/sctk-adwaita` at the rev `Cargo.toml` pins: sctk-adwaita 0.10.1 as published, plus Rune's
`vendor/sctk-adwaita.patch` — 7 files, 1,138 lines (5 files, 1,033 at `4918969f`). Applied through our own
`[patch.crates-io]`, re-made by `scripts/vendor-patches.sh`.

**Why.** From `#1188` on, Rune draws a decorated Wayland window's content rounding its bottom two corners under the
adwaita client-side frame: the frame's one-point border follows the same arcs, and its shadow reaches over the window's
foot. `AdwaitaFrame::content_corner_radius` is Rune's addition to the published crate, and `rune`'s `window::corners`
asks for it — through `winit`, which depends on `sctk-adwaita` and inherits **our** patch because our `winit` copy is a
path dependency of the workspace root. Published `sctk-adwaita` has no such method, so the alternative is a `rune` that
does not compile on Linux.

**What we changed.** Nothing — the copy and the patch are Rune's, byte for byte, and the patch file is committed so the
change is readable here. This one is a *patch of a dependency of a patch*: `vendor/winit` is ours, and it resolves
`sctk-adwaita` through this entry rather than from crates.io.

**What it costs.** 240 KB, 26 files, re-made on every `sctk-adwaita` or `winit` bump. It is in the gate's Linux build
(`cargo tree -i sctk-adwaita` → `winit` → `rune`), so a patch that stops applying is a red gate, not a red job on a
platform nobody runs. The pictures do not move: headless captures draw no window frame; what changes on screen is the two
bottom corners of a real window under a compositor that defers decorations to the client.

**Drop it when** upstream `sctk-adwaita` gains `content_corner_radius` and the arc-correct border, or Rune stops
patching it. Delete `vendor/sctk-adwaita`, `vendor/sctk-adwaita.patch` and the `[patch.crates-io]` line together; this
script will not let the line outlive the rev's list.

## `parley_engine` — Rune's copy, and the crate that made this rev resolvable at all (#247)

Copied from Rune's `vendor/parley_engine` at the rev `Cargo.toml` pins: parley_engine 0.12.0 as published, plus Rune's
`vendor/parley_engine.patch` — ten files, 994 lines (708 at `4918969f`; 778 at `1bded156`). Applied through our own `[patch.crates-io]`,
re-made by `scripts/vendor-patches.sh`.

**Why.** Two reasons, and the first is why the pin could move at all. `#861` added
`parley_engine`'s `line-dictionaries` feature to Rune's `rune-text` (Windows: Thai, Lao, Khmer and Burmese line breaks
from ICU4X's baked dictionaries), and that feature exists only in Rune's patched copy: asking for it from crates.io made
the rev **unresolvable**, which is what held the pin at `4af66a06` (#939) while `dev` ran 80 commits ahead. Patching
`parley_engine` here is what puts a crate with that feature in the graph, so the bump is possible at all. The second
reason is what the patch does: UAX #9 rule L1 for a paragraph's trailing whitespace and isolates (BidiTest.txt 770,241 of
770,241, from 644,283 without it), and shaping that stops redoing work from the same inputs — an analyzer keeps its ICU
segmenters, a run's and a style's metrics are made once per font instance and size, 14% off a text's shaping with the
layouts identical.

**What we changed.** Nothing — the copy and the patch are Rune's, byte for byte.

**What it costs.** 336 KB, 24 files, re-made on every `parley` bump. It is in the gate's Linux build through
`parley 0.12` → `parley_engine`, so the wall's own text is shaped by the patched engine and the gate proves it every run.
The L1 fix could move a paragraph whose text ends in whitespace; the wall's labels do not, and the capture review for
`#247` found the text moved by sub-pixel rounding only.

**Drop it when** `parley_engine` publishes both changes (the shaping caches and L1) *and* `line-dictionaries`, or Rune
stops asking for the feature. Then delete `vendor/parley_engine`, `vendor/parley_engine.patch` and the
`[patch.crates-io]` line together.

## `accesskit_windows` — Rune's copy, because UI Automation is Windows' own (#247)

Copied from Rune's `vendor/accesskit_windows` at the rev `Cargo.toml` pins: accesskit_windows 0.35.2 as published, plus
Rune's `vendor/accesskit_windows.patch` — six files, 2,185 lines (1,893 at `4918969f`). Applied through our own
`[patch.crates-io]`, re-made by `scripts/vendor-patches.sh`.

**Why.** Rune's Windows accessibility adapter reports headings and landmarks with `HeadingLevel`, `LandmarkType` and
`LocalizedLandmarkType` — what Narrator's and NVDA's heading and landmark navigation read — and answers a field past its
64 KiB text-run limit from the field's value (`src/long_text.rs`). Both are Rune's additions; the published crate has
neither, so a consumer gets an adapter that compiles and then says nothing useful. It is **Windows only** and is not in
the gate's Linux build: `check (windows-latest)` compiles it, which is the only proof CI can give.

**What we changed.** Nothing — the copy and the patch are Rune's, byte for byte.

**What it costs.** 356 KB, 19 files, the largest patch of the AccessKit copies by line count (2,185 lines across six
files), re-made on every AccessKit bump. It was already in the pinned rev's `[patch.crates-io]` at `4af66a06` and this repository did
not carry it then: nothing on Linux or macOS noticed, because the crate is not in either graph. That is the whole reason
`scripts/vendor-patches.sh` now derives its list from the rev instead of naming two crates (#247).

**Drop it when** upstream `accesskit_windows` reports headings and landmarks itself, or Rune stops patching it. Delete
`vendor/accesskit_windows`, `vendor/accesskit_windows.patch` and the `[patch.crates-io]` line together.

## `accesskit_atspi_common` — Rune's copy, for a levelled item's own set size (`#296`)

Copied from Rune's `vendor/accesskit_atspi_common` at the rev `Cargo.toml` pins: accesskit_atspi_common 0.21.1 as
published, plus Rune's `vendor/accesskit_atspi_common.patch` — one file, 446 lines (115 at `4918969f`). Applied through
our own `[patch.crates-io]`, re-made by `scripts/vendor-patches.sh`. New in the `1f1d68c4` rev's patch list.

**Why.** AT-SPI exposes `setsize`/`posinset` for a list row or a tree item. A levelled item in a flat tree carries
its own level's set size, but the published crate asks the container first: a container then reports its number of
children as its own sibling set size, and a second-level tree item answers with the root's count instead of its
level's. Rune's patch reads an item-like node's (and a `Row`'s) own `size_of_set` before falling back to the
container, so a screen reader says "3 of 7" about the right seven. It is **Linux only** and is in the gate's build
through `accesskit_unix` → `accesskit_atspi_common`, which means the gate compiles it on every run.

**What we changed.** Nothing — the copy and the patch are Rune's, byte for byte, with its own test.

**What it costs.** 248 KB, 19 files, re-made on every AccessKit bump. It cannot move the pictures: it changes what a
Linux screen reader hears, not what the window draws.

**Drop it when** upstream reports a levelled item's own set size and Rune stops patching it. Delete
`vendor/accesskit_atspi_common`, `vendor/accesskit_atspi_common.patch` and the `[patch.crates-io]` line together.

## `accesskit_unix` — Rune's copy, for a table cell's AT-SPI interface (#344)

Copied from Rune's `vendor/accesskit_unix` at the rev `Cargo.toml` pins: accesskit_unix 0.24.1 as published, plus
Rune's `vendor/accesskit_unix.patch` — three files, 121 lines. Applied through our own `[patch.crates-io]`, re-made by
`scripts/vendor-patches.sh`. New in the `1bded156` rev's patch list.

**Why.** AT-SPI exposes a table cell's place, span and table through the `TableCell` interface; the published adapter
registers none, so Orca cannot read a merged cell's span. Rune's patch adds the interface, and it is the other half of
the `accesskit_atspi_common` copy above: the common copy answers the cell's row/column/span, and this one serves those
answers on the bus. It is **Linux only** and is in the gate's build through `accesskit_unix` → `rune`, which means the
gate compiles it on every run.

**What we changed.** Nothing — the copy and the patch are Rune's, byte for byte.

**What it costs.** 224 KB, 29 files, re-made on every AccessKit bump. It cannot move the pictures: it changes what a
Linux screen reader hears, not what the window draws.

**Drop it when** upstream `accesskit_unix` serves `TableCell` itself and Rune stops patching it. Delete
`vendor/accesskit_unix`, `vendor/accesskit_unix.patch` and the `[patch.crates-io]` line together.

## `accesskit_macos` — Rune's copy, for headings VoiceOver can find (#247)

Copied from Rune's `vendor/accesskit_macos` at the rev `Cargo.toml` pins: accesskit_macos 0.27.2 as published, plus
Rune's `vendor/accesskit_macos.patch` — seven files, 1,589 lines (six files, 1,176 at `4918969f`). Applied through our
own `[patch.crates-io]`, re-made by `scripts/vendor-patches.sh`.

**Why.** From `#975` on, Rune reports headings to NSAccessibility as AppKit's `AXHeading` with their level as the value
(the published role, `Heading`, is none VoiceOver knows), so VoiceOver's rotor and VO-Command-H find them; its
accessibility children, focused element and hit test answer from the superclass off the main thread instead of racing
the main thread's borrow; and a field past the 64 KiB text-run limit keeps its line, string and selection ranges. All
three are Rune's additions. It is **macOS only** and is not in the gate's Linux build: `check (macos-latest)` compiles
it.

**What we changed.** Nothing — the copy and the patch are Rune's, byte for byte.

**What it costs.** 228 KB, 16 files, re-made on every AccessKit bump. Unlike its Windows twin this crate is new in the
pinned rev's patch list since `4af66a06` (it arrived with `#975`), so this bump is where the wall starts carrying it.

**Drop it when** upstream `accesskit_macos` reports headings as `AXHeading` and is re-entrant off the main thread, or
Rune stops patching it. Delete `vendor/accesskit_macos`, `vendor/accesskit_macos.patch` and the `[patch.crates-io]`
line together.
