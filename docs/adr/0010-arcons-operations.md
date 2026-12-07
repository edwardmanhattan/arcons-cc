# ADR-0010 — Arcons Operations: a third client, and the chain is the data

- Status: proposed
- Date: 2026-12-07
- Ticket: [#348](https://github.com/edwardmanhattan/arcons-cc/issues/348), epic
  [#347](https://github.com/edwardmanhattan/arcons-cc/issues/347)
- Context: ADR-0002 (the wall is read-only), ADR-0009 (the desk writes the feed),
  `docs/minos-backend-postman.json` (the operations contract), Rune's pin `1bded156`

## Context

Minos has an operations domain. An **operation** is a planned force with a lifecycle
(`planning → preparation → execution → closure`), a roster of hulls, a forest of posts and hull slots,
a commander on every post, and a set of fields that say what the operation is for. The API is written
for a CMS client: application permissions on `/system/operations`, whole-operation responses after
every mutation, field-keyed 400/409 errors, batch roster adds with per-request receipts, and no live
event stream.

Neither application in this repository can be that client. The wall's account is read-only by
ADR-0002, and a display in an operations room should not hold a token that can delete a plan. The
desk's job is the live feed (ADR-0009): it reports a position for a vessel, with the commander's
authority and the operator's signature. Operations is a table, a form and a tree editor, not a map;
folding it into the desk would make the desk a general CMS by accident. A third binary is the honest
shape.

The plan and its tickets live in epic [#347](https://github.com/edwardmanhattan/arcons-cc/issues/347).

## Decision 1 — one workspace, `crates/ops`

The app is a binary crate in this workspace, `cargo run -p ops`, in `members` and `default-members`
beside the wall and the desk. It reads the wall's tokens through `arcons-cc`, uses the same Rune pin,
and is built and tested by `scripts/verify.sh`.

What that costs, stated plainly:

- The gate now builds three binaries. A red ops test is a red wall PR; the reverse is true too.
- The Debian route still packages the wall and the desk. The ops app is **not** in the `.deb` in this
  ticket; packaging it is a later decision, not a silent fourth artefact.
- **`INV-01…12` stay claims about the wall.** The ops app gets its own tests, and
  `tests/invariant_coverage.rs` does not grow a line for a form. The absence rules are still the
  absence rules: a missing echelon, commander, hull or window end is a state, not a zero.
- The ops crate depends on the wall's crate for tokens and the Minos vocabulary, never the reverse.
  Nothing in the wall names the ops app.

Rejected: a module inside the wall's binary (the wall's process must not hold a token that writes a
plan); a screen inside the desk (ADR-0009's charter is the feed, and the desk's account is the wrong
one); a second repository (Rune's pin, the vendored engine, the shared tokens and the Minos vocabulary
would duplicate on day one and drift after).

## Decision 2 — its own account, and a read client that cannot write

The ops app signs in as a **CMS account**, not the wall's and not the desk's. It needs `read` on
`/system/operations`, `/system/units`, `/system/users` and `/system/helpers`; the `create`, `update`
and `delete` actions on `/system/operations` as the screens need them; and `update` on `/system/units`
for the readiness appointment. It needs no `/system/live-feed` write and no commander credential.

Configuration is the wall's and the desk's: `$XDG_CONFIG_HOME/arcons-cc/config.toml`, the same
credential reader, mode `0600` or refused. The file is read beside `config.toml` as `ops-credentials.toml`; it does **not** take the wall's
`credentials` key, so one config serves three clients and three secrets stay three files.
`--credentials PATH` overrides for one run.

The wall's `arcons_cc::data::Http` stays GET-only. The ops client is new, in `crates/ops/src/http.rs`,
and ticket #348 gives it read methods only. The first write method arrives with the editor ticket,
beside the screen that needs it, and no wall code path can reach it.

## Decision 3 — `rune-kit` for the controls, the wall's tokens for the look

The app uses Rune's own component kit: `Table` for the register and the fleet, `Select` for the type
and the filters, `TextInput`/`Field` for the brief, `DateTimeField` for the window, `Dialog` for the
readiness and batch sheets, `Canvas` + `ZoomPan` for the chain, and Rune's typed in-app drag
(`DragPayload`, `accepts_payload`, `on_payload_hover`, `on_payload_drop`) for re-parenting and hull
placement. The kit is already a workspace dependency at the pin; adopting it is not a new dependency
and not a Rune bump.

Colours and sizes come from `src/tokens.rs`: the kit is built with `Kit::from_palette` from the wall's
`bg`/`ink`/`accent`, and any ops-only size (`OPS_WINDOW`, `OPS_PAD`, `OPS_ROW_H`, …) is named there.
No colour literal lives in `crates/ops`.

The kit's `DateTimeField` is **local**; it carries no zone. The window is edited as WIB and sent with
`+07:00`, the desk's rule from ADR-0009 decision 3. Extracting the desk's zoned field into a shared
crate is a later option, not a reason to invent a second date parser today.

## Decision 4 — the tree is the data; the canvas is a projection

Every node has a parent (or is a root) and every hull has one place. The editor computes a tidy-tree
layout from that forest — `arcons_cc::ui::tree::layout` is public and takes no supreme root — and the
canvas pans and zooms over it. **A node's screen position is never stored.** A freeform node graph
would make position a second source of truth the API does not have, and two clients would disagree
about where a box belongs.

The model the editor keeps:

- a **post** names its commander (`id_commander`); a **hull slot** names a hull and inherits the
  vessel's standing commander; a node with neither is an empty slot. A node never holds both.
- the tree is a **forest**; several roots are normal, and no super-root is invented.
- **one person is one vertical line**: a commander's appointments must be contiguous — a post and
  those above or below it, never two unrelated branches. The picker shows free, on-chain and
  unrelated candidates, and the server is the last word.
- **readiness is two facts**: an uncommanded roster hull blocks `planning → preparation`; an unplaced
  hull does not. The two lists are never collapsed into one red dot.
- every mutation returns the whole operation. The app replaces the tree and roster from the response,
  keeps the selected node id and the camera, and reverts an optimistic change on a refusal.

## Decision 5 — no map in v1, and no operation/exercise link

An operation's payload has a `viewpoint`, a free-text `area` and a `map_tag`; it has no per-node
geometry. The app therefore edits the viewpoint as latitude and longitude, prefilled from
`GET /viewpoint`, and leaves the wall's map out of the window. A viewpoint picker over the wall's map
thread is a later decision, not a hidden dependency.

Minos has no `id_game` on an operation and no `id_operation` on a game. The app does not invent one;
the epic records the question. The wall can show an operation as a plan (register, tree, fields) but
cannot draw its force on the chart until the backend supplies the join or the geometry.

## Decision 6 — a capture harness beside the desk's

`crates/ops` is an `AppSpec` with named scenes, `--scene`/`--snap` and `--compare`; `scripts/capture-ops.sh`
renders each scene at 1440×900 and `--scale 1`, proves two runs are byte-identical, and compares
against `fixtures/golden/ops/` through the same `arcons_cc::verify::compare` the wall and the desk use.
`scripts/verify.sh` renders every scene the binary lists. A golden is written by `--update-goldens`
and reviewed by a human; the gate compares, it never rewrites.

## Consequences

- The gate's claims grow by one binary and one scene family; the Debian package does not yet.
- The ops account is a new deployment fact: the runbook's permission table gains `/system/operations`,
  `/system/units`, `/system/users` and `/system/helpers`, and the operator gets a third credential file.
- The wall's read-only property is unchanged: the new client lives in a crate the wall does not link
  and the wall's `Http` keeps no write.
- The desk's installation identity is not reused. The ops app has no device id because it authors no
  fixes; its work is the operator's account and the operation's own rows.

## Open questions

Recorded in epic [#347](https://github.com/edwardmanhattan/arcons-cc/issues/347): clearing a node's
commander, an aggregate for the register, a state-change timestamp, the operation/exercise link, a
write route for `operation-types`, cancel/reopen, and `PATCH`'s branch/type fields.
