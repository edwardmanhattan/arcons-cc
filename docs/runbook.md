# Runbook: putting the wall up

What an operator does from a cold machine to a wall that stays up, and what to check when it does
not. Everything here was run on this machine; where a compositor needed something, it says so.

## 1. Configuration, in the order it is read

Flags win over the environment, and the environment wins over the file. Nothing is read from the
source tree: a credential in a checkout is a credential in a backup.

| setting | flag | environment | `config.toml` |
| --- | --- | --- | --- |
| where the config is | `--config PATH` | — | `$XDG_CONFIG_HOME/arcons-cc/config.toml` |
| Minos REST base | — | `MINOS_BASE_URL` | `minos_url` |
| Centrifugo endpoint | — | `MINOS_SOCKET_URL` | `centrifugo_url` |
| the credential | `--credentials PATH` | `MINOS_REFRESH_TOKEN` or `MINOS_IDENTIFIER`+`MINOS_PASSWORD` | `credentials` (a path) |
| start camera | — | — | `map_center`, `map_zoom` |
| stale threshold | — | — | `stale_after_s` |
| the log | `--log-file PATH` | `RUST_LOG` (level) | — |

```toml
# ~/.config/arcons-cc/config.toml — no secret in this file, so mode 0644 is fine
minos_url      = "https://api.example.internal/api/v1"
centrifugo_url = "wss://api.example.internal/connection/websocket"
credentials    = "credentials.toml"     # relative to THIS file
map_center     = [-6.10, 106.88]
map_zoom       = 11.0
stale_after_s  = 300
```

An unknown key is refused with exit `1` and the key's name. A typo that silently defaulted is a wall
showing the wrong ocean with a configuration that looks right.

## 2. The credential

```toml
# ~/.config/arcons-cc/credentials.toml
refresh_token = "…"        # preferred: nothing to type at boot, and it rotates
```

or, where a refresh token cannot be issued:

```toml
identifier = "wall@example.internal"
password   = "…"
```

```sh
chmod 600 ~/.config/arcons-cc/credentials.toml
```

**A file with any group or other permission bit is refused** — `0644`, `0640`, `0604` all exit `2`
with the mode it found and the `chmod` that fixes it. The check happens before the contents are read:
a file we may not trust is a file whose contents should not be in memory either.

The wall account needs `read` on **`/system/live-feed`** *and* **`/system/units`** (`GET
/units/{id}`, `/commander`, `/specifications`). Feed-only draws a map and fails every click. The
self-check reads one row per resource, so the account also needs `read` on each subject it prints
(`/system/installations`, `/system/tactical-objects`, `/system/tactical-object-placements`,
`/system/unit-organisations`, `/system/tni-command`, `/system/banglinstra`): a missing one is a
`FAILED` row that names it, and exit `4`.

### The operations app's credential

`ops` is the third client (ADR-0010). It reads the same `config.toml` for `minos_url` and the same
`MINOS_BASE_URL` / `MINOS_IDENTIFIER` / `MINOS_PASSWORD` / `MINOS_REFRESH_TOKEN` environment, but its
secret has its own file beside it:

```toml
# ~/.config/arcons-cc/ops-credentials.toml
refresh_token = "…"
```

```sh
chmod 600 ~/.config/arcons-cc/ops-credentials.toml
cargo run -p ops -- --self-check; echo $?   # 0 ok · 1 config · 2 credential · 3 login · 4 operations read
```

