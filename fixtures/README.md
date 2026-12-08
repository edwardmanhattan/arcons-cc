# Fixtures

Wire-shaped data the tests read. **Fixtures come from the wire** — recorded from Minos, or copied
from the pinned spec — never generated from our own types. A test that round-trips our struct through
our own serializer proves only that we agree with ourselves.

## `scripts/` — input, not data

Rune's `--script` format: an array of timestamped input events (`t` in seconds). `scripts/capture.sh` hands
`fixtures/scripts/<scene>.json` to the renderer when it exists, so a capture can be **driven by a pointer**
instead of by a function call — the only kind of test that catches a gesture that reaches no handler (#80).

| file | what it does |
| --- | --- |
| `panes-pan.json` | presses the border at 50% of the `panes` panel and drags it to 58%, which is the share `panes` sets in code. The two captures are the same picture, so one asserts the other |

`workspaces-switch.json` presses the **third workspace chip** at (221, 27) — the point the header's chips
put it at — so the switch in that capture is the call to `State::switch_to` the press makes, not the
scene's own constructor (#138). Rendered without the script, the capture is workspace 1 with its panes
and the assertion's two halves both fail.

Coordinates are window points at `--scale 1`, and `verify` projects against the layout the gesture must produce.

## `intents/` — a capture driven by the API

An array of `{"at": <seconds>, "intent": {…}}`, the intent written exactly as a client sends it
(`docs/control.md`). A scene that carries one **builds only the wall before the actions** and lets `poll` apply the
steps on the frame clock through `control::apply` — the same door the pointer and the socket use (#172).

| file | what it does |
| --- | --- |
| `workspaces-new-remote.json` | `workspace.from_pane` from the map pane, then `workspace.focus` on the workspace it made. The scene's twin (`workspaces-new`) reaches the same wall by calling `new_workspace_from_pane` in code, and the two captures are **byte-identical**: `fixtures/golden/workspaces-new-remote.png` *is* `workspaces-new.png`, and a test says so |

Curated, not recorded: an intent script is input (like `scripts/`), not wire data. What it must never become is a
second description of the wall — the twin's golden is what decides whether it is right.

## `control/` — the geometry and the exchanges a client mirrors (#220, #224)

Not input, and not wire data: a **contract recording**. `control/tiling/` holds one JSON file per tiling,
written by `cargo run -- --record` from the wall's own functions (`Layout::cells`, `ui::view::panes_on`,
`Layout::drop_for`) — never by hand, and never read from this machine's `layout.toml`, so the files are the
same bytes on every machine. A client in another language (the phone of #217) reproduces them and thereby
knows it agrees with the wall about where a pane is.

Why a file and not a paragraph: three numbers decide where a drop lands and where an edge is, and none of them
is on the wire — `tokens::MIN_PANE_PT` (160), `tokens::PANE_EDGE_BAND` (0.3) and
`config::layout::RATIO_RANGE` (0.05…0.95), plus `tokens::GAP` (8) for the drawn rectangles. A client that
guessed 20% for the band would send `centre` where the wall's own hand sends `left`, so the file carries the
numbers **and** the rectangles they produce.

| field | what it is |
| --- | --- |
| `viewport` | the panel's own points: the rectangle the tiling lands in |
| `numbers` | the four numbers above, as the wall's tokens say them today |
| `panes` | the pane **ids**, in the order the tiling's leaves refer to them |
| `tiling` | the arrangement in `layout.toml`'s spelling (`split`, `ratio`, `a`, `b`, `pane`); a leaf is an index into `panes` |
| `cells` | `Layout::cells`: the tiling, which is what a point is hit-tested against |
| `rects` | `ui::view::panes_on` at `numbers.gap`: the rectangles the operator sees |
| `drops` | a hand holding `dragged` released at `at`: a `retile` on an edge, a `swap`, or `null` for nothing |

**The band's rule, stated once** (`Layout::drop_for`): a release belongs to the pane under it; each of that
pane's four edges is `|point − edge| / span` deep, an edge counts only below `edge_band`, the nearest that
counts wins, and **no edge in band is a swap**. The `drops` in every file are that rule's answers — 0.25 of a
pane's span is that edge, 0.35 is a swap — so a client replays them instead of discovering the difference by
dragging a pane on somebody's wall.

| file | the wall it records |
| --- | --- |
| `one-pane.json` | one pane, where none of the four numbers has anything to say |
| `side-by-side.json` | two panes, an even split |
| `side-by-side-dragged.json` | the same two at 58%, the share `panes` sets in code |
| `stacked.json` | two panes, split on the other axis |
| `dragged-to-nothing.json` | the border dragged to 0: the clamp stops the pane at `MIN_PANE_PT` |
| `narrowest-share.json` | the tightest ratio a resize may send (0.05) — 64 pt, which the clamp lifts to 160 |
| `three.json` | three panes: the right half split again |
| `four-nested.json` | four panes, nested two deep on both sides |
| `window-too-small.json` | a 300 × 200 viewport, too small for two panes: the split halves |

Two rules for this directory:

1. **Re-record, never edit.** `cargo run -- --record` writes every file from the wall; the gate fails on a
   file that differs, a case with no file, and a file no case produces. Editing one so a test passes is a
   client and a wall that agree about nothing.
2. **A case is a wall.** Every tiling is built through the gestures (`Layout::split_with`, `Layout::set_ratio`),
   and a test refuses a case whose cells do not cover its viewport, overlap, leave a pane below
   `MIN_PANE_PT`, or carry a split outside the ratio range.

### `control/session.jsonl` — what the wall answers (#224)

`session.jsonl` is **the wire, recorded**: one JSON object per line,
`{"send": {…}, "expect": {…}}`. `send` is the request as a client sends it (a JSON string instead of an
object is a line that is deliberately not JSON), and `expect` is the wall's answer line **verbatim** — kept
as `RawValue` so a float cannot move by one unit in the last place on the way to the file. Every verb in
`docs/control.md` is sent at least once, every rule and malformed field a client can provoke is exercised,
and the file opens with the projection (`read: "wall"`) before a change and reads it again after one.

It is written by `cargo run -- --record`, which builds a wall from `fixtures/intents/control-corpus.json`
(so no deployment's pane names reach the tree) and drives it through the **wall's own session loop** over a
`Loopback` carrier — the door the unix socket uses (#195) — never by hand. `tests/control_corpus.rs` replays
it through the same loop and fails when the file is stale, when a verb has no exchange, or when a refusal a
client can provoke has no example. `scripts/conformance.sh fixtures/control/session.jsonl` is the same
replay outside the gate, for a client in another language.

Two rules for this file:

1. **Re-record, never edit.** `cargo run -- --record` writes it from the wall; an edit that makes a test pass
   is a client and a wall agreeing about nothing.
2. **No timed exchange.** A `watch` stream (#221) is a race, not a fixture: a coalesced publish is covered
   by Rust tests, where a thread can be held at the moment it happens, and never by a file a machine compares.

## `rest/` — recorded 2026-11-06

From the dev Minos at the commit pinned in `docs/spec/`, with the wall's read-only account. The
server said `127` hulls and `126` of them had never reported, which is the case `INV-02` exists for.

| file | what it is |
| --- | --- |
| `positions.json` | `GET /live-feed/positions`, complete and unedited: every hull, one with a fix, 126 without a `position` key at all |
| `positions-speed-absent.json` | **Derived**: the one recorded fix with `speed_kn` and `speed_ms` removed. The key is gone, not null — the shape the API uses when a device reported no speed |
| `positions-speed-null.json` | **Derived**: the same fix with both set to `null`, the other encoding of the same fact |
| `auth-login.json` | `POST /auth/login` with `return_refresh_token: true`. **Both tokens replaced with `REDACTED-…`**: a token in the tree is `INV-08` broken at rest, and a fixture is not worth that. The payload also carries `must_change_password`, which the pinned `TokenPair` does not model — that is the unknown-field tolerance test |
| `unit.json` | `GET /units/1` |
| `specifications.json` | `GET /units/1/specifications` — one append-only version, every measurement nullable |
| `commander-empty.json` | `GET /units/1/commander` — an empty list, which is a valid answer: nobody has ever commanded this hull |
| `units-page-1.json`, `units-page-2.json`, `units-page-3.json` | `GET /units?page_size=50&page_number=1..3`, recorded 2026-11-09: 127 hulls over three pages, `has_next_page` true, true, false. **Trimmed to the first four rows of each page and the presigned `image_url` replaced with a stable example host** — a presigned URL is a time-limited credential (`INV-08`), and the envelope and `metadata` are exactly as recorded, which is what the paging test reads (#52) |
| `error-401.json` | `POST /auth/login` with an account that does not exist. Junk credentials, so the recording itself holds no secret |
| `error-404.json` | `GET /units/99999999` |

Two rules for adding one:

1. **Record it, do not invent it.** If a case does not exist on the wire (the feed has only one
   reported hull today), derive it from a recording by *removing or nulling a key* and say so in the
   table above. Never write a payload from a struct in `src/`.
2. **Redact tokens, passwords and hostnames** before committing. `grep -r REDACTED fixtures/` should
   find every one, and nothing else should look like a JWT.

## `rest/` — recorded 2026-11-11, the operational resources

From the same dev Minos, with the wall's read-only account, for #107. Nothing was trimmed: the symbol
library is 56 entries and the whole catalogue was recorded. Every `asset_url` is a presigned URL, so
its scheme, host and query are replaced with `https://objects.example.test/…?X-Amz-Expires=REDACTED`
(the path — the object key — is kept); the query is the credential (`X-Amz-Credential`,
`X-Amz-Signature`) and a fixture is not worth an `INV-08` break. The envelope and every key are
otherwise exactly as the wire sent them.

| file | what it is |
| --- | --- |
| `viewpoint.json` | `GET /viewpoint` — `data: {}`, because this deployment has not chosen a view. That is the recorded state: both coordinates absent together, not `0,0` |
| `installation-types.json` | `GET /installation-types` — five kinds in picker order. None carries `symbol_code` on this deployment, which is why the type models it as optional |
| `installations.json` | `GET /installations?active_only=true` — an **empty list**: the dev instance has registered no facilities. A valid answer, and the one that says "draw no facilities", not "the read failed" |
| `tactical-objects.json` | `GET /tactical-objects?page_size=200&page_number=1&active=true` — all 56 active symbols, with `metadata` (`total_records: 56`, one page) |
| `tactical-objects-manifest.json` | `GET /tactical-objects/manifest` — `version: 1`, the same 56 symbols with `asset_key` and `asset_url`, unpaginated |
| `tactical-objects-facets.json` | `GET /tactical-objects/facets` — `total: 56`, six domains (four with `count: 0`) and three categories |
| `tactical-object-placements.json` | `GET /tactical-object-placements` — three marks on the operational map, each embedding its whole `symbol` |
| `unit-organisations.json` | `GET /unit-organisations` — four structures, one per service branch |
| `unit-organisation-1.json` | `GET /unit-organisations/1` — the Navy's structure: one root, seven nodes, nested `children`. Recorded because it is the real id the list named |
| `tni-commander.json` | `GET /tni-commander` — the post, with **no `commander` key**: the post is vacant, which is a real state and not an error |
| `tni-commander-history.json` | `GET /tni-commander/history` — an empty list. Nobody has been appointed yet, so the dev instance cannot record a non-empty history; the field names are pinned by the spec and the drift test |

The empty answers (`viewpoint`, `installations`, `tni-commander/history`) are recorded rather than
worked around. A test that needs a non-empty history cannot get one from this server without appointing
an officer, and inventing the row would be worse than the gap.

## `rest/` — the newsroom, 2026-11-12 (#135)

The dev deployment **answers** `GET /banglinstra/stories` (200, `read` on `/system/banglinstra`) and
`GET /banglinstra/stories/{id}` (404 for a story that does not exist) — but its table holds **zero
stories**, because the intel ingest had put nothing in it. So one file here is a recording and two are
not, and this table says which:

| file | what it is |
| --- | --- |
| `newsroom-stories-empty.json` | **Recorded** 2026-11-12: `GET /banglinstra/stories?scope=international&window=latest&min_confidence=0.5&page_size=25&page_number=1`, complete and unedited. An **empty list** with `total_records: 0`, `total_pages: 0` — a valid answer, and the one that says "no stories", not "the read failed" |
| `newsroom-stories-page-1.json` | **Derived from the pinned spec** (`docs/spec/minos-api.yaml` @ `5758f37`), not recorded: one page of six, 128 stories in total, with the absences the ticket needs — a story with **no `country`**, and a country with **no `place`**. The deployment had no rows to record, and inventing them from a struct in `src/` is the one thing this directory forbids; the field names and the omissions are the spec's |
| `newsroom-story-1.json` | **Derived from the pinned spec**, the same way: story 412 with **three articles, oldest first**, and `source_count: 3` equal to their length. The lead article carries `tone: 0.0` (a measured zero, not an absence); the second has no `event_code` or `quad_class`; the third is `flagged: true` and has no `tone` |

**Replace the two derived files with recordings as soon as the deployment holds stories.** They are
here so the decoder and the request line can be tested today; a recording of real rows is strictly
better, and the moment one exists these two should be deleted rather than kept alongside it.

## `desk/report/` — the desk's write path, 2026-11-23 (#278)

The desk posts one vessel's fix to `POST /live-feed/fixes/relayed`, a route newer than the pinned contract. These
files are what the development deployment answered, written by `scripts/record-desk-report.sh` — **and every one of
them wrote nothing**: a missing field, a hull with no commander appointed, a time older than 30 days, a hull that
does not exist, and a body the route could not read. The script takes the credential from the environment and never
writes the token or the deployment's host into a file.

| file | what it is |
| --- | --- |
| `required-fields.json` | **Recorded**: `{}`, answered `400` naming `id_unit`, `latitude`, `longitude` and `recorded_at` — the body is flat, and those four are required |
| `no-commander.json` | **Recorded**: hull 1, answered `403` on `id_unit` — *"This vessel has no commander appointed, so there is no report to attribute."* |
| `age.json` | **Recorded**: hull 8 (the one hull with a commander), 40 days old, answered `400` on `recorded_at` — the age rule is a field refusal on this route, not a rejected count |
| `no-such-vessel.json` | **Recorded**: `id_unit: 999999`, answered `404` with `data: null` |
| `unreadable.json` | **Recorded**: `"latitude": "-6.1"`, answered `422` on `_request` |
| `created.json` | **Pinned to `docs/spec/minos-api.yaml` @ `minos 496ae25`**, not recorded: `/live-feed/fixes/relayed`'s `FeedRelayedEnvelope → FeedRelayedResult`. Recording one would store a fix for a real vessel, and hull 8's last fix is 56 days old, so an accepted timestamp would move the picture; the file says which it is. It carries `latest: false`, the answer that says a late report did not move the picture |

**Replace `created.json` with a recording the first time a human lets one through** — the script has the lever for
it, `scripts/record-desk-report.sh --write <id_unit> <lat> <lon>`, which sends one live fix for a hull you name and
writes what came back — and keep the `latest: false` case: it is the one an operator is most likely to misread.

## `scenes/` and `golden/` — recorded 2026-11-07

`scenes/feed.json` is the picture the named scenes load: 40 hulls in the `GET /live-feed/positions`
envelope, so a scene parses through the same `FeedPosition` the REST client uses. It is **derived
from `rest/positions.json`**: the envelope and every key are the recorded ones, and the values are
filled in so each trap has one hull (hull 7 never reported, hull 11 is older than the stale
threshold, hull 13 is backfilled, hull 17 has no course, hull 9 is a measured `0.0`). Say so rather
than pretending a dev server produced it.

`scenes/feed-manual.json` is `feed.json` with unit 3's fix carrying the contract's optional provenance
(#288): `manual: true`, `reported_by` and `reported_for` as `FeedActor`s, with the field names pinned to
`docs/spec/minos-api.yaml` @ `496ae25`. It is **derived, not recorded** — the dev feed's only fix is a
device fix — and it exists for the `manual` and `manual-marker` captures and the provenance tests. The actor
names and ids are the scene's; the shape is the contract's.

`scenes/newsroom-international-1.json`, `scenes/newsroom-international-2.json` and
`scenes/newsroom-regional-1.json` are the newsroom scenes' pages (#136): **derived from the pinned spec**,
like the list page in `rest/`, because the dev deployment holds no stories to record. Each is the
`GET /banglinstra/stories` envelope with its `metadata` as the wire sends it — 25 rows, page 1 of 6 (128
records) for International, page 2 of 6 for the same, and page 1 of 3 (61 records) for Regional — and each
carries the absences the ticket needs: stories with **no `country`**, countries with **no `place`**, and
`source_count` from 1 to 7 so the singular is covered. The first titles differ across the three files,
which is what makes "page 2 is not page 1" and "two panes, two scopes" assertable. **Replace them with
recordings** the moment the deployment's intel ingest has rows; the same rule as the `rest/` pair above.

`scenes/newsroom-story.json` and `scenes/newsroom-story-page-2.json` are the two **story details**
(#137), derived from the pinned spec like the pages above: `GET /banglinstra/stories/{id}` is
`{story, articles}`, and each file's `story` is the very row its list page carries — id, title,
`source_count`, source and both clocks — so a header and a row cannot disagree. The first has three
articles, oldest first: a lead with `tone: 0.0`, a person, `event_code` and `quad_class`; a second with
a tone and **no** CAMEO fields; and a third that is `flagged: true` with none of them. Its story has
**no `country`**, which is the dash the capture asserts. The second is the row the `newsroom-story-back`
scene presses on page 2, with two articles.

`scripts/newsroom-story-back.json` presses the detail's `back` word at (622, 86) — the pixel the
`newsroom-story` capture puts it at — so the list's return is proven by a pointer rather than by the
scene calling the function.

`scenes/objects.json` is the `objects` scene's operational layer (#110): **derived from
`rest/tactical-object-placements.json`**, the same three marks and the same coordinates, with two
labels filled in ("North Cardinal 3", "Green cone 7") and the cone's bearing set to 45°. The third
mark keeps the recording's `"label": ""`, which is the unlabelled case the capture asserts. Everything
else — the envelope, every embedded symbol, every other key — is the recorded wire shape.

`scenes/chain-of-command.json` is the `pane-tree` scene's structure (#116): **derived from
`rest/unit-organisation-1.json`** by moving the recorded node 3 (Irjenal) out of Wakasal's subtree and making
it a root — the key a root does not have, `parent_id`, is gone. That is the one thing the recording cannot
show and the forest claim needs: `nodes` is a **forest**, and more than one root is normal. Every field value
is the wire's; nothing was invented. The supreme command is the recorded `rest/tni-commander.json`, vacant,
so the capture also proves a vacant post draws its title and no name.

`scenes/buoy.png`, `scenes/cone.png` and `scenes/light.png` are **stand-ins for the presigned SVG
artwork**: the recorded `asset_url` points at object storage, and a scene may not open a socket
(`INV-11`). Each is a 32 × 32 shape in one exact colour, so the assertion can find the decoded bytes at
a placement's projected point rather than any ink at all. They are repository art, like `hull.png`,
not wire data.

## `ops/` — the operations contract, pinned 2026-12-07 (#348)

The Minos backend carried no live operations on the recording machine, so these are **pinned to the
Postman contract** (`docs/minos-backend-postman.json`, added in `0aa6701`), not recorded. The
register, the brief, the chain editor, the commander picker, the batch and the execution surface
read them. When the backend has an operation, re-record
them from the wire without changing a type; the shapes are the contract's.

| file | what it is |
| --- | --- |
| `operations.json` | `GET /operations` — six summaries. Papua's `time_end` is **absent**, which is a window still being planned and the dash the register draws |
| `operation-1.json` | `GET /operations/1` — the forest and the roster (#350): two roots, a post with a commander, a filled hull slot with its inherited commander, a dashed empty slot, and a leaf whose `children` is omitted. Four hulls, two placed, so the register and the editor share one detail |
| `operation-types.json` | `GET /operation-types` — seven seeded joint types; the create form's lookup |
| `helpers.json` | `GET /helpers` — the service branches the register's branch labels use |
| `users.json` | `GET /users?search=` — the six people the commander picker offers, with rank and NRP; the fixture's node commanders are ids 11–15, and 16 commands nothing |
| `unit-103-commander.json` | `GET /units/103/commander` — newest first, open then closed; the current appointment is the entry with no `to_at` |
| `unit-104-commander.json` | `GET /units/104/commander` — an empty history, the hull that has never been commanded |
| `units-page-1.json` | `GET /units?page_size=25&page_number=1` — eight CMS hulls: 101–104 are on the recorded operation's roster, 105–108 are available; the class and branch names the sheet draws |
| `unit-classes.json` | `GET /unit-classes?page_size=100&page_number=1&sort=name` — the class filter's two names |
| `batch-added.json` | `POST /operations/1/units` with 102, 105 and 106 — `201`, the post-batch operation and the `metadata` receipt: 105 and 106 added, 102 already present. The fixture the results scene reads |
| `operation-execution.json` | `GET /operations/1` at `execution` — the same forest and roster as `operation-1.json`, so the read-only surface is the same operation and not a second shape |

`golden/ops/chain-edited.png` is the editor after a placement and a re-parent: `KRI Z` fills the
empty root slot and `KRI X` moves from `Gugus 1` to `Gugus 2`, using the same model functions the
write path applies optimistically. The detail is still `operation-1.json`; nothing in the scene is a
request.

`golden/ops/commander-picker.png` is the commander picker over `Gugus 1`, with the root's commander
selected: the candidate commands an ancestor, so the tree lights `Operasi Gabungan → Gugus 1` and
the dialog sits to the right of it. The candidate list includes free, on-chain and elsewhere people;
the elsewhere rows are dimmed and name the branch they command.

`golden/ops/readiness.png` is the readiness panel over the recorded detail: `KRI W` is in **MUST
FIX** (never commanded) and both unplaced hulls are in **CAN WAIT**; `KRI Z` is commanded but still
advisory. The register's `READY` column uses the same cache and the same counts.

`golden/ops/add-hulls.png` is the fleet sheet over the recorded detail: the four rostered hulls are
dashed, dimmed and unchecked; `KRI V` and `KRI U` are checked; the destination is `Gugus 1`, so the
primary says `Add 2 and place`. The sheet carries the API's own branch and class filters, the page
footer and the sentence that hulls without a commander can be added now while preparation waits.

`golden/ops/add-results.png` is the same sheet after a partial run read from `batch-added.json`:
`KRI V` is placed under `Gugus 1`, `KRI U` was refused, and `KRI Y` was already in the tree under
`Gugus 2`, so its row offers **Show**. The receipt says 2 added and 1 already on the roster, and the
force tray behind the sheet shows the post-batch counts.

`golden/ops/execution.png` is `operation-1.json` at `execution`: the header says `Running`, the banner
says the force and the tree are fixed from execution onward with no timestamp, and the add controls,
the node menus, the inspector actions and every drag source are absent. The tree, roster, selection
and inspector still read, and `Close…` is the only action.

`golden/ops/<scene>.png` is compared the same way as the wall's: through
`arcons_cc::verify::compare`, with the ops scene's bounds, and only by a human running
`scripts/capture-ops.sh --update-goldens`.

`golden/<scene>.png` is one capture per scene, compared **byte for byte** (`INV-11`). It changes only
through `scripts/capture.sh --update-goldens`, which a human runs after looking at the diff. A golden
that changes in passing is a golden that has stopped being a check.
