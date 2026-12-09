# The deslop lens

`deslop-please` is a **review prompt**, not a gate. It reports structural smells — a module cycle, a
tangle, a field walked from outside, a file that grew past a threshold — and every number it prints is
a proxy for a question a reader should ask. It is run by hand, against one module, when a change is
large enough to want a second pair of eyes on the shape.

The workspace is judged by `scripts/verify.sh`. The lens is not part of it: the tool is 0.1.4, its
counts are textual, and a finding is not a proof. Putting it in the gate would make agents optimise the
count instead of the design.

## Running it

The scope must be a **module**, not the crate. `--scope arcons_cc` also lints the workspace's nested
packages and the vendored `maplibre_native`, which are not this app's structure.

```sh
deslop-please --scope arcons_cc::ui .
deslop-please --scope arcons_cc::control .
deslop-please --scope arcons_cc::scene .
deslop-please --scope arcons_cc::data .
deslop-please --scope arcons_cc::live .
```

The invocation the seam epic used was `deslop-please --scope arcons_cc::ui`; the path argument is the
checkout. Read a finding against the code before acting on it. The useful output is the cycle list and
the named tangle; the raw field count is the least interesting number.

## What the numbers meant

The baseline was **98 findings** on 2026-11-25: 79 `field-leak`, 7 `long-file`, 5 `module-cycle`,
4 `shallow-module`, 2 `tangle`, 1 `wide-directory`. The vendored `maplibre_native` findings were out of
scope from the start.

The triage kept three problems:

1. **Module cycles** — the `control::server`/`sessions` set, the `desk::scene`/`ui` set, and the `ui`
   6-set were cut first. The last seven-module set (`config`, `control`, `data`, `live`, `scene`, `ui`,
   `units`) was the app's layering; #322 cut its six non-domain edges: the four leaves (`tokens`,
   `minos`, `selfcheck`, `corpus`) and the `scene` catalog moved behind `State`. The app graph is now
   acyclic. The one remaining `module-cycle` finding is the vendored engine.
2. **The `ui`/`control` seam** — `control` named `State`, `MenuItem`, and the menu's re-entrant run
   loop. The seam moved the wall's door into `ui/door.rs`, made the menu a value that returns an
   `Intent`, and made `control::Host` a passive mailbox that `State::answer` drains. In production,
   `control` names no `ui` type; every `crate::ui` left in `src/control*` is inside a `#[cfg(test)]`
   module. The 82-thing tangle is gone.
3. **File layout** — the long files that remain are either the wall's own session module or tests; the
   accepted list is below.

The seam's structural result is described by the tickets that shipped it (#306–#331). The lens was not
installed on the machine that finished the epic, so this page does not invent a fresh count: run it
with the commands above and read the cycle list first.

## Accepted exceptions

These are deliberate. A future lens run will report them; they are not a defect and should not be
"fixed" by moving code without a reason.

- **The vendored tree.** `vendor/maplibre_native`, the nine Rune patches under `vendor/`, and anything
  they pull in are upstream's shape. The lens is scoped to this app's modules; do not widen it.
- **`src/ui/mod.rs` is one module, about 7,200 production lines.** It is the wall's session: the
  frame, the workspaces, the panes, the interactions and the view that reads them. The seam moved the
  door (`ui/door.rs`), the vocabulary (`src/verb.rs`), pairing, tiling and the corpus out of it; what
  is left is one state record read in one place. Splitting it further would trade one long file for a
  dozen files that share the same private things, which is more reader load, not less.
- **`src/control/relay.rs` is about 2,100 lines.** The relay's carrier, pairing, backoff and tests are
  one protocol; the file is long because the protocol is.
- **The public fields on `ui::State`.** The seam's design proposed a separate `Facts` view; the
  shipped slices kept `State`'s fields public because the view, the scene builder, `verify` and the
  tests all read the same record in the same crate, and a second read view would drift from it. `State`
  owns the wall; `ui/door.rs` is the only place an `Intent` is settled. A field being public is the
  wall's shape, not a second source of truth.
- **Test-only long files.** `src/control.rs`, `src/scene.rs`, `src/ui/view.rs`,
  `crates/desk/src/ui/mod.rs` and `src/verify.rs` are long because they hold the cases that prove the
  behaviour; the production code lives in the modules beside them.
- **Shallow modules.** `units` is the domain vocabulary; `desk::field` is one widget with its rules;
  `maplibre_native::bridge` is the FFI seam. A shallow module that names one thing is not a depth
  problem.
- **`config` at 40/78.** Configuration, the environment, the files and `--self-check` share a boundary
  that is a judgment call; the leaf moves in #322 made `config` read like a setting again, and the
  remaining weight is the CLI.
- **The `src/` wide directory.** The four leaf modules (`verb`, `minos`, `selfcheck`, `corpus`) and
  `tokens` live at the crate root because they are shared by the app and its tools. A `src/leaves/`
  directory would add a hop to every import and hide the point.

## Not doing

No lens in `scripts/verify.sh`. No second read model of `State`. No mechanical split of `ui/mod.rs` or
`relay.rs`. No changes to the vendored tree to make a count smaller.
