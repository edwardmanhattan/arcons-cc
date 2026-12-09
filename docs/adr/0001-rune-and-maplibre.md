# ADR-0001 — Rune for the interface, MapLibre Native for the map

- **Status:** accepted (scaffold, #2)
- **Date:** 2026-11-06
- **Deciders:** Edward Manhattan

## Context

A wall display has three jobs, and they pull in different directions: draw a map that moves, put
readable text on it from across a room, and stay up for hours unattended. v0.1 has to do all three
with no network at cold start and no display at verification time — a capture nobody can take in CI
is a claim nobody can check.

That last constraint decides most of this. We need a UI stack that renders **headlessly to pixels**,
from a fixed clock, so a capture is reproducible and a test can count what is in it.

## Decision 1 — Rune

`rune` (github.com/anomalyco/rune), **pinned by rev**:

```
rune = "04389ed930177f1f475ff3de5249304545b3d5b4"
```

Why:

- **Headless is a first-class mode, not a testing afterthought.** `--snap` renders a scene to PNG,
  `--tree` dumps the element tree, `--script` drives input on a virtual clock. That is exactly the
  "headless scene + pixel assertion" rung of `docs/verification.md`, and it is why `INV-11`
  (same fixtures + same clock ⇒ byte-identical PNG) is reachable at all.
- **The renderer, text and springs are in-process.** No windowing toolkit's theme, no webview, no
  system font, so a capture does not vary with the machine's settings.
- Same code path native and headless: what CI proves is what the wall draws.

Costs we accept: it is pre-release, so a rev bump is a deliberate act; `rune` on crates.io is a
different project (the Rune scripting language), so every dependency line carries `git =`; and it is
large — the build pulls a few hundred crates and wants Vulkan.

The pin is by **rev, never `branch = "dev"`**: `dev` moves, and a wall display that silently changes
renderer is not verifiable. `tests/doc_claims.rs` (#12) will fail if this ADR and `Cargo.toml`
disagree about the rev.

### The rev, and what we now take from upstream (#65)

Was `7ead7d63fcf6f9dd9669385a8b90e2ae80015d7b` (2026-11-06); now
`46cfcd64cf348ea9391c5db01f0d488c548d74d9` (2026-11-09), 159 commits on. Nothing in `src/` changed for
the bump: these are things we **intend to use**, not things this commit switches on. Each is a
sentence, because an ADR that lists an API without saying what it buys is a changelog.

- **`Tx::clock` / `Tx::wake_at`** — timers are events, so the 1 Hz keep-alive (#43) becomes a wake
  rather than a thread, and the Multi View render budget (#64) can be scheduled per pane without a
  thread per pane. Not adopted yet: today's threads are the working version, and a rewrite belongs in
  those tickets.
- **Focus as an API** (`Tx::focus`, `El::autofocus`, `ModalFocus`, `El::focus_fill`) — "the active
  pane" with a focus ring is upstream's model instead of our own key routing, which is what #64's
  panes need and what `card-open` fakes today.
- **`rune-kit::shell::TabStrip` / `TabDragState`**, with `Reorder` and `El::matched_crop` — drag to
  reorder with the incoming gap drawn where the dragged thing will land. That is #64's drag-to-swap,
  already written and public upstream; we write the adoption, not the interaction.
- Smaller, and the reason `El` is worth re-measuring upstream: `El` is 192 bytes with in-place
  builders (#337), popup tooltips, scroll modes and RTL. None of it is load-bearing for v0.1.

### Bumped again: `46cfcd64` → `b73010b` (#79)

54 commits on, 2026-11-09, and the reason is the v0.2 pane work rather than the renderer: `rune-kit` grew
**`image_zoom`** (`Stage`, `Preview`, `ImageZoom` — a full-window layer over a live element with zoom, a
close affordance and Escape, which is the shape of "full-size this pane for a moment", #85), and the
60-ish handlers between the pins are fixes we would otherwise work around. Nothing in `src/` changed for
the bump; the only visible difference is **text rasterisation** — the wordmark and the card's glyphs, at
the same positions, which is what the eight goldens' diff was before they were regenerated. What the pane
backlog needs *already existed* at `46cfcd64` and needs no bump: `rune-kit`'s `menu` (including
`context_menu` at a `PointerPress`), `dialog`, `overlay::scrim`, `text_input`, `segmented`, and
`shell::{SplitView, PaneState, PaneMotion}` — so #80–#84 are API work we have, and #85 is the one the bump
buys.

Two things about *our* code that the bump did not fix, and #84 records: `Drag::x`/`y` are **element-local**
(`runtime/input/gesture.rs`), and a drag reaches the element that was **pressed**, not its ancestors — so
the pane drags were computing drops from the wrong point and the map's drag never fired once panes existed.
Neither is a Rune bug; both were ours.

The bump is not free, and the frame budget is where it shows. **`INV-12`'s raw CPU went up ~7–10%**
(4.09–4.12 → 4.38–4.76 ms per frame with 200 markers, this laptop, Intel iGPU), while the
**reference-machine number went down** (4.23–4.32 → 3.77–4.12 ms) because the fixed calibration
workload upstream got ~20% more expensive in the same bump (machine factor ×0.95–0.97 → ×1.14–1.18).
So the normalised budget — the one the gate enforces — improved, and the honest reading is "our
per-marker work is now a smaller share of a Rune frame", not "Rune frames got cheaper". The ratio
assumes the reference workload is a constant; a renderer bump is exactly when it is not. #48's design
still leaves 3.8–4.1 ms against a limit of 8, so the budget stays where it is; the numbers in this
paragraph are the new measurement.

### Bumped again: `b73010b` → `14e3c5d` (#106)

169 commits on, 2026-11-11. **The new surface was read in full, and one addition replaced a
hand-rolled assumption**: the card's name is the one multi-paragraph, feed-supplied text on the
wall, and it now takes `El::dir_by_paragraph` so each paragraph lays out in the direction of its own
words, as a browser's `unicode-bidi: plaintext` does. A Latin name is one text and lays out exactly
as before — which is why the goldens' diff is rasterisation and not layout — while a right-to-left
name no longer leans on the wall's direction. The other eight replace nothing this tree hand-rolls
yet: it has no tooltip, no scroll view, no web page and no keyboard focus to hand back; the wall's
"focus" is a pane (`Layout::focused`), not an element. Each is listed here with the ticket that will
adopt it, so the next wave cites this shape instead of reinventing one:

- **`El::help`, `help_row`, `help_keys`, `help_side`/`help_above`, `help_when_truncated`** — a hint
  attached to the control it describes, with rows and keycaps, and shown only when a text is cut.
  The wall explains itself in visible rows today ("Enter names it, Escape leaves it as it was"),
  which is the right shape for a keyboard-first wall; a control that needs a hint on hover is the
  pane menu's and settings sheet's chrome, when they grow one.
- **`Tx::return_focus` and `El::press_focuses_below`** — focus handed back to the trigger when a
  menu or sheet closes, and the region under a menu's scrim focused as a press there would. The
  pane menu opens at a right-click point, which is not an element and does not survive the close;
  the settings trigger does, so it is the first candidate when the wall grows a keyboard path to
  the sheet.
- **`El::dir_by_paragraph`** — adopted on the card's name, above. Pane names are operator-typed and
  may be Arabic or Hebrew too, but #83's plate is one line; it takes this when a name can hold a
  newline.
- **`El::unselectable`**, **`El::set_content`** — a web page's text selection and a styled text
  reused with new words. The wall is native and rebuilds its tree per frame, so neither has a call
  site; the first web build and the first templated row will.
- **`Tx::relaunch`** — restart in place with the same arguments, which is what a setting that
  cannot be applied live needs. Nothing in `settings.toml` is in that class yet (#82 is one value,
  applied and written).
- **`El::on_far_from_bottom_under`** — "jump to latest" for a viewport under a frame. The wall has
  no scroll view; a scrollable feed (#11's plot) is where it lands.

What the bump buys beyond the nine, and why it is taken now rather than with those tickets:

- **The window groups its own modules**: `rune::desktop` → `rune::window`, `cursor` →
  `input/cursor`, `pixels` → `image/pixels`, `titlebar` → `window/titlebar`, `windows.rs` →
  `window/`. The public re-exports (`rune::Pixels`, `rune::WindowOptions`, `rune::Display`) are
  where they were, so this is a naming fact: a path written from an old screenshot of the tree is
  stale, and the names above are the current ones.
- **A wall that stays up**: `gpu/health.rs` and `render/gpu_loss.rs` replace a lost device or an
  unconfigured surface instead of panicking the process (#492); a window covered whole by other
  windows rests (#570); `clipboard/secret.rs` clears a secret on a timer. A display that is up for
  hours is the product, and a device loss used to be a coredump.
- **Resizing is layout, not a view run**: a commit whose only change is the viewport re-solves
  layout and re-breaks text, skipping the view. Panes resize on every gutter drag and every full-size
  toggle (#85), so this is `INV-12`'s cadence paid less often.
- **More newest surface for the wave**: `App::on_visibility` (#497) for a wall that is off screen,
  `rune::marks` (#569) for a launch trace, `El::{core_animation, icon_rotation, native_surface,
  surface_anchor, surface_unscaled, video}`, and the new modules later tickets name —
  `el/{help,input,paragraphs}.rs`, `overlay/{presence,lifetime}.rs`,
  `runtime/input/{hover_delay,press_run,key_releases}.rs`, `text/{inline_fit,synthetic_bold}.rs`,
  `render/breaker.rs`.

**Text rasterisation moved again**, exactly as at the last bump: all sixteen goldens differ, and
every difference is glyph pixels on a text row — the wordmark and header status, the card and menu
labels, the name plates, the sheet — with no geometry, colour or marker change. Measured before the
goldens were rewritten: `empty` differed on 1692 pixels of 921,600, confined to the header's 13 text
rows; `picture`, `stale`, `photo` and `settings-dismiss` on 1510, also header text only; the
menu-bearing scenes up to 5,482 where their labels are. `scripts/assert.sh` passed every structural
assertion against the new renderer before `scripts/capture.sh --update-goldens` was run, so the
pictures moved where text is drawn and nowhere else.

The frame budget is unchanged and still clear: two post-bump gate runs measured **2.9–3.8 ms** on
the reference machine for one 1280×720 pane with 200 markers panning (limit 8) and **3.8–10.7 ms**
for four 960×540 panes (limit 14), normalised by the same-run calibration workload. The spread is
the calibration workload's, not the wall's — #79 recorded the same effect — and both ends are inside
the limits, so the bump costs no budget and no budget decision.

### Bumped again: `14e3c5d` → `04389ed`

164 commits on, 2026-11-12. **The changes that move the wall's pixels are named, so the goldens'
diff is attributable rather than assumed** — and this time the direction is the one #130 asked for:

- **A stroke no wider than a device pixel draws as a hairline** (#616), as Chromium draws it. Every
  marker and facility symbol is a stroked glyph, so the antialiased edge of each symbol moves. The
  ink mask at the old threshold is *identical* and its best overlap is at (0,0): positions did not
  move, coverage did.
- **Run cells rasterize at their text's raster factor** (#599), so a count under a scaled tree is as
  crisp as the words beside it. The tree canvas (#127) is the call site, and this **removed the
  8/255 tolerance exception** those two scenes needed in `verify::golden_bounds` (#130): measured on
  lavapipe across two runs, the tree scenes now differ by **1/255**, so every scene keeps the
  two-step colour contract. The rounding counts did not fall (296 and 289 one-step pixels); the
  colour difference did, which is the difference between glyph coverage and glyph shape.
- **A scaled or moving canvas stays centred in its snapped box** (r267), again the tree canvas.
- **One mask fill for the CPU and the GPU** (#622, #630), and masks kept across launches (#684):
  the same bytes on both paths, which is the direction `INV-11` and the golden bounds want.
- `ImageZoom::gliding` (#685) is the predicate a glide-driven camera can poll; the tree camera does
  not glide (`TreeCamera::touched` fits once and stays), so there is no call site yet.

Two hours later the head moved two commits further, `205b8d4` → `04389ed` (the web accessibility
mirror's rebuild cadence and a macOS precompiled-pipeline path); neither touches Linux rendering, so the
pin is the newer rev and the goldens and measurements above stand.

**The goldens were regenerated after the diff was read**: every change is glyph or icon coverage on
a text/symbol row — the header text, name plates, card labels, marker and facility symbols — with no
geometry, colour or marker-count change. `scripts/assert.sh` passed every structural assertion
against the new renderer (`empty` has no marker ink; `panes` has 3 panes and 39 markers each) before
`scripts/capture.sh --update-goldens` was run. The diff is 1,300–13,600 pixels per scene, all at
symbol and glyph edges; the tree scenes are the largest because their text is scaled.

### Bumped again: `04389ed` → `25db9cd`

`04389ed930177f1f475ff3de5249304545b3d5b4` → `25db9cd122a6972816342fdb24db3c4ad0c72e0f`, in both
`rune` and `rune-kit` and in `THIRD-PARTY-NOTICES.md`, in one commit.

**Two commits, 2026-11-12**, and neither draws anything the wall can see:

- **`93fa605c` — *Exercise the sibling cache budget in the layer walk (r298)*.** **Tests only**: it
  tightens the walk in `crates/rune/src/render/layers/plan_tests.rs` so one frame provably keeps one
  sibling cache while borrowing the other (`Disposition::Cached { cache: None }`), and fixes the second
  spec's box to be the 32×16 its label claims. No production file is touched. A test that can now fail
  is a reason to take the rev, not a reason to fear it.
- **`25db9cd1` — *Windows: a launch trace splits the first frame's show (#721)*.** Five
  `crate::marks::mark` calls (`loop.built`, `window.frame_installed`, `frame.first.done`,
  `window.cloaked`, `window.uncloaked`), one of them inside `platform/win32/cloak.rs` (Windows-only
  module), and a changelog entry. `marks::mark` writes a tracing instant; it paints no pixels, and the
  hunk beside the custom title bar is under `#[cfg(target_os = "windows")]`.

So the pixel surfaces this ADR watches — `Text`, `Icons`, `Render`, `canvas`, `image` — are untouched,
and the honest evidence is **zero**: `scripts/capture.sh` reported every scene *identical to its golden,
byte for byte* (no rounding, no tolerance needed) before this section was written. That is the case a rev
bump is not allowed to invent: if a renderer change does not move the wall, the goldens must not move
either, and #134's rule that a bump is a reviewed commit rather than an automation is what makes the
difference sayable.

The rev is taken now because the pin should hold a state we have read, not the state we happened to have
read once: two commits behind is already a diff nobody reviewed, and the two we are behind are the two
easiest to review there will ever be.

### Bumped again: `25db9cd` → `8219692` — 83 commits, and the wall does not move

`25db9cd122a6972816342fdb24db3c4ad0c72e0f` → `82196923fcb43d493353455edab0113cb4493c38`, in both `rune`
and `rune-kit`, in `THIRD-PARTY-NOTICES.md`, and in `Cargo.lock`, in one commit. This is not the two-commit
bump of #134; it is **83 commits, 352 files, +26,638 / −1,583**, filed by the upstream tracker as #159 — the
largest range this pin has ever taken, and the first where the honest evidence is expected to be *something*
rather than *nothing*.

**What it is made of.** Twenty commit subjects are Windows platform work (occlusion and covered draws, CPU-first
hand-over, `ITaskbarList3`, jump lists, D3D12 idle threads, vendored winit), two are macOS (CoreText fallback
weights, the Dock's badge), and of the rest, eight are text or fonts, six are accessibility and focus, and the
tail is media locking, video layers, notifications, Luau, and three r281 layer-cache fixes. Sixteen of the 83
touch the pixel surfaces this ADR watches (`text/`, `render/`, `edit.rs`, `rune-kit`'s search) — 23 files, +1,469
— and 7,849 more lines arrive in `vendor/parley_engine`, the shaping engine the text commits are built on.

**Every one of those sixteen is either a cache behind a claim of identical output, or a script this wall does
not write.** Grouped, because that is the review:

- **Shaping and glyph coverage.** `#725` gives the vendored parley engine mixed-direction text (itemisation, an
  isolate-aware shaper, an LRU of shaped atoms); `#745` CJK forms and language; `#788` a line-break strictness
  switch; `#789` Hiragino's weights; `#764` COLR v1 gradients; `#779` a COLR painter 15–40% faster. The wall's
  text is left-to-right Latin in Inter and IBM Plex Mono, and four of those six draw no glyph it has. The two
  that could move a Latin glyph claim the opposite: `#782` states *"every layout is identical (glyphs,
  positions, clusters, line boxes)"* for a 14% faster shaping path, and `#779` states *"every byte of the images
  identical"*.
- **Font resolution, which is the one that could really have moved something.** `#766` replaces Linux's folder
  walk and its `fc-list`/`fc-match` subprocesses with an in-process fontconfig match, and macOS's folder walk
  with CoreText's own fallback. A fallback happens when a character the app's fonts lack is drawn — on this
  wall, an arrow or a symbol inside an operator's own name, never in the fixtures. It also means a cold
  fallback no longer forks a process, which is the kind of change a wall notices at start-up and not in a
  picture. `objc2-core-text` entering `Cargo.lock` is this commit, and it is Apple-only.
- **Caches that only write.** `#746` re-uploads only the atlas rows that hold glyphs when the GPU comes back
  (*"snapshots identical"*), `#784` lets a resting window write its mask cache, and the three r281 layer
  commits rebind parked targets once, bind them against the new outline texture, and composite a cache hit
  with the layer's turn. The wall has no turned instances and no layer cache of its own; the modal scrim is a
  plain draw.

So the picture is the easy half. **The range's real content for us is behaviour a settled golden cannot see**,
and that is what the ticket's integration question was for:

- **Backspace deletes one code point, as Chromium does** (`#764`, `edit.rs` and `edit/input.rs`). Before, it
  deleted a whole grapheme cluster. This is *our* field: `begin_rename` (#83, #113, #139) and the workspace
  chip's rename (#154). A Latin name is unchanged; a name typed with a combining accent now loses the accent
  alone. Named here because it is the one commit in the range that changes what an operator can do.
- **Accessibility changed shape without a pixel moving** (`#726`, `#727`, `#732`, `#734`, `#763`, `#778`): a box
  that only takes a press is no longer a button to a screen reader, tree items and grid cells with a press are
  Tab stops under `Cx::web_focus`, every hover group lights while keyboard focus is inside it, focus falls back
  to a surviving neighbour when its element leaves, and F6 cycles landmarks. The wall's scrims and its pane
  press-boxes are exactly the *"surface that is not a control"* case, and `hover_group_focus` is now
  `hover_group` — the menu's keyboard model (#164) gets its affordance without us building one.
- **Motion has a cause** (`#750`): a commit no input in its window caused mounts and unmounts at once, with no
  entrance transition. The wall animates nothing — `src/units/motion.rs` is motion *semantics* over fixes, not
  a transition — so this is not ours to feel. It is recorded because the day we add a transition, the escape
  hatch is `Tx::animated`, and the difference between a data-driven arrival and an input-driven one becomes a
  decision rather than an accident.
- **`rune::exit_deadline(after)`** (`#787`): a quit that runs long now ends, and says where it waited. The
  wall's `SIGTERM` path already quits **through Rune's own quit path** so the map thread's GL context is
  dropped in order (`src/platform.rs`), which means a map thread that will not let go can hold the process past
  systemd's `TimeoutStopSec` and earn a `SIGKILL`. Arming a deadline after `flush_layout` (#153) is now
  possible and is **not taken here**: a bump is a dependency change, and that is a behaviour change. It is its
  own ticket, [#174](https://github.com/edwardmanhattan/arcons-cc/issues/174).

**What the control-plane epic (#162) gets for free** — the half of the ticket the bump exists to answer:

- **`El::on_background_press`** (#732): a pointer's press on a surface that is not a control, without becoming
  a button or a Tab stop. That is precisely what a remote's cursor press on the water needs (#167), and what
  #154's chip right-click did by hand.
- **`El::labelled_by` / `described_by` / `busy`, `Tx::announce`, `Tx::assistive_technology`** (#732, #734, #778):
  the menu's rows can name themselves from their own titles, a rename can announce its result, and work that
  only an assistive client wants costs nothing without one. The menu's keyboard model (#164) is now
  constructible rather than aspirational.
- **F6 landmarks and focus fallback** (#727): a modal a remote opens has a focus story for the moment its
  control disappears — which is #166, closing panes under a focus ring.
- **`RUNE_REGION_MISS`** (#730): the tool the next budget regression needs, because it names what made a memo
  or region build again. Our frame budget is a gate, so this is the diagnostic that comes with it.
- **Script IME steps** (#735): `{"type": "ime", "preedit"…}` and `{"type": "ime", "commit"…}` drive an
  input method in a headless run. Our fixtures are Latin and typed with `{"type": "type"…}`; recorded because
  it is how a future capture proves typing without touching the machine's layout.
- **Bidi and search folding** (`El::isolate`, `El::dir_by_paragraph`, `text::LINE_BREAK`,
  `rune_kit::search::Fold::for_language`): the wall has no bidi text and no CJK, and its filter matches its own
  vocabulary. Noted, unused — `icu_normalizer` in the lockfile is kit's search folding, not ours.

**The evidence is zero, and this time zero is a claim worth making.** `ARCONS_GOLDENS=exact scripts/capture.sh`
rendered all **40 scenes twice each, and every scene is identical to its golden byte for byte** — no tolerance,
no rounding budget, no one-step pixels:

```
40 scenes, exit 0 — "identical to fixtures/golden/<scene>.png — byte for byte"
```

That is 83 commits, 16 of them in the renderer, and not one pixel of the wall. The gate is otherwise green
(`cargo fmt`, `clippy -D warnings`, 40 scenes plus their assertions, the frame budget), and `Cargo.lock` moved
only the six `rune*` git sources plus two transitives — `icu_normalizer` and the Apple-only
`objc2-core-text` — neither copyleft, both recorded in `THIRD-PARTY-NOTICES.md`.

If a future reader wonders why this section is longer than the bump: because 83 commits is where a renderer
change *hides*, and the only way to say it is not there is to have looked at each of the sixteen places it
could be and to have the goldens say the rest.


## Decision 2 — MapLibre Native (`maplibre_native`)

Why: it renders a style with vector tiles **from a local seed**, which is what "cold start with no
network" requires; it has a `Continuous` renderer that suits a moving camera; and it has a Vulkan
backend on Linux, the same driver stack Rune uses.

**Reviewed for #10 (2026-11-07): keep it.** `docs/research/map-engines.md` compares it against
`maplibre-rs`, `galileo`, `versatiles` and a custom raster renderer on the six criteria that decide
this (offline, text quality, frame cost, licence, packaging, maintenance). It is the only candidate
that meets the first two today — a 2.6 MB seed that renders byte-identically with no network
namespace, and the liberty style's own labels — and the costs we carry (build, vendored patch, and a
full RGBA frame copied through the CPU every frame) are measured there. That document names the
triggers that re-open the question; this ADR changes the day one of them fires.

**The `map` feature is off in the gate**, and that is the design rather than a delay: its build
script fetches and compiles C++, and `scripts/verify.sh` promises *no network, no display, no GPU
beyond software Vulkan, every run*. The projection, the camera and the scheduling are therefore in
`src/map/geometry.rs` and `src/map/thread.rs` with **no MapLibre in them**, and the engine lives
behind `--features map` (vendored at `vendor/maplibre_native`, see `vendor/README.md`).


**The wall's binary is built from the precompiled amalgam** (`scripts/build-wall.sh`, #26). The local
checkout route compiles the same C++ with this machine's compiler, and at `-O2` and above the result
segfaults on the first map frame inside glslang (`-O0` and the debug build are fine, upstream's
artifact is fine). The local route stays for development; the wall gets the artifact upstream built.

Three ways to build the engine, measured on this machine (2026-11-06):

| how | cost | when |
| --- | --- | --- |
| `MLN_PRECOMPILE=1` | downloads upstream's prebuilt amalgam: **378 MB** static lib + 0.5 MB headers, then links. Whole crate built in **46 s**. | the default for a developer, and the only route that never compiles C++ |
| `MLN_LOCAL_REPOSITORY=<checkout>` | compiles the C++ from an existing checkout — no 2 GB clone. **~4.5 min** incremental here. | this laptop, via `~/.cargo/config.toml`, pointing at the TFG checkout it already has |
| neither | clones ~2 GB of C++ and submodules, then builds it | the fallback nobody should pay for twice |

The map seed lives at **`assets/tiles-cache.seed.sqlite`** (2.6 MB, recorded from TFG's cache). It is
embedded with `include_bytes!` so a wall install cannot be missing it beside the binary, and it is
copied to a writable cache on first run because MapLibre writes tiles into the same file. Every
`resources`/`tiles` `expires` row is pinned to 2100 **before** MapLibre opens the cache: the seed was
captured with ordinary HTTP expiry, so without pinning a fresh install asks the network to revalidate
the style and a machine with no network can never report style-loaded.

**Both sides project with the same camera, by construction.** The map thread publishes the camera and
size of the frame it rendered (`map::geometry::Rendered`); markers call `Rendered::project`, which is
the same `project` the picture was drawn against. There is one lat/lon → pixel conversion in the
client, and `INV-04`'s test fails the moment a second one appears.

## Decision 3 — the UI thread never blocks

Reads, the socket and the map each own a thread and a runtime of their own; the view loop reads what
they last published and draws it. Rune's view function runs between frames with `&mut State`, so a
blocking call there stops the compositor's frame loop, not just the request. This is why `reqwest`
carries `blocking` and `tokio` exists at all, and why the socket SDK is vendored.

## Hardware note — the hybrid laptop, recorded because it is load-bearing

This machine's panel is wired to the Intel iGPU; there is also an RTX 2050 that is not driving
anything. Rune picks the adapter and `RUNE_GPU_LOG=1` says which. Recorded here from the scaffold's
own run, on Wayland under Hyprland:

```
rune: GPU "Intel(R) Graphics (RPL-P)" (wgpu; Vulkan, IntegratedGpu, 0000:00:02.0):
      the compositor's GPU; compositor on 0000:00:02.0
rune: a surface draws with wgpu Vulkan on Intel(R) Graphics (RPL-P)
```

Under XWayland (`DISPLAY=:0`, no `WAYLAND_DISPLAY`) the same adapter is chosen, for the documented
reason `lowest power`. **The map must land on that adapter too**: paying a discrete-GPU copy per
frame is a stutter on every pan, and it would show up as `INV-12`'s frame CPU budget rather than as
an error. That is why #5 has to say which adapter it used, not just that it drew.

## Hardware note 2 — the map renders on the compositor's GPU too (#16)

Rune chooses the compositor's GPU. **MapLibre does not, by itself**: it enumerates the Vulkan
physical devices, sorts them *itself*, and takes the first. Measured on this laptop, 2026-11-06,
before the fix:

```
[INFO] {arcons-map}[Render]:      Sorted order:
[INFO] {arcons-map}[Render]:            [0] NVIDIA GeForce RTX 2050
[INFO] {arcons-map}[Render]:        Using "NVIDIA GeForce RTX 2050" with driver: "/usr/lib/libGLX_nvidia.so.615.78.08"
rune: GPU "Intel(R) Graphics (RPL-P)" (wgpu; Vulkan, IntegratedGpu, 0000:00:02.0): the compositor's GPU
```

Every map frame would be shaded on a GPU nobody is looking at, then read back across the bus at 4 Hz —
a laptop that never idles, and (later) an INV-12 budget number nobody can explain.

Mesa's `MESA_VK_DEVICE_SELECT` does not move it: MapLibre picks from its own list. **Limiting the
Vulkan loader to one ICD does**, because then there is only one device to pick. `arcons-cc` sets
`VK_DRIVER_FILES`/`VK_ICD_FILENAMES` from `main`, before any thread starts, choosing:

- `ARCONS_MAP_VK_DRIVER=<path>` — that ICD manifest, verbatim;
- `ARCONS_MAP_VK_DRIVER=off` — leave it to the loader;
- unset or `auto` — **the integrated GPU**, because on a hybrid laptop that is the one the panel hangs
  off and it is what Rune picks. Ad-hoc ranking, not filtering: this machine offers
  `intel_hasvk_icd.json` (Haswell-era) beside `intel_icd.json`, and the legacy one sorts first and
  finds no device on a modern iGPU. `lvp`/`swrast` (lavapipe) is never preferred: it is what a CI
  runner has, not what a wall has.

After the fix, one log line from each half of the window, on the same device:

```
arcons-cc: the map renders through /usr/share/vulkan/icd.d/intel_icd.json — the integrated GPU, where the panel is
[INFO] {arcons-map}[Render]:        Using "Intel(R) Graphics (RPL-P)" with driver: "/usr/lib/libvulkan_intel.so"
rune: a surface draws with wgpu Vulkan on Intel(R) Graphics (RPL-P)
```

Two sharp edges, recorded because they cost coredumps to find:

- A `VK_DRIVER_FILES` path the loader accepts but which drives no usable device makes MapLibre throw
  a C++ exception that nothing on the Rust side can catch: the process aborts. `choose_driver` refuses
  a path that is not a file and ranks the legacy Intel driver away, which covers the two ways to get
  there by accident; the remaining one is a driver genuinely broken on the machine.
- The ICD list is read from the loader's own search paths (`$HOME`, `$XDG_DATA_DIRS`,
  `/usr/local/share`, `/usr/share`), so a distro that keeps manifests somewhere else falls back to
  "the loader decides" rather than guessing.

## What is deferred

| deferred | owner | why |
| --- | --- | --- |
| the map feature inside the gate | #9 | it needs a C++ toolchain or a 378 MB download; the gate stays free of both |
| a test that names the adapter the map got | #16 follow-up | the evidence is two log lines today; an assertable report needs MapLibre to expose its device |
| `vendor/rune` | before v0.1 ships | it is a git dependency today; vendoring makes the build reproducible offline |
| true fullscreen | #8 | Rune exposes it as `Tx::toggle_full_screen`; `--fullscreen` is still borderless at the primary output's size until #8 picks the output and decides when to toggle |
| the exercise plot, orders, participants | #11 | out of scope for v0.1 on purpose |

## Consequences

- Verification works without a display, which is what makes `scripts/verify.sh` the gate.
- A Rune rev bump is a `Cargo.toml` + ADR change in one commit, not a `cargo update`.
- The map's build cost arrives in one prepared ticket instead of on every clone.

### Read and **declined**: `8219692` → `09ab92a5`, because the range cannot build on macOS

The tracker filed #185: `dev` had moved 104 commits past the pin. The range was read the way a bump is read — every
commit that touches a pixel surface named, and the gate run to see what moved — and then it was **not taken**, because
the range does not compile on macOS for anything that depends on Rune rather than being Rune.

**The defect.** `#791` ("Input methods: compositions carry their clauses, and committed text can be converted again")
is the fourth commit in the range, and it makes `rune`'s macOS path call `winit::platform::macos::{set_ime_text,
take_ime_clauses, take_ime_replacement}`. Those functions are not in the published `winit` 0.30.13; they are in
**Rune's own vendored copy**, applied by `[patch.crates-io]` in *Rune's* manifest. Cargo applies patches from the
workspace root only, so an app that depends on Rune by rev gets the unpatched crate and:

```
error[E0425]: cannot find function `set_ime_text` in module `winit::platform::macos`
error[E0425]: cannot find function `take_ime_clauses` in module `winit::platform::macos`
error[E0425]: cannot find function `take_ime_replacement` in module `winit::platform::macos`
error: could not compile `rune` (lib) due to 3 previous errors
```

`check (macos-latest)` is a real gate, so the bump is a red PR. Taking it would mean vendoring `winit` ourselves — 3.1 MB,
175 files, re-made on **every** future bump — to repair a packaging defect in a dependency. That is a project decision
with a permanent maintenance cost, not a bookkeeping one, so the pin held at
`82196923fcb43d493353455edab0113cb4493c38` and #185 stayed open with this analysis — until the section at the end of
this decision paid it.

**What the review found anyway, for the day it is takeable.** The only pixel movement would have been icon edges: with
the range built on Linux, 45 scenes differed from their goldens in `rune::Icon` antialiasing alone — two rows of each
workspace chip's glyph, the pane header's glyphs, the settings glyph (~100 px a scene, brightest channel +45) — from
`#828`, icon elements covered with the op Chromium's Ganesh picks. Nothing else moved: not text (`#862`'s weight
ranges, `#878`/`#872`'s paint caches), not markers (`#885`'s rounded-containment snap on integral rectangles), not the
wheel (`#856`'s Chromium distances — the wall's wheel intents carry their own deltas).

**What would change this decision.** Any of: the IME extensions reaching a published `winit` (or a `rune` feature that
gates them), a rev whose macOS path does not need them, or an explicit decision that this wall vendors `winit` — which
belongs in `vendor/README.md` with the re-vendor step, not in a bump commit.

### Taken: `8219692` → `4af66a0` — 162 commits, and `vendor/winit` becomes ours (#185)

The section above declined the bump because taking it meant owning a patched `winit`. #185 then sat; re-read against
`dev` today, two things had changed.

**The newest `dev` cannot be resolved by anyone.** `0796df5f` is 242 commits past the pin, and `cargo` stops before
compiling:

```
error: failed to select a version for `parley_engine`.
  ... required by package `rune`
package `rune` depends on `parley_engine` with feature `line-dictionaries`
but `parley_engine` does not have that feature.
help: available features: bytemuck, complex-scripts, default, libm, std
```

`line-dictionaries` is a feature of Rune's vendored `parley_engine` only — neither `0.12.0` (what Rune asks for) nor the
published `0.13.0` has it. It arrived with `#861`, the commit immediately after the rev taken here, so the newest rev a
consumer can resolve is `4af66a06b554ba6a489e971eb88b03af1161f448` (`#939`). The pin goes there: **162** commits, not 242.

**The macOS defect had not changed, so the cost was paid rather than waited out.** `#791`'s three functions are still
absent from published `winit` 0.30.13, and there is no winit fork to point a `[patch]` at (`anomalyco/winit` does not
exist). The only way past the pin was the one this ADR named: vendoring it — done as the previous section asked, in
`vendor/README.md` with a re-vendor script (`scripts/vendor-patches.sh`, which takes the copies from the pinned rev),
and not inside a bump commit.

It turned out to be **two** crates, not one. `check (macos-latest)` went green on `winit` alone; `check
(windows-latest)` then failed on `hal.set_present_rects` — Rune's DX12 partial presents, which live in its patched
`wgpu-hal` for the same reason and are missing from the published crate. 2.4 MB, 86 files. The pattern is the one this
ADR is about: Rune's own workspace is not buildable by anyone who depends on Rune, and each fix is a copy we carry.
Both are in `scripts/vendor-patches.sh`, whose `CRATES` list is now the record of what we owe Rune's packaging.

**What the review found: text edges move too, on all 49 scenes.** The character is what the earlier reading predicted —
antialiasing, never geometry. Per scene 2,500–4,000 pixels differ, the largest channel delta 186–214, and every
differing pixel is in the header strip: the title, the workspace chips, the chips' glyphs, the add-workspace icon. The
pane bodies are byte-identical. The chip glyph rows are `#828`'s icon coverage; the text edges are `#862`'s weight
ranges and `#878`/`#872`'s paint caches, now reaching the header's labels. Read at 8×, the digits and the chip outlines
are marginally brighter and softer on the same pixels.

Goldens were regenerated with `scripts/capture.sh --update-goldens` and read before they were taken, as
`docs/verification.md` requires.

**What would take the pin further.** `parley_engine`'s `line-dictionaries` being published (then the remaining 80
commits to `dev` are a normal bump again), or Rune gating the feature. Neither is ours to fix. What is ours is the
cost of the next bump: one `scripts/vendor-winit.sh` run and one review of the pictures.

### Taken: `4af66a0` → `d0eaf33` — 197 commits, and the vendored set becomes the rev's (#247)

#247 was filed against `f54cbcfa`, which was `dev` when it was written. `dev` had moved by the time this was taken:
`git ls-remote … refs/heads/dev` answered `d0eaf332c9c1ff8f3ab599be8e57012a72921c9a`, **35 commits past the issue's
rev** and 197 past the pin (2026-11-13 → 2026-11-19). Both `rune` and `rune-kit` move to it. The issue's `f54cbcfa` was
already superseded before the branch was cut, which is the whole reason the pin is a rev and not a branch: the rev a
review was written against is not the rev a bump takes, so a bump records the one it took.

**The rev resolves, and the vendored `parley_engine` is why.** #939 held the pin because Rune's `#861` asks for
`parley_engine`'s `line-dictionaries`, a feature that exists in no published version. Upstream has since pinned
`parley = 0.12` / `parley_engine = 0.12` with `default-features = false` *and* patched `parley_engine` from its own vendor
tree — so a consumer needs the same copy. Removing our `[patch.crates-io]` line for it fails exactly as it did at #939,
now naming the extracted crate:

```
error: failed to select a version for `parley_engine`.
    ... required by package `rune-text v0.0.1 (…?rev=d0eaf332…#d0eaf332)`
package `rune-text` depends on `parley_engine` with feature `line-dictionaries`
but `parley_engine` does not have that feature.
help: available features: bytemuck, complex-scripts, default, libm, std
```

The feature is asked for under `cfg(target_os = "windows")` and the resolver still sees it on Linux, so this is not a
Windows-only hazard: **no copy, no build anywhere**. The section above guessed the copy would make the rev resolvable;
it is the thing that does.

**The vendored set is now the rev's list, six crates, and it was four at the old rev.** `4af66a06`'s manifest already
listed `parley_engine` and `accesskit_windows` beside `winit` and `wgpu-hal`, and #185 carried two. Neither missing copy
showed: `parley_engine` reached a Linux build only as `parley`'s own dependency, from crates.io and unpatched — enough
while nothing asked it for `line-dictionaries` — and `accesskit_windows` is in no Linux or macOS graph at all. So the pin
stood with half its patches uncarried and every gate green. `d0eaf332` adds `sctk-adwaita` (`#1188`, Wayland's rounded
bottom corners) and `accesskit_macos` (`#975`, headings in VoiceOver). The lesson is the list's *source*, so
`scripts/vendor-patches.sh` now reads `[patch.crates-io]` from the rev's manifest: it copies what the rev patches, fails
with the lines to add when our manifest is short, and fails with the three things to delete when the rev has dropped one.

| crate | at the pin | at `d0eaf33` |
| --- | --- | --- |
| `winit` | 7 files, 313 lines | 16 files, 617 lines |
| `wgpu-hal` | 4 files, 163 lines | 8 files, 440 lines |
| `parley_engine` | in the rev's list, **not** carried | carried, 10 files, 708 lines |
| `accesskit_windows` | in the rev's list, **not** carried | carried, 6 files, 1,785 lines |
| `sctk-adwaita` | not in the rev's list | carried, 4 files, 917 lines |
| `accesskit_macos` | not in the rev's list | carried, 6 files, 1,176 lines |

Beside the rev's six, `[patch.crates-io]` carries one crate for the wall's own reason — `tokio-centrifuge`, patched so
Minos reads the wall's token from the connect frame's `data` (#4). It moves with the socket SDK, never with the pin, and
`vendor/README.md` says when it goes.

What the gate compiles here: `winit`, `wgpu-hal`, `sctk-adwaita` and `parley_engine` are all in a Linux build.
`sctk-adwaita` is now **load-bearing on Linux** — dropping the copy fails the build at our own `winit`, which asks for it:

```
error[E0599]: no method named `content_corner_radius` found for reference `&AdwaitaFrame<WinitState>`
note: `WindowExtWayland` defines an item `content_corner_radius`, perhaps you need to implement it
error: could not compile `winit` (lib) due to 1 previous error
```

`accesskit_windows` and `accesskit_macos` are not in any Linux graph; `check (windows-latest)` and `check (macos-latest)`
are the only places they are compiled, which is why they are the two crates a bump can leave behind without a red gate.

**What moves the wall's pixels.** The app-facing API did not change: `El`, `text`, `icon`, `col`/`row`/`spacer`,
`AppSpec`, `Runtime`, `Cx`, `Tx`, the pointer/wheel/drag events, `shape::Shape`, `tok::TextStyle`, `Color`/`oklch` all
compile and behave as they did, so `src/` is untouched by this bump and the new ways upstream added (`Tx::prepare_text`,
`El::press_on_down`, `El::wheel_scrolls`, `Latest`, `memo`) are not adopted here — they are not renames of anything the
wall does. What moved is under the API:

- `#935` — **text at rest lays out from its box's exact place**, and a leaf's content draws from its exact box rounded
  once on the paint containment's grid, so pens, baselines and glyph masks round where Chromium's do. This is the change
  the captures are: every glyph, in every scene, at the same place.
- `#1147` — text in a scrolling list moves in whole pixels with its box, so a scroll offset or a growth window on a
  fraction no longer leaves text drifting against its row.
- `#963` — text under `El::offset` moves with its box again (the tree pane's camera pan draws through it), and
  side-by-side underlines meet without overlapping a pixel.
- `#948` — a text laid out again in its own box fits, so a shrink-to-fit label (a chip sized to its text) no longer wraps
  its last word at a thousandth of a pixel. It is named because it *could* have changed layout; the captures say it did
  not.
- `#1116` — a colour-only span resolves its ink at glyph emission, before mask dilation and gamma, instead of through a
  separate shaping run.
- `#1035` (`rune_kit::Markdown`'s outside list discs in device pixels), `#943` and `#1050` (glyph atlas pages, grayscale
  edge blending at byte precision — GPU paths, not the headless CPU painter), and `#1188` (a Wayland window's rounded
  corners — the frame, not the pictures) are named for the next reader, not because they moved a capture.

The frame order was refactored (#1236: one `frame::host_step` for the window, overlay, layer, headless and virtual
desktop hosts) and it is a refactor: no frame the wall draws changed phase, no handler ran in a new order, and nothing in
`src/ui/` had to change. The codebase was also split into `rune-core`, `rune-text`, `rune-gpu`, `rune-media`,
`rune-image`, `rune-spell` and `rune-edit` (`#1189`–`#1209`), which changed the lockfile and not one line of ours.

**What the review found: all 51 scenes moved, by sub-pixel rounding, and not one of them by layout.** Differing pixels
(a channel past 2, which is the comparison's own tolerance) run 1,063–11,767 a scene, 134,845 across the set; the largest
channel delta is 23–207. Every scene's best alignment against its golden is **no shift at all** — all nine one-pixel
translations were tried and every one of them matched worse — so nothing reflowed, no chip widened, no line rewrapped.
In one marker label the ink's centroid sits 0.39 device px higher and 0.16 px left of the old one, with the ink's extent
and total unchanged; over the newsroom's eleven text lines the ink in each 60-row band matches within 0.09%, and the
list's ink as a whole within 0.02%. The workspace chip's glyph moves a fifth of a pixel the same way, which is the same
rounding reaching a leaf's content rather than text. Read at 4–8×, the same letters on the same pixels with edges one
step brighter or darker.

Goldens were regenerated with `scripts/capture.sh --update-goldens` and read before they were taken, as
`docs/verification.md` requires; `scripts/assert.sh` answers every structural and colour question on the new captures
before that.

**What could not be run.** `VERIFY_WITH_MAP=1` needs a C++ toolchain this machine does not have, so the map feature is
compiled by CI's `map (macos-latest)` and `map (windows-latest)` jobs alone; `map (windows-latest)` is red for the parked
reason in #228 and that red is expected, not this bump's.

**What would take the pin further.** `parley_engine` publishing `line-dictionaries` would let the wall carry one fewer
copy; until then, a bump is `scripts/vendor-patches.sh` — which now copies whatever the rev patches — one reading of the
picture diff, and a review of the goldens that moved.

### Taken: `d0eaf33` → `2899b3d3` — 306 commits, and five scenes move by sixteen pixels (#280)

`dev` stood at `2899b3d3a41b6c9d00e52884cddfdd66ab71374b` (`#1691`, 2026-11-23) when #280 was written: **306 commits**
past the pin `d0eaf332` (2026-11-19). Both `rune` and `rune-kit` move to it and nothing in `src/` does — the build is
clean with the app's source untouched, so no API the wall uses was renamed or changed behaviour. The new ways upstream
added in the range (`WindowHandle::scale`, `Tx::window_visible`, `Tx::scroll_key_center_at`, `El::on_pill_secondary`,
the menu and Luau additions) are not adopted here: a bump takes the renderer, not every feature beside it.

**The vendored set is still the rev's six, and the copies were re-made.** `scripts/vendor-patches.sh` reads the same
`winit`, `wgpu-hal`, `sctk-adwaita`, `parley_engine`, `accesskit_windows` and `accesskit_macos` from `2899b3d3`, so
nothing was added or dropped. The first two grew with upstream's own patches — `winit` 617 → 1,611 patch lines and
`wgpu-hal` 440 → 1,405 — while the other four are byte-identical; `vendor/README.md` carries the new counts. The
lockfile's one name change is `tiny-skia-path` → `rune-tiny-skia-path` (0.11.4 either way), which now has its own
BSD-3-Clause row in `THIRD-PARTY-NOTICES.md`.

**What could have moved the wall's pixels.** The range is mostly launch and platform work — macOS first-frame
ordering, Windows input and presentation, market and Luau features — and none of that reaches a headless capture. The
commits that do touch drawing are named for the next reader:

- `#1672` — a face's glyphs at one size share a **hinting instance** — and `#1621` — synthetic bold, overlapping ink
  spans and link underlines flatten or cache per line. These are the two text-raster changes of the range, and the
  wall's five moved scenes are glyph edges.
- `#1289` and `#1299` — fragment shapes and the remaining fragment shaders evaluate at **exact pixel centres**, the
  class that moves a stroked edge sitting on a fraction. The desk's moved pixels are its chart's graticule, which is
  this class.
- `#1622` — the CPU rasterizer's segment, image and shadow bounds **stop panicking on sub-texel, degenerate and
  non-finite spans**. Every added branch returns empty or zero for an input the wall does not draw, so it is named as
  a guard rather than as this bump's picture; the captures agree.
- `#1573` — blurred and inset shadows take each corner's own radius; `#1532` — a one-line field clips its overflowing
  placeholder; `#1326` — a sticky fade's bottom snaps to the pixel grid; `#1462` — `aspect_fit` stretches when
  `max_w`/`max_h` exceeds it. Each is a pixel on a shape or a box, and each is named so a later reading can match a
  scene to it.
- `#1591`, `#1599`, `#1609` and the launch series are **frame timing**, not pixels: what is drawn at rest does not
  change, and every scene's two runs are identical (`INV-11`).

**What the review found: no layout moved and no golden needed replacing.** All **51** wall scenes were rendered and
compared; **46 are byte-identical**. Five differ, every pixel by **exactly one step**:

| scene | pixels | where |
| --- | --- | --- |
| `installations` | 15 | the card's text ink |
| `newsroom`, `newsroom-page-2`, `newsroom-story`, `newsroom-story-back` | 16 each | the first glyph column of the rows, at x=16, y=111–644 |

The largest channel delta anywhere is **1/255**, and no pixel differs by more than one step. The best alignment
against each golden is **no shift at all** — all twenty-five translations in a ±2 px neighbourhood were tried and
every one matched worse — so nothing reflowed and no line rewrapped. The desk's four scenes differ by **38–40 pixels
each, all one step, zero changed**, on the chart's 1 px degree graticule (twenty columns and twenty rows, again best
at no shift). `scripts/assert.sh out/installations.png` answers every structural and colour question on the new
capture.

**No golden was regenerated.** Every difference is inside the scene's stated bounds: the wall's lines read
`15 px differ (0 changed, 15 rounding)` and `16 px differ (0 changed, 16 rounding)`, the desk's read
`40 px differ (0 changed, 40 rounding)`. A `--update-goldens` run would rewrite 55 files to move a channel by one
step, which is the noise the bounds exist to absorb; the reviewed pictures are still the reviewed pictures.

**What could not be run here, and what now can.** `VERIFY_WITH_MAP=1` is part of this ticket's gate on this machine:
the prebuilt core means the map feature compiles in seconds (`docs/build-environment.md`), so the hole #152 described
is closed locally and not only in CI. The vendored `winit`/`wgpu-hal`/`accesskit` copies compile on macOS and Windows
only, in CI's `check` and `map` jobs; `map (windows-latest)` remains red for the parked reason in #228, and that red
predates this bump.

**What would take the pin further.** The next bump is `scripts/vendor-patches.sh`, one reading of the picture diff,
and this section again; `parley_engine`'s `line-dictionaries` is still the one feature that keeps a copy, and Windows
still draws through MapLibre's unsupported target. Neither is ours to fix.

### Taken: `2899b3d3` → `1f1d68c4` — 245 commits, two new vendored crates, and no scene moves (#296)

`dev` stood at `1f1d68c4f07f9f814e86b065cffe685f9a694606` (`#1997`, 2026-11-25) when #296 was opened: **245 commits**
past the pin `2899b3d3a41b6c9d00e52884cddfdd66ab71374b` (2026-11-23). Both `rune` and `rune-kit` move, and the workspace
compiles with nothing in `src/` touched — no API the wall uses was renamed or changed. The bump is taken now because
the desk's screen (#294) spends exactly the surface this range reworked: `TextEdit`, `WheelEvent`, drag, and text
clipping; reading the renderer while that code is fresh is cheaper than reading it after the next screen.

The range adds ways the wall does not adopt: `El::elide_middle`/`elide_head` and `line_home_end` on `TextEdit`, the
`ColorScheme` override, `El::no_scroll_anchor`, `El::line_fills` and `PillStyle`'s ring, per-segment icons on
`SegmentedControl`, and the offscreen renderer. A bump takes the renderer, not every feature beside it.

**The vendored set grows from six to eight.** `scripts/vendor-patches.sh` reads the rev's `[patch.crates-io]`, and
this rev patches two crates the pin did not:

- **`naga`** (`a1cfa9cd`, #1815) — 4.9 MB, 162 files, one file and 157 patch lines. Rune compiles its interface
  shaders at runtime, and its WGSL uses pipeline overridable constants. naga 30.0.1's pipeline-constants pass
  rewrites `Statement::Emit` ranges by looking up only their first and last handle; when a constant folds onto a
  handle that already exists, several old handles become one new one and the range stretches over expressions the
  original did not emit, or inverts. The shader then fails with `ExpressionAlreadyInScope`. Rune's patch records
  the span each old handle produced and rebuilds the range from the first old handle's start to the last one's end,
  which is exact even when a fold appends nothing. Without the copy, Rune at this rev can fail to compile a shader
  the wall draws.
- **`accesskit_atspi_common`** (`8a54a0a7`, #1819) — 240 KB, 19 files, one file and 115 patch lines. AT-SPI exposes
  `setsize` for a row or a tree item, and a levelled item in a flat tree carries its own level's count; the
  published crate asks the container first, so a container reports its number of children as its own sibling set
  size and a second-level item answers with the root's count. Rune's patch reads an item-like node's (or a `Row`'s)
  own `size_of_set` before falling back. It is Linux only, and it is in the gate's build through `accesskit_unix`.

The other six copies were re-made, and four grew with upstream's own patches: `winit` 20 files/1,611 lines → 29/2,122,
`wgpu-hal` 12/1,405 → 18/2,690, `sctk-adwaita` 4/917 → 5/1,033, `accesskit_windows` 6/1,785 → 6/1,893.
`parley_engine` (10 files/708 lines) and `accesskit_macos` (6/1,176) are byte-identical. `vendor/README.md` carries
the new counts and the two new sections.

**What could have moved the wall's pixels.** Five commits, named for the next reader:

- `cc051b12` (#1747) — a text input's uninked caret, placeholder and selection now derive from `El::color` instead
  of hardcoded values. This is the one that could have moved the desk's search and rename fields.
- `b21e0f50` (#1755) — truncated text clips to its box, and end truncation keeps the first grapheme. Any wall label
  with an ellipsis is this class.
- `9f35ebad` (#1813) — sub-texel image and scaled-layer crops clamp the upper texel bound to at least the lower one.
  The newsroom scenes are the wall's bitmaps.
- `800f89e9` (#1868) — `min_w`/`max_w` are clamped before `aspect_ratio` transfers them, matching Chromium. The
  desk's chart and unit cards set both.
- `e481c19f` (#1800) — backdrop blur grows past four slots. Named and dismissed: the wall has no backdrop blur; its
  `tx.blur()` is focus, not pixels.
- The hover rewrites (`4bd96797` #1797, `cbf6e396` #1986) and the scroll-bar scoping (`2bef386e` #1799) need a
  pointer, and a capture has none.

**What the review found: no scene moves at all.** All **53** wall scenes and all **5** desk scenes were rendered
twice; every scene's two runs are identical (`INV-11`). **48** wall scenes are byte-for-byte identical to their
goldens, and the same five scenes the #280 bump already bounded differ by the same numbers: `installations` by 15
pixels, `newsroom`, `newsroom-page-2`, `newsroom-story` and `newsroom-story-back` by 16 each, every pixel by exactly
one step (`max Δ1/255`, `0 changed`). All five are inside their stated bounds, so they are rounding, not this bump.
The desk's five scenes are byte-for-byte identical, including both text fields.

**No golden was regenerated.** `--update-goldens` moved nothing: the captures and the reviewed pictures agree. That
is the strongest result a bump can have, and it is the reason to take it while the pin is 245 commits old rather
than 600.

**The lockfile.** One new crate: `moxcms` 0.8.1 (BSD-3-Clause OR Apache-2.0), which `rune-image` uses for the RGB ICC
profile conversion added in `86a5a574` (#1991); it is named in `THIRD-PARTY-NOTICES.md`. `naga` and
`accesskit_atspi_common` lose their registry source and checksum because they are now built from `vendor/`.

**What could not be run here.** The vendored `winit`, `wgpu-hal`, `sctk-adwaita` and `accesskit` copies compile on
macOS and Windows only, in CI's `check` and `map` jobs. `map (windows-latest)` remains red for the parked reason in
#228, and that red predates this bump.

### Taken: `1f1d68c4` → `4918969f` — 340 commits, the vendor's Linux WM state, and no scene moves (#311)

`dev` stood at `4918969f04dce020f63b34e024368a86e5e1857d` (`#2441`, 2026-11-26) when #311 was opened: **340 commits**
past the pin `1f1d68c4f07f9f814e86b065cffe685f9a694606` (2026-11-25). Both `rune` and `rune-kit` move to it, and the
workspace compiles with nothing in `src/` touched. The range is taken now because it is the one the wall's text and
pictures have been waiting on: shaped/positioned text, the text-paint cache, the image atlas and the opacity fold all
moved, and reading them while the desk's text fields and the wall's labels are fresh is cheaper than reading them
after the next screen.

**What could have moved the wall's pixels**, named for the next reader:

- `8bc2ebcd` (#2148) — layer opacity and GPU springs now scale only colour fields when they fold. The wall's
  `panes-drag` pane is drawn at `PANE_LIFTED` opacity, so this is the one scene the change could touch. It did not:
  `panes-drag` is byte-identical.
- `39ffcbe9` (#2405) and `df2e20e8` (#2397) — `PositionedText` is wired into layout, paint, selection and caret
  browsing. It is an opt-in geometry type; the wall's labels and fields use `El::text`/`TextEdit`, not this path.
- `110572c6` (#2403) — text/paint drops throwaway table layouts and compacts the `Inh` scratch. The code paths are
  Markdown tables and the paint builder; the wall draws neither a table nor a rich-text run, and its labels measure
  the same.
- `42b39e4c` (#2260) — the CPU glyph atlas grows lazily from 256 KiB. This changes when pages are allocated, not what
  a glyph rasterises to; the text is byte-identical.
- `307b8b71` (#2242), `807f7a51` (#2120), `e794ddf2` (#2142) — `PaintKeep` now excludes exiting and sticky-held
  subtrees and copies scroll-translated ones. These are animation and scroll paths; a capture is one frame, and the
  newsroom scenes are unchanged.
- `b5603e8b` (#2191), `037775cd` (#2124), `ce1caa8a` (#2115) — image-atlas residency and reclamation. The wall's
  newsroom pictures are the bitmaps these pages hold; the pixels are the same.
- `0efe56a7` (#2095) — the `text_quads` cache is bounded in entries and bytes. A cache bound changes memory, not a
  quad's position; the labels are unchanged.
- `36a50e61` (#2183) — the theme's `SETTINGS_GEAR` hexagon is taller. The wall copies its own icon bodies from the
  catalogue (`src/ui/icons.rs`) and does not use this theme; no wall pixel.
- `022d773c` (#2425) — `RUNE_SYSTEM_FONTS=off` is opt-in. The wall loads its font the way it did.
- `f5ac08be` (#2435), `95d9c7a6` (#2372), `41191bad` (#2373) — `rune-kit`'s segmented metrics, menu padding and
  switch look. The wall draws its own menu, chips and settings rows and does not use `rune-kit`; the desk uses its
  own screen too.
- `4918969f` (#2441) — the DX12 pipeline-state serialization is Windows-only; this gate renders on Linux.

**What the review found: no scene moves.** All **53** wall scenes and all **5** desk scenes were rendered twice; every
scene's two runs are identical (`INV-11`). **51** wall scenes are byte-for-byte identical to their goldens. The two
that differ are the same two #296 already bounded: `installations` by 15 pixels and `newsroom` by 16, every pixel by
exactly one step (`max Δ1/255`, `0 changed`), both inside their stated bounds. The other three newsroom scenes that
were 16-pixel rounding at #296 are now byte-identical. All five desk scenes are byte-identical, text fields included.

**No golden was regenerated.** `--update-goldens` was not run: the captures and the reviewed pictures agree.

**The vendor set stays eight, and this bump needs the new copies.** The first `cargo check` failed with
`wayland_wm_state` and `WindowExtX11::take_wm_state_changed` missing; the new Rune calls both, and the old winit
copy does not have them. `scripts/vendor-patches.sh` re-made all eight from the new rev:

- **`winit`** — 29 files/2,122 lines → **43 files/2,652** (219 files, 3.1 MB). The new Wayland WM state, the
  XDG toplevel icon protocol and the X11 WM-state handshake are the additions.
- **`wgpu-hal`** — 18 files/2,690 → **19 files/2,884**. The DX12 `Create*PipelineState` serialization and the
  Vulkan swapchain `Device::Lost` guard are the additions.
- The other six — `naga` (1/157), `sctk-adwaita` (5/1,033), `parley_engine` (10/708), `accesskit_windows` (6/1,893),
  `accesskit_atspi_common` (1/115) and `accesskit_macos` (6/1,176) — are byte-identical to the copies at `1f1d68c4`.

**The lockfile.** The Rune revs move; two new transitive crates arrive: `windows-registry` 0.6.1 (Windows, MIT OR
Apache-2.0) and `wayland-protocols-plasma` (MIT). Neither is direct or copyleft, so `THIRD-PARTY-NOTICES.md` keeps its
rows and its Rune rev is the only line that moves. `moxcms` remains the one image-stack row.

**What could not be run here.** The vendored `winit`, `wgpu-hal`, `sctk-adwaita` and `accesskit` copies compile on
macOS and Windows only, in CI's `check` and `map` jobs. `map (windows-latest)` remains red for the parked reason in
#228, and that red predates this bump.

### Taken: `4918969f` → `1bded156` — 938 commits, the Linux text gamma, and every scene reviewed (#344)

`dev` stood at `1bded156c8a36e2ccf050fa8725aa518482984fa` (`#3764`, 2026-12-05) when #344 was taken: **938 commits**
past the pin `4918969f04dce020f63b34e024368a86e5e1857d` (2026-11-26). Both `rune` and `rune-kit` move to it, and the
workspace compiles with nothing in `src/` or `crates/desk/` touched. The range is mostly additive — new `rune-kit`
controls, input and focus queries, platform APIs, rendering internals — and the one change that could not be left for
the next bump is the text gamma, because it rewrites the appearance of every label on the wall and of every field on
the desk.

**The API audit found no break on our surface.** Every API the two binaries call still exists with the same shape:
`AppSpec`, `Runtime`, `try_run_windows_with_args`, `WindowSpec`, `App`, `El`, `TextEdit`, `Key`, `View`, `Tx`,
`Color`, `oklch`/`oklcha`, `tok::TextStyle`, `shape::Shape` and `Icon`. The range renames or removes plenty of things
that are not ours to call: `rune-luau` is replaced by pure-Rust `rune-psychoscript` (not in our feature set or
lockfile), the internal modules are split again, and `Tx`'s rare requests move into a box (1,728 → 680 bytes). The
newest commit, `Cx::no_focus_rescue()`, has no counterpart here: the wall's focus is its own pane focus, not Rune's
focus rescue. The additions we did read and deliberately do not adopt in this bump are named in #344; the one that
touches an existing decision is `rune-kit`'s new `TimeField`/`DateTimeField`/`DatePicker`, which is why ADR-0009's
date/time rejection is amended beside this section.

**What moved the pixels: `7e6ffa31` (#2727).** The commit uses Linux Chromium's text gamma for grayscale outline modes
on Linux (Windows and Apple keep the old curve). A bisect over the range is exact: the parent of `7e6ffa31` renders
`workspaces-empty` byte-for-byte against its golden, and `7e6ffa31` moves it by 2,177 pixels with a 40-step channel
maximum. The later text commits add movement to some scenes, and the latest 102 commits (`bb766317` → `1bded156`) add
none: the per-scene counts are identical with and without them.

**What the review found.** All **54** wall scenes and all **5** desk scenes were rendered twice; every pair is
identical (`INV-11`), and every wall `scripts/assert.sh` question still passes. None matched its golden: the smallest
move is `empty` at 2,140 pixels (39-step maximum), and the largest is `newsroom` at 38,025 (56); `panes-chrome` moves
10,598 (225) and `panes-filter` 17,620 (226); the desk's `time-calendar` moves 28,168 (218) and `batch` 32,665 (58).
These are not the one-step rounding #296 and #311 bounded. The pictures were read, the lighter Linux text was accepted
as the wall's text, and the **59 goldens were regenerated from those reviewed captures** — `scripts/capture.sh
--update-goldens` and `scripts/capture-desk.sh --update-goldens`, by hand. The only bound that moved is
`panes-filter`'s one-step rounding allowance, 550 → 900: CI's lavapipe measured 598 after the gamma, and the change
budget stays 200, so a moved row is still red. This is the first bump since #247 whose acceptance criterion is the
pictures rather than "no scene moves".

**The vendor set grows to nine.** `scripts/vendor-patches.sh` read the rev's list and reported `accesskit_unix`
missing; it is now the ninth `[patch.crates-io]` line, with its own section in `vendor/README.md`. The copies were
re-made from `1bded156`:

- **`winit`** — 43 files/2,652 lines → **98 files/7,860** (222 files, 3.2 MB). The key-repeat scoping, the IME
  input-source and marked-text fixes, the swipe navigation, and the monitor deduplication are the new material.
- **`wgpu-hal`** — 19 files/2,884 → **21 files/3,784**. The incremental-present path and the command-pool trim are
  the new material.
- **`sctk-adwaita`** — 5 files/1,033 → **7 files/1,138**; **`parley_engine`** — ten files/708 → **ten files/778**;
  **`accesskit_windows`** — six files/1,893 → **six files/2,185**; **`accesskit_macos`** — six files/1,176 →
  **seven files/1,589**; **`accesskit_atspi_common`** — one file/115 → **one file/446**.
- **`naga`** — one file/157, byte-identical to the copy at `4918969f`.
- **`accesskit_unix`** — new: 0.24.1, three files/121 lines. It serves the AT-SPI `TableCell` interface whose answers
  the `accesskit_atspi_common` copy provides; Linux only, and in the gate's build.

**The lockfile.** The Rune revs move; `Cargo.lock` gains `rune-justify` (MIT) and seven transitive crates —
`ab_glyph`, `ab_glyph_rasterizer`, `owned_ttf_parser`, `ttf-parser` (the `sctk-adwaita` titlebar font path),
`jpeg-decoder` (`rune-image`), `accesskit_android` (Android only) and `wgpu-core-deps-emscripten` (web only) — and
drops `swash` and `yazi`. None is copyleft; all are named in `THIRD-PARTY-NOTICES.md`.

**What could not be run here.** The vendored `winit`, `wgpu-hal`, `sctk-adwaita` and `accesskit` copies compile on
macOS and Windows only, in CI's `check` and `map` jobs. `map (windows-latest)` remains red for the parked reason in
#228, and that red predates this bump.

### Taken: `1bded156` → `f283329b` — 292 commits in three days, one caret phase (#346)

`dev` stood at `f283329b6dccddb8ba5f14e410a44761e273191f` (`#4289`, 2026-12-08) when #346 was taken: **292 commits**
past the pin `1bded156c8a36e2ccf050fa8725aa518482984fa` (`#3764`, 2026-12-05). Both `rune` and `rune-kit` move to it,
and the workspace compiles with nothing in `src/`, `crates/desk/` or `crates/ops/` touched. The range is the usual
mix of platform fixes and additive `rune-kit` work; taking it now keeps the next bump a review rather than a jump.

**The API audit found no break on our surface.** Every API the three binaries call still exists with the same shape.
The additions we read and deliberately do not adopt in this bump are the new `rune-kit` primitives (Sheet, SwipeRow,
NavigationStack, ShortcutRecorder, TextField, ColorPicker), `Kit::with_text_scale`, `TextRole`, `Menu::boundary`,
`Popover` trigger/overlay splitting, `Select::options`, and the media and live-shape APIs: none is needed by the wall,
the desk or the ops app, and adopting one is its own change.

**The vendor set stays nine, and the rev's copies moved.** The first `cargo check` failed inside `rune-text`'s shape
path with `cannot find function with_no_wrap_analysis in crate parley_engine`; `scripts/vendor-patches.sh` re-made
the set from the new rev:

- **`parley_engine`** — ten files/778 lines → **ten files/994**. The new `rune-text` calls `with_no_wrap_analysis`
  for the no-wrap shaping fast path; the published engine does not have it.
- **`wgpu-hal`** — 21 files/3,784 → **22 files/5,264**. The DX12 adapter/LUID and command changes (`#4289`, `#4281`)
  and the Metal device changes are the additions.
- **`winit`** — 98 files/7,860 → **100 files/8,028**. The Windows event-loop and keyboard changes (`#4286`, `#4285`)
  are the additions.
- The other six — `naga` (1/157), `sctk-adwaita` (7/1,138), `accesskit_windows` (6/2,185),
  `accesskit_atspi_common` (1/446), `accesskit_unix` (3/121) and `accesskit_macos` (7/1,589) — are byte-identical to
  the copies at `1bded156`.

**What moved the pixels: `56ed47d49` (#3959).** `CaretStyle` gives the text caret configurable geometry and a smooth
pulse. The capture clock is fixed at two seconds, and the new pulse phase leaves the caret off at that instant in
`workspaces-rename-hidden`: the golden draws a 2×13 caret, the capture does not. The text is unmoved. Everything else
is byte-for-byte: all 54 wall scenes but that one, all 5 desk scenes and all 9 ops scenes matched their goldens. The
one caret capture was read, the phase accepted, and **that golden was regenerated from the reviewed capture** with
`scripts/capture.sh --update-goldens workspaces-rename-hidden`, by hand. No bound moved.

**The lockfile.** The Rune revs move; `svgtypes` 0.15.3 → 0.16.2, `usvg` 0.45.1 → 0.50.0 and `tiny-skia` /
`tiny-skia-path` 0.11.4 → 0.12.0 arrive under `rune-image` (Rune's own `rune-tiny-skia-path` fork stays at 0.11.4
inside its tree). The audio stack gains six MPL-2.0 crates — `symphonia-bundle-flac`, `symphonia-bundle-mp3`,
`symphonia-codec-aac`, `symphonia-codec-pcm`, `symphonia-format-isomp4`, `symphonia-format-riff` 0.5.5 — whose rows
are added to `THIRD-PARTY-NOTICES.md`; `xkbcommon` and `xmlwriter` drop out. No direct dependency and no copyleft
crate beyond the already-named Rune audio set.

**What could not be run here.** The vendored `winit`, `wgpu-hal`, `sctk-adwaita` and `accesskit` copies compile on
macOS and Windows only, in CI's `check` and `map` jobs. This machine checks Linux; the platform jobs are the proof
for the rest.

### Taken: `f283329b` → `f22ab04c` — 118 commits, Linux subpixel text, four goldens reviewed (#365)

`dev` stood at `f22ab04cad8ea08f2fd7641c376a8e48e7aa1989` (`#4547`, 2026-12-09) when #365 was taken: **118 commits**
past the pin `f283329b6dccddb8ba5f14e410a44761e273191f` (`#4289`, 2026-12-08). Both `rune` and `rune-kit` move to it,
and the workspace compiles with nothing in `src/`, `crates/desk/` or `crates/ops/` touched. The range is small and
mostly paint, scroll, IME and platform fixes; it carries the Linux subpixel-order change, which is why the pictures
were reviewed rather than assumed.

**The API audit found no break on our surface.** Every API the three binaries call still exists with the same shape.
The additions we read and deliberately do not adopt in this bump are the macOS `App::on_service`, native window
tabbing, the memory gauges, the Linux accent-color and reduced-transparency queries, and the new `rune-kit` Sheet
padding: none is needed by the wall, the desk or the ops app.

**The vendor set stays nine, and two copies moved.** `scripts/vendor-patches.sh` ran clean on the first `cargo check`
(the new `rune-text` does not move `parley_engine` this time):

- **`winit`** — 100 files/8,028 lines → **105 files/8,563**. The Wayland window-state changes, the macOS IME and key
  view changes, and the Windows window change are the additions.
- **`wgpu-hal`** — 22 files/5,264 → **24 files/5,768**. The DX12 device/sampler/suballocation changes and the Vulkan
  `vkCreateWaylandSurfaceKHR` guard are the additions.
- The other seven — `naga` (1/157), `sctk-adwaita` (7/1,138), `parley_engine` (10/994), `accesskit_windows`
  (6/2,185), `accesskit_atspi_common` (1/446), `accesskit_unix` (3/121) and `accesskit_macos` (7/1,589) — are
  byte-identical to the copies at `f283329b`.

**What moved the pixels: `d0c63fe0c` (#4458).** Text now supports BGR and flat LCD subpixel order on Windows and
Linux. The glyphs' edges change by one step, and on the anti-aliased highlight rows of two dialog rows by two steps;
no glyph, row or picture moved. Four goldens crossed their bounds and were read before regenerating:

- wall `panes-drag` — 4,049 pixels at one step (rounding budget 600);
- ops `commander-picker` — 233 pixels above one step, the largest 2/255 (change budget 200);
- ops `readiness` — 1,505 at one step; ops `add-hulls` — 2,411 at one step.

The other **53 wall scenes, all 5 desk scenes and the other 6 ops scenes** stayed within their bounds (the desk's five
are byte-for-byte identical). The four reviewed goldens were regenerated by hand with `scripts/capture.sh
--update-goldens panes-drag` and `scripts/capture-ops.sh --update-goldens commander-picker readiness add-hulls`.

CI's lavapipe measured the same change differently: `panes-drag` 812, `add-hulls` 652 and `commander-picker` 59,712
one-step pixels (the picker's two highlighted candidate rows shift their tint by one step across the row). Those
three scenes' **rounding** allowances move to 1,200, 1,000 and 90,000 — each the measurement plus about half. The
change budget stays 200, so a moved row is still red; `readiness` was under its existing 600 on CI and keeps it.

**The lockfile.** The Rune revs move and Rune's `procwatch` 0.1.0 joins the graph; no published crate changes and no
direct dependency is added. The notices row names `procwatch` with the Rune bundle, and no copyleft crate arrives.

**What could not be run here.** The vendored `winit`, `wgpu-hal`, `sctk-adwaita` and `accesskit` copies compile on
macOS and Windows only, in CI's `check` and `map` jobs. This machine checks Linux; the platform jobs are the proof
for the rest.