It does **not** take the wall's `credentials` key, so one `config.toml` can serve the wall, the desk and
the ops app without one overwriting another's secret. `--credentials PATH` overrides the file for one
run. The account needs `read` on `/system/operations`, `/system/units`, `/system/users` and
`/system/helpers`; `create`, `update` and `delete` on `/system/operations` as the screens need them;
and `update` on `/system/units` for the readiness appointment. It needs no `/system/live-feed` write and
no commander credential. The ops app is not in the `.deb` yet (#348); build it from the workspace.

### Rotating it

1. Issue a new refresh token for the wall account.
2. Write it: `install -m 600 /dev/stdin ~/.config/arcons-cc/credentials.toml` with the new TOML.
3. `systemctl --user restart arcons-cc` — the wall re-reads the credential at startup, once.
4. `arcons-cc --self-check; echo $?` → `0`. If it says `3`, the token was not accepted; the old one is
   gone, so put the previous value back before trying again.

## 3. Before a session: the self-check

```sh
arcons-cc --self-check; echo $?
```

```
0 ok · 1 config unusable · 2 credentials refused · 3 login failed
4 REST read failed · 5 socket refused · 6 map seed invalid
```

One line per check; the exit code is the **first** failure in that order. A healthy wall:

```
arcons-cc 0.1.0 self-check
  config      ok  /home/wall/.config/arcons-cc/config.toml (file · minos from env)
  credentials ok  /home/wall/.config/arcons-cc/credentials.toml mode 0600 · refresh token (from file)
  settings    ok  no /home/wall/.config/arcons-cc/settings.toml, using the defaults (pane gap 0 pt)
  layout      ok  no /home/wall/.config/arcons-cc/layout.toml, opening the default wall (0 workspace(s) remembered)
  control     ok  no wall listening at /run/user/1000/arcons-cc/control.sock (start the display)
  relay       ok  not now (no relay is configured) — this wall works locally
  login       ok  refresh token accepted, access token valid for 900 s
  picture     ok  127 hulls, 126 never reported
  socket      ok  subscribed to live-feed
  map seed    ok  /opt/arcons-cc/assets/tiles-cache.seed.sqlite
ok
```

`settings` is the display's own file, not the configuration: the wall writes it when someone changes a
preference on screen (`settings.toml`, mode 0600, beside `config.toml`). A wall that has never had one is
healthy — the line says which file it looked for and what it used instead.

`control` is the plane a client drives the wall through (#165): the socket's path, and one of three states —
`listening` (the display is up and a `ctl` command can reach it), `no wall listening` (nothing is running; start
the display), or `off (ARCONS_CONTROL=0)` (this wall has no socket on purpose). It is a fact, not a verdict, and
it never changes the exit code: a wall nobody is driving is a wall that is working. `docs/control.md` is the
client's reference.

`relay` is the outbound carrier a phone reaches the wall through (#196): **`not now`** when `ARCONS_RELAY_URL` is
unset — the default, and a wall that works locally — `configured at … (the relay answers)` when the relay accepted the
wall's credential, or `configured at …, but the relay is not answering`. It is the third fact of the same kind: no relay
and an unreachable relay both leave a wall drawing the sea, and neither changes the exit code. The frames are pinned in
`docs/control.md`; a relay that says no to the wall's credential says `the relay refused the wall`, and that one is worth
reading — the wall stops retrying it.

`layout` is the same kind of line about a bigger file (#153): the workspaces, the panes, their cameras and
their names, written a second and a half after the operator stops arranging (`layout.toml`, mode 0600, and
also on `SIGTERM`). A wall with no file opens the default wall; a corrupt one says so and does the same.
Because it is written by the wall, **a service unit that runs the display as one user and restarts it as
another** will not find the previous arrangement — that is a runbook fact, not a bug.

It never prints a token, a password, or a URL containing either. The token line states a *lifetime*
and nothing else; the credential line states the file's *mode* and nothing else.

## 4. Running it

```sh
arcons-cc --fullscreen --no-decorations --log-file ~/.local/state/arcons-cc/wall.log
```

| flag | what it does | notes |
| --- | --- | --- |
| `--fullscreen` | borderless, positioned on the primary output's own geometry | verified on Hyprland/Wayland and on X11 |
| `--no-decorations` | borderless at `--window-size` | for a tiled wall slot: the compositor gives it a size, and a title bar would be something to click |
| `--window-size WxH` | logical points | ignored when fullscreen |

**Verified on Wayland (Hyprland, 2026-11-07):** `--no-decorations --window-size 1100x700` opens a
borderless window at that geometry (screenshot in the #8 PR); `--fullscreen` covers the focused
output. The compositor owns placement: a fullscreen window goes on the focused monitor unless a rule
moves it (`windowrulev2 = monitor 1, class:^(arcons-cc)$`), and a tiled `--no-decorations` window is
sized by the layout, not by `--window-size`.

**Not verified here:** X11, which this machine has no session for. The flag maps to winit's
`with_decorations(false)` for both backends, and the request is documented rather than measured — say
so rather than implying a test that did not run.
WSLg (WSL2's Wayland) has no compositor-side placement of its own and opens at the requested size,
windowed; use `--window-size`, not `--fullscreen`.

Exit codes are the self-check's: a unit file that reports `status=2` says "the credential is
refused" without anyone reading a log line.

## 5. A systemd user unit

```ini
# ~/.config/systemd/user/arcons-cc.service
[Unit]
Description=Arcons Command Center
After=graphical-session.target network-online.target
Wants=network-online.target

[Service]
Type=simple
ExecStartPre=/usr/local/bin/arcons-cc --self-check
ExecStart=/usr/local/bin/arcons-cc --fullscreen --no-decorations --log-file %h/.local/state/arcons-cc/wall.log
Restart=on-failure
RestartSec=10
# The wall ends itself 5 s after `SIGTERM` if its quit is still running (`QUIT_DEADLINE`), so this is a
# backstop, not the mechanism: it must be longer than 5, or systemd's `SIGKILL` arrives first.
TimeoutStopSec=10
# `--self-check` in ExecStartPre means a wall with a refused credential never opens a window at all.
# The GPU variables are the app's own: `ARCONS_MAP_VK_DRIVER` selects the integrated GPU (`#16`).

[Install]
WantedBy=graphical-session.target
```

```sh
systemctl --user daemon-reload
systemctl --user enable --now arcons-cc
journalctl --user -u arcons-cc -f
```

`ExecStartPre=` failing is a service that will not start, which is the right answer: a wall showing a
stale picture from three days ago is worse than a wall showing nothing at all.

`SIGTERM` (what `systemctl --user stop` sends) sets a flag the view loop reads; it quits through the
runtime's own path, so the GL context and the socket are dropped in order and the exit status is `0`.

**The stop has an order, and it is the order that keeps a clean stop clean** (`ui::stop`, #153, #174):

1. `layout.toml` is written while the state is whole. A `SIGTERM` a second after a split keeps the split, and a
   slow disk cannot truncate the file.
2. **The exit deadline is armed** — 5 s, `platform::QUIT_DEADLINE`. If the quit is still running then, Rune says
   on stderr which step it reached, marks `quit.deadline`, and ends the process.
3. The pane map threads are joined, which is the step that can hang.

So a wedged map thread costs a logged stop and not a `SIGKILL`. Read the log for `quit.deadline`: **its absence is
the good news** — a wall that left in order never reaches the deadline, and a wall that was killed at the unit's
`TimeoutStopSec` (the `code=killed, signal=KILL` in `systemctl --user status`) was one whose deadline was set
longer than that timeout, which `tests/doc_claims.rs` refuses to let the two files disagree about.

## 5b. A second screen, if there is one

A fleet is `ADR-0006`: one authority owns the wall, every other screen draws it. On one machine that needs no network at
all — the viewer connects to the wall's own control socket:

```sh
# the wall (as above), then, on the same machine:
ARCONS_AUTHORITY=socket /usr/local/bin/arcons-cc --fullscreen
```

`ARCONS_AUTHORITY=/path/to/control.sock` points at another wall's socket; unset means this process *is* the wall.
**The authority is the only process that reads Minos** (#203): a viewer holds no credential, opens no socket of its own,
and draws the fleet and the ages it was sent — so five screens show one age, and `--self-check` says who holds the
credential.
`arcons-cc --self-check` says which in its `authority` row, because a viewer and a wall answer the same requests and an
operator has to be able to tell them apart. A viewer that cannot reach its authority says so in one line and draws its
own default wall rather than a blank screen.

## 6. Build the binary a wall runs

```sh
scripts/build-wall.sh              # → target/release/arcons-cc
```

Release, `--features map`, and the map engine's C++ taken from **upstream's prebuilt amalgam** rather
than compiled here (#26). The first build downloads that amalgam (~378 MB); after that it is a minute
or two. `MLN_LOCAL_REPOSITORY` — which `~/.cargo/config.toml` sets for development — is cleared by
the script on purpose: compiled on this machine at `-O2` and above, MapLibre's C++ segfaults on the
first map frame inside glslang, while the debug build and the amalgam both render. That is why every
capture in `fixtures/golden/` was taken on a debug build, and why the wall must not be given one.

**A plain `cargo build --release --features map` is refused** — `build.rs` fails the build and prints the
command that works. `MLN_PRECOMPILE` defaults to `0`, so before that guard the trap was silent: `#93` walked
into it while taking v0.1's definition of done, and produced a binary that segfaulted five seconds into a wall
run while every check in the repo stayed green (they all use debug builds).

Frame cost with this binary, warm, 1080p, render plus RGBA readback: **42.5 ms median** (30.9 ms at
720p). Debug is 65.2 / 45.5 ms — `docs/research/map-engines.md` has both rows.

### The packages CI builds

An operator does not have to build anything. The `debian` job in `.github/workflows/ci.yml` runs
`scripts/build-debian.sh` and attaches what it made to the run: a tarball and a `.deb` for **each**
application — the wall (`arcons-cc`) and the desk (`arcons-desk`, the binary is `/usr/bin/desk`).
Download them from the run's *Artifacts*; the run's summary carries the sha256 of each file.

The job runs on `main` and on demand, not on every pull request:

```sh
gh workflow run ci.yml --ref main          # or a branch: --ref <branch>
gh run watch                               # then Artifacts → arcons-debian-x86_64
```

They are built on `ubuntu-24.04`, and **Debian 13 (trixie) is the floor** — not a choice, a consequence.
MapLibre's prebuilt core refers to `__isoc23_strtol` and `__isoc23_sscanf` (glibc 2.38) and to a
libstdc++ newer than 22.04's GCC 11, so a build on an older runner does not link at all; Debian 12
(glibc 2.36) is refused cleanly at install by the `libc6 (>= …)` the package declares, instead of
installing and failing to start.

```sh
sudo apt install ./arcons-cc_0.1.0_amd64.deb     # or: dpkg -i, then apt-get -f install
arcons-cc --self-check; echo $?
```

The `.deb`'s `Depends` is a **table in `scripts/build-debian.sh`**, one row per soname these binaries can
need, because the list is five rows long and a query (`dpkg -S libgcc_s.so.1`) answers for the 32-bit
multilib packages too. `libvulkan1` is added by hand: MapLibre loads it at run time, so it appears in no
`NEEDED` entry. A soname with no row fails the build rather than shipping a package that cannot start.

`libc6` carries a floor read off the binary's own `GLIBC_*` symbols (2.38 or 2.39 on a 24.04 build), so a
machine whose C library is too old is refused at install with a number in the message. The Vulkan
**driver** is a `Recommends: mesa-vulkan-drivers`: a machine without one installs the package and
`--self-check` says what is missing. `--self-check`'s `map seed` row asks
about the **source tree's** `assets/` path, which an installed binary does not have — the map still
draws the offline seed, because it is `include_bytes!`d into the binary. That row is a wart, not a
package problem.

The phone is not packaged here: an APK is an artefact of `phone-android`, and an iOS bundle needs a
Mac (`docs/verification.md`).

## 7. What the startup should say

```
arcons-cc: the map renders through /usr/share/vulkan/icd.d/intel_icd.json — the integrated GPU, where the panel is
INFO minos https://api.example.internal/api/v1 (refresh token from file) · socket wss://… · stale after 300 s
INFO first map frame in 1645 ms
```

- The GPU line is the one to read first on a hybrid laptop: MapLibre sorts devices itself and will
  pick the discrete GPU, which is not where the panel is wired (`#16`). `ARCONS_MAP_VK_DRIVER=off`
  turns the pinning off; `ARCONS_MAP_VK_DRIVER=<path>` names one ICD file.
- `first map frame` is measured from process start. The ticket's target is under 3 s, and on this
  machine (debug build, Hyprland/Wayland, Intel RPL-P, `--features map`) the measured range is
  **1.6–2.3 s** — 1645 ms and 2281 ms across two runs. It is printed on every run, so a regression is a
  number in the log rather than a feeling.
- `RUNE_GPU_LOG=1` adds Rune's own line (`a surface draws with wgpu Vulkan on …`). Keep it in mind
  when frames are slow: the two lines together say which GPU each half is using.

## 8. The soak, before a release says it is one

```sh
scripts/soak.sh 30
```

Thirty minutes of the live picture with **one deliberate reconnect**, then it reads what the wall wrote:
RSS flat after warm-up (default: no more than +10 MB), the socket came back and re-read the picture
(`INV-09` — two sessions, two picture reads), no password, refresh token or JWT-shaped string anywhere in
the log (`INV-08`), and a clean stop. It exits non-zero with the reason, so it is a release check and not
a ceremony.

The same soak decides v0.1's last measurable promise — **a fix moves its marker within 1 s of arrival** —
from the `fix_ms=` field the `socket` line carries: the worst wait any fix had for a frame. `-1` means no fix
has arrived yet, and is skipped rather than counted as zero.

Every wall run now logs `alive uptime_ms=… rss_mb=…` every 30 s from the socket thread. That line is the
point: it says the **process** is alive even when the compositor is not drawing, which is exactly the case
a soak has to survive. `rss_mb=-1` means the platform will not say — better than an invented number.

**The window does not have to be in front.** The soak asks the compositor to raise it, and does not rely on
it: since `#43` the wall is woken once a second whether or not anything is drawing it, and a `SIGTERM`
turns the signal flag into a wake so the loop reaches the ordered quit path — measured at **60–120 ms,
exit 0**, on a window sitting on a workspace nobody is looking at (before the fix: ignored for the full ten
seconds the soak waited, then `SIGKILL`ed). A soak that fails this is a wall systemd would have hard-killed.

## 9. When something is wrong

| symptom | read this |
| --- | --- |
| no window, exit `1` | the config: the message names the key and the file |
| no window, exit `2` | the credential's mode; `chmod 600` is in the message |
| a window that says `no socket` | the wall is read-only: no credential was found. `--self-check` |
| `socket down: refused 101` | the token was refused; rotate it (§2) |
| `socket down: refused 103` | the account may not subscribe to `live-feed`: a permissions change, not a code bug |
| `refused 109` | the token expired mid-session; the actor refreshes once and comes back by itself |
| a picture that stops updating, header says `reconnecting` | the socket, not the REST client: the last read is still on screen, and the banner says so |
| the header says `127 units` but hulls that have a photograph draw the symbol | the register did not reach the last page: the log's `registered=` says how many hulls it covered, and `pictures=` how many of them have one. `registered=25` against a fleet of 127 is one page of the register, not a fleet (`#52`) |
| the map shows a different place than `map_center` says | the log's first map frame names both cameras: `the map's first frame lat=… lon=… zoom=… asked_lat=… asked_lon=… asked_zoom=…`. They agreeing is the normal case; a `WARN the map drew a different camera than the one asked for` is a real fault, because markers project against the drawn frame (`INV-04`). #56 was filed on a screenshot and could not be reproduced — the line exists so the next report has evidence (`#56`) |
| the log says `the picture did not arrive` or `the fleet register did not read` | the wall retries by itself: pictures on a doubling wait from 5 s to 5 min, the register on a flat minute, and a fresh register hands out fresh presigned URLs. A line that repeats every minute is a permission problem, not a timing one — check `--self-check`'s `register` line, which uses `/system/units` (`#53`) |
| a picture that stops updating, header says `live` and the log's `socket fixes=` stops climbing | **the backend is not publishing**, not the wall: `fixes=0` after 30 s is a fact to take to whoever posts fixes. An independent client against the same socket and token sees the same silence (`#28`) |
| every hull dim | the feed's own timestamps are older than `stale_after_s`; check `age_seconds` on the wire before blaming the wall |
| the map is blank but markers are placed | the seed: `--self-check` proves it is present, `--probe-map` proves it draws |

## A client on the wall, from a terminal

The wall answers on a unix socket while it runs (`docs/control.md`). From a second session on the same machine,
as the same user:

```sh
arcons-cc ctl pane focus 2          # exit 0: it changed
arcons-cc ctl workspace new         # exit 0
arcons-cc ctl pane close 7          # exit 1 if that is the wall's last pane: the rule's name on stderr
arcons-cc ctl surface close         # exit 2 when the display is not running
arcons-cc ctl wall | jq .focused    # the pane that has the keys, and the whole wall's shape
arcons-cc ctl pane close            # closes that pane: no id needed since #181
```

`0` answered (changed, or already so), `1` refused, `2` no wall. There is no password and no port: the socket is
`0600` in `$XDG_RUNTIME_DIR/arcons-cc/`, so **a client must be the user the wall runs as** — that is the whole
credential, and it is why the plane is off in a container with no run directory unless `ARCONS_CONTROL` says
otherwise.
## 10. A phone against a wall on your desk, with no deployment

The phone's path — pair, read, watch, send — needs a **relay**: the wall never listens on TCP, and a phone in another
room cannot use the socket, so both dial out and meet in the middle (`docs/control.md`, *The relay*). Production has one
somewhere; for a desk, `tools/dev-relay` is that middle and nothing else.

```sh
# 1. the relay, on the machine that runs the wall
dart run tools/dev-relay/bin/main.dart --host 0.0.0.0 --port 7000 --verbose

# 2. the wall, with the relay configured and the control plane on
ARCONS_RELAY_URL=tcp://127.0.0.1:7000 cargo run

# 3. the phone, from `clients/phone/app`, pointed at this machine's LAN address
flutter run --dart-define=ARCONS_RELAY=tcp://192.168.1.20:7000
```

The relay prints both commands when it starts, so nobody has to copy them out of this page twice.

### The five lines, and what each one proves

Run them in order. A failing line is a bug with a symptom, not a guess — which is why the list exists at all
(`docs/adr/0008-the-phones-framework.md`, decision 4).

| # | do this | it proves |
| --- | --- | --- |
| 1 | wall: draw a code (`arcons-cc ctl pair begin`) · phone: type the six digits, name the phone, press **Pair** | pairing over the relay: the `pair.claim` frame with no device key, its answer with no `to`, and the key landing in the platform store |
| 2 | swipe the app away and reopen it | the key was **read back** from Keystore/Keychain — no pairing screen, and the phone dials with it |
| 3 | reboot the phone, unlock once, reopen the app | `kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly` on iOS and the AndroidKeyStore wrapping key surviving a reboot |
| 4 | uninstall the app, reinstall, reopen | **the key is gone** and pairing is offered: the Keychain keeps items an uninstal should not (`docs/adr` decision 4), so the app's first-run flag deletes it; on Android the app's data went with the uninstall |
| 5 | wall: `arcons-cc ctl pair forget phone` · phone: tap a card | a revoked device is not a crash: the read is not answered, its deadline ends it, and the screen says `not connected` — the phone does not re-dial as a stranger |

Line 5 is the shape `docs/control.md` names: a refusal for a key no row holds is written **with no `to`**, so a phone can
observe the silence and nothing else.

## Reporting one test fix from the desk (#278)

The desk writes `POST /live-feed/fixes/relayed` — the route for a position somebody ashore typed in on a commander's
behalf, not the beacon's. It takes its deployment and credential from the environment and from nowhere else:

```sh
MINOS_BASE_URL=https://<deployment>/api/v1 \
MINOS_IDENTIFIER=<operator> MINOS_PASSWORD=<password> \
cargo run -p desk --features map
```

Then: pick a hull that **has a commander appointed** (a hull without one is refused `403` — that is the answer, not a
failure), set the time in the field, place the vessel on the chart, and press **Send N reports**. The line under the
tray names what each vessel's own answer was: `recorded — the picture moved`, `recorded — … so the picture did not
move` (a report older than what the vessel's handset already sent), or the field Minos refused.

**Where the deployment and the credential come from** is the wall's own order, in the wall's own files: the
environment wins, the file answers when it does not. `MINOS_BASE_URL`, or `minos_url` in
`$XDG_CONFIG_HOME/arcons-cc/config.toml`; then `MINOS_IDENTIFIER`+`MINOS_PASSWORD` (or `MINOS_REFRESH_TOKEN`), or
`$XDG_CONFIG_HOME/arcons-cc/credentials.toml` at **mode 0600** — the wall's own reader, mode check included, so a
world-readable credential is refused by name and by mode before anything is read. ADR-0009 also has this right
about the desk's own state: nothing about a token, a password or a host is logged (`INV-08`), and a send that cannot
reach the deployment says so in the tray rather than showing a spinner forever.
