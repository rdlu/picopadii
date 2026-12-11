---
title: "Decisions"
weight: 1
---

The decisions so far, newest first, and the proposals that wait for a
decision. Each line links to the section that has the details.

## Open proposals

| Topic | Proposal | Section |
|---|---|---|
| Windows | A WinUSB vendor interface in the PC identities, never in console identities. Decide in M4. | [§8.1](design/control-channel.md#81-two-transports-one-protocol) |
| WebUSB page | M6 (owner, 2026-10-27). A static page on gamepadii.dlu.one, not on the pad, uses `padii-proto` compiled to WebAssembly over the existing channel. The firmware adds only the WebUSB BOS capability (vendor code `0x72`, kept). The pad gets no network stack: a CDC-NCM web-config costs flash, RAM and time in core 0's USB task, and adds a network on each plug-in. The page works while the user plays: HID and keyboard through the vendor interface; Xbox on Linux through EP0 (to test); Windows in XInput only with XInput++ (M4). Limits: Chromium browsers only; Linux needs gamepadii's udev rule. To test: EP0 requests from Chrome while xpad holds the interfaces, and Chrome's WebUSB blocklist against our IDs. If the gamepadii GUI uses Tauri, the page shares its front end. **Android** (owner, 2026-10-27): first test the page in Chrome on Android, which has WebUSB; then no app is necessary. Make a native app only for a function a page cannot give: start on plug-in, use offline, an overlay during play. If an app is necessary, it is the Tauri gamepadii (Tauri 2 builds for Android) with a small Kotlin plugin. The plugin gets the USB permission from `UsbManager` and gives the device's file descriptor to Rust (libusb `libusb_wrap_sys_device`), so the gamepadii backend and `padii-proto` stay the same. Rules on Android: claim only the vendor interface, with `force = false` (`true` detaches usbhid or xpad); in Xbox mode use EP0 with no claim. The plug-in filter matches the vendor interface (`FF`/`70`), never `045e:028e` (that matches every real Xbox pad). Android 10 and later give the serial only after the permission, so in Xbox mode the user selects the pad and the `PADP` check comes after the permission. Android maps 045e:028e with no change, but a generic HID gamepad often badly, so Xbox is the likely play mode (EP0, no pushed events; `Status` polls are enough). A phone gives little current to USB, so a brightness limit for a phone host can be necessary (a profile setting: the pad cannot identify the host). To test on a phone: an EP0 `Hello` while xpad holds the pad, and usbhid still works with the vendor interface claimed. | [§8.9](design/control-channel.md#89-the-platforms-gamepadii-runs-on) |
| Profile set | The name of the set on the pad, and a split by input mode (gamepadii side). | [§7.1](design/configuration.md#71-schema) |
| PICO-8 name | Write to Lexaloffle (the PICO-8 FAQ asks for it before a product uses the name); until then the theme is Tiny8. | [§6.8.2](design/screen.md#682-themes) |
| Hardware lease | A lease file for the S16, shared with the gamepadii session. | [How we work](process.md#sharing-the-s16-proposal) |
| Variants (owner's request, 2026-11-11) | Named variants of up to 16 macros in their own 128 KB flash area; a profile lists the variants it can use and the player changes the variant (the character) during play. The word is "variant" (owner, 2026-11-11): "set" is gamepadii's pad set. gamepadii reviewed it (2026-11-11): no `game` field, a macro name, missing sets allowed, one `Apply` for a profile and its sets. The screen (owner, 2026-11-11): the profile's name and the set's name take turns in the name's place, long names scroll. The switch (owner, 2026-11-11): the variant layer on Fn + Select (in place of the user layer): the favourites (up to 6) on B1–B4, R1, L1, the two recent ones on R2 and L2, Up opens the Variant page; Fn + Left and Right keep their turbo toggle. Names (owner, 2026-11-11): a variant's name up to 20 characters, a profile's name up to 24 characters (now 16 bytes), both counted in characters. The owner's idea: a profile is a game or a class of games, and a variant can later hold a key map overlay too (the wire name is `Variant(id)`). Every question is answered; it waits for the plan. | [§7.1.2](design/configuration.md#712-variants-2026-11-11) |
| SOCD default | Neutral in the compiled profile (M1); "off" becomes neutral on the Switch. | [M1 rounds](m1-rounds.md) |
| Switch Pro `bInterval` 1 (builder, 2026-11-12) | The S16's Switch Pro identity keeps `bInterval` 8 (the genuine Pro's). 1 ms would cut the relay's added delay by about 3.5 ms in the mean; it changes the pad's own Switch Pro mode for every user too, and no capture shows a Switch with it. A console test decides; the owner decides. | [§10.3.5](design/rust-stack.md#1035-the-xip-cache-and-the-code-in-ram-2026-11-12) |
| Syncing a host (builder, 2026-10-28) | Not built yet: a counter per section (`global_gen`, one per slot); the reason for the last `config_gen` change (the section and the source); the active profile's hash in `Status`; events for "saved" and "reverted"; the unsaved bits in the `ConfigChanged` event. | [§8.10](design/control-channel.md#810-the-m2-message-set-joint-session-draft-2026-10-26) |

## 2026-12-11

- **The Silksong example has the sea of the Sea of Sorrow expansion**
  (owner, 2026-12-11). The expansion came out on 2026-12-11. Its art in
  `tools/padctl/game-screen/` is still original, from lines and curves:
  the needle is a harpoon over the waves, in the icons, the zen logo
  and the splash. The splash shows the title in our own 5 x 7 font. The
  labels do not change: no source shows a new input in the expansion.
  `silksong-key-colours.txt` gives each action its own LED colour, on
  the keys of the owner's Silksong key map.
  ([§6.8.8](design/screen.md#688-the-game-screen-2026-11-06))
- **The repository is public, and the docs site is on GitHub Pages**
  (owner, 2026-12-11). The site is at <https://picopadii.dlu.one/>
  (`site/static/CNAME`, `baseURL` in `site/hugo.toml`). The `Pages`
  workflow (`.github/workflows/pages.yml`) builds the site, checks its
  links, and deploys it at each push to `main` that changes an input
  of the site.
- **A release is published on GitHub** (owner, 2026-12-11). The tag
  goes to GitHub, and a GitHub release carries the notes of
  `docs/releases.md` and one file: the S16's default UF2, named
  `picopadii-YYYY.W-s16-rp2040.uf2`. The XSM3 UF2 and the test builds
  are never attached. The steps are in the `release` skill. The guide's
  install page links to the latest release.
- **The firmware takes embassy from git main** (owner, 2026-12-11: the
  latest version of every dependency). Every embassy crate of `pad-rp`
  comes from one commit of embassy's git main (`8b3dfe71`, through
  `[patch.crates-io]`): embassy-rp, embassy-executor, embassy-time,
  embassy-sync 0.9, embassy-usb 0.7, embassy-usb-driver 0.3 and
  embassy-futures. embassy-usb 0.7 and its driver 0.3 are on crates.io,
  but no embassy-rp release has a driver for 0.3 yet. Go back to
  crates.io at the first embassy-rp release that has it. No USB
  identity changes its device, configuration, string or BOS
  descriptors; the answers that change are in §10.2.
  ([rust stack §10.1](design/rust-stack.md#101-runtime-and-hal))
- **The pad stalls the device qualifier** (builder, after the review).
  embassy-usb 0.7 answers `GET_DESCRIPTOR(DEVICE_QUALIFIER)` only for a
  high-speed device; 0.6 sent 10 bytes for every identity. We take the
  stall with no patch: USB 2.0 §9.6.2 asks for it from a full-speed
  device, and vpad gives it too. The halt, status and interface
  requests that now stall are in §10.2. Round 19 looks for each. If a
  console fails after the merge, look at these first.
  ([rust stack §10.2](design/rust-stack.md#102-usb-device))
- **The patched copy of embassy-rp is gone.** Git main has both of its
  changes: the end of a waiting EP0 stage at a new SETUP (2026-11-02;
  main also ends it at a bus reset or a suspend) and the remote wakeup
  (2026-11-03). ([rust stack §10.1](design/rust-stack.md#101-runtime-and-hal))
- **The firmware builds with Rust 1.100** (builder). Git main needs it
  (`core::mem::DropGuard`). This changes "Rust 1.99 everywhere"
  (2026-10-25) for `pad-rp/` only: `pad-rp/rust-toolchain.toml` pins
  1.100. The root workspace, with the crates that gamepadii shares,
  stays at 1.99, so gamepadii needs no change. The two projects still
  raise the root's version together.
  ([rust stack §10.8](design/rust-stack.md#108-tooling-and-tests))
- **Rust 1.100 everywhere** (owner, 2026-12-11: "if there's a new rust
  version, let's use it as well"). 1.100.1 is the newest stable. The
  root `rust-toolchain.toml` and the workspace's `rust-version` are
  1.100; `pad-rp/rust-toolchain.toml` is gone, so the whole repository
  has one version again. This raises the MSRV of the crates that
  gamepadii shares: gamepadii must use 1.100 before it takes a commit
  from this date. ([rust stack §10.8](design/rust-stack.md#108-tooling-and-tests))
- **The host port uses `embassy_usb::host`** (builder), in place of
  `embassy-usb-host` 0.1.0 (2026-11-06). It uses only the bus layer;
  the enumeration stays the pad's own (2026-11-11). The patched
  `rp-pio-usb-host` implements the host traits of driver 0.3, and has
  no `fixed` and no `rp-pac` of its own now.
  ([rust stack §10.3.1](design/rust-stack.md#1031-the-choice-m6-2026-11-06))
- **Core 1's thread-mode state takes the core 1 lock** (builder).
  embassy-sync 0.9 has no `ThreadModeRawMutex`. `pad-rp/src/core1_lock.rs`
  keeps the rule of 2026-11-12 (no critical section for that state). It
  also panics on core 0 and inside the same lock, which the old lock
  did not check. ([glossary](design/glossary.md))
- **The input loop sends nothing on a halted IN endpoint** (builder).
  embassy-rp's write now waits while the endpoint is halted. The 1 ms
  pass must not wait, so it checks the halt first (`report_in.rs`).
  It sends again after the host clears the halt, as after a disable.
  ([rust stack §10.1](design/rust-stack.md#101-runtime-and-hal))
- **A halt change or a new enable is not a take** (builder, after the
  review). embassy-rp git main drops an armed IN report at each
  `SET_FEATURE` or `CLEAR_FEATURE(ENDPOINT_HALT)`, also on an endpoint
  that is not halted. A `SET_CONFIGURATION` or a `SET_INTERFACE` drops
  it too, as before. The input loop saw only the free buffer, so it
  counted the dropped report as taken: a release or the Home of a wake
  could stay lost until the next input change. Now the capture wrapper
  marks each halt change and each enable change on `0x81`, and the
  loop sends its state again (`pad-rp/src/report_in.rs`). The host can
  get the same state twice; that is harmless.
  ([rust stack §10.1](design/rust-stack.md#101-runtime-and-hal))
- **The capture log keeps one entry for each packet** (builder). Driver
  0.3 moves a whole transfer in one call. The capture wrapper cuts it
  into packets of the endpoint's size, so a capture reads as before.
  ([rust stack §10.2](design/rust-stack.md#102-usb-device))
- **The USB interrupt's transfer code runs from RAM** (builder).
  embassy-rp's interrupt now continues a transfer itself, and
  `CriticalSectionRawMutex::lock` is not inlined; both go to
  `.ram_text`, and `tools/ram-text.py` checks them. The host stack's
  `wait_for_device_event` stays in the flash: its old pattern never
  matched, and the host-port rounds passed so.
  ([rust stack §10.3.5](design/rust-stack.md#1035-the-xip-cache-and-the-code-in-ram-2026-11-12))
- **A patched embedded-graphics, for `az` 1.3 and `fixed` 1.31** (owner,
  2026-12-11: the latest version of every dependency).
  embedded-graphics 0.8.2 and embedded-graphics-core 0.4.1 ask for
  `az` ~1.2.0, so cargo could not take az 1.3 or fixed 1.31. The copies
  in `vendor/` (the repository's root) ask for az 1.2; az 1.2 to 1.3 is
  semver-compatible. The source is not changed. Both workspaces use them
  through `[patch.crates-io]`. padii-screen's own `Cargo.toml` still
  asks for crates.io: gamepadii's git dependency does not change. The
  pin of the vendored rp-pio-usb-host to `fixed` 1.28 (2026-11-06) is
  gone; since the move to embassy main (above) it has no `fixed`. The Credits page names
  embedded-graphics as a `patched copy`. Remove the patch when an
  embedded-graphics release accepts az 1.3.
  ([§10.1](design/rust-stack.md#101-runtime-and-hal),
  [§10.3.1](design/rust-stack.md#1031-the-choice-m6-2026-11-06))

## 2026-11-24

- **A variant holds a key map overlay** (owner, 2026-11-24: "for me
  variants have a bigger meaning: it includes at least the keymap as
  well"; [§7.1.2](design/configuration.md#712-variants-2026-11-11)).
  The "Later" proposal of 2026-11-11 is now the plan, in steps: the
  wire, the pad, padctl, a hardware round.
  - **The format:** key 4 `map` and key 5 `shift` of the variant, with
    the format of the profile's fields 1 and 8. Each entry replaces the
    profile's action for that key while the variant is active. An
    empty map is no overlay; the encoder leaves it out.
  - **SOCD and the D-pad mode stay the profile's** (owner, 2026-11-24:
    "SOCD and D-pad mode are fine for now"). The Fn key cannot be in an
    overlay. The game screen's labels stay the profile's for now.
  - **The size:** the overlay counts in the variant's 1024 bytes
    (owner, 2026-11-24). No new limit.
  - **The wire:** capability `VariantLayouts` (26). A pad with no such
    capability drops keys 4 and 5 and reports them as ignored. `Status`
    gets no new field: the active variant's CRC-32 covers the overlay.
    The section reads stay the stored records; padii-config's
    `Profile::lay_variant` gives the merged map to a host.
  - **The backup** stays format 4: it copies the variant's bytes.

## 2026-11-13

- **The host port is in the default build, from release 2026.46**
  (owner, 2026-11-13: "release with everything we did. So far I feel
  that the pad is very stable."). This replaces the wait for the soak
  in the 2026-11-07 decision: the owner decides on the merge round, the
  carry round, the Stats round and an afternoon of the soak S3 with no
  fault. The soak goes on with the release build. The default UF2 is
  built with `host-port`; `-no-port` is the build without it.

- **The crates are padii-\*** (owner, 2026-11-13). The ten library
  crates under `crates/` change their names from `pad-*` to `padii-*`
  (`pad-core` is now `padii-core`, `pad_core` is now `padii_core`).
  `pad-*` is too generic: on crates.io, in a search, and in
  gamepadii's code. `padii` is the family name of gamepadii and
  picopadii, and it names neither project, so the shared-crate rule
  stays true. Only the names change: no behaviour, wire byte, fixture
  or other public API. The firmware (`pad-rp`), its host tests and the
  tools keep their names. A wire string keeps its text: the interface
  strings `pad-proto control channel` and `pad-proto config channel`,
  the `PADP` mark and the record magics. gamepadii changes its
  `[dependencies]` and its imports. Older entries on this page keep
  the old names.

- **One version for the whole repository, set at each release** (owner,
  2026-11-13: "not only picopadii but the shared crates as well"). The
  firmware and every crate (the shared crates too) carry the same
  year.week version (the 2026-10-27 rule), set at a release, not at
  each change. A release is a local tag `vYYYY.W` on `main`, with
  notes in [releases](releases.md); gamepadii pins the tag. The
  channel's `MINOR` goes up by one at a release that has wire changes
  (not for each field), and the golden fixtures of that minor stay. The
  first release is `2026.46` with channel `2.1`, after the soak S3:
  the version was `2026.44.0` and the minor `0` since October, through
  the host port, the merge, the variants and the macros. The steps are
  the `release` skill (`.claude/skills/release/SKILL.md`).

- **The memory rows on the Stats page** (owner, 2026-11-13: the other
  storage areas and the memory use, with the real stack use of both
  cores). A new group, Memory, between Device and Now: `Firmware`,
  `Variants`, `Capture`, `Images`, `Storage` (from Device), `RAM`,
  `Stack 0`, `Stack 1`, each `used/size KB`. The stacks show their
  high-water mark: the boot paints the free part of each stack, and the
  Stats page's draw on core 1 scans 4 KB of each stack a frame from the
  bottom for the first changed word. Nothing runs on core 0 after the
  boot. The memory rows never change a theme's font: in a font where a
  row's widest value does not fit beside its label, the value is always
  on the row under it (Mac: `Firmware`, `Variants`, `Stack 0`). The
  control channel does not carry the numbers: that needs a new
  `Status` field. pad-screen: new `Stats` fields (a change of its
  public API). See
  [§6.8.3](design/screen.md#683-the-fn-keys-layers-the-menu-and-the-status-marks).

- **The merge is built** (builder, M6 part 3 step 3, from the six
  decisions below). Not tested on the S16: the merge round decides.
  The builder's choices: the controller's sticks go in after the
  analog sticks, not before the analog combine (else a board's analog
  sticks lose them); the macros are off while `added` is merge, checked
  at each pass; the Switch Pro reports repeat the controller's newest
  three IMU samples at each report, only after the host turns the IMU on
  and with the profile's gyro on; the S16 keeps its own IMU calibration
  in its SPI reads; the Switch 2 Pro and the PS3 send zeros for the
  motion; in the modes with rumble levels, the host's level (0-255)
  goes to the controller as a step 0-100. The five settings are lines of
  the Controller submenu, changed in place with Left/Right. **Wire
  change:** profile fields 20 to 24.
  ([rust stack §10.3.8](design/rust-stack.md#1038-the-merge-m6-part-3-step-3-2026-11-13),
  [M6 rounds](m6-rounds.md#the-merge-round-2026-11-13-the-switch-part-to-do))
- **The merge: the six decisions** (owner, 2026-11-13: the
  recommendations). Buttons by position, an OR with the S16's keys, the
  SOCD after the OR; the controller's sticks win out of a 10 % dead
  zone; five profile settings (`added_buttons`, `added_sticks` on, off,
  swap, `added_dead_zone` 10 %, `added_gyro`, `added_rumble`, all on);
  zeros for the motion in the PS3 mode for now; the merge is allowed in
  tournament mode with no macros; Fn opens the menu. The builder starts
  now, in parallel with the soak.
  ([M6 plan](m6-plan.md#step-3-the-merge-updated-decided-2026-11-13))
- **A latency check starts each maintenance round and each milestone**
  (owner, 2026-11-13). The inject build and `hwtest --measure` for
  60 s, against the baseline of `b08d700`. Why: core 0's loop got 10
  times slower between M3 and M6 and no round saw it.
  ([process](process.md#tests))

## 2026-11-12

- **The WebUSB page is a gamepadii concern** (owner, 2026-11-12). The
  firmware's part of M8 is done: the channel works from Chrome with no
  change, pad-client builds for `wasm32`, and the guide page exists.
  The page, its hosting and its exit test (Chrome on Linux and Windows,
  HID and XInput++) belong to gamepadii. picopadii keeps the channel
  and the descriptors that the page needs.
  ([M8 plan](m8-plan.md))
- **A capture and the merge never run in the same boot** (owner,
  2026-11-12). The capture is for tests of the relay and of the modes
  before a relay. So the merge (M6 part 3, step 2) can use the RAM of
  the capture log (`capture::LOG`, 32.9 KB) in a boot with no capture:
  a capture boot does not merge. The merge's design takes this into
  account. ([M6 plan](m6-plan.md#step-2-the-merge-and-the-relay-design-for-the-owners-review))
- **Gate 2 passes with B4's +12 %** (owner, 2026-11-12). With the Pro 3
  receiver streaming, the LED frame took 210 µs against 188 µs in the
  default build: 22 µs over a 10 % limit that was set for an 890 µs
  frame. The LED and OLED rates hold. Gates 1 to 4 pass; the soak (gate
  5) is the last one. ([M6 rounds](m6-rounds.md#second-rerun-results-2026-11-12-b08d700-on-the-pc-plain-xinput-for-one-boot))
- **The longest frame gap counts only the keep-alives that a device
  sees** (builder, the frame gaps of the gates rerun). The driver noted
  the gaps of an empty port too (the frame clock off, frames only from
  the line samples, as late as core 1's executor) and reported them at
  the next attach: the 14.8 ms of A6 is that, not a gap that the
  keyboard saw. `HostPortReply` field 16 keeps its place and type; its
  meaning is now the longest time between two keep-alives in a row.
  ([rust stack §10.3.5](design/rust-stack.md#1035-the-xip-cache-and-the-code-in-ram-2026-11-12))
- **The host port's core 1 state takes no critical section** (builder,
  A7's pass max). The record, the Switch host, the trace, the send and
  the control transfer are used by core 1's thread mode only; their
  lock is now a `ThreadModeRawMutex`. The critical section (spinlock 31,
  both cores) made core 0's input pass wait while the host task ran
  cold flash code in it, at each report of a streaming device.
  ([rust stack §10.3.5](design/rust-stack.md#1035-the-xip-cache-and-the-code-in-ram-2026-11-12))
- **The LED frame runs from RAM; the frame interrupt's lead is 10 µs**
  (builder, B4's LED frame). `lights::State::frame` (the input and the
  composer) and `pad_lights`' colour and motion functions go to
  `.ram_text` (5.4 KB). `LEAD_US` goes from 30 to 10 µs: the interrupt
  is in RAM, and its busy wait cost core 1 30 µs each 1 ms.
  ([rust stack §10.3.5](design/rust-stack.md#1035-the-xip-cache-and-the-code-in-ram-2026-11-12))
- **Latest wins on the relay's IN endpoint** (builder, D4 of the gates
  rerun). With the 8BitDo USB Adapter 2 each copy waited a full read of
  the host in the IN buffer (to host 11.6 ms in the mean = to endpoint
  3.7 ms + 8 ms): the buffer was a queue of one report. Now a newer copy
  takes the place of a full report (`0x30`) that waits: the input loop
  revokes the armed buffer with the RP2040's `EP_ABORT` (B2 and later)
  and arms the newer copy with the same PID and timer byte. A reply
  (`0x21`, `0x81`) never gives its place. **Wire change** (additive):
  `RelayDelayReply` field 3, `replaced` (optional `u32`): the copies
  replaced. Expect to host about 4 ms in the mean with the Adapter 2.
  ([rust stack §10.3.3](design/rust-stack.md#1033-the-relay-m6-part-3-step-2a-2026-11-08))
- **Core 0's hot path and the 1 ms paths run from RAM** (builder, for
  gates 1 and 2 of the host-port gates round). The cause of the slow
  loop: boot2 reads the flash with command 03h, one bit at a time, so an
  XIP cache miss costs about 1.5 µs, and core 1's work evicts core 0's
  lines from the one 16 KB cache. The linker puts core 0's input pass,
  the USB send, the executor, the timer queue and its interrupt, the
  critical section, the memory copies, the divisions and the host port's
  frame interrupt and 1 ms tasks in RAM (21.6 KB in the default build,
  32.1 KB with the host port); `main` copies them at the boot.
  `tools/ram-text.py` fails a build when a hot function is in the flash
  or core 0's stack does not fit. RP2040 only. Not taken: a quad-read
  boot2 (the S16's flash chip is not known).
  ([rust stack §10.3.5](design/rust-stack.md#1035-the-xip-cache-and-the-code-in-ram-2026-11-12))
- **The relay's report goes to core 0 first** (builder, finding 4 of the
  gates round). The host task decodes a report and puts it in `REPORT`
  before the record and the capture.
  ([rust stack §10.3.5](design/rust-stack.md#1035-the-xip-cache-and-the-code-in-ram-2026-11-12))
- **The measure page, version 3** (builder, finding 2). Byte 3 is the
  shift of the pass mean: the mean in ns is `pass_mean << shift`, so a
  mean over 65.535 µs no longer saturates. hwtest reads versions 1 to 3
  and shows a version 2 mean at its cap as a lower bound.
  ([spike M0](spike-m0.md#measure-stats-request))
- **The lights-time bar shows `*` for unsaved changes** (owner,
  2026-11-12). The floppy icon took the room of the frame times. The
  normal build's bar does not change. During a gates round the owner
  does not save on the pad: a save wrote `added=merge` to the flash in
  the round. ([M6 rounds](m6-rounds.md#the-host-port-gates-round-to-do))
- **The rounds use no wired genuine Pro** (owner, 2026-11-12): it
  charges over the cable and draws too much power. The 8BitDo Pro 3
  receiver and the 8BitDo USB Adapter 2 with the Pro over Bluetooth take
  its place. ([M6 rounds](m6-rounds.md#the-host-port-gates-round-to-do))
- **No VBUS switch on the S16's host port** (builder, finding 6). The
  port already resets the bus at its start (a resume, then 60 ms of
  reset, for a device that was on the line). The board file and
  GP2040-CE's COSMOX config have no 5 V enable pin. A powered Pro that
  does not answer after a restart needs a replug.
  ([rust stack §10.3.5](design/rust-stack.md#1035-the-xip-cache-and-the-code-in-ram-2026-11-12))

- **No flash chip check for gate 6; the soak covers it** (owner,
  2026-11-12). boot2 reads the flash at `clk_sys` ÷ 2: 62.5 MHz in the
  default build since the first build, 66 MHz at 132 MHz, with no flash
  failure in either. The S16's chip and its `03h` rating stay unknown. A
  too fast flash clock shows as crashes; the soak (gate 5) would show
  them. An unexplained crash in the soak: check the flash clock first.
  ([M6 rounds](m6-rounds.md#gate-6-132-mhz-what-is-still-open))
- **No round with the wired genuine Pro through the proxy** (owner,
  2026-11-12). The wired Pro was only a reference: it showed that the
  S16 talks to Switch devices. The main case is the Pro over Bluetooth
  on the 8BitDo USB Adapter 2. The Adapter 2's `21 21` reply (R4 of the
  stage 2 fixes round) has the layout of the provisional reply, so the
  provisional reply stays. No powered hub is needed.
- **`added` at off stops the host port** (builder, for host-port gate 4
  of the decision 2026-11-07). With off, the host task does not take
  PIO0: no PIO program, no line sample, no frame clock on core 1. Off to
  merge or relay starts the port with no restart. Merge or relay to off
  restarts the pad in the same mode (a relay boot: in the mode to go
  back to), with no carried session: the driver's bus and task cannot
  stop otherwise (the owner OKed the restart, 2026-11-12). While off, `padctl host` shows no device; `merge` now
  runs the port (it reads the controller, the merge does nothing yet).
  ([rust stack §10.3.3](design/rust-stack.md#1033-the-relay-m6-part-3-step-2a-2026-11-08))
- **The relay delay on the channel: `RelayDelay` (34, capability 25)**
  (builder, for the owner's Super Mario All-Stars test). The host-port
  build times each copy from its arrival on the host port to the IN
  endpoint and to the host's read: a histogram with fixed edges (250 µs
  to 16 ms), the mean and the longest. `reset` starts it again. A new
  request, as `HostSwitchReply` has 8 bytes left. `padctl host` and
  `padctl host delay` show it. By design a copy waits 0 to 8 ms for the
  host's read (the S16's `bInterval` 8): about 4 ms added in the mean.
  ([rust stack §10.3.3](design/rust-stack.md#1033-the-relay-m6-part-3-step-2a-2026-11-08))
- **The host-port gates round has its own builds**: the inject and
  lights-time builds with `host-port` (`mise run uf2:host-port-gates`
  builds those two and the default inject and lights-time builds). The
  round runs on the PC only. ([M6 rounds](m6-rounds.md#the-host-port-gates-round-to-do))

- **A proxy capture stops 30 s after the Switch's last configuration**
  (R4 of the stage 2 fixes round). In a proxy boot each new
  `SET_CONFIGURATION` starts the 30 s again; other boots keep the first
  one. Why: on the dock the Switch configured the S16 8 s after the boot.
  The Adapter 2 came back 13 s after its sync. The capture stopped at
  38.4 s, before a second sync. The log has room: the R4 log used 4.8 KB
  of 32 KB. ([configuration §7.2.3](design/configuration.md#723-the-capture-log-2026-11-11))
- **The proxy passes a host-port detach to the Switch** (finding T8 of
  the stage 2 capture round). In a proxy boot, a detach on the host port
  takes the device side off the bus: its USB pull-up goes off, so the
  Switch sees a detach. It comes back when the host port has a
  configured device again, after at least 0.5 s off, with no time limit.
  The Switch then enumerates the S16 again and sends a new handshake, as
  with a real device. The queues are cleared at the detach. Why: the
  8BitDo USB Adapter 2 detaches and attaches again at each link of its
  controller; with the device side kept on the bus, the Switch got no
  new handshake after the second sync. **The relay boot (no capture)
  does not do this**: there the S16 is the Switch's controller itself
  (its own identity and handshake), and a controller that goes gives
  neutral reports (the relay's step 2 design, decision 6). A detach of the S16 at each sync
  would make the Switch drop the S16 and run a new handshake for no
  gain, and the carried session across the relay's restart does not
  need it. ([M6 plan](m6-plan.md#stage-2-the-proxy-owner-2026-11-11-built-not-tested-on-the-s16),
  [configuration §7.2.3](design/configuration.md#723-the-capture-log-2026-11-11))
- **The relay screen shows the capture's mark** (finding T8: the relay
  screen hid `REC N`). A note goes in the product's place: the capture's
  mark while a capture runs, else the state of a device that does not
  answer yet. One font for every note in each theme (Tiny8 in DOS and
  Commodore). pad-screen's `RelayView` has the new field `note`.
  ([screen §6.8.9](design/screen.md#689-the-added-controller-built-2026-11-08-not-tested-on-the-s16))
- **The Switch host waits for a device that does not answer yet** (the
  stage 2 round's desk tests and T8). In the first commands (up to
  `80 02`), an OUT report that the device does not take, or a needed
  step with no reply, puts the host in `waiting` at that step: one try
  each 1 s, no attempt limit, no bus reset, no new enumeration, until
  the device answers or detaches. A Switch 1 does the same: in T8 it
  sent each first command once to the unlinked Adapter 2 and waited.
  After `80 02` a stop and 3 attempts stay. The enumeration's tries do
  not give up on a timeout: after 6 tries, one try each 2 s while the
  device stays attached (a Pro Controller that sleeps on USB answers
  only after a button press). The OLED says `Wait for link` and `Press
  a button` (the Device page and the relay screen). **Wire change**:
  the Switch state `waiting` (code 11) in `HostSwitchReply`.
  ([rust stack §10.3.2](design/rust-stack.md#1032-the-switch-host-m6-part-3-step-1-2026-11-07))

## 2026-11-11

- **padctl sets a profile's name** (owner's request, 2026-11-11).
  `padctl set profile SLOT "name=TEXT"` reads the slot's meta record
  (`[1, n]`) and puts it again with the new name and the same cycle
  flag. With other fields in the same command, the profile record and
  the meta record go in one transaction (one `Apply`). `name=` or
  `name=default` clears the name. padctl takes the limit from `Hello`
  field 21, else field 15 on an older pad, and refuses a longer name
  before it sends anything. `get profile` shows the name. No firmware
  change and no wire change. ([padctl](advanced/padctl.md#change-a-profile))
- **Up opens the Profiles page in the profiles layer** (owner,
  2026-11-11: "Up opens Profiles page"). The profiles layer now works as
  the variant layer: the big thumb Up is the list key
  (`layer::LIST_KEY`, labelled "List" in both layers) and opens the
  menu's page of the same items. Back on that page goes back to the
  layer when the list key opened it, else to the menu's list. A pick on
  the page works as before (a go key; the keep-open rule). **No shift**
  (manager, 2026-11-11): the other slots keep their keys (P13 L3, P14
  R3, P15 UP2, P16 L3B), and P12 has no key: it is on the Profiles page
  only. A player keeps the keys that they know.
  ([§7.4](design/configuration.md#74-hotkeys-and-the-fn-key))
- **The capture proxy, stage 2** (owner's task; builder, 2026-11-11;
  [M6 plan](m6-plan.md#stage-2-the-proxy-owner-2026-11-11-built-not-tested-on-the-s16),
  [§7.2.3](design/configuration.md#723-the-capture-log-2026-11-11)).
  - **The proxy:** the S16 on a Switch with a Switch Pro device on its
    host port passes each OUT report of the Switch to the device and
    each IN report of the device to the Switch, as they came. Two
    queues of 8 reports between the cores; a full queue drops the
    oldest. The S16's own replies and its own host handshake do not
    run.
  - **Not transparent:** the enumeration on both sides (the Switch
    gets the S16's Switch Pro descriptors, a genuine Pro Controller's),
    the string reads (the host port reads strings 1 to 3 itself, as a
    Switch does), EP0 (the Switch sends no class request). The device
    side waits for a configured device on the host port, at most 10 s.
    A detach on the host port does not reach the Switch.
  - **The arming:** no new setting and no new boot key. The host-port
    build, `added` at `relay` (saved), and a capture armed at the
    plug-in (L3, or the arm marker).
  - **The log:** bit 7 of an entry's kind marks the host port (`h-` in
    `padctl capture get`); header byte 6, bit 1 marks a proxy log. The
    version stays 1. A wire change in pad-proto (`capture::Side`,
    `Entry::side`, `HOST_PORT`, `FLAG_PROXY`, `Recorder::side_*`).
  - **The `21 21` reply is provisional:** joycontrol's MCU state (`01
    00 FF 00 08 00 1B 01`, zeros, the CRC-8 `C8` at byte 48) in place
    of 34 zeros. No capture on main has a genuine Pro Controller's
    reply. The stage 2 round captures it and confirms or replaces it.
- **The variants as built** (builder, 2026-11-11, the variants plan,
  stage E). §7.1.2 is no longer a proposal: its anchor is now
  `#712-variants-2026-11-11`, with a list of the points where the build
  differs. The player guide has a Variants page. `padctl variant make
  FILE NAME [short=S] [macros=MFILE]` writes a variant file with no
  pad, so a player (and the hardware round) can make variants without
  gamepadii. The user layer is gone from the design pages and the
  guide.
- **The variants on the OLED** (builder, 2026-11-11, the variants plan,
  stage D3; [§7.1.2](design/configuration.md#712-variants-2026-11-11)).
  - **The bar:** the profile's name and the active variant's name take
    turns after `P3 `. A name that fits stays 3 s. A long name scrolls
    once (the game screen's scroll), and its turn lasts that scroll. A
    new variant shows at once; a new profile shows its own name first.
    With no variant, the profile's name stays. The game screen keeps
    the profile's name only.
  - **The bar's right end:** the firmware's USB state is now a field of
    pad-screen's `View` (`bar_right`). The name stops before it and
    before the unsaved icon. A name that fits draws as before.
  - **The Variant page:** the names, five lines, the active one checked,
    a favourite starred. The font comes from a probe of ten wide
    letters, never from the names. A longer name is cut. The hint is
    "Start pick · Y fav".
  - **The variant layer:** the short names on their keys. The boxes are
    placed for a probe of six wide letters (or fewer, when the theme
    has no room), so the layout does not change with the names. A
    label is cut and centred in its box.
  - **The pick's banner** shows "Variant" and the name, cut to the
    banner's width.
  - **The names:** core 1 reads them from the variants area, only for
    the IDs that the screen needs now (the active one, the layer's
    eight keys, the page's five lines). A table of 16 names (about
    1.5 KB) in its own static. A write or a delete of a variant clears
    it. In the `Service`, the table cost 1.5 KB of core 1's stack: the
    service's value is partly built there.
- **The variant layer** (builder, 2026-11-11, the variants plan, stage
  D2; [§7.1.2](design/configuration.md#712-variants-2026-11-11)).
  - **Fn + Select** opens it. It replaces the user layer, which had the
    fixed keys only ("to be defined"). No other combo changes: Fn +
    Left and Fn + Right keep their turbo toggle, and the BOOTSEL hotkey
    (S1 + S2 + A1) is as before.
  - **The keys:** favourites 1–6 on B3, B4, R1, L1, B1, B2 (the
    profiles layer's reading order: the top row, then the bottom row);
    the recent variants on R2 (the last) and L2 (the one before); Up
    (the big thumb Up) opens the menu's Variant page; Start, Home,
    Back and Capture are the fixed keys. A pick is a go key: RAM only,
    as `SelectVariant`, with a banner.
  - **The Variant page:** the profile's list, the cursor on the active
    variant. Confirm picks; Y (B4) adds the variant to the favourites
    or takes it out (a profile setting: unsaved until a save; not for
    the game slot). The menu list has a Variants entry after Profiles.
    On a model with no Fn key, the list has the Quick settings layer
    first, then Profiles and Variants: the page does what the layer
    does.
  - **The recent variants:** core 1 keeps the last two active variants
    before the active one, in RAM since the plug-in. A change of the
    running profile clears them.
  - **`SelectVariant`** now shows a banner (`Pc::Variant`).
- **The active variant's macros run** (builder, 2026-11-11, the
  variants plan, stage D1;
  [§7.1.2](design/configuration.md#712-variants-2026-11-11)).
  - **`RunningMacros`** has the variant ID. For a running profile with
    a `variants` list, the macros come from the active variant only;
    the profile's own macros section is not used. A missing variant
    gives no macros.
  - **The order after each wake:** `refresh_variants` learns the active
    variant's hash, then the macros post. The storage task wakes core
    1 after it opens the variants area, so the first boot (the area's
    format) posts the macros when the area is ready.
  - **The hand-off** is version 3: bytes 20–21 hold the variant pick.
    A restart in another mode keeps the pick; a plug-in starts with
    the profile's default. A version-2 record is refused (as version 1).
  - **Tournament mode** (M9) is not built. Core 0 has one macro player
    for every source, so `MacroPlayer::set_enabled(false)` (the relay
    uses it now) also stops a variant's macros. M9 calls the same
    switch. A host test checks it.
- **The variants on the channel** (builder, 2026-11-11, the variants
  plan, stage C;
  [§7.1.2](design/configuration.md#712-variants-2026-11-11)).
  - **The section** `[0x72, id]` is not a config section. Pass 1 of
    `Apply` decodes and checks it; pass 2 writes its canonical bytes to
    the variants area at once, after the images and before the config
    sections. `Save` and `Revert` do not touch it. An empty `Put`
    deletes the variant.
  - **Two requests:** `ListVariants { first }` (32) gives at most 32
    entries `[id, len, hash]`, `next` and the area's use;
    `SelectVariant { id }` (33) picks the running profile's variant in
    RAM. The ID must be in the profile's `variants` list (else `200`);
    `None` is no variant. Capability `Variants` (24).
  - **The active variant:** the pick while it is in the running
    profile's list, else the profile's default (the first ID). A
    profile switch, a new or cleared game slot, `Revert` and a
    plug-in drop the pick.
  - **`Status`** has the active variant (19), its CRC-32 (20) and the
    area's use (21). The longest `Status` is now 145 bytes with the
    header: three 64-byte packets on the vendor interface.
  - **`Hello`** has the name limits: a profile name (21) and a
    variant name (22) in characters and bytes, the macro name (23)
    and the variant short name (24) in bytes. `name_len` (15) is now
    96, the profile name's bytes.
  - **The hashes:** core 1 learns a variant's CRC-32 when it writes,
    reads or lists it, and reads the active variant once after a wake
    when it does not know its hash. The boot reads none.
  - **Not yet:** a config backup does not hold the variants.
- **The active variant's macros reach core 0 through the macros
  hand-off** (manager, 2026-11-11, for stage D): as at a profile
  switch, `config_service::post_macros` posts them. Core 1's config
  service holds the selection; core 0 has no variant state.
- **The variants area** (builder, 2026-11-11, the variants plan, stage
  B; [§7.1.2](design/configuration.md#712-variants-2026-11-11)).
  - **The place:** 128 KB right below the capture log (RP2040
    `0x101B8000`, RP2350 `0x103B8000`). The image area (`FLASH`) is
    128 KB smaller. A UF2 never writes there.
  - **The map:** a second `pad-store` map, with its own header magic
    (`picovar`), 31 pages and a key for each variant ID (0–255). A
    page holds 3 variants of 1 KB, so the area holds about 87 at the
    maximum size and more when they are smaller.
  - **The flash:** both maps share one driver in core 0's storage task.
    The driver has no lock: a critical section around a flash step
    could stop both cores, because the step pauses core 1 through its
    FIFO interrupt.
  - **The open:** the storage task opens the area at its start. The
    first boot formats it: 32 erases, each one flash step between two
    input passes. A factory reset erases the area too.
  - **The hand-off region** is 3072 B (2816 B before): the profile
    name of 96 bytes made the meta record 112 B.
- **The capture log stays** (owner, 2026-11-11, after gamepadii's
  question). Next: a filter for repeated input reports (every device
  mode), and two ways to arm it: L3 (the key above X) with each mode's
  boot key, and a one-shot flag from the menu or gamepadii (for the
  modes with no boot key and for user bug reports).
  ([§7.2.3](design/configuration.md#723-the-capture-log-2026-11-11))
  - **Built (builder, 2026-11-11):** the capture runs in every device
    mode but learn mode.
  - **The filter rule:** each mode names its stream reports (an
    endpoint, and a report ID or every report there): the Switch Pro
    `0x30`, the Switch 2 Pro `0x09`, the PS3 `0x01`, XInput and
    XInput++ the input report (type `0x00`), HID, keyboard and HORI
    every report on IN 1. The first 4 after each bus reset are in full,
    then a `skipped` count. An OUT packet on an endpoint other than EP0
    that is the same as the last one there is counted (a `repeated`
    event, code 14); the first is in full. The other IN packets (the
    Switch Pro's `0x21` and `0x81` replies) stay in full.
  - **The keys:** L3 (the key above X, B3; not L3b) held at plug-in
    arms a capture: with a boot key, in that key's mode (B1 + L3, B2 +
    L3, B3 + L3, L2 + L3, R1 + L3, R2 + L3); alone, in the mode at
    plug-in. Not with R3 (learn), not after a restart or a crash. No
    boot key or combo uses L3.
  - **The marker:** a 16-byte arm marker at the start of the capture
    area's last page, not a setting. `ArmCapture` (request 31,
    capability `CaptureArm` 23) and the menu's Maintenance → Capture
    write it; the next plug-in arms in the mode of that boot, and the
    arming's erase removes it. `ClearCapture` removes it too;
    `CaptureData.armed` (field 3) shows it; the OLED shows `REC next`.
    The log ends before that page, so the last log stays readable.
  - **A capture that is not saved yet** (round K, K10; builder,
    2026-11-11): while the capture of this boot records or its save
    runs, `CaptureData.recording` (field 4) gives its entries.
    `padctl capture get` then says that a capture is recording, not
    `no capture on the pad`.
  - **The XSM3 build:** header byte 6, bit 0. `padctl capture get`
    warns "made with the xsm3 build: keep it private".
- **The settings area keeps its size** (owner's question, 2026-11-11).
  Every key at its limit is about 30 KB of 56 KB. Many moves go into
  variants, a proposal
  ([§7.1.2](design/configuration.md#712-variants-2026-11-11)).
- **The host port talks to a Switch Pro device as a Switch 1** (builder,
  for the owner's check; the task after the capture round, stage 1).
  The order of `hid-nintendo` (2026-11-09) streamed with the Pro 3
  receiver only: the Ultimate answered it and dropped, the Adapter 2
  left at `SET_CONFIGURATION` or (linked) did not answer `80 02`.
  The capture gives the order of the real console, so the host copies
  it:
  - **The enumeration** is the S16's own code (`pad-rp/src/host_enum.rs`)
    in place of `embassy-usb-host`'s `enumerate`, for every device: the
    first read of 18 bytes, the device descriptor 8 then 18 bytes on
    address 0, `SET_ADDRESS`, the configuration 9 then all, string 0
    (`wLength` 0x82), `SET_CONFIGURATION`, the configuration again, the
    HID report descriptor, string 0 (`wLength` 0xFF). The strings 1 to 3
    (`wLength` 0x40) stay the handshake's first steps. Not copied: the
    Switch's suspend between its two resets, its 200 ms after the second
    reset, and its address 3.
  - **The handshake** is one table of steps with the capture's gaps:
    the pause of 1.5 s, `00 00` ×2, `80 05`, `00 00`, `80 01`, `80 02`,
    the subcommands from `03 30` to `40 01` (with the SPI reads that the
    host does not use, and `01 04` with the owner's Switch's pairing
    data), a pause of 0.6 s, `48 01`, `21 21`, a rumble report, `30 01`.
    Each report has the capture's length (2, 49, 10 bytes), rumble bytes
    and counter. The order of `hid-nintendo` is replaced, not kept as an
    option: one table is simpler, and the git history keeps the old one.
  - **Ready** after `30 01`, with a full report in the last second. Then
    a rumble report each 64 ms (the Switch's rate in the capture),
    neutral too; a change goes at once.
  - **`21 21` once, no reply needed.** The Switch repeats it because the
    S16's device side answers zeros; that is a device side finding for
    stage 2.
  - **The two rumble reports of the handshake** are the capture's: a
    weak pulse of the left actuator after `21 21` (`00 01 40 72`), and
    56 ms after `30 01` a strong pulse of the right actuator
    (`81 00 63 ad`). The second is the buzz that a player feels at a
    connection (the owner: with only the first, no buzz; with both, it
    "feels like the switch"). The next rumble report ends each one.
  - **`01 04` has a made-up console address** (`60:6B:FF:00:00:01`),
    not the owner's Switch's (owner, 2026-11-11: the repository will be
    public). The round ran with the capture's address; the unit tests
    run with the made-up one.
  - No wire format change. The step codes `0x0000` and `0x1000` are new;
    `0x8101`, `0x8003` and `0x0138` and the state `status` are no longer
    sent. gamepadii must know the codes.

- **The capture proxy, stage 1: built** (builder, for the owner's
  check; the task of 2026-11-07, "The S16 as a capture proxy"). The S16
  in Switch Pro mode records what a USB host does to its device side,
  keeps it on the flash, and `padctl capture get` prints it on the PC.
  The builder's choices:
  - **The keys: B1 + L3 held at plug-in.** B1 gives the Switch Pro; L3
    is no factory boot key, is in no combo, is a common key of every
    model and is not one of the eight keys that GP2040-CE reads at boot
    (B4 and L1 stay free for platform modes). A boot key catches the
    first plug-in into the Switch, which a menu entry cannot. The two
    keys wait for their release, as after a restart: the host's first
    requests see no press.
  - **The log: 32 KB of RAM, in µs since the boot.** Every SETUP
    packet (the standard requests too), each EP0 data stage (OUT in
    full, IN its length), each packet on the other endpoints, and the
    bus events. The first 4 stream reports (`0x30`) after each bus
    reset are in full, the rest only counted. A full log stops and
    counts the drops: the start is the point. RAM: bss 119 KB before.
  - **The recording: a wrapper of the USB driver**, not a patch of
    embassy. embassy-usb answers the standard requests inside the
    stack, so its `Handler` never sees them; the driver sees each one.
    With no capture, each call costs one atomic load.
  - **The stop: 30 s after the first `SET_CONFIGURATION`**, or a full
    log, or 60 s after the boot with no configuration. Then core 1
    seals the log and core 0's storage task programs it, one page a
    step, as a settings save; the OLED shows `REC saved N`.
  - **The flash: 32 KB right below the image region**
    (`0x101D8000`–`0x101E0000` on the RP2040, `0x103D8000`–`0x103E0000`
    on the RP2350), the memory layout's `CAPTURE`. The firmware image
    ends below it (the linker and `build.rs` check). It is erased at
    each arming (8 sector erases, about 0.4 s before the USB starts),
    so the save programs only. The settings storage and the image
    region do not move; `pad:backup` and `pad:restore` take it as any
    other byte of the flash. `FactoryReset` does not erase it.
  - **The wire: requests 29 `GetCapture` and 30 `ClearCapture`**,
    capability 22 `Capture`, in every build. The log's format is in
    pad-proto (`capture.rs`), so gamepadii can read it too.
  See [the capture proxy](m6-plan.md#the-capture-proxy-owner-2026-11-07-after-the-long-packet-fix),
  [configuration §7.2.3](design/configuration.md#723-the-capture-log-2026-11-11)
  and [the capture round](m6-rounds.md#the-capture-round-stage-1-2026-11-11-pass).

## 2026-11-10

- **Each macro step is a history entry** (owner, 2026-11-10, round K4:
  the fireball showed "sometimes diagonal X, sometimes the diagonal X
  right, sometimes just right X"; the direction approved: "each step of
  a macro gets its own entry, macro steps never join each other; core 0
  logs when each step starts"). Core 0 logs a step event at the pass
  where a macro step adds a button or a new direction of its own. Each
  event is a macro entry with the step's state; no step or direction
  joins it. The frame's state starts no entry for the macro's inputs.
  Builder's choices: the log holds 8 events a frame, and a full log
  puts a new event in place of the newest (the last entry shows the
  macro's state now, and a pass never moves the queue); an event needs
  a change of the host's state, so a live key let go under the macro's
  same input gives no event. pad-screen's API changes (gamepadii):
  `MacroStep`, `MacroSteps`, `STEP_CAPACITY`,
  `History::update_with_steps`. See
  [screen §6.8.1](design/screen.md#681-the-main-screen), "Each step is
  an entry", and [round K-fix](m7-plan.md#round-k-fix-each-macro-step-is-an-entry-2026-11-10-checked-on-the-s16).

- **The macro mark in the history** (owner, 2026-11-10: "Can it be a
  thicker line on the history status line around the command, or a
  different one, like dots or dashes?"). Dashes, picked by the manager:
  a macro entry's held mark is dashed, 2 px on and 1 px off (a dashed
  frame in every shipping theme). The owner chose dashes from the
  previews (2026-11-10: "lets keep the dashes"), `overview-macro.png`
  against `overview-macro-dots.png` (dots, 1 px on and 1 px off). A thicker frame needs a taller history
  band, and so a shorter key map. Builder's choices: a released macro entry
  keeps a dashed underline until it fades, as a macro step is often
  shorter than a screen frame; the filled marks (Tight, Padded) get a
  dashed frame. The rule: an entry is a macro entry when every input
  that started it came from the macro and from no live key in that
  pass; it keeps this from its start. pad-screen's API changes
  (gamepadii): `MacroInputs`, `History::update_with_macro`,
  `Entry::from_macro`, `Dash`, `MainScreen::macro_dash`. pad-core's:
  `Pipeline::macro_only`. See
  [screen §6.8.1](design/screen.md#681-the-main-screen).

- **The macros in the config backup: format 3** (builder, 2026-11-10,
  M7 phase 3). A pad with `Cap::Macros` gives a file of format 3, with
  each stored slot's `[0x70, n]` that has macros. Not the game slot's
  (RAM only, as its images). A format 3 file holds the macros of every
  slot that it holds: a restore writes the file's macros of a slot
  whose hash on the pad differs, and an empty section (the pad removes
  its macros) for a slot with none in the file. This is the rule of the
  images: a slot of the file gets exactly the file's parts. A slot that
  the file lacks loses its macros with its `ClearProfile`. The macros
  are config: they go in the restore's batches, after their slot's
  profile, before the `Save`, and the read-back hash covers them.
  **Format 1 and 2** say nothing about the macros: a restore leaves the
  pad's, leaves them out of the read-back, and padctl prints a note.
  **A pad with no `Cap::Macros`** gives format 1 or 2, as before (the
  file cannot say what it does not know). A file with macros to such a
  pad is refused before anything is sent (`RestoreError::NoMacros`),
  not skipped: a skip leaves the `macro-N` keys with nothing to play,
  a half restore. The plan counts a macros write as one unsaved
  section (the active slot's too) and a clear of a slot with macros as
  three. pad-client's API changes (gamepadii): `Backup::holds_macros`,
  `PadSlots::macros`, `Restored::macros_slots` and `macros_left`,
  `RestoreError::NoMacros`, `FORMAT` = 3 and `FORMAT_V2`. See
  [§8.12](design/control-channel.md#812-config-backup-and-restore-m4-part-d-2026-11-03).

- **A read after a reply shows the request** (builder, 2026-11-10,
  after the S16 showed the state from before a write). A direct read
  (`Status`, `ListProfiles`, `ListLedPresets`, `Hello`) that a host
  sends after it has a request's reply shows that request's change.
  `channel::serve` publishes the data of the direct reads before it
  puts the reply in the cache or the outbox; before, the config
  service published after the reply, and core 0 answered an EP0
  `Status` from the old data. No wire change. See
  [§8.10](design/control-channel.md#810-the-m2-message-set-joint-session-draft-2026-10-26).

- **Stats and Credits in Maintenance** (owner, 2026-11-10: "can we
  move this about to the maintenance submenu and split into the stats
  and the credits?"). The main list has no About entry; Maintenance
  stays its last entry. The Maintenance submenu is Stats, Credits,
  BOOTSEL, Factory reset, and it opens on Stats. Up on Stats goes
  around to Factory reset: its 5 s hold still protects it, and no two
  key presses from the list reach it. The Stats page has the groups
  Firmware, Device and Now; the Credits page has Fonts, Code and
  Thanks. Each page has its own title bar with the information sign
  (`INFO_BAR`) and picks its font only from its own rows (N15). So DOS
  and Commodore keep Tiny8 on the Stats page (`Mode` and `Uptime` do
  not fit their 8 px fonts) and use their own font on the Credits page.
  Back from a page goes to the submenu, on its line; Home exits. The
  planned Konami code of the "Fun" games (M7) goes on the Credits page.
  pad-screen: `About` is now `Stats` and `Credits` in an `AboutPage`
  (a change of its public API). See
  [§6.8.3](design/screen.md#683-the-fn-keys-layers-the-menu-and-the-status-marks)
  and [configuration §7.4](design/configuration.md#74-hotkeys-and-the-fn-key).

- **No large record by value on core 1** (builder, 2026-11-10, after
  round M's HardFault). A macros `Put` overflowed core 1's 32 KB stack:
  the record (1.6 KB) was decoded and returned by value, and core 1's
  closure held the boot config (5.6 KB with its copies). A large record
  is now written in place, into a static or a caller's `&mut`
  (`pad_config::decode_macros_into`, `config_service::Boot`).
  `tools/stack-frames.py` also checks core 1's deepest chain of direct
  calls, with an interrupt and a margin of 1 KB, against its stack, in
  the default and the host-port build. See
  [§10.9.1](design/rust-stack.md#1091-core-1s-stack-2026-11-10).

- **The storage use** (owner, 2026-11-10: "if space is starting to
  become a problem we should have a way to measure it (about screen, a
  channel for external apps like gamepadii to have this info as
  well)"). `Status` field 18 is `[used, capacity, largest,
  image_slots]`; the About page's Device group has a `Storage` row
  (`31.2/56 KB`); padctl's `status` prints it; pad-client has
  `Client::storage_use`. The definition (builder, 2026-11-10):
  `used` is the newest record of each key (the value and 10 bytes),
  `capacity` is 14 pages of 4094 bytes (57 316), and `largest` is the
  longest section that a `Save` surely stores. A longer one can still
  fit, so "full" is `largest` below the section's length: a save *can*
  fail, not *must* fail. An exact "must fail" needs the place of each
  record in the pages, which costs a scan of the map. The store keeps
  each key's length, so the use costs no flash read. See
  [configuration §7.2.2](design/configuration.md#722-the-storage-use-2026-11-10).

- **Macros in a game profile** (owner, 2026-11-10; M7, gamepadii
  W3.6). A macro is a list of steps; a key with the action `Macro(n)`
  (code 11, `macro-0` to `macro-15`) plays macro *n* of the active
  profile. Each slot and the game slot have up to 16 macros. The
  owner's rules for the player (phase 2):
  - One macro plays at a time. A press of a macro key while a macro
    plays is ignored (`again` = `ignore`, the default) or queues one
    more play (`queue`). A `repeat` macro plays while its key is held;
    it ignores `again`.
  - The player ORs the step's inputs with the live keys, at pipeline
    stage 2: before the direction modifiers and SOCD, with no turbo.
    The steps count from the input pass timestamps.
  - A profile switch stops the macro and drops a press that waits.
  - Macros never play in the controller relay or the merge.
  - The pad keeps no macro names: gamepadii keeps them.
  - A tournament rule (M9) can turn macros off.
- **Phase 1 is the wire and the storage only** (builder, 2026-11-10).
  Sections `[0x70, n]` and `[0x71]`, `Cap::Macros` (21),
  `ProfileEntry` field 7 and `Status` field 17 (the CRC-32 of the
  section), storage keys `0x40 + n`. A step is `[buttons, dpad,
  hold_ms]` or `[…, wait_ms]`; the inputs use the game screen's
  numbers (bit *n* of `buttons` is input *n*, bit *d* of `dpad` is
  input 32 + *d*). The pad keeps nothing to play yet: a macro key does
  nothing. See [configuration §7.1.1](design/configuration.md#711-macros-2026-11-10).
- **The limits** (builder, 2026-11-10): 16 macros in a section, 128
  steps in all, 512 bytes encoded. 128 of the shortest steps take
  521 bytes, so the bytes bind first. The settings map holds the worst
  case (every section at its largest: about 31 KB of values) with
  room for 18 more values of 1 KB (pad-store's `budget` test). 1 KB
  for each slot's macros left only 9.
- **A slot's macros are unsaved like its profile** (builder,
  2026-11-10): they stay in the channel's overlay until `Save` or
  `Revert`, the active slot's too, and a switch does not drop them. The
  game slot's stay in RAM and go with the game slot; a new game slot
  profile clears them unless the same `Apply` writes them. A config
  backup (format 2) does not hold them yet: a restore leaves the pad's
  macros as they are.

## 2026-11-09

- **The RP2040 stays at 132 MHz** (owner, 2026-11-09: "keep 132").
  The 144 MHz round did not change the genuine Pro Controller's failed
  enumeration, and 132 MHz already gives whole bit times on the USB
  lines. 144 MHz costs a higher core voltage (1.15 V), a slower flash
  (36 MHz, not 66 MHz) and a patched boot2. The `clk-144` test build
  stays. For the RP2350, 144 MHz is the choice to test if its host port
  shows trouble: at 150 MHz its send bits are not whole.

- **A 144 MHz test build of the host port** (owner's go: "yes" to a
  144 MHz test build first; the final clock is the owner's decision
  after the test). The suspect: the PIO dividers at 132 MHz are
  fractional (send 2.75, receive 1.375), and a genuine Pro Controller
  ignores the host's token-and-DATA pairs. The `clk-144` feature (RP2040
  only; `mise run uf2:host-port-144`): 12 MHz × 120 = 1440 MHz VCO, ÷ 5
  ÷ 2 (the highest valid VCO), the core at 1.15 V (the datasheet's
  voltage above 133 MHz), the dividers 3, 1.5 and 24 (the EOP). The
  flash: boot2 at `clk_sys` ÷ 4, 36 MHz; ÷ 2 would be 72 MHz, faster
  than any build ran. The cost: an XIP cache miss takes about 2.7 µs,
  not 1.5 µs; the driver's send and receive run from RAM. The default
  and host-port builds do not change, and neither does the RP2350. Two
  corrections of §10.3.1: boot2's divider is 2, not 4 (`rp2040-boot2`
  assembles its blobs with 2), so the flash runs at 66 MHz at 132 MHz;
  and "exact" dividers can be fractional. By the model of the divider,
  a clock that is a multiple of 12 MHz gives each full-speed bit the
  same whole number of clk_sys cycles, so 132 MHz puts no divider jitter
  on the line. How sure that 144 MHz fixes the Pro Controller: low; the
  round decides.
  ([§10.3.1](design/rust-stack.md#1031-the-choice-m6-2026-11-06))
- **The placeholder rule and the listen time are removed** (owner's go,
  2026-11-09; the desk test: a genuine wired Pro Controller sends an
  unprompted `81 01 00 03 <MAC>` at the attach, and the rule sent it
  nothing). The Switch host starts the handshake at the enumeration. An
  unprompted `81 01`, before or in the status step, is that step's
  reply and gives the MAC. The Adapter 2's placeholder now gets the
  handshake: it stops at `80 02` with no reply, or detaches. The wire
  keeps the states `listen` and `placeholder` for older firmware.
  ([§10.3.2](design/rust-stack.md#1032-the-switch-host-m6-part-3-step-1-2026-11-07))
- **A bad packet on a poll no longer ends the polls** (the genuine Pro
  Controller stopped after 10 to 20 s of the automatic handshake). A
  reply to an IN poll that overflowed the receiver (no EOP after 68
  bytes) was `Babble`, and one such poll error ended the polls for
  good. Now the driver drops it as it drops a bad CRC16: it is not
  ACKed, so the device sends the data again, and the polls go on. A
  reply with a PID that does not belong there counts the same.
  `HostPortReply` field 31, `in_bad_packets`, counts both since the
  boot (a wire change). Likely the trigger: the IMU on (`40 01`) puts
  data with fewer line transitions into each report; the start with
  `80 02` and `80 04` only had zeros there and streamed for 90 s. Not
  taken: a keepalive (the manual start streamed with and without one),
  a pause between the subcommands (`hid-nintendo` sends each one at the
  reply of the one before). How sure: high that one overflow stopped
  the polls; medium that nothing else stops the controller.
  ([§10.3.2](design/rust-stack.md#1032-the-switch-host-m6-part-3-step-1-2026-11-07))
- **The Switch handshake follows `hid-nintendo`** (its source and the
  usbmon capture of its bind). No `80 01`; the stick calibration before
  the IMU's; `40 01`, then `03 30`, then `48 01`; the home light `38 01
  F0 FF 11 11` (on, full brightness) in place of `38 01` (the start
  intensity 0: off). A sequence proven with a wired Pro Controller and
  the Pro 3 receiver on Linux. Not taken: leave out `80 03` (the 3
  Mbit/s UART); `hid-nintendo` sends it to a wired Pro Controller, so
  it stays.
  ([§10.3.2](design/rust-stack.md#1032-the-switch-host-m6-part-3-step-1-2026-11-07))
- **The root port gives a slow device more time** (the genuine Pro
  Controller's plug-in failed for seconds three times; cause not known,
  how sure: low). The idle between a token and its DATA packet is 5 bit
  times (was 3, the least allowed): the packets with no answer were the
  token-and-DATA pairs. 10 ms after a SET_ADDRESS, as Linux (was 2 ms).
  A status stage of a control read with no answer and no NAK sends the
  SETUP again (was: OUT tries for the whole 500 ms). The enumeration
  gets 6 tries, with back-offs up to 2 s (about 6 s; was 4 tries, 1.75
  s). Not taken: a longer debounce before the first try (it delays every
  device), and a change of the system clock (the PIO dividers are
  fractional at 132 MHz; a change needs the owner).
  ([§10.3.1](design/rust-stack.md#1031-the-choice-m6-2026-11-06))
- **The live view's small buttons are squares of 5 px** (owner: "make
  the plus/minus/home/capture a bit bigger. the pressed state is only
  1px wide"). −, +, Capture and Home were squares of 3 px: a press
  filled only the centre pixel. Now a square of 5 px: released, its
  frame; pressed, filled, so 3 × 3 pixels change. The row under the gyro
  bar is now one free row (was two), so that two rows of the squares fit
  above the lower places on the relay screen and on the Test page in
  every theme. A test checks the size, the two rows and the 9 changed
  pixels for each of the four buttons.
  ([screen §6.8.9](design/screen.md#689-the-added-controller-built-2026-11-08-not-tested-on-the-s16))
- **The PIO times the resume's EOP** (the carried session round, C2:
  the receiver lost its address in the restart; an audit with no logic
  analyser). The old end drove SE0 and J with two `exec` writes from the
  flash, with an XIP cache line of its own between them: the SE0 was
  about 4 to 7 µs, over the 2.5 µs that a device may take as a reset
  (USB 2.0 §7.1.7.5). Now the TX state machine runs its EOP slot at the
  low-speed clock: SE0 for 8 cycles, 1.333 µs (T_LEOPT 1.25 to 1.5 µs),
  then J, with no CPU step between them. The steps are in RAM with this
  core's interrupts off for about 2 µs, and no spinlock (core 0 does not
  wait). Not taken: a CPU loop timed by cycles in RAM (bus contention
  can stretch it; the PIO cannot be late). Two hardenings: a warm attach
  gets no SOF before its resume, and `set_speed` releases the pins
  before `set_config`'s `jmp` with side-set 0. The audit found no other
  SE0: the watchdog reset, the bootrom, boot2 and the init leave the
  pins inputs with J from the device's pull-up. If the second try still
  fails, the next step is a logic analyser, or a new USB identity with
  no restart (a design note, not built). How sure: medium-high.
  ([§10.3.4](design/rust-stack.md#1034-the-carried-session-2026-11-09))
- **The relay's restart carries the host port's USB session: no reset,
  no enumeration** (owner: "go with the no reset approach"; the session
  end round: a USB reset in a Switch session is the trigger of the
  receiver's 8 s of NAKs). This replaces the session end (`80 05` and a
  port reset), which is gone from the build. Before the restart, the
  host task stops the polls of a streaming `057e:2009` device between
  two of them and writes a carry record into the hand-off region: the
  address, the speed, the device descriptor's fields, the configuration
  descriptor, the data toggles of the IN and OUT pipes, and what the
  Switch host learned (the MAC, the device info, the calibrations, the
  product, the report counter). The frames go on until the restart; the
  idle bus of the restart suspends the device (USB 2.0 §7.1.7.6). At the
  next boot, a warm attach gets the resume and no reset (§7.1.7.7: a
  resumed device keeps its address and configuration). The host task
  reads the device descriptor on the old address (200 ms); with the
  carried descriptor it polls at once with the carried toggles, and the
  Switch host waits for the first full report with no handshake. NAKs
  until the limit: a trial of 300 ms for a first report. Else, and after
  any failed poll of an adopted session: a reset and the enumeration, as
  before. Choices: no `80 05` (it undoes the `80 04` that the session
  needs) and no `80 04` again (a suspend keeps the device's state; with
  no full report in 1 s the handshake runs again, on the same session);
  no SET_CONFIGURATION or CLEAR_FEATURE(ENDPOINT_HALT) to set the
  toggles (each resets a toggle, and SET_CONFIGURATION is a new session
  to some devices); the toggles are saved exact, and a wrong one costs
  one packet each way (USB 2.0 §8.6.4: the receiver ACKs and drops a
  packet of the wrong toggle, the sender moves on). The record counts
  only after a restart with a valid hand-off record, once. New trace
  steps 9 to 12 and the adopt failure codes. How sure: medium that the
  receiver answers after the resume with no reset; the round shows it.
  ([§10.3.4](design/rust-stack.md#1034-the-carried-session-2026-11-09))
- **The host port ends the Switch session before the relay's restart**
  (owner: "let's try ending the session before the restart"; the relay
  improvements round, G1 against G2 and G5). After the quiet channel,
  when a `057e:2009` device is polled, the host task sends `80 05` (the
  end of the USB-only mode that the handshake's `80 04` started;
  dekuNukem `USB-HID-Notes.md`), looks 100 ms for its `81 05`, resets the
  port and reads the device descriptor once on address 0 (300 ms). Then
  the restart goes, at most 1 s after the quiet channel. A reset alone is
  not the choice: G2's four retries were full resets with frames, and the
  receiver NAKed after each. Subcommand `06` (HCI state) is not taken: it
  can drop the Pro 3's radio link. `80 06` ("possibly resets?") is the
  fallback, a compile-time constant (`session_end::END_COMMAND`). No
  device-side detach exists without VBUS (USB 2.0 §7.1.7.3, §7.1.7.5).
  The steps go to the next boot in the hand-off region and show first in
  the attach trace (new step kinds 6 to 8). How sure: low that `80 05`
  makes the receiver idle; the trace shows it.
  ([§10.3.3](design/rust-stack.md#1033-the-relay-m6-part-3-step-2a-2026-11-08))
- **The warm attach's resume drives K; an attach trace shows each
  failed try** (after the relay fixes round). The resume of the relay
  fixes drove SE0, not K: the TX program's side-set wins over `set
  pins` (RP2040 datasheet §3.5.1). Now the resume writes K with both
  the side-set and the `set`. The pad also keeps an attach trace from
  the boot (`HostSwitchReply` field 28, `padctl host`), with each
  failed control transfer's request, stage and answer, and probes
  address 1 once when a warm attach gets no answer. No padctl or config
  knob. How sure: high that the old resume was not a resume; not known
  whether a true resume removes the 8 s (the receiver can have its own
  timer). ([§10.3.3](design/rust-stack.md#1033-the-relay-m6-part-3-step-2a-2026-11-08))
- **The gyro bar shows the rate's size, full at 360 dps, with a peak
  hold** (owner: "the gyro bar moves only a little, even at a hard
  shake"). The length of the gyro vector, not the sum of the axes /
  128 (full at about 2300 dps). The scale is hid-nintendo's 14.247
  LSB/dps; the Pro 3's calibration (`0x3be7`) agrees within 0.1 %. 360
  dps puts a calm turn at a quarter to a half and fills at a hard
  shake; the peak hold falls from full to empty in 0.5 s, so a short
  shake shows. ([§6.8.9](design/screen.md#689-the-added-controller-built-2026-11-08-not-tested-on-the-s16))
- **The live view draws the controller's real layout** (owner: "the
  button marks should follow the pad's real layout"): the D-pad and
  the face buttons (X top, A right, B bottom, Y left) as diamonds, the
  sticks, the shoulders at the top corners, the small buttons in the
  middle. pad-screen has two shapes, `Symmetric` and `Offset`. **The
  firmware uses `Symmetric`, the owner's Pro 3, for every
  controller:** no reliable mark tells the controllers apart (the Pro
  3 and the Ultimate share the receiver, `057e:2009`, the strings, the
  type, the firmware and the MAC prefix). Not taken: the row of 18
  marks. ([§6.8.9](design/screen.md#689-the-added-controller-built-2026-11-08-not-tested-on-the-s16))
- **The relay screen has no key map** (owner, after the relay round:
  "we dont need the s16 button map, just use the main part to show the
  relayed pad with some of the status on the right"). The main part
  shows the live view, larger, with the product under it; a status
  column of 27 px on the right shows the link (`Live`, `Wait`), the
  battery and the report rate. The battery left the bar for the column
  (builder). ([§6.8.9](design/screen.md#689-the-added-controller-built-2026-11-08-not-tested-on-the-s16))
- **The relay fixes: the builder's choices.**
  - **A warm attach gets a resume before its reset**: a device on the
    host port at the driver's first line sample after the boot. The
    port's 5 V cannot be switched (GP2040-CE's S16 config has no 5 V
    pin), so a power cycle is not possible; a longer reset was not
    taken (the 60 ms reset already did not wake the receiver). How
    sure: low; the round decides.
    ([§10.3.3](design/rust-stack.md#1033-the-relay-m6-part-3-step-2a-2026-11-08))
  - **The OLED aborts a cut transfer and sends every page again**
    after a failed frame; the write timeout is 50 ms (was 20 ms); the
    screen task waits with a new timer at each frame, not a `Ticker`.
    ([§6.8.6](design/screen.md#686-how-the-frame-buffer-is-drawn-2026-11-02))
- **The relay boot's EP0 hang: the builder's choices** (design
  [§10.3.3](design/rust-stack.md#1033-the-relay-m6-part-3-step-2a-2026-11-08)).
  - **The input loop waits with a new timer at each pass, not with a
    `Ticker`** (`pad-rp/src/pace.rs`). A late ticker never waits, so a
    pass longer than 50 µs stopped every other core 0 task, EP0 too. A
    new `Timer::at` always waits once. A late loop drops the ticks that
    it missed and does not run them back to back. The scan period stays
    50 µs.
  - **The relay reads its seqlocks only when a report can go** (a reply
    waits, or the host streams), so the pass before the handshake is as
    short as without the relay.
  - **The relay's restart waits for a quiet channel** in the firmware:
    no served request for 300 ms, at most 2 s after the change. The
    alternative, padctl treating a disconnect after `Apply` as success,
    was not taken: the restart also cut a `Save` and the read back that
    come after the `Apply`, and every client (gamepadii too) would need
    the same rule. padctl only says that the pad restarts.
  - **The cause is from the code, not measured.** The relay round
    checks it first, with no controller on the host port.

## 2026-11-08

- **The user's view of the added controller, step 2b: the builder's
  choices** (M6 part 3; design
  [§6.8.9](design/screen.md#689-the-added-controller-built-2026-11-08-not-tested-on-the-s16)).
  - **The host mark takes the sidebar's last row** (the LED row when
    four fit). No row moves, so no other row goes off the screen. The
    LED brightness is the value read least, and the LEDs show it.
  - **The word always shows; the battery only where it fits** (the
    text sidebar and the full icon sidebar). `Pad` is the word for a
    streaming controller with `added` off.
  - **The default build has no Controller entry.** Its port does not
    exist, so the entry could only say "No host port".
  - **The merge's rows are not on the menu.** Those per-profile
    settings do not exist yet. Merge is on the Mode page, tagged
    "later".
  - **The Mode page has no second confirmation** before the restart,
    as the Input mode page. Its bottom line says "Relay on or off
    restarts".
  - **The relay screen's texts go to the bar and the bottom line**, and
    the live view takes the sidebar's place: the middle has no room
    for both.
  - **The Device and Test pages stay open with no key**, as the About
    page: the user holds the controller.
  - **The Test page's buzz** is 300 ms at a fixed strength, over the
    channel's and the relay's rumble, then their rumble again.
  - **A layer's message comes before a host banner.**

- **The relay, step 2a: the builder's choices** (M6 part 3; design
  [§10.3.3](design/rust-stack.md#1033-the-relay-m6-part-3-step-2a-2026-11-08)).
  - **The timer byte is the S16's** (the owner's rule), one count for
    each report it sends, the replies too: no jump at a neutral period.
  - **Each controller report goes once**, not again at the S16's
    refresh: no IMU sample twice. With no fresh report (100 ms), a
    neutral report at the refresh time.
  - **The S16 keeps its own MAC**: the host sees one Pro Controller with
    one address, whichever controller is on the port.
  - **The SPI calibration reads wait up to 800 ms** for the controller's
    calibration, because the relay boot is often faster than the
    controller's handshake. The user calibration (`0x8010`) stays the
    S16's (none).
  - **The mode to go back to** goes through the restart in the
    hand-off's flags (bits 4 to 7). At plug-in with relay saved, no boot
    key: a Switch Pro; a boot key wins and the relay waits. Only a
    change of `added` restarts.
  - **A layer open pauses the relay** (neutral reports), as the owner's
    "Fn opens the menu, which stops the relay".
  - **The frame clock runs only while the line shows a device.**
  - **The listen time: 1 s for every `057e:2009` device**, then the
    serial read. With no `81 01` after it, the handshake skips `80 01`
    (the Adapter 2 linked). An unprompted `81 01` in the listen time: a
    placeholder, sent nothing.
  - **Merge is stored and does nothing yet** (padctl and `FIELDS.md`
    say so). A build with no host port treats `added` as off.

- **The relay's behaviour and the user's view** (owner, 2026-11-08;
  M6 part 3 step 2).
  - **Relay switches the mode by itself:** turning Relay on restarts
    the S16's USB as a Switch Pro for that boot (a one-boot mode, as
    `padctl mode --one-boot`); turning it off goes back to the boot
    mode. The host sees a short replug.
  - **The default is Off:** a controller that links changes nothing on
    its own. The sidebar mark and a banner show that it is ready; the
    user turns Relay (or later Merge) on in the menu.
  - **The relay sends an exact copy** of the controller's report. The
    S16's Home and Capture keys are not added; the S16's keys work
    only locally (Fn opens the menu, which stops the relay).
  - **The user's view, all four parts of the proposal:** the sidebar
    mark (`Pad+` merge, `RLY` relay, `Pad!` stopped, blinking while it
    links, with the battery), the banners ("<product> linked",
    "Controller lost", "Relay on", "Relay off"), the relay screen (the
    key map dimmed; `RELAY`, the product, the battery, the rate, a
    live view), and the menu entry *Controller* after Rumble (Mode,
    Device, Test, the merge rows). See
    [M6 part 3](m6-plan.md#the-users-view-the-screen-and-the-menu-proposal-2026-11-07).

## 2026-11-07

- **The host port goes into the default build** (owner, 2026-11-07:
  "it should be part of the core product … and can really
  differentiate this firmware"; unless the delays suffer). The relay
  and the merge are core features, not a test build. The `host-port`
  feature becomes the default when these gates pass, measured on the
  S16 with the host-port build against the default build:
  1. **Core 0's input latency** with the measure build: the same
     distribution (no new tail) with the port empty, with a keyboard,
     and with a controller streaming.
  2. **Core 1:** the LED and OLED frames keep their rate; the config
     service answers at once while a controller streams (the send
     round saw a short run of HostPort timeouts with a stuck adapter).
  3. **No cost with the port empty:** the frame clock and the polls
     run only while a device is attached.
  4. **A way off:** the Controller menu's Mode Off stops the host
     task and frees its PIO.
  5. **A soak:** 1 hour with a controller streaming, and a day of
     normal play with the port empty, with no crash record.
  6. **The clock** (owner, 2026-11-07): **132 MHz on the RP2040**
     (12 MHz × 132 = 1584 MHz VCO, ÷ 6 ÷ 2; inside the 133 MHz rating,
     no voltage change; 5.6 % faster than 125 MHz) and **150 MHz on
     the RP2350** (its default). Both are exact for the host port's
     PIO dividers (132: 2.75 and 1.375; 150: 3.125 and 1.5625). Check
     at 132 MHz: the flash's SPI clock (33 MHz with boot2's divider 4),
     the WS2812 timing, the I2C rate, and the latency gate above. The
     host-port test build's 120 MHz is replaced.

- **The relay is a copy of the full report (R2)** (owner, 2026-11-07;
  the builder recommended R1, the merge with the S16's keys idle). In
  relay mode the S16 sends the controller's 0x30 report as it came, in
  the Switch Pro identity: the exact sticks and the three IMU samples,
  not rebuilt from a decoded record. The S16's device side answers the
  host's handshake and subcommands itself; its SPI reads give the
  controller's own calibration (read in the Switch host handshake);
  the host's rumble goes to the controller. The S16's keys are not in
  the report during the relay; core 0 still reads its Fn key, so the
  menu can stop the relay. The merge comes later on its own stage
  (R1's path) and reuses the handoff and the decoder. See
  [M6 part 3, step 2](m6-plan.md#step-2-the-merge-and-the-relay-design-for-the-owners-review).

- **The relay mode comes before the merge** (owner, 2026-11-07). M6
  part 3 step 2 builds the relay first: the S16 carries a controller
  on the host port alone to the host (first the 8BitDo Pro 3 receiver,
  which streams gyro and rumbles on the S16). The merge with the S16's
  keys follows on the same path. The design's options and the owner's
  decisions are in
  [M6 part 3, step 2](m6-plan.md#step-2-the-merge-and-the-relay-design-for-the-owners-review).

- **The Switch host, M6 part 3 step 1** (coordinator, 2026-11-07). The
  host-port build runs the Switch Pro handshake by itself after a
  `057e:2009` device enumerates, and decodes its full reports into a
  record. The state machine is pure, in `pad-identity` (the caller
  gives the time), and is tested on models of the 8BitDo receivers.
  Each needed step has 3 tries 200 ms apart; each enumeration has at
  most 3 attempts. The record goes over a new request, `HostSwitch`
  (28, capability 20), not `HostPortReply` (no room). The rumble goes
  out as report `0x10` each 50 ms while not neutral. Nothing goes to
  core 0 in step 1. Step 2 (the merge and the relay) is a design for
  the owner. ([§10.3.2](design/rust-stack.md#1032-the-switch-host-m6-part-3-step-1-2026-11-07),
  [M6 part 3](m6-plan.md#part-3-an-added-controller-step-1-built-2026-11-07))
- **The root port's timing as Linux** (coordinator, 2026-11-07, for the
  USB Adapter 2): 100 ms of a stable attach, a 60 ms reset, 50 ms of
  recovery, and a first 64-byte read of the device descriptor on
  address 0 before a second reset and the enumeration. A patch of the
  vendored driver and the host task.
  ([§10.3.1](design/rust-stack.md#1031-the-choice-m6-2026-11-06))
- **The S16 as a capture proxy for the 8BitDo dongle** (owner,
  2026-11-07; chosen over a Raspberry Pi proxy or a USB analyzer). The
  dongle answers the Switch Pro handshake from stored replies and
  never streams to a PC host; it drops about 3 s after enumeration
  (the owner's 8BitDo investigation, with usbmon captures). Only a
  capture on a real Switch shows what the Switch does differently. The
  S16 does it: the Switch sees the S16's device side, the dongle is on
  the host port, and the S16 logs both directions, EP0 included.
  - **To keep the capture useful** (the 8BitDo session's caution): the
    gate can be in the Switch's enumeration or control requests. So the
    device side presents the dongle's own descriptors and strings (read
    before the device side attaches) and logs every request of the
    Switch on EP0; class requests go to the dongle.
  - **Order:** after the long-packet fix. It reuses the relay path of
    [M6 part 3](m6-plan.md#part-3-an-added-controller-step-1-built-2026-11-07)
    and the DS4 relay. The log must survive the move from the Switch to
    the PC (flash, or a read on the Switch side).

- **The host port's long OUT packets: one stream, a masked
  transaction** (builder, from the send round's finding 1). The cause:
  the driver's CPU code between the token and the DATA packet made a
  gap of about 15 bit times at 8 bytes and 18 or more from 9 bytes. The
  device's turn-around timeout is 16 to 18 bit times. The fix: one
  symbol stream for the token, 3 bit times of idle, and the DATA
  packet; each whole transaction with core 1's interrupts off
  (PRIMASK, at most about 70 µs) after the frame guard; no
  `critical_section` in the TX feed, so core 0 never waits. Not DMA
  (no channel in the driver; the CPU must catch the handshake packet
  anyway). The send's reply counts NAKs, no answers and bad handshakes
  apart (`HostSendResult` 8 `no-answer`, 9 `bad-handshake`;
  `HostSendReply` fields 3 to 5; `naks` now counts NAKs only). The
  record counts dropped IN packets (`HostPortReply` fields 29, 30). A
  wire change: the `25-host-port*.rep.cbor` and `26-host-send*.rep.cbor`
  fixtures changed.
  ([§10.3.1](design/rust-stack.md#1031-the-choice-m6-2026-11-06),
  [the long-packet round](m6-rounds.md#the-host-port-long-packet-round-done-the-serial-read-is-the-gate))

- **The host port sends a control transfer that the PC chooses**
  (coordinator, 2026-11-07; for the dongle's drop on Linux about 2.8 s
  after the string reads). `HostControl` (27), capability
  `HostControl` (19): the SETUP fields and at most 64 OUT bytes; an IN
  reads at most 255 bytes. Reply `HostControlReply { result, time_ms,
  data }`, results `done`, `no-device`, `busy`, `stall`, `timeout`,
  `bad-request`, `failed`. On the host task between two polls, on EP0,
  with the driver's bounded stage polls (500 ms). The log has each
  transfer with its time, result and `wValue` (event kind 5 `control`,
  `HostEvent` fields 5 and 6). padctl: `host control TYPE REQUEST VALUE
  INDEX LENGTH [DATA]`. A wire change: new `27-host-control*.cbor`
  fixtures. ([§10.3.1](design/rust-stack.md#1031-the-choice-m6-2026-11-06))

- **An added controller on the host port** (owner, 2026-11-07; an
  idea, M6 part 3; next after the host port, before the DS4 relay). A controller or dongle on the
  host port adds its sticks, triggers, buttons, gyro and rumble to the
  S16's own keys, in one merged report. The Switch modes come first:
  they carry gyro and rumble together, XInput has no gyro. Not a
  passthrough to the PC (the RP2040 is no hub). Needs the long OUT
  packets fixed and the Switch Pro handshake proven on the S16. See
  [M6 part 3](m6-plan.md#part-3-an-added-controller-step-1-built-2026-11-07).

- **The host port sends one OUT report that the PC chooses** (owner,
  for a test of the 8BitDo project; the first piece of the DS4 relay,
  which must also send OUT reports). In the host-port build only.
  - **The request:** `HostSend { bytes }` (26), capability `HostSend`
    (18), reply `HostSendReply { result, time_ms, naks }`. At most 64
    bytes. The pad does not look at the bytes: no message is in the
    firmware.
  - **The endpoint:** the first interrupt OUT endpoint of the polled
    interface (`host_record::output_endpoint`). One transaction; a NAK
    or no answer is tried again at the endpoint's `bInterval` for about
    100 ms (`send_tries`), then `nak-timeout`.
  - **Core 1 rules of step 2b:** the host task sends between two
    polls, each try through the bus lock's guard, with an await on its
    timer between tries. The config service waits for the reply with an
    await (`SendBox`). Nothing on core 0.
  - **The record's log:** `HostPortReply` fields 24 to 28
    (`out_endpoint`, `last_report_ms`, `sends`, `events`, `log`). The
    log keeps the last 8 events (attach, enumerated, detach, first
    report, send), each with its time in ms since the boot. Only the
    last report, with its time: the reply has room for no more (468 of
    504 bytes at most).
  - **A wire change:** the three `25-host-port*.rep.cbor` fixtures
    changed; new `26-host-send*.cbor`. padctl: `host send BYTES` and
    `host --watch [SECONDS]`.
  ([§10.3.1](design/rust-stack.md#1031-the-choice-m6-2026-11-06),
  [the send round](m6-rounds.md#the-host-port-send-round-partly-done-long-out-packets-fail))

- **The host port's step 2b: core 1 always gets time** (builder, from
  the step 2 round's two core 1 stalls).
  - **The cause is a livelock of the frame interrupt.** While a
    transfer held the bus, the step 2 rule looked again after 5 µs
    (about one run of the interrupt, so the alarm was often already
    past), then gave the frame up with an alarm at the frame's time +
    970 µs. When the bus was held again at that alarm, the same time
    came again, now in the past, for ever. The interrupt tail-chained,
    and thread mode never ran again. A model in the host tests shows
    it. Not measured on the pad.
  - **The alarm is always ahead.** A look again after 20 µs, at most 4
    times for a frame and until 50 µs past it; else the next frame on
    the grid whose alarm time is ahead. At most 1 + 4 runs a frame. Not
    taken: no looks at all (a frame that the holder releases just before
    its time would wait for the next frame).
  - **The holder starts an overdue frame** when it releases the bus
    lock (a guard in the patched driver: `frame_due(0)`, no wait).
  - **A poll is one transaction** (`PioPipe::poll_in`, a patch), then a
    wait of `bInterval`, at least one frame, on the host task's timer.
    The rate stays `bInterval`: no back-off for a device that NAKs, so
    that a quiet device's first report is not late. Cost: about 1–2 % of
    core 1 at 1 ms.
  - **The host task has a place marker** (`stall::HOST`). The crash
    message shows it as `h=PPNNNN` (no sub-part, so the longest message
    still fits). Not in `padctl host`'s `places`: no wire change.
  ([§10.3.1](design/rust-stack.md#1031-the-choice-m6-2026-11-06),
  [the step 2b round](m6-rounds.md#the-host-port-step-2b-round-partly-done-the-stall-is-fixed))
- **The host port's step 2: a frame clock, the busy stage, retries and
  polls** (builder, from the desk round's three findings).
  - **The 15 ms gap came from core 1's executor.** With no device the
    driver sent no frame; the gap was the delay of a 1 ms task on core
    1's cooperative executor. A host measurement points at the config
    service's channel request (one step with no `await`; about 5–23 ms
    on the pad by maintenance round 6's factor). Not proven: the record
    now keeps core 1's longest wait and the place markers then.
  - **The keep-alive is a frame clock, not a task.** The timer's alarm 1
    interrupts core 1 (its NVIC only) 30 µs before each frame start on a
    fixed 1 ms grid, and sends the SOF or the EOP. A transfer that holds
    the bus starts the frame itself before a transaction that could run
    over it. Not taken: an interrupt executor (a cross-core wake through
    the SIO FIFO, and the transfers' busy loops in the interrupt), a PIO
    SOF (no free instructions in PIO0).
  - **The vendored driver gets a source patch** (`src/bus.rs`,
    `src/embassy.rs`, "picopadii patch"): the frame clock, the busy
    stage (a NAKed stage is polled again after a frame, with no new
    SETUP; USB 2.0 §9.2.6.4), and the reset without the bus lock. To
    send upstream after the owner's OK.
  - **Retries:** at most 4 tries for each attach, back-off 250, 500,
    1000 ms, a bus reset before each retry; `disconnected`,
    `too-large` and `no-pipe` stop at once.
  - **Polls:** the first interrupt IN endpoint of the first HID or
    `ff/5d/01` interface, at its `bInterval`. The record keeps the
    count and the last report (64 bytes). Nothing goes to the pad's USB
    device or the input pipeline.
  - **A wire change:** `HostPortReply` fields 17 to 23 (`retries`,
    `report_interface`, `report_endpoint`, `reports`, `last_report`,
    `longest_wait_us`, `late_places`); `failures` counts each failed
    try. The three `25-host-port*.rep.cbor` fixtures changed.
  ([§10.3.1](design/rust-stack.md#1031-the-choice-m6-2026-11-06),
  [the step 2 round](m6-rounds.md#the-host-port-step-2-round-failed-core-1-stalls))

## 2026-11-06

- **A new game slot profile clears the old game's images** (manager,
  with gamepadii). An `Apply` with the game slot's profile (`[3]`)
  clears the game slot's labels, screen part and splash, except the
  parts in the same `Apply`. An `Apply` of images only keeps the other
  parts. So a new game does not show the old game's images.
  ([§6.8.8](design/screen.md#688-the-game-screen-2026-11-06),
  [§8.10](design/control-channel.md#810-the-m2-message-set-joint-session-draft-2026-10-26))

- **Round 1's findings of the game screen** (builder; manager's rules).
  - An `Apply` of image sections only shows no "PC" banner. An `Apply`
    with a config section, and `game put`, keep it: `game put` changes
    the game slot's profile, and a live preview puts only images.
  - No banner goes over the splash. A banner that comes during the
    splash shows for 1.5 s after it. The wake sign does not wait.
  ([§6.8.8](design/screen.md#688-the-game-screen-2026-11-06),
  [M7 plan, round 2](m7-plan.md#round-2-the-two-findings-of-round-1-passed-2026-11-06))

- **The firmware shows the game screen** (builder, step 4; builder
  choices, for the owner and gamepadii to check). Not tested on the
  S16: the round is step 5 ([M7 plan](m7-plan.md#the-game-screen)).
  - A profile with labels or an icon gets the game screen, except in
    learn mode. Data that does not decode or place shows the main
    screen, logged and counted once.
  - The boxes follow the pipeline's output (the buttons after the map,
    the directions after SOCD), as the history does. In a D-pad mode
    that sends a stick, no direction's box inverts.
  - The history shows an action's long label, else its short label; a
    direction's label replaces its arrow (a diagonal: both labels, or
    the arrow). pad-screen's `GameScreen::draw_history` takes the
    actions now: a change of pad-screen's API.
  - The splash shows for 1.5 s (the proposal), and a new key press
    ends it. The start and the end of the game slot are switches; any
    later put of the game slot shows no splash, even a new one.
  - The game slot has no name: its game screen shows `Game`.
  - The name scrolls at the frame rate (50 Hz): 1 px each frame, as
    designed. The game screen with 28 labels takes 2.7 times the main
    screen's draw on the host, so the firmware draws it in three parts.
    A new `buffer::Clip` cuts the name with the fast blits.
  ([§6.8.8](design/screen.md#688-the-game-screen-2026-11-06))

- **The game screen's wire sections are built** (builder, step 3;
  builder choices, for the owner and gamepadii to check). Not tested on
  the S16.
  - The codes: `[0x40, n]` labels, `[0x50, n]` screen, `[0x60, n]`
    splash; the game slot's `[0x41]`, `[0x51]`, `[0x61]` (no slot
    argument, as `[3]`). `Cap::GameScreen` (17).
  - `labels`: a CBOR map `{0 schema, 1 font, 2 [actions]}`. An action
    is an array `[input, x, y, short, long]`, not a map, so 32 full
    actions take 916 bytes (the limit is 1024). A flow action has `x`
    and `y` `null`; history-only is `x` 255 and `y` `null`. The pad's
    choice of font is no field 1 (a reader also takes 0).
  - The input numbers are the key map's output codes: a `Button` code
    (0–31, 17–31 kept), or 32 + a `Direction` code. So the pad compares
    them with the profile's key map outputs, with no other table. They
    are not the index in `KeyAction::ALL`.
  - `screen`: a CBOR map `{0 schema, 1 icon_10, 2 icon_8, 3 zen_logo}`,
    each of its exact length. `splash`: 1024 raw bytes. An empty
    section clears its part.
  - `Apply` checks them (pass 1: `check_labels`, the lengths, the slot
    holds a profile after the `Apply`, else `212`) and writes a stored
    slot's sections first, one sector write for each slot. They are
    never unsaved and not in the overlay. The `Save` of a cleared slot
    clears its images; a `Revert` that empties a slot clears them. A
    profile write keeps them. The game slot's go with every clear of
    the game slot.
  - `ProfileEntry` fields 4–6 and `Status` fields 14–16 give the CRC-32
    of each part. A `ListProfiles` reply now pages (about 10 entries
    with all hashes); the firmware sets `next`.
  - The config backup is format 2 when it holds image sections (else
    format 1, as before). The restore writes them after the last
    `Save`, one transaction for each slot whose hashes differ, then a
    read-back; the config hash check leaves them out.
  - The menu's factory reset page names the images.
  ([§6.8.8](design/screen.md#688-the-game-screen-2026-11-06),
  [§8.10](design/control-channel.md#810-the-m2-message-set-joint-session-draft-2026-10-26),
  [§8.12](design/control-channel.md#812-config-backup-and-restore-m4-part-d-2026-11-03))

- **The image region is built** (builder, step 2 of the game screen).
  64 KB at 0x101E0000 (RP2040) and 0x103E0000 (RP2350); the firmware
  image is 64 KB smaller. Each slot's sector has a 16-byte header
  (magic, version, three lengths, CRC-32) and three parts at fixed
  places: labels (at most 1024 bytes), the screen part (at most 320:
  the two icons and the zen logo are 284) and the splash (1024 or
  none). A bad header or CRC means "no images", so the GP2040-CE
  leftovers need no format. A write is one erase and up to 10 page
  programs, header last, through the settings storage's task: one
  flash step at a time, the worst input pause one erase (about 45 ms).
  The factory reset erases the region too. No wire change: the
  sections come in step 3. Not tested on the S16: the hardware round
  is step 5. ([§7.2.1](design/configuration.md#721-the-image-region-2026-11-06))

- **The game screen is approved: option F** (owner, the joint session
  with gamepadii, W1.8 and W1.9). The owner: "yes, approved".
  1. The layout: free cells in a grid, the icon in the bar in place of
     "P1", three label fonts (Tiny8, Spleen 5x8, Cozette), and one grid
     for each font in every theme, with or without an icon.
  2. The icons: two square images, 10 × 10 and 8 × 8, in the SSD1306
     page layout. The pad uses the one that fits the theme, with no
     scaling.
  3. The labels: a short label of at most 4 capitals (the pad refuses a
     small letter), a long label of at most 16 ASCII characters, and at
     most 28 actions.
  4. "Flow" is the default: with no cells set, the pad places the
     actions in list order, in the largest font with room.
  5. The storage: three sections for each slot, `labels[n]`,
     `screen[n]` (the icons and the zen logo) and `splash[n]` (1024
     bytes, raw), in one 4 KB sector for each slot. The sectors are in
     a 64 KB image region below the settings (0x101E0000 on the
     RP2040). The section codes are on the wire only, in 0x40–0x6F:
     they are not keys of the settings map. The game slot keeps its
     three sections in RAM (about 2.4 KB), and a mode restart loses
     them.
  6. The inputs: an input has at most one action. One action on two
     keys inverts the same cell. An action with no input is allowed,
     and never inverts.
  The build order: pad-screen (the grid, the checks, the drawing), the
  image region, the wire sections, the firmware's game screen, then a
  hardware round.
  The design: [screen §6.8.8](design/screen.md#688-the-game-screen-2026-11-06).

- **Free label positions in pixels** (owner, through gamepadii W1.12).
  The owner: "yes, approved". This replaces the cells of a grid.
  - An action's position is `x` u8 and `y` u8, relative to the label
    area, not to the screen. `x` = 0xFF marks a history-only action.
  - The box is the font's cell size. One font for each profile.
  - All the actions on the screen have a position, or none has one
    (`NoPosition`). With none, the flow places them.
  - The checks: `OutOfArea` and `Overlap`.
  - At most 28 actions on the screen and 32 in all.
  - A put of the game slot does not blank or flash the screen. The
    splash shows only at a profile switch or when `splash[n]` changes.
  - One render function, also for wasm32: gamepadii's simulator uses
    the pad's code.

- **The game screen, step 1: built in pad-screen** (2026-11-06). Three
  findings of the build:
  - The label area is 128 × 34, not 128 × 35. The history band of the
    game screen has room for every printable ASCII character (the long
    labels go there later). The PlayStation and Switch names need that
    room too. So Cozette has a 4 × 2 flow grid, not 4 × 3. The four
    examples still get Cozette.
  - A short label takes the capitals, the digits, the space and
    `#*+-.:<=>@_~` only. The other signs are taller than the capitals
    in Spleen 5x8 or Cozette (`TooTall`).
  - The Silksong example's long label "Tool / Silk Skill" has 17
    characters. It is now "Tool/Silk Skill".
  The design: [screen §6.8.8](design/screen.md#688-the-game-screen-2026-11-06).

- **The game screen (gamepadii W1): the owner's answers** (owner, through
  gamepadii D16). Not built: the layout comes first, then a joint
  session.
  - The images go in a separate 64 KB region below the settings
    (0x101E0000–0x101F0000 on the RP2040). Each slot has one 4 KB
    sector with a CRC. A factory reset erases it.
  - An image goes to flash at Apply, outside Save and Revert.
  - The game slot's images stay in RAM and are lost at a mode restart.
    gamepadii sends them again.
  - A game profile gets its own **game main screen**: no side bar, the
    mode and the profile name at the top right (a long name scrolls),
    and the game icon in the side bar's room. The action labels show on
    its key map, in the order of the profile's list, until the screen
    is full.
  - The labels use 2 or 3 fixed fonts, the same in every theme. The pad
    uses the largest one in which all the labels that show fit.
  - Labels are printable ASCII. The splash is 1024 bytes, raw. The zen
    logo is 64 × 32.

- **An event's time is held back at most 1 s** (manager, gamepadii W2).
  On the S16, after about 50 minutes, every key edge had the same
  `time_us` (430 s at an uptime of 3526 s). `Front::event_stamp` gave a
  time "before" the last event the last event's time. A quiet period of
  more than 2^31 µs made each new time look "before", so the old time
  stayed. A late key edge is only some ms late, so the hold now covers
  1 s back only.
  ([§8.10](design/control-channel.md))
  Checked on the S16 by gamepadii (2026-11-07, build `1394dd5dc591`):
  after 2271 s with no key (more than 2^31 µs), 332 key events each
  had their own time, in order (W2 closed).

- **The PS3 mode shows the DualShock 3 names** (manager). A new
  `Platform::Ps3` (pad-boards) gives `Select` and `Start` for S1 and
  S2; the other names are those of `Platform::Ps`. A model file keeps
  three label sets: `Labels::get(Ps3)` reads the `ps` labels, because
  a plate prints the same shapes on both pads. A new variant, not a
  table chosen by the mode: `InputMode::button_names()` stays the one
  source for the firmware and gamepadii.
  ([§5.4](design/ps3-notes.md#the-buttons), [§6.8.1](design/screen.md#681-the-main-screen))

- **The host port: `rp-pio-usb-host` and `embassy-usb-host`, one task
  on core 1, 120 MHz, in a test build** (builder, M6 part 2). Pure Rust
  on our embassy versions; the enumeration is in the stack. The driver
  does a transfer as a busy loop of up to about 10 ms, so the task is
  on core 1, not core 0 (the input path). The build runs the system
  clock at 120 MHz (exact PIO dividers); the default stays at 125 MHz.
  The driver is patched to `fixed` 1.28: its 1.31 conflicts with
  `embedded-graphics` 0.8.2 through `az` (until 2026-12-11). The pad reports what it saw
  with a new request, `HostPort` (25, capability 16), read with
  `padctl host`. The default build has none of it.
  ([§10.3.1](design/rust-stack.md#1031-the-choice-m6-2026-11-06),
  [M6 plan](m6-plan.md#part-2-the-host-port-step-2-built-2026-11-07-not-tested-on-the-s16))
- **The S16 drawing follows the pad, not the GP2040-CE layout, for six
  keys** (owner: "move all the 4 top right buttons one to the left, so
  they are closer to l3 … on the real pad they are actually smaller and
  they are between Y and LB"; "move l3 a bit to the left as well and X
  a tiny bit to the right, they align in a slight angle (L3, X and A)").
  A2, A1, S1 and S2 are 10 mm keys, one pitch (21 mm) to the left: x
  144 to 207.
  L3 is at x 117 and X (B3) at x 114, on a slant above A (x 111). The
  positions stay `unverified`: an estimate, not a measurement. The
  OLED, the docs drawings and gamepadii read them from the model file.

## 2026-11-05

- **M8: no WebUSB landing page, and the config identity waits**
  (owner). The PC modes get no WebUSB platform capability: users open
  the page by hand. The config identity as a boot mode moves to later,
  with gamepadii's firmware update; XInput++ covers Windows for the
  page. ([M8 plan](m8-plan.md#the-parts))
- **M5 is done; M8 (the WebUSB page) starts** (owner: "the m5 is fine
  for a initial version", "lets start m8"). The page is gamepadii's web
  surface (gamepadii D13, D14); pad-client runs in it unchanged, in a
  Web Worker. The firmware already serves it: vendor requests to the
  device, WinUSB on the vendor interface. The Xbox mode cannot use
  WebUSB on Windows (xusb22 holds the whole device), so the exit test on
  Windows uses XInput++. ([M8 plan](m8-plan.md))
- **The Guide has an install page** (owner: "what is missing are
  instructions on how to install the firmware using bootsel. either on
  a clean pad or coming from gp2040-ce. picopadii alone cant migrate the
  profiles, but the basic install."). It covers the install with
  BOOTSEL from GP2040-CE (a web-config backup first), on a pad with no
  firmware, and back to GP2040-CE. picopadii does not transfer the
  GP2040-CE settings; the page points to gamepadii's guide for it, to
  come. ([install](guide/install.md),
  [§7.3](design/configuration.md#73-import-from-gp2040-ce))
- **The docs show what picopadii adds** (owner: "on the documentation
  we should put a bit more emphasis on things that gp2040-ce dont have.
  for instance: the rumble mode, the profiles (buttons and led). and the
  protocol that can be used to change settings from an external gui, on
  demand."). The Guide has the page "What picopadii adds", after
  set-up. The home page leads with three feature cards: rumble as
  light, profiles with keys and lights, settings from a program while
  you play. Each GP2040-CE fact on the page comes from its source, and
  the page names the commit (v0.7.12, main at `8013b41`). A weaker form
  in GP2040-CE is said exactly; a fact we cannot check is not on the
  page ([guide, what picopadii adds](guide/what-picopadii-adds.md)).
- **The docs site: three sections** (owner, M5). The top menu is Guide,
  Advanced, Developers and Search. Developers has the design pages (§1
  to §12) and a Project part: the decisions, the roadmap, the process,
  the credits, the plans, the rounds pages, the M0 spike and the fork
  assessment. ([M5 plan](m5-plan.md))
- **Pictures in the guide** (owner): drawn layouts of the pad, and the
  owner's photo on the set-up page (later). A separate tool draws the
  layouts: SVGs of the S16 from its model file, into
  `docs/guide/images/layout/`.
- **The look of the site** (owner: "follow the style of my other doc
  pages, like NMS Items and sofleii"): the Hextra skin of sofleii, its
  fonts (iA Writer Duo, 0xProto), the `whoami` footer, dark by default
  with a theme toggle, and a home page with a typed headline, a version
  badge, buttons and feature cards. The accent is picopadii's own green.
  Hextra is a vendored copy in `site/themes/hextra/`, as in sofleii: no
  Go modules, no network for a build.
- **The files stay where they are** (builder, M5 part A). The code, the
  tools and `CLAUDE.md` name `docs/design/...` and the project pages
  (about 70 places; `pad-core/src/crash.rs` keeps the length of a path).
  So the site places the files with Hugo mounts (`site/hugo.toml`). A
  link is written relative to the file in the repository; the link
  render hook resolves it by the file's real path, so it works on the
  site and on the forge. `mise run docs:check` (in `mise run check`)
  fails on a missing page, file or anchor.
- **No PlayStation mode** (M5 part B). The `playstation` stub of part A
  became `docs/guide/modes/hori.md`, "Switch (HORI)": the HORI identity
  is a Switch pad, not a PlayStation one. The pad has no PlayStation
  mode and no mode for the Xbox consoles. Those consoles accept a
  controller only after an authentication, which is M6
  ([guide, the modes](guide/modes/_index.md)).
- **The layout tool** (M5). `tools/pad-layout` draws the guide's SVGs
  (`mise run docs:layouts`) from the model files and the firmware's own
  tables (the boot keys, the menu keys, the Fn layer, the quick
  settings labels), not from text written by hand. The Fn key is in
  picopadii's green accent, not in sofleii's magenta.
- **No link in a hextra callout** (M5). A link inside the `callout`
  shortcode breaks the build: the callout renders without the page
  context, so the link render hook cannot resolve it. Put the link after
  the callout ([M5 plan](m5-plan.md), "The rules").
- **picopadii's own udev rule** (M5 cleanup).
  `tools/udev/70-picopadii.rules` gives `uaccess` to each identity of
  `pad_proto::usb::IDENTITIES`, to both boot ROMs (`2e8a:0003`,
  `2e8a:000f`) and to the learn identity's hidraw node.
  `mise run host:udev` installs it; `tools/udev/check-rule.py` (a gate)
  fails on a missing or extra ID. gamepadii's `70-gamepadii.rules`
  covers the same USB IDs: one of the two is enough.
- **A factory reset in the menu, with a hold to confirm** (owner: "Yes,
  with a hold to confirm"). The menu has the entry "Factory reset",
  before BOOTSEL. Its page says what the reset erases: every profile,
  the global settings, the presets, the game slot and the XSM3 keys.
  Start held for 5 s confirms (BOOTSEL's 2 s is too short for a step
  that erases the settings); a release before that does nothing. The
  reset is the channel's `FactoryReset` path: core 1 asks core 0's
  storage task to format the store, then the pad resets with no
  hand-off. `padctl factory-reset --yes` stays the other way
  ([design §7.4](design/configuration.md#74-hotkeys-and-the-fn-key)).
- **The firmware file comes from GitHub releases later** (owner: "GitHub
  releases later"). Until then, the user builds it. The set-up page says
  so ([guide, set-up](guide/set-up.md)).

## 2026-11-04

- **The channel-under-load test of M4 runs on Linux** (owner: "we dont
  have a gamepadii windows version ... for now at least. it will take
  time"). The Linux run counts for M4. The Windows part (gamepadii over
  WinUSB while a game runs) waits for a Windows build of gamepadii.
- **No wake from the Switch 2's deep sleep** (owner: "lets not pursue
  the deep sleep wake"). In its first seconds of sleep the console
  turns the USB port off and on twice, with any device (a status-LED
  cable with a Pro Controller), then gives power only. It no longer
  talks USB, and a re-plug does not wake it. So a wired pad without a
  battery cannot wake it from a deep sleep. The wake as built stays: a
  Home press in the first seconds of a sleep (the pad connects again,
  and the console wakes; "Synchronized" shows), the remote wakeup for
  hosts that allow it, sticky Home, the dark state, the wake sign and
  the counters. The wake sign stays once per suspend.
- **The crash page at boot** (the Switch 2 restarts: three boot
  splashes in the console's sleep; they were power cuts, not crashes,
  see above). After a crash the
  OLED shows the crash record for 8 s in place of the splash: the
  count, the kind, the uptime, the PC and LR of a hard fault, and all
  of the message. It shows in a bus suspend too. The firmware reads the
  record without a clear, so `pad:crash` still reads it. `crash.py`
  reads the USB identities from pad-proto's `IDENTITIES`, so it finds
  the pad in each mode (it missed the Switch 2 Pro).
  ([§6.8.7](design/screen.md#687-the-crash-page-2026-11-04))
- **A Collect is Pending while the EP0 request is not done** (the flaky
  vpad backup test). Core 1 takes the request, computes its CRC-32 out
  of the lock, then admits it. A Collect between the two found no seq in
  the cache and answered `103` with token 0, which pad-client reads as
  `306`. With one client, half of the test runs failed. Now `Collect`
  answers Pending from the take until the finish. The real pad had the
  same window (some microseconds); hosts need no change.

- **The key file parser is in pad-client** (gamepadii's request, for the
  owner's load assistant there). `pad_client::secret` has `parse`, `crc`,
  `field_names` and `KeyFileError` (bad line, unknown field, field again,
  not hex, bad length, missing fields: no byte of the file in any of
  them). padctl re-exports it; the format does not change. One parser
  for both tools.

- **The wake sign blinks every key on the S16** (owner: "how the home
  key blinks? it does not have led!"). The S16's Home key (A1) has no
  LED. The sign blinks the Home keys that have an LED; with none, every
  key blinks white 3 times (it was once). `Layout::lit` in pad-lights
  gives the keys with an LED.

- **The XSM3 state (0x86) is 1 until an answer is there** (manager, on
  the xsm3 session's reading of GP2040-CE, known to work on a 360). It
  answered 2 with no challenge before. Now 2 means "the answer to the
  last challenge is ready", until the next challenge or a bus reset.
  Two other differences stay: a second 0x82 on one connection starts a
  new init (GP2040-CE ignores it; the crate takes it), and a wrong
  `wLength` already stalls (fixed-size arrays). If the console round
  fails after a second init, look there first.

- **The XSM3 responder in the firmware, the first M6 step** (owner,
  2026-11-04: the key material lives in a file on the pad that the
  user writes with padctl; the firmware gets the xsm3 crate as an
  optional dependency behind a feature;
  [console authentication §4.4.1](design/console-auth.md#441-as-built-m6-2026-11-04)).
  The default build and CI do not change. The console test is the
  owner's ([M6 rounds](m6-rounds.md)). The builder's choices, which
  the owner can change:
  - **A stub and a patch** (`pad-rp/xsm3-stub`). Cargo cannot resolve
    an optional path dependency that is missing, even when the feature
    is off. pad-rp depends on `xsm3 0.1.0`, which a `[patch.crates-io]`
    points at the stub; the xsm3 build replaces it with
    `--config 'patch.crates-io.xsm3.path="…"'` (`mise run uf2:xsm3`,
    `firmware:xsm3`, `test:xsm3`). The stub has the crate's version and
    dependencies, so Cargo.lock is the same for both builds. The stub
    stops a build with the feature and without the crate, with a
    message. The default build includes xsm3 only when the crate has a
    remote (the owner's choice).
  - **The word "secret"** for bytes that a local signer needs
    ([glossary](design/glossary.md)): "key" is a physical key and a
    store key here.
  - **A wire change** (pad-proto): `PutSecret` (22), `EraseSecret`
    (23), `SecretStatus` (24), capability `Secrets` (15), the open code
    `SecretKind` (0 XSM3). Write only: no request reads the bytes
    back; the status gives "stored", the CRC-32, and the responder's
    counts. A pad without the feature answers `500`
    (`NotSupported`) and does not list the capability. The capability
    is in every mode of the xsm3 build: the user loads the keys in any
    mode.
  - **The storage**: one value of the settings storage, key `0x0100`
    (out of the config's keys). A flash keeps it; a factory reset
    erases it (it formats the store). Not in a section, the config
    backup, `config_gen` or the unsaved mark.
  - **Core 0 loads the key material at boot**, before core 1 starts,
    from the store it has open for the config, in XInput only. A load
    or an erase takes effect at the next plug-in. The key material
    stays in a static for the boot (the session borrows it).
  - **EP0**: plain XInput only (XInput++ is not a 360 identity).
    `wValue` is not checked. 0x86 gave 2 (ready) when no challenge
    waited; now 1 until an answer is there (the entry above). A refused step keeps the state busy, stalls 0x83 and counts
    the refusal (the xsm3 crate's proposal). With no keys, every
    request stalls, as before.
  - **The serial**: the 64 bits of the flash's unique ID in base 26,
    12 letters `A` to `Z`. The USB serial string stays `PADP`.
  - **The status** has `longest_us`, the longest step's compute: the
    round checks the crate's estimate (5 to 7 ms for an init) with it.

- **Sticky Home** (manager's fix after the owner's wake round on build
  61dcdcf: the Switch 1 woke after about 10 Home presses;
  [§5](design/platforms.md#remote-wakeup-2026-11-03)). A Home (Guide)
  press stays in the reports until the host has taken one report with
  Home in it. In every mode, in a sleep or not; no other button. Builder's
  choices: no timeout (a host that resumes late still gets the press it
  woke for; a host that never reads sees nothing); a bus reset keeps
  the press; the system layer's neutral pass clears it (the layer's
  reports stay neutral); a second tap while a report with Home is in
  flight joins the first. The normal timing does not change (host
  test).
- **The wake counters on the About page** (manager, for the next
  round): the suspends and the host's own resumes, the remote wakeup
  enable and its requests, the Home presses that asked for a wake or
  could not, the resume signals sent and refused, the bus resets, the
  SET_CONFIGURATION requests, and the Switch 2 Pro's init starts. RAM
  only. Seven short rows in the Now group (each count up to `999+`), so
  no theme's font changes. Not in padctl: that is a wire change.
- **Dark in a suspend** (owner: "the gamepad should minimize the
  energy consumption on console sleep. the 8bitdo only wakes if I press
  home"). 1.5 s after the suspend, the LEDs go off and the OLED panel
  gets display-off; both come back at the resume. Core 0 keeps its
  input loop (no lower clock: the executor already sleeps the core
  between ticks). The pad does not reach the USB suspend limit of
  2.5 mA. Before this, the firmware did nothing at a suspend.
- **The wake sign** (owner: "is there a way to have some indication
  that the wake call is being sent? the 8bitdo blinks the home
  button"). For 1.5 s: the banner "Wake / sent", "Wake / refused" or
  "Wake / off", and 3 white blinks of the keys that send Home (every
  key once if none does). It shows over the dark state and in zen and
  zen off, at the brightness setting. Builder's choice: a brightness
  setting of 0 shows no blink (the owner turned the LEDs off). Core 1
  starts it from the counters; no new path between the cores.

## 2026-11-03

- **Home or Guide wakes a suspended host** (owner: "lets do it now?";
  the key choice is the builder's, and the owner can change it;
  [§5](design/platforms.md#remote-wakeup-2026-11-03)). In XInput,
  XInput++ and the Switch Pro (the identities that declare remote
  wakeup), a press of the key that sends Home or Guide sends the resume
  signal, when the host enabled remote wakeup. No other key wakes the
  host: a bumped pad must not wake a PC. One wake for each suspend; Home
  held into the suspend is not a press. The press then reaches the host
  as usual, so the console can show its Home menu. The Switch 2 Pro
  does not declare remote wakeup (S2's capture), so it does not wake
  the Switch 2. embassy-rp gets a second patch: `Bus::remote_wakeup`
  sets SIE_CTRL.RESUME ([§10.1](design/rust-stack.md#101-runtime-and-hal)).
  To check: the sleep and wake round
  ([M4 rounds](m4-rounds.md#the-sleep-and-wake-round-the-synchronized-message)).
- **The analog stick choices stay as built** (owner: "yes for both").
  The boot centre, the dead zone of 160 counts and full deflection at
  1840, the hysteresis of 4 counts, the D-pad mode's stick taking a held
  direction per axis, and one ADC burst between two passes. They stay
  constants until a profile field is needed (a later wire change).
- **The D-pad mode centres the stick it does not use** (owner: "yes for
  both", a fix). Before, a mode change from padctl or gamepadii while
  a direction was held left the old mode's stick deflected until the
  mode came back. Now `DpadMode::apply` writes both sticks each pass:
  its own stick, and the centre on the other; the digital mode centres
  both. The analog sticks write theirs after it. A change from the
  pad's menu was safe before too (the layer's neutral pass).

- **The OLED draws pill keys** (M4 part F, builder). pad-screen makes
  a pill's bitmap when the layout is made, not from tables made at
  compile time. A model can give any angle (0 to 179) and any length,
  so tables for each size and angle cost too much flash; tables for the
  C16-S's two angles only fix one model's data in the code. The bitmap
  keeps one run of rows for each column. The draw makes the outline and
  the ring from it, a column at a time, through `blit_columns`, as for
  round keys. Draw cost: about the same as a round key; the S16 has no
  pill, so its draw does not change. The pixel rule is the round
  shapes' rule: a pill as long as it is wide is the round shape, pixel
  for pixel (a test). The width is the round shape of the key's size;
  the length is that width times the model's length over the diameter,
  to the nearest odd pixel count. At most 4 different pills in one
  layout (a key over the limit is drawn round). When no shapes keep
  the gap, the pills get 2 px shorter and the layout tries again, down
  to round; with no gap at all, the longest pills that overlap no key
  stay. The C16-S's keys touch in 7 of 8 themes, round keys included
  (its unverified positions); its pills lose 2 px in some of them.
  Firmware (S16, RP2040): flash +5.6 KB, RAM +424 bytes.
  ([§6.8.1](design/screen.md#681-the-main-screen))

- **The analog sticks** (M4 part F, builder; the owner kept the choices: see the entry above; **was waiting for the
  owner**). `pad_core::analog` and the ADC read on core 0
  (`pad-rp/src/adc.rs`). The builder's choices:
  1. A centre found at boot (the mean of 16 values), not a fixed
     centre; a mean more than 128 counts from 2048 (a stick held at
     boot) gives 2048.
  2. A radial dead zone of 160 counts and full deflection at 1840
     counts, with a linear scale between. A full diagonal is on the
     circle, not in the corner.
  3. A hysteresis of 4 counts per axis, so ADC noise does not send a
     report each pass.
  4. With the D-pad mode: in a stick mode, each axis of the D-pad's
     stick with a held direction is digital; an axis with none is the
     analog stick. In the digital mode both sticks are analog.
  5. The ADC on core 0 with no wait: one round-robin burst into the
     FIFO between two passes, read at the start of the next pass.
  The tuning is a constant until a profile field (a wire change). No
  board with sticks is built or tested on hardware; the boards stay
  `unverified`.
  ([§6.4](design/architecture.md#64-the-pipeline-padii-core))

- **One table for the mode texts, and `LedEffect::uses_speed`** (owner
  OK, for gamepadii). `InputMode` in pad-config has `name` (the lists:
  Xbox, HID, Keyboard, Switch, Learn, Switch Pro, XInput++, Switch 2
  Pro), `short_name` (the sidebar: Kbd, SwPro, XIn++, Sw2Pro, else the
  name), `host` (a new `Host`: PC, Switch, Switch 2) and `button_names`
  (the history's names). The firmware, the menu and screen-preview take
  them from it; the OLED texts do not change. In pad-config, beside the
  codes: the logs and a host tool need the texts with no display code.
  `LedEffect::uses_speed` is true for Rainbow, Chase and Ripple; a
  pad-lights test checks it against the composer's frames.
  ([§7.4](design/configuration.md#74-hotkeys-and-the-fn-key),
  [§7.1](design/configuration.md#71-schema))

- **The Emotion-17 model file moves to M7** (owner: "yes lets move to
  m7"). GP2040-CE has no config for it, and the owner has no data yet
  (a photo with sizes, or a learn round on a real pad). M4 closes
  without it. The pill keys it needs come with the C16-S in M4.

- **The config backup's three choices stay as built** (owner: "keep the
  defaults"). The file: a CBOR map with a magic, format 1, the board,
  the model ID, the model data's hash, the build (information only), the
  config hash and the sections. Another board or model: refused unless
  `--other-model`. All or nothing: one transaction, a read-back of the
  config hash, then one `Save`; `Revert` on a failure before it. A
  config over 16 unsaved sections needs `--batches`. The S16 round
  passed (M4 rounds, "The config backup round").
  ([§8.12](design/control-channel.md#812-config-backup-and-restore-m4-part-d-2026-11-03))

- **Config backup and restore over the channel** (M4 part D, builder).
  `padctl backup FILE` and `padctl restore FILE`; the logic is in
  pad-client (`Client::backup`, `Client::restore`), for gamepadii too.
  No protocol change. The file format, the rule for another model, and
  the batches were builder's choices; the owner kept them (the entry
  above). The names say "config backup", so it is not the
  flash backup of `mise run pad:backup`. vpad boots its config again
  after a factory reset, so a host test can do backup, factory reset,
  restore. ([§8.12](design/control-channel.md#812-config-backup-and-restore-m4-part-d-2026-11-03))

- **Each image has the RP binary info** (owner OK, 2026-11-03, for
  gamepadii's firmware store, C12). `picotool info -a <file>.uf2` shows
  the name `picopadii`, the version (the build ID, the same const as
  `Hello.build_id`), the date of the commit, the URL, a description,
  `pico_board`, and the target entry `board=<board> model=<model>
  chip=<chip>` as the one program feature. The target entry is a
  contract with gamepadii: a new token goes at the end, and a reader
  ignores keys that it does not know. The build date is the commit's
  date, not the build's time: two builds of one commit stay the same
  file. `tools/check-binary-info.py` checks each UF2 that `mise run uf2`
  makes. Flash +372 bytes on the RP2040, RAM +0.
  ([§10.11](design/rust-stack.md#1011-the-binary-info-of-a-uf2-file))

- **M1 is closed; M4's scope changes** (owner, after the M4/M5 check of
  2026-11-03). M1: its exit test is met (M1 round 4 B on the Switch 1
  and 2; the owner's play test of 2026-10-29); the S13 stays
  `unverified` data with no Pico test. M4: its exit test is met
  (2026-10-30). It stays open for backup and restore, and for the other
  boards (the ADC stick read, pill keys on the OLED, the Emotion-17
  model file), plus three hardware rounds (the Switch 2 Pro round 2,
  sleep and wake, gamepadii over WinUSB in a game). The new LED effects
  and the display saver move to M7; the config identity moves to M8,
  with WebUSB. M5 has not started. The page "M6 rounds" is now
  "Rounds between milestones" (`maintenance-rounds.md`): its rounds are
  fixes and small features, not M6's console authentication.

- **About stays open until Back** (owner: "keep About open until
  Back"). The 10 s idle close skips the About page (`Layer::deadline`),
  so the credits can be read. The other pages close as before.

- **No MIT notice for GP2040-CE** (owner: "no notice then"). The
  firmware has no GP2040-CE code. What comes from it are facts: the
  board pin maps and key positions, the flash address of its config,
  and USB descriptor bytes that a console needs as they are. The
  credits page's special thanks names GP2040-CE as their source. If code
  or a whole file ever comes from GP2040-CE (CLAUDE.md forbids it), its
  MIT notice must come with it.

- **The About page** (owner). In the owner's words: "a new info page on
  the main menu will be useful. it's like the About on several apps,
  with version and other minimal information about the firmware and the
  device". The page is the menu's last entry, after BOOTSEL, on both
  lists. It is read-only, with four groups: the firmware (name, version,
  build ID), the device (name, model, chip, UID), now (mode, USB state,
  channel version, uptime) and the font credits. Then (owner): "for the
  credits we can include on both the documentation and the about page
  the other important pieces of code we use, like embassy". So a Code
  group names the main libraries (`pad-rp/src/about.rs`, checked against
  `Cargo.lock` and `cargo metadata`), and the new
  [credits](credits.md) page lists the fonts, those libraries and every
  crate of the firmware, made by `tools/credits.py`. Then (owner): "also
  special thanks to gp2040-ce that was the inspiration". So the page
  ends with `Thanks: GP2040-CE, the inspiration`, and the credits page
  has a special thanks section. It is thanks, not a licence entry: no
  GP2040-CE code is in the build. Builder's choices: one scrolling list
  of rows, not sub-pages; the font from the values that change only
  (DOS and Commodore use Tiny8); Up/Down a row, L2/R2 five rows. See
  [§6.8.3](design/screen.md#683-the-fn-keys-layers-the-menu-and-the-status-marks).

- **vpad presses the pad's own keys** (owner, for gamepadii C9). A
  state names a key of the S16 as `key-` and its name (`key-b1`,
  `key-s2`, `key-fn` for the Fn key). The prefix keeps the old USB names
  (`l3`, `start`) as they are. vpad runs the firmware's input pass and
  config service on the held pins (`tools/vpad/src/pad.rs`): the Fn
  key's layers, the quick functions and the shift layer change its RAM
  config, and the events are the pad's, the key edges first. The pieces
  of `config_service.rs` that vpad needs moved into `layer.rs`
  (`Layer::key_down`, `layer::shift_press`); the firmware calls them
  too. vpad also pushes the config events after a channel request now
  (it pushed none before). No OLED, no LEDs, no restart.
  (`tools/vpad/README.md`)

- **Event times never go back in seq order** (manager, from M6 round
  3). The config service takes the queued key edges before it pushes
  its events, so an edge comes before the event it caused. An edge that
  is still older than the event before it gets that event's `time_us`;
  its `queued_us` stays exact. No wire change: only the values.

- **pad-screen and pad-lights are shared crates** (owner). gamepadii
  uses them at a fixed commit, as it uses pad-proto, pad-config,
  pad-boards, pad-core and pad-client. `tools/check-shared-crates.sh`
  checks all seven. pad-screen's comments now say "the firmware", not
  the firmware crate's name. Departure Mono and Tiny5 keep `OFL-1.1`
  (owner).

- **Each shipped font has typed licence data** (builder, gamepadii
  C18). `pad_screen::Font` has `licence`, `credit`, `source` and
  `licence_file`, so gamepadii does not copy them from comments. The
  licence is an SPDX ID. Where no SPDX ID fits, it is a `LicenseRef-`
  ID: `LicenseRef-CC-BY-ChiKareGo2` (CC Attribution, no version given)
  and `LicenseRef-misc-fixed-public-domain` (a one-line public-domain
  notice). Arcade is `OFL-1.1-RFN` (it has a Reserved Font Name);
  Departure Mono and Tiny5 are `OFL-1.1`. Every ID is also in
  pad-screen's `license` field. See
  [§6.8.2](design/screen.md#682-themes).
- **The stall watch is in the default build** (owner, after M6 round
  8). `core1-watch` is a default feature of `pad-rp`; the RP2350 build
  names it. Round 8 showed no false fire (60 s of injected presses) and
  a correct fire in both cases (R0, R0b). During play, a hang of core 1
  is now a reset of about 2 to 3 s, with a crash record. The branch
  `draw-steps-hang` stays parked (owner).

**`queued_us` is a live-view metric; the limit is one OLED frame** (owner)

`queued_us` is for gamepadii's live view. The pad does not need it to
work. The 1 ms goal of rounds 6 and 7 is dropped. The new limit: an
input event waits at most one OLED frame (`FRAME_MS`, 20 ms). `b3034d7`
meets it (max 3.5 ms, round 6). Not to stall is what is important: the
stall watch stays, and round 8 finds the cause of the round 7 hang so
that a hang of core 1 cannot occur again. The branch `draw-steps-hang`
is parked. ([M6 round 8](maintenance-rounds.md))

**A core 1 stall watch, a test feature for now** (builder)

Core 0 checks core 1's heartbeat and the channel's inboxes each 250
ms, in its own task, and panics with core 1's place markers when core
1 stops. A hang then ends in the crash record and BOOTSEL, not in a pad
that needs a person's hands (M6 round 7). The place markers are in
every build: a store each, a few per frame. The watch is the
`core1-watch` feature, in the `inject-key`, `watch` and `stall-test`
UF2 files. It stays out of the default build until round 8 shows that
it does not fire on a good build; the owner decides then (open
proposals).
([§6.5.1](design/architecture.md#651-the-core-1-stall-watch-2026-11-03))

## 2026-11-02

**The OLED draw is faster, and it yields to core 1's other tasks** (builder)

The main screen's draw held core 1 for 13 ms in each 20 ms frame, and
the input events waited behind it (M6 round 5). pad-screen now writes
the frame buffer's page bytes from tables made at compile time, with
the same pixels (golden frames): about 6 times fewer instructions. The
draw lets the other tasks run after the history update and before the
history line, so that no part holds core 1 for more than about 1 ms.
The cost is about 17 KB of flash.
([§6.8.6](design/screen.md#686-how-the-frame-buffer-is-drawn-2026-11-02))

**embassy-rp is patched for an abandoned EP0 transfer** (owner)

One EP0 IN transfer that the host gave up stopped EP0 until a re-plug
(seen with the gamepadii GUI, reproduced on the S16 with one cut
`Hello`). The owner chose a vendored embassy-rp with the fix over a
work-around in our code, and an upstream report after the OK.
([§10.1](design/rust-stack.md#101-runtime-and-hal))

**The pad has a name, stored on the pad** (owner)

The owner: "one feature ... is the name of the pad. can it be stored on
the gamepad itself. on the cli/gui then the user can rename". The name
is the global field 19 `name`: text, at most 24 bytes of UTF-8, not set
by default (a save leaves it out). padctl (`set global name=...`) and
gamepadii rename the pad. The owner's decisions:

- The pad shows the name in `Hello` (field 20), on the boot splash, and
  as the USB product string in our own identities only (HID, XInput++,
  keyboard with ` Keyboard` after it). The borrowed identities (XInput,
  the Switch Pro, the Switch 2 Pro, HORI) and the learn identity keep
  their strings.
- A pad with no name shows the model's name and a short serial
  (`Haute42 S16 9AB9`).

The short serial is the CRC-16/CCITT-FALSE of the 8 bytes of the flash
unique ID, not its last 4 hex digits: the S16's ID is ASCII text
(`433030383835362e`, `C008856.`), whose last byte can be the same on
every chip. `Hello` has a new name at once (core 1 encodes the reply
again); the splash and the product string have it at the next plug-in.
([§7.1](design/configuration.md#71-schema),
[§8.10](design/control-channel.md#810-the-m2-message-set-joint-session-draft-2026-10-26),
[§8.6](design/control-channel.md#86-usb-ids))


**A held key keeps its action until it is released** (owner)

The question: "A key is held while the profile changes (for example,
from the menu or gamepadii). Should it keep its old action until you
release it?" The answer: yes. A key held when the maps change is a
latched key: it keeps its button or direction, its turbo and its invert
until it is released; its next press takes the new profile. SOCD,
4-way and the D-pad mode are the new profile's at once. An open layer
already releases the held keys, so a switch from a layer latches
nothing. `InputState` and the input events agree with the report: the
up edge names its down edge's action.
([§6.4](design/architecture.md#64-the-pipeline-padii-core))

**`queued_us` is the time an input edge waits in the pad** (owner)

From the core 0 pass that saw the edge (the event's `time_us`) to core
1's encode of the event, in µs; 65535 means that or more. Core 0 adds
no work. Every input event now has it.
([§8.10](design/control-channel.md#810-the-m2-message-set-joint-session-draft-2026-10-26))

**pad-client reports a `103` on a `Collect` as `306`** (gamepadii request)

A host collects only after the pad took its Submit. A `103` then means
that the eviction marker went (more than 6 clients at once), and the
request can have run. The pad does not change.
([§8.10](design/control-channel.md#810-the-m2-message-set-joint-session-draft-2026-10-26))

**The model data has the key shape and the Fn key** (gamepadii request C2a)

`KeyData` field 8 is the shape: not written for a round key, else
`{0: kind, 1: length, 2: angle}` (pill: kind 1, tenths of a mm,
degrees). `ModelData` field 9 is the Fn key's ID: not written when the
model has none. A host draws an unknown kind round. The S16's model
data grows from 730 to 732 bytes, and its model hash changes.
([§8.10](design/control-channel.md#810-the-m2-message-set-joint-session-draft-2026-10-26))

**After a stalled Submit, a code that a stall cannot have means "ask again"** (gamepadii report)

`Status.last_result` is one value for all hosts. With 8 hosts at once,
another host's request ended between a stall and the `Status` read, so
a host saw `0` and reported "error 0". pad-client now takes only `100`,
`101`, `102`, `109` and `501` as a refusal (and `300` as busy), and submits again on any
other code. The pad does not change.
([§8.11](design/control-channel.md#811-the-transport-in-m2-2026-10-26))

## 2026-10-30

**M6's order: the PS3, the Xbox 360, the PS4, the Xbox One, the PS5** (owner)

The PS3 comes first: it needs no signer and no host port. The owner
gets an Xbox 360 console with wired pads, and buys a DualShock 4 for
the PS4. (Pointer, 2026-11-06: the PS3 mode is built and waits for
the console test: [M6 plan](m6-plan.md), [§5.4](design/ps3-notes.md).)

**M6's PlayStation test is the PS4 with a DualShock 4; the PS5 comes last** (owner)

The owner has a DualShock 4, and a Mayflash for the PS5 is easier to
get later. The PS4 comes first: the identity alone, then the DS4 as the
relay signer (unproven), then the local signer with the DS4's keys if
the relay fails. The PS5 is low priority, at the end of M6. The PS3
needs no signer.

**M6 is console authentication through relays; Extras, WebUSB and kiosk move to M7, M8 and M9** (owner)

The owner: "Let's change the milestone to use this using the relays".
The PlayStation and Xbox identities leave the parked row. The basis is
the owner's research page, now `docs/design/console-auth.md` (§5.3).
Its values come from a reading of GP2040-CE: every value is a claim to
check with a capture or a console. The order: the USB host port, then
the PS4 relay, the Xbox 360 (relay and the local XSM3 responder), and
the Xbox One relay. The owner has a licensed dongle or pad, and borrows
or buys the consoles. The PS5's own identity and wireless stay parked.
Older entries use the old milestone numbers.

**M5 is the documentation; the later milestones move up by one** (owner)

The owner: "what is missing on these milestones is the full
documentation, one part focused on regular users, another for advanced
uses, and another for developers and hackers". It is its own milestone,
M5, after M4. The guides are three sections of the same Hugo site:
Guide, Advanced and Developers; the design pages move under Developers.
The guides describe the pad's own operation (the keys, the menu,
padctl), whether gamepadii is present or not. gamepadii's documentation
links to them (owner: "our docs should focus on operation regardless
gamepadii's presence").
Extras becomes M6, the WebUSB page M7, and the kiosk and lockdown modes
M8. Older entries use the old numbers.

**The Switch state stays across a sleep** (builder, after the owner's round;
[§5](design/platforms.md#the-switch-identities-across-a-sleep-2026-10-30))

A suspend, a resume, a bus reset and a lost configuration keep the
Switch Pro and Switch 2 Pro state: the handshake or init, the report
mode, the player lights, the pairing key. Only a power-on clears it.
A bus reset drops only the Switch Pro's waiting reply. A new handshake
or init works at any time. Why: after a console wake the console
showed "Synchronized" in both modes, and the owner's 8BitDo did not.
The pad cleared its state at each bus reset; a controller that stays
powered does not. The channel's session still ends at a bus reset.
To check: the sleep and wake round
([M4 rounds](m4-rounds.md#the-sleep-and-wake-round-the-synchronized-message)).

**The buzzer and the on-board LED are parked** (owner)

No known Haute42 board has a buzzer or a visible on-board LED; in
GP2040-CE the buzzer is a user's add-on ("some kind of homebrew
project"). M4 part G is parked until a supported board has one.

**The Switch 2 Pro reports firmware 3.0.0** (builder, after the owner's round;
[§5.2](design/switch2-pro-notes.md#the-firmware-version-2026-10-30-after-the-first-switch-2-round))

The pad reports firmware 3.0.0 (`03 00 00`) in the `10 01` reply and
in the `C0 02` reply. The bytes are major, minor, patch (ndeadly's
`commands.md`; Linux's `struct switch2_version_info`). Nintendo
publishes no controller version numbers. The highest public version is
2.1.4 (an emulator, 2026-04-25), and a GP2040-CE PR reports that a
current console takes 2.1.4 as old. So the pad reports one major
version above it. Risk: the console may want the exact current
version, or a DSP version. The pad still refuses an update (`0D`). The
round decides
([M4 rounds](m4-rounds.md#the-switch-2-pro-round-2-the-firmware-version-c-gl-gr)).

**C, GL and GR are logical buttons 14, 15 and 16** (owner: "Map them in profiles";
[§8.4](design/control-channel.md), `crates/pad-config/FIELDS.md`)

`pad-core` `Buttons::C`, `GRIPL`, `GRIPR` (bits 14–16); `pad-config`
`Button` codes 14 `c`, 15 `gripl`, 16 `gripr`. The keys are the Linux
names (`BTN_C`, `BTN_GRIPL`, `BTN_GRIPR`), as the wire rule of §8.4
says, not `gl` and `gr`. No factory key has them. Only the Switch 2 Pro
mode sends them (report byte 5, bits 4, 3, 2); every other mode sends
nothing for them. A wire change: gamepadii needs the new commit.

**The Switch 2 Pro works on the Switch 2; C, GL and GR become profile actions** (owner)

On build a8c0a46 the Switch 2 takes the pad in the Switch 2 Pro mode.
The console offers a firmware update, because the pad reports the
version of an old capture; the pad will report the current version.
C, GL and GR become logical buttons that a profile can map (owner: "Map
them in profiles"), with no factory key.

**XInput++ works on Windows** (owner's round)

On build a8c0a46 the owner tested XInput++ (`1209:0005`) on Windows:
"windows is working with xinput++". So the MS OS 2.0 descriptors bind
xusb22 to interface 0 under our own ID. The test PID stays until a
real pid.codes PID before a public release.

**The Switch 2 Pro identity comes from public sources; no authentication blocks it** (owner, builder;
[§5.2](design/switch2-pro-notes.md), [M4 plan](m4-plan.md#part-b-the-switch-2-pro-identity))

- The owner has no Switch 2 Pro Controller to capture. The owner's
  8BitDo pads show as a Switch 1 Pro Controller (`057E:2009`) in their
  Switch mode, so they are not a source for the Switch 2 identity.
- The sources are public only: ndeadly's research notes and their USB
  capture of a console with a Pro Controller 2, SDL's driver, and
  Switchbrew. GP2040-CE gives quirks only.
- The console asks for no secret. The pairing answer is AES-128 under a
  key that both sides compute from public data. So the identity is
  worth building.
- Every value is unverified until a round on a Switch 2.
- The mode (builder, provisional until the owner decides): code 7, key
  `switch2-pro`, `057E:2069`, right after the Switch Pro in the menu
  order. `Sw2Pro` on the sidebar and `Switch 2 Pro` in the menu. No
  boot key. A new random Bluetooth address at each boot, so the pad
  keeps no pairing key in the flash.
- C, GL and GR have no key: the pad has no action for them. A map
  needs an owner decision and a wire change.
- gamepadii needs the new commit, and its udev rule must list
  `057e:2069`.

**The input modes in a list: the best supported first** (owner;
[§7.4](design/configuration.md#74-hotkeys-and-the-fn-key))

- The order: XInput++, Switch Pro, Xbox (the plain XInput mode), HID,
  Keyboard, HORI (`switch`). Learn mode stays out of the lists.
- The source is `InputMode::MENU_ORDER` in `pad-config`, a shared
  crate: gamepadii can use it. The menu's Input mode and Default mode
  lists and padctl's help use it.
- The wire codes, `InputMode::ALL` and the boot keys do not change.
- A future Switch 2 Pro mode goes right after the Switch Pro.

**New factory boot keys: B1 Switch Pro, L2 HORI, R1 XInput++** (owner;
[§7.4](design/configuration.md#74-hotkeys-and-the-fn-key),
[M4 plan](m4-plan.md))

- The factory boot keys are B1 Switch Pro, B2 XInput, B3 HID, L2 HORI
  (`switch`), R1 XInput++, R2 keyboard, R3 learn. B4 stays free.
- The HORI mode can go later, if the Switch Pro keeps working well.
- The names `SwPro`, `XIn++` and `Xbox` are no longer provisional.
- A wire change: the factory global record (field 10) has seven
  entries. The fixtures `factory-global-s16.cbor` and
  `global-leds-split-s16.cbor` changed; gamepadii needs the new commit.
- A global record saved with the boot keys in full (before the sparse
  saves; the fixtures `global-s16-before-leds.cbor` and
  `global-s16-before-split.cbor`) keeps B1 as the HORI mode. L2 and R1
  come from the factory set there.

**The Switch Pro identity works on the Switch 1 and the Switch 2** (owner's round)

On build f784b73 the owner played Super Smash Bros. Ultimate on a
Switch 1 and Hollow Knight: Silksong on a Switch 2 in the Switch Pro
mode, with rumble shown on the LEDs. The provisional serial `PADP`
stays: the consoles take it, and padctl and gamepadii find the pad with
no probe. The 8 ms report interval stays until a test shows late input.

**M3 is closed** (manager, on the owner's word "if you finish this milestone you can start the next")

The full gates pass on d0fb929: `check`, `firmware`, `uf2` and
`vpad-test` (vpad-test on 81d2a81, the Switch Pro test included). Every
hardware step of the M3 rounds passes on the S16. One note from the
key colours round: a single brightness step in the middle of the ladder
(60 % to 50 %) is hard to see on white; two or three steps are clear.
No change is planned unless the owner asks.

**XInput++ is an input mode of the firmware; the config identity has
its descriptors** (builder;
[M4 plan](m4-plan.md#as-built-part-c-xinput-and-the-config-identity-2026-10-30),
[M4 rounds](m4-rounds.md))

- XInput++ is `InputMode::XInputPlus`, code 6, key `xinput-plus`,
  identity `1209:0005` (the next pid.codes test PID). A wire change:
  gamepadii needs the new commit, and its udev rule must list
  `1209:0005`.
- XInput++ is a composite device (class 0) with two interfaces: the
  360 capture's gamepad interface, and the channel's vendor interface.
  Its MS OS 2.0 set gives interface 0 the compatible ID `XUSB10` and
  interface 1 WinUSB. That xusb22 binds by `XUSB10` comes from
  community notes only: the Windows round decides.
- On Linux, xpad binds XInput++'s interface 0 too (its entry for vendor
  `1209`). This corrects the note of 2026-10-27.
- The OLED and the menu call the XInput mode Xbox; the wire key stays
  `xinput`.
- The config identity's descriptors are on the host: `1209:0004`, one
  bulk interface `FF/71/02`, MS OS 2.0 at the device level, WebUSB
  (vendor code `0x72`, no landing page). No mode uses it until the
  owner decides when the pad uses it.
- Provisional until the owner decides: no boot key; the names `XIn++`,
  `XInput++` and `Xbox`; two interfaces only; the product strings; the
  config identity's subclass, string and endpoints.

**The Switch Pro is an input mode of the firmware** (builder;
[M4 plan](m4-plan.md#as-built-part-a-the-pad-rp-wiring-2026-10-30),
[M4 rounds](m4-rounds.md))

- `InputMode::SwitchPro` is code 5, key `switch-pro`, identity
  `057E:2009`. A wire change: gamepadii needs the new commit.
- The pad sends the waiting handshake reply before the state. While
  the host streams, it sends a report at each poll, armed late so that
  it is fresh.
- The channel stays on EP0, with no vendor interface, as in XInput.
  The serial is the mark `PADP`, and pad-client probes a `057E:2009`
  device only with that mark.
- The rumble goes into the M3 rumble as light; the player lights go
  into the snapshot for the OLED later.
- Provisional until the owner decides: no boot key; `SwPro` and
  `Switch Pro` as names; the serial mark; the 8 ms poll; the address
  from the flash's unique ID. HORI stays.

**The other Haute42 boards, pill keys and analog sticks** (builder;
[M4 plan](m4-plan.md#as-built-part-f-boards-and-pills-host-side-2026-10-30),
[§6.7](design/boards-and-models.md#67-boards-models-and-profiles-padii-boards))

- One board for each GP2040-CE Haute42 config, one model for each of
  its OLED layouts. The COSMOX gets the T16, T13, R16 and E16; the new
  boards are the C-AS, C-AT, M Lite, M Ultra (with the C16, C16-S, M
  Ultra Gen 2 and X-Move) and X Series Analog. All `unverified`, each
  with its source in the file.
- `KEY_NAMES` gets `r3b` (21) and `up3` (22) at its end, for the
  C-AT's second R3 and third Up. A name is the key's GP2040-CE default
  action, with a suffix for the second or third key of that action.
- A key has a shape: round (the default, so no old file changes) or a
  pill with a length in mm and an angle in degrees, clockwise from the
  x axis. The size stays the width.
- A board can have analog sticks: a `[[stick]]` with a side and the
  ADC pin and inversion of each axis, and `status.sticks`. A stick is
  not a key. The firmware reads no ADC yet.
- Where the M Ultra and X Analog configs' layout names disagree with
  their comments, the files follow the comments: they agree with the
  keys and the LED data.

**M4 starts with the Switch Pro identity** ([M4 plan](m4-plan.md); owner)

- The Switch Pro identity is M4's first part (owner, 2026-10-30).
- XInput++ and the config identity use pid.codes test IDs
  (`1209:xxxx`) for now; a real PID comes before a public release
  (owner, 2026-10-30).
- The Switch Pro identity's descriptors are the bytes of a real Pro
  Controller's capture. Its protocol follows the public RE notes and
  the kernel's `hid-nintendo`; each value that only the RE notes give
  is marked, to check against the owner's 8BitDo captures (builder).
- The SPI calibration declares the stick centre at `0x800` with `0x600`
  to each end: a still stick reads at the centre, a D-pad stick mode at
  full deflection (builder; [M4 plan](m4-plan.md#part-a-the-switch-pro-identity)).
- The Switch Pro mode has no boot key until the owner picks one
  (builder; open in the [M4 plan](m4-plan.md#part-a-the-switch-pro-identity)).

**The owner's play test: no late or lost input** (owner)

The owner played on the S16 (build 6cef3da) on 2026-10-29: "so far so
great". No late or lost input was seen. The input tail from round 18
stays a known item for M4, with no work planned unless a game shows it.

## 2026-10-29

**A profile's own key colours: field 17** ([§7.1](design/configuration.md#71-schema) "As built (2026-10-29): a profile's own key colours"; owner, the format; builder, the size)

A game profile (the RAM-only game slot) must carry its own colours. A
preset that is not saved is lost on a restart, and the game slot then
drops (`216`), so a game slot cannot point to a preset.

- **The format (owner):**
  ```
  ? 17: key-colours,          ; profile field 17, over field 14
  key-colours = { ? 0: key-led, ? 1: { * key-id => key-led } }
  key-led = { ? 0: rgb, ? 1: -3..3, ? 2: rgb, ? 3: -3..3 }
  ```
  Part 0 is the default entry; parts of an entry: rest colour, rest
  brightness step, pressed colour, pressed brightness step.
- **Field 14 is the base** (owner): for each key and each part, the
  key's entry, else the default entry, else field 14's colours with no
  step. Field 17 paints over field 14; both can be set. The pressed
  colour falls back the same way, then to field 14's pressed look.
- **`0x000000` is off** (owner): a dark key. A step does not light it,
  the effects keep it dark, and an off pressed part keeps a press dark.
- **The steps** move along the brightness ladder from the global
  brightness and stop at 1 and 100; 0 stays off. Zen ignores them.
- **The size (builder).** With every part of 32 keys, the longest
  profile record is 1073 B; the storage's largest value is 1024 B. So
  the key list holds at most 24 keys (905 B; the S16 has 21), and
  `MAX_PROFILE_LEN` is 1024 B (600 B before). A model with more keys
  lights the others with the default entry. The cost: the hand-off
  region 2816 B (1792 B before); the channel's overlay about 6.8 KB
  more `.bss`; an entry in RAM is 9 bytes, so core 1's largest frames
  grow by about 3 KB (`Service::run` 8764 B, limit 16 384 B).
- **The error path** numbers the parts (`profile[n].key_colours.1.3[4]`):
  a wire path has at most 32 bytes. A step out of range is `203
  OutOfRange` (pad-config `ErrorKind::OutOfRangeSigned`).

**gamepadii's files name keys by their default action** (owner, in gamepadii, its D11)

A profile file names a key by the key of its default action in the
model's factory profile (`south north`: the key that is South by default
now sends North). On a duplicate default, the first key in `KEY_NAMES`
order gets the plain name, the next gets `-2` (S16: `dpad-up-2`,
`thumbl-2`). Keys with no button or direction default keep the board
name (`turbo`). The pad and the wire still use key IDs.

So the factory map (`pad-config` `factory::MAP`) and each model's keys
are now part of gamepadii's file format: a change to a key's default
action renames that key in every file. Change the factory map only with
the owner's OK, and tell gamepadii.

**The game slot through a mode restart: built** ([§7.4](design/configuration.md#74-hotkeys-and-the-fn-key) "As built (2026-10-29): the game slot through a restart"; builder)

The restart hand-off (`pad-rp/src/handoff.rs`, version 2) carries the
game slot, as the entry "The game slot for a game launcher" below asks.
Not yet tried on the S16 ([M3 rounds](m3-rounds.md)).

- **The size rule.** Each part has its own room at its maximum length:
  global 512 B, meta 32 B, profile 600 B, game slot 600 B. So all of
  them always fit, and no part pushes out another one. The `.handoff`
  region grew from 1280 B to 1792 B (the record is 1764 B). The rest
  of SRAM4 has no user.
- **Active as before.** A set game slot is always the running profile,
  so the record carries its bytes only; the next boot runs it from the
  first input pass.
- **A preset that is gone** drops the game slot after the restart, as
  `Apply` refuses a game slot that names a missing preset (`216`). The
  check runs after the slot index. A preset can be gone when it was
  only in the overlay: a restart loses the overlay.
- **No restart loop.** The boot after a restart takes the mode of the
  record. The game slot's `mode` makes no pending mode and no restart,
  as before: its `Apply` does not restart, and `Restart { Pad }` uses
  the one-boot mode, else the active profile's mode, else the default.
  So nothing restarts the pad after the boot.
- **A power cut or a plug-out** clears the RAM: the record fails its
  CRC, and the game slot is gone. BOOTSEL and a factory reset write no
  hand-off.
- **A version-1 record** (before this change) is refused.
- **padctl** has `game put profile N|FILE`, `game get` and `game
  clear`, for the round. gamepadii is the real client.

**The input tail with taps waits for play** ([M3 rounds](m3-rounds.md), round 18; owner)

Round 18's long tail (injected presses up to 20 ms while the owner
tapped real keys, in builds from before M3 too) does not block M3. The
owner plays on the S16 from 2026-10-30 and reports any late or lost
input. With a report, the work starts in M4: first the injector records
whether it waited for a real key, so a test tells a test artifact from
a delay in the input path.

**Part F closed** ([M3 plan](m3-plan.md); owner)

The polished main screen needs no more work: the rounds fixed it along
the way. M3 has no feature left to build.

**Earthquake: the strength sets the ripple too** (pad-lights `rumble`; the round of 2026-10-29, R3)

At 15 % and at 100 % rumble the owner saw "similar": the strength set
only the shake, and the fast ripple under it looked the same. Now the
strength also sets the ripple's speed (about half the effect speed for
a weak rumble, all of it at 255) and the rings' light (40 % of the way
from the key's colour to the ring's colour, up to all of it). The
shake's depth is strength² × 220 / 255², of 255 (before: linear, up to
160). A weak rumble is a light tremor; a full rumble is a violent
quake. The rings blend from the key's colour, not fade: a weak ring is
between the key's colour and the ring's colour. `tools/rumble.py` plays
a rumble of a known strength for this test.

**One key name list for every board** (pad-boards `KEY_NAMES`; owner, through gamepadii)

One profile works on every model: a profile file names keys by the
board's input names and keeps only what differs from each model's
default. So every board uses the names in `KEY_NAMES`, and the key ID of
a name is its place in that list, on every board. A board leaves out the
keys it does not have. A new kind of key gets a new name at the end; an
old name never gets a new meaning. A test checks each board. The COSMOX
board already had these IDs, so nothing changed on the wire.

**A stable key for every setting value** (pad-config `keyed`, `FIELDS.md`; owner and gamepadii)

gamepadii writes profile files in KDL. One string for each value must
work in the files, in padctl and on the pad. So each settings enum in
pad-config has a choice key, as the rumble enums had: `SocdCode`,
`DpadModeCode`, `InputMode`, `Sidebar`, `Button`, `Direction`,
`KeyAction`, `QuickFn`, `LedEffect`, `ColourSet`, `BlinkBy`,
`RumbleEffect`, `SolidColour`.

- **A key never changes once it is out.** The name can change. A new
  value gets a new key. A retired value has no key (ColourSet 31), and
  its old key is never given to another value.
- The key is the variant name in kebab case (`LastWins` is
  `last-wins`), with one exception: `XInput` is `xinput`, which padctl
  printed before. Each key is the string that padctl printed before.
- A value with an argument puts it in the key: `KeyAction::Button(b)`
  is `b`'s key (`south`), `KeyAction::Dpad(d)` is `dpad-up`,
  `QuickFn::Favorite(3)` is `favorite-3` (the slot is 0-based). A
  favorite slot of 16 or more (validation refuses it) has the key
  `favorite`, which `from_key` does not take.
- Builder choice: a trait `Keyed { const ALL; fn key; fn from_key }`
  next to the inherent `const fn key` and `fn from_key` on each enum.
  The inherent functions work in `const` code and need no import; the
  trait lets one generic test check every enum (kebab-case, unique,
  the round trip, a pinned list) and lets a host write one generic
  parser.
- Not in scope: the theme ID is already text (`modern-b`), and there
  is no font enum in pad-config. `LedColours` (`custom:3`) and
  `EffectSpeed` (`chase:80`) have a number in the value, so they are
  not keyed enums; padctl's text forms stay. `RumbleLeds` is read only.
- No wire change: the codes and the CBOR stay the same.

**The game slot for a game launcher** (configuration §7; owner, with gamepadii; the game slot through a restart is built, above; the game screen is not built yet)

A game launcher (ES-DE or another game GUI) runs gamepadii at each
game start. gamepadii puts a temporary profile in the game slot (RAM
only) and clears it after the game.

- **A game screen, not the OLED theme** (owner, corrected the same
  day). The OLED theme stays global. A game profile carries a *game
  screen*: a logo, a large and a small font, the game name, a short
  text that gamepadii defines (subtitle, system, year), and an action
  label for each button. Where it shows (owner, changed the same day):
  - **the main screen:** the action map can replace the button map;
  - **zen only:** the logo, some status icons, and either the profile
    name or the game name. The logo is not on the main screen.
  It can hide the other status marks to make room.
  Proposal, to confirm before a build:
  - the fonts are the pad's built-in fonts, picked by key (the pad's
    choice list names them); no font upload;
  - the logo is a 1-bit bitmap, smaller than the screen; its size is
    still open: it leaves room for the game or profile name and some
    status icons (owner: "it will not be the full screen");
  - an action label has a short form for a map cell and a long form
    ("LP - Low Punch") for a list;
  - the game screen is a section of the game slot (RAM only, about
    2 KB), so it costs no flash; stored profiles do not carry it yet.
  gamepadii's review (the same day), for the design:
  - give each font's character set and the glyph for a missing
    character, so gamepadii can warn before it sends text;
  - state the logo's bit layout (rows first, MSB the left pixel, each
    row padded to a byte?) and the logo area in each layout;
  - key the action labels by the action (`Button` position, `KeyAction`),
    not by the key ID, so one game profile fits every model; state the
    byte limits of the short and the long form;
  - the section is over `MAX_SECTION_LEN` (600 B): it needs its own
    limit (it fits `staging_len`);
  - a hash of the game screen in `Status` or `ListProfiles`, so a
    launcher skips the send when the screen did not change.
  - gamepadii's proposal for the labels: an action on two keys shows
    its short label in both map cells and its long label one time in
    the list; an action on no key is not in the map, and the list
    marks it "no key" (gamepadii warns before the send); a key with no
    label shows the button name, as now.
- **The game slot stays through a mode restart.** The restart hand-off
  carries it, as it carries the unsaved sections now. The buttons need
  no translation: a key action names a button by its position (South,
  East, West, North, `pad-config` `Button`), and each mode puts the
  position into its own report. The keyboard mode uses its own keymap.
- **No one-message "play" request now.** Hello, then Begin, Put and
  Apply are enough: the game loads at the same time.
- **The game screen is built later.** gamepadii reviews its shape first.

**The rumble lights: an effect and a colour, open codes, and the pad describes its choices** ([§7.1](design/configuration.md#71-schema), [§7.4](design/configuration.md#74-hotkeys-and-the-fn-key), [§6.8.3](design/screen.md#683-the-fn-keys-layers-the-menu-and-the-status-marks), [§8.10](design/control-channel.md#810-the-m2-message-set-joint-session-draft-2026-10-26))

- The owner: "the rumble page has the same problem as the themes. We
  should separate in two groups. One is the effect, and another is the
  color set. The special console colors are not really needed here. A
  set of solid colors are. Some special effects specific for rumble as
  well (lightning, fire, earthquake, glacier melt or something
  impactful)." And: "these effects can change in the future. so the
  protocol and fields must contemplate it."
- **A new field, 16 `rumble`**: a map of numbered parts (effect,
  solid colour, exact colour, `BlinkBy`); a part that the firmware does
  not know is skipped, so a new parameter needs no new field. Field 12
  `rumble_leds` is read only: the pad maps it to field 16 at load and
  writes field 16 only. The colour sets leave the rumble; eleven solid
  colours come in, teal first.
- **Open codes**: an effect or a colour is a code that is never used
  again for another thing. A new effect is a firmware change only.
- **The unknown-code rule**: the pad keeps a stored code that it does
  not know and plays Blink in its place; `Apply` refuses a write with
  such a code (`207`, the path names the part). The check is in
  `Apply`, not at load, so a flash record never fails.
- **The pad describes its choices**: `ListChoices { kind, first }`
  (message 21, capability 14) lists each kind's codes, stable keys,
  names and parameters. A host builds its menus from the pad, not from
  a copy of the table. Kinds are open codes too (0 the rumble effects,
  1 the rumble colours); a kind that the pad does not have is an empty
  list, not an error. gamepadii asked for the stable kebab-case `key`
  in each entry (its profile files use it); the rumble enums in
  pad-config have `key` and `from_key`.
- **Hello gives the firmware's limits** (coordinator, for gamepadii):
  optional fields 18 `unsaved_sections` (16) and 19 `staged_sections`
  (40).
- Builder choices: four new effects with a look of their own,
  Earthquake (the fast ripple and a shake across the rows, never a full
  on and off), Lightning (dark keys, random short strikes, never two
  slots in a row), Fire (a flicker from the lowest keys up) and Glacier
  melt (ice blue keys, white drips down). Each is a pure function of the
  seed, the time, the strength and the speed: integer math, no state.
  The menu has no Blink by row: Blink, Blink rate and Blink depth are
  three entries of the effect list. The Colour row's first entry is the
  effect's own colour (`None` for the blink, `Default` for Colour and
  Lightning). A reply of `ListChoices` has at most 8 entries (the
  longest fits a frame). MINOR stays 0: every addition is optional.

**pad-client: one host client for padctl and gamepadii** ([§8.11](design/control-channel.md#811-the-transport-in-m2-2026-10-26); owner OK, with gamepadii)

- A new shared crate, `crates/pad-client`, has the EP0 flow of padctl's
  `client.rs` (`Hello`, `Status`, Submit and Collect with the header
  match, the restart, the section read and write, `Save`, `Revert`,
  `SetMode`, the LED presets) and the probe policy of its `find.rs`.
  gamepadii uses it, so it does not write the EP0 flow a second time.
  padctl keeps sysfs, usbfs, its command line and its text.
- The conditions: std, but small (no CLI parsing, no printing, no C
  library); typed errors with a stable kind each (gamepadii returns
  them as JSON); a blocking `Ep0` trait, and a `Send` transport makes a
  `Send` client (a GUI's worker thread), with no async runtime; room
  for the pushed events of the interrupt endpoint as a second trait
  later (a doc comment now, not built).
- gamepadii's two requests: the transport error is the crate's own
  (`TransportError { Stall, Timeout, Disconnected, Other }`), because
  nusb reports a stall as its own error, not as an errno; and the probe
  policy is a pure function, `verdict(identity, has_vendor_interface,
  serial)`, which each host fills from its own source (sysfs, nusb).
- Builder choices: the identity input is the crate's `Identity` enum,
  built on pad-proto's `usb::IDENTITIES` (no pad-proto type fits, and
  pad-identity is not a shared crate). The reason to leave a device
  alone is an enum too (`LeaveAlone`). A usbfs error other than `EPIPE`,
  `ETIMEDOUT` and `ENODEV` is `Other` with the `io::Error` inside.
- The shared crates are five now. The wording changes (owner,
  2026-10-29): gamepadii uses these crates as a git dependency fixed to
  a commit; it does not copy them.

**Protocol and field references in the shared crates** ([§8](design/control-channel.md#8-the-control-channel-version-2), [§7](design/configuration.md#7-configuration); owner)

- `crates/pad-proto/PROTOCOL.md` (the channel: transports, framing,
  session, messages, Status, errors, events, evolution, USB identities)
  and `crates/pad-config/FIELDS.md` (each section's fields, the enums,
  the retired and read-only values) go with the crates. gamepadii gets
  them with its git dependency; it does not get `docs/`.
- **The code is the authority**, with `pad-proto.cddl` and the golden
  fixtures. The two pages summarize them. Where a design page and the
  code disagree, the code is correct; the design pages keep the
  history and the reasons.
- Tests keep the tables true: `tests/protocol_doc.rs` in pad-proto and
  `tests/fields_doc.rs` in pad-config check the IDs, the names, the
  field indexes, the codes and some defaults against the code.
- A wire change updates the two pages in the same change (the
  `wire-change` skill).

**A pick in a value list keeps** ([§6.8.3](design/screen.md#683-the-fn-keys-layers-the-menu-and-the-status-marks), [§7.4](design/configuration.md#74-hotkeys-and-the-fn-key); owner, in the round on build 0a4f0cb)

- The owner: "whenever I select something on the list, I can't confirm
  it anymore. So on the vertical list, if I select an item with A,
  then I press B to go back, it should keep the item I selected on the
  lists."
- The chosen option: A or Start in a value list keeps the picked value
  at once, with the same edit that Start on the page does. A global
  setting (the LEDs' effect and colours, the theme) changes with one
  `edit_global`, the rumble style with one `edit_profile` on the active
  profile. The value is unsaved until a save. A back key, L1/R1 or Home
  on the page after that does not drop it. A pick of the value that the
  setting has already makes no edit. B (and each back key) in the list
  still closes it with no change. Left/Right on the page still only
  preview: Start keeps them, a back key drops them.
- Builder rule for the other rows: a pick keeps **only the picked row**.
  The page's other Left/Right changes stay a preview. So a pick never
  keeps a value that the owner did not look at in the list. For the
  rumble style, the kept style takes the profile's blink (`BlinkBy`),
  not the page's Blink by row; a profile style that does not blink
  gives `Both`.
- The preview shows the page, so it shows the picked value. The theme
  list's pick changes the theme at once; after Back the screen keeps
  it. Code: `pad-rp/src/menu/pick.rs`. No wire change.

**The dim warning and the Rumble page** ([§7.4](design/configuration.md#74-hotkeys-and-the-fn-key), [§6.8.3](design/screen.md#683-the-fn-keys-layers-the-menu-and-the-status-marks); owner, after build f08626d)

- **The dim warning** (owner: "add some sort of warning symbol if the
  led brightness is less than 20% (the colors start to use only the
  basic RGB, losing fidelity), but it's still useful for zen mode").
  A warning mark shows before a brightness of 1 % to 19 %, on the LEDs
  page's Brightness row and in the brightness banner. Not at 0 (off),
  not in zen or off (zen's 10 % is on purpose). The level stays
  allowed. The limit is `layer::DIM_WARNING_BELOW` (20). Builder
  choices: the mark is Cozette's warning triangle (U+F071, MIT), 7 × 7
  and a 5 × 5 redraw; the menu list's LEDs line has no mark.
- **A Rumble page** (owner: its own page, next to LEDs through L1/R1).
  It edits the active profile's `rumble_leds` and `rumble_speed`, kept
  at Start with one profile edit, dropped at Back; the lights preview
  the choice as if a rumble were on. Builder choices, for the owner to
  confirm in the next round:
  - Three rows, not two: Style, Blink by (Both, Rate, Depth; `-` and
    skipped for a style that does not blink), Speed (steps of 10, a bar
    of ten cells). A third row keeps the style list short: with
    Blink by in the list it had 66 lines.
  - The style list: Off, Dim, Colour, Blink off, Blink dim, Blink
    colour, `Blink <set>` for each colour set, `Fast Rainbow`, `Fast
    Chase`, `Fast Ripple` (26 lines). A (B1) opens it, as on the LEDs
    page.
  - The RGB of Colour and Blink colour stays PC-only: the page keeps
    the profile's colour, or the default teal.
  - The preview strength is 75 % (191 of 255), on the whole page, not
    only the Style row: the speed and the blink change it too. The
    preview goes through the lights' config, as the LEDs page's; core 0
    and the snapshot do not change.
  - The icon is drawn by hand (Cozette has no vibrate glyph): a pad's
    body with a zigzag on each side.
  - In a mode with no rumble (all but XInput) the page still edits the
    profile; its bottom line says `Rumble: XInput only`.
  - No wire change.

## 2026-10-28

**The OLED menu: value lists, groups and pages** ([§6.8.3](design/screen.md#683-the-fn-keys-layers-the-menu-and-the-status-marks))

- **The owner's request**, after the LED menu test: on a long list
  (effects, colours, themes), A opens a vertical list; L1/R1 change the
  group (LEDs to Theme and on); L2/R2 move a page in a vertical list,
  as ES-DE does. A is B1.
- **A value list.** On the LEDs' Effect and Colours rows and the Theme
  page's Theme row, A (B1) opens a full-screen list of the row's
  values. The value from before is checked and selected. Up/Down move
  and wrap; the preview (the LEDs, the screen's theme) follows the
  cursor. A or Start picks and goes back to the row. Each back key
  (Back, B, L3, R3) goes back to the row with the value from before.
  The page keeps its choices only at Start on the page, as before.
  Left/Right on the row work as before.
- Builder choices: only these three rows get a list. The other rows
  have three values or fewer (Bar, Sidebar, Zen, Tap) or are numbers
  with an order (the turbo rate, the menu hold, the brightness), so
  Left/Right are enough. On those rows A confirms the page, as since
  round 9. Profiles, Input mode, SOCD, D-pad and Default mode are
  vertical lists already. The position shows as the list pages' scroll
  mark, not as a number.
- **Groups.** On an entry's page, L1 and R1 go to the page of the
  previous and next entry, in the list's order, around the ends. Save
  and the layers' entries (they open no page) are skipped. Builder
  choices: a choice not kept is dropped, as with Back, because only
  Start keeps a choice. In an open value list, L1 and R1 close it with
  the value from before, then go. On the list of entries they do
  nothing.
- **Pages.** In each vertical list (the list of entries, the list
  pages, a value list), L2 and R2 move five lines (the lines that
  show) and move the window by five. They stop at the ends and do not
  wrap. ES-DE does the same for its jump keys: its `IList::scroll`
  stops at the ends when it moves more than one line. ES-DE uses the
  shoulders for a page and the triggers for the first and last line;
  the owner asked for L2/R2 as the page keys. They do not repeat.
- **The keys do not conflict.** In the menu, L1, R1, L2 and R2 did
  nothing before. They are not back keys (Back, B2, L3, R3, the second
  L3) and not confirm keys. B2 is a back key since round 9, so it
  closes a value list too; no new key is necessary for that. Turbo
  (Fn + a key) and the quick functions work only outside the menu.
- **The theme list is a font picker** (owner, on 846204e: "can the
  themes list use the fonts of each one. it was some sort of good
  looking preview"). Each theme's name in the theme list is in that
  theme's bar font. Builder choices: the bar font, not the small font,
  because the bar fonts are the largest and look the most different.
  All lines have the height of the tallest name (Tiny8 ×2, 10 px), so
  no line moves with the cursor; four lines fit, not five, so the
  window and an L2/R2 page are four lines in this list. The title bar,
  the check, the frame and the scroll mark are in the theme from
  before (the checked one, with the page's bar and sidebar), not in
  the theme under the cursor as on 846204e: the names are the preview
  now, and a title bar that changes height with the cursor would move
  the lines. The other value lists do not change.
 ([§8.10](design/control-channel.md#810-the-m2-message-set-joint-session-draft-2026-10-26))

- **A. Learn mode is for one boot only** (owner). The pad refuses
  `SetMode { learn, one_boot: false }`: learn mode as the default
  starts every boot with no channel and no Fn layer, so no host can
  undo it. A global record with `default_mode` learn fails the same
  way, through `Apply` or at boot (`200`, path `global.default_mode`).
  `SetMode { learn, one_boot: true }` stays (the learn wizard).
  Builder choices: a profile's `mode` of learn is refused too (the
  same trap when that profile is active; path `profile[n].mode`); the
  code is `200 Invalid`, not a new code; pad-config gets
  `ErrorKind::LearnAtPlugIn`. A stored record with learn (only an
  older build could write it) no longer resolves: that section boots
  with its factory values. padctl's `set global default_mode=learn`
  already refused before it sent anything.
- **B. `Status` names the unsaved sections** (owner): bit sets
  `unsaved_profiles` (index 8) and `unsaved_presets` (9), and the flags
  `UNSAVED_GLOBAL` (64) and `UNSAVED_MODEL` (128). The `UNSAVED` bit
  stays.
- **C. `Status` gives the next restart's mode** (owner): `next_mode`
  (10), the mode of a `Restart { Pad }` now; `default_mode` (11), the
  global setting in RAM; the flag `ONE_BOOT` (256). `RESTART_PENDING`
  stays.
- **D. More for syncing** (owner: "anything that can help syncing the
  states"). Built: `presets_gen` (12), as `profiles_gen` for the LED
  presets; `channel_gen` (13), `config_gen` after the last channel
  change, so a host sees a change made on the pad. `config_gen` keeps
  its meaning. The rest are proposals (above).
- The new `Status` fields are optional, so an older host and an older
  pad still work. The minor stays 0 (no release yet; the same as the
  LED preset fields). The largest `Status` is 76 bytes with the header
  (it was 52): two 64-byte packets at most on the vendor interface.

**M3** ([M3 plan](m3-plan.md))

- **Partial gates between milestones** (owner): "the firmware is now
  pretty stable and it's easier to recover than to wait a full test".
  Before a commit and a flash: `mise run check:changed`
  (`tools/check-changed.py`: rustfmt, clippy and the tests of the
  changed crates and the crates that use them; the RP2040 firmware
  build and its stack frames when it is affected; the shared-crate
  check). The full gates (`check`, `firmware`, `uf2`, `vpad-test`) run at
  each milestone. `check` now also runs rustfmt in `pad-rp`'s own
  workspace: the first partial run found `screen.rs` not formatted.
- **Black Six removed, code 31 retired** (owner, on b9b6a17: "the
  black six color has no difference at all, maybe it should be
  removed"). On the WS2812s its white `C0C0C0`, grey `606060` and body
  `303030` looked the same. The code is never reused. A stored or
  received 31 is an unknown code: it reads as not set, the fallback
  applies, and a write lists the field as ignored. The CDDL keeps a
  "31 retired" comment.
- **Clear Purple is a clear shell** (owner: "the grape and clear
  purple are basically the same as well"). The owner chose to make
  Clear Purple distinct, not to remove it. Clear Purple, Glacier and
  Clear Pink are now clear shells: a faint colour of low saturation on
  the keys, and a bright, whiter glow of the colour under a pressed
  key (light through a clear case). Grape stays a solid deep purple
  shell. Builder choices: the colours (Clear Purple `584078`, glow
  `E0C8FF`; Glacier `386078`, glow `C8F0FF`; Clear Pink `784058`, glow
  `FFC8E0`); the glow is also the `Ripple` ring. At 67 %: Grape
  (39, 5, 63), Clear Purple (32, 23, 44), its glow (82, 73, 93). No
  wire change: the kind is in `pad-lights` only.
- **Sega and Neo Geo colour sets** (owner, round 20: "we forgot to
  add themes for 3 and 6 main buttons (Sega) and Neo Geo"). Builder
  choices: five full sets, codes 29 to 33: `Arcade Four` (Neo Geo),
  `Red Trio` (the first Japanese Mega Drive pad), `Black Six` (the
  black six-button pads), `Violet Six` (the first grey Japanese
  Saturn pad), `Pastels` (the white Japanese Saturn pad). Sega's A B C
  are south, east and R2, X Y Z west, north and R1: the two rows B1
  B2 R2 and B3 B4 R1 of the factory map. The Neo Geo's A B C D are
  west, south, north and east, as the NEOGEO mini's pad. The Saturn's
  L and R are L1 and L2. The black pads get lit buttons (black reads
  as off), and a black body is a dim grey. The colours are a first
  guess for the next round. Details in the
  [M3 plan](m3-plan.md#console-colour-sets).
- **The rumble speed** (owner, round 20 R2 and R3 on 7350c82): the
  blink options look right, "but I was expecting faster speeds for
  both" (rate and depth). The fast effects look right but are too slow
  too ("I was expecting them faster as well"); `fast:ripple` looked
  best, "an earthquake effect". The owner chose a speed setting: a
  profile setting, as the effect speed (0–100), that scales the blink
  rate and the fast effects, with a range past the normal effect
  speed, and a default faster than before. Built (builder choices, for
  the owner to confirm in the next round;
  [§7.1](design/configuration.md#71-schema) "The rumble speed"):
  - The profile's field 15 `rumble_speed`, 0–100, not set: 50. A
    profile field only. The `rumble_leds` shapes do not change.
  - The blink band moves in a straight line with the speed: 4–12
    blinks a second at 0 (round 18's), 7–21 at 50, 10–30 at 100. The
    strength picks inside it for `both` and `rate`; `depth` takes the
    band's middle (8, 14, 20). The default 50 is near the proposal
    "rate 6–20, depth 15".
  - The fast effect's speed is 100 + 1.5 × the rumble speed: 100 at 0
    (round 18's), 175 at the default, 250 (2.5 times) at 100. A fast
    Ripple starts a ring each 250 ms × 100 / that speed: 142 ms at the
    default, 100 ms at 100.
  - The frame time stays 8 ms during a blink or a fast effect: the
    fastest blink (30/s) still has two frames or more in each half,
    and the fastest ring moves 16 mm in a frame, below its width.
  - Flashes of about 3 to 30 a second can trouble photosensitive eyes;
    the docs and padctl's README say so, and a host shows a note next
    to the setting. 30 a second is the top for that reason too.

- **Zen at 10 %** (owner, on 7350c82): at 1 % a key shows one channel
  only and the colours look wrong; at 7 % the yellows change most; from
  about 15 % the colours look right. Zen shows a fixed 10 %, never more
  than the setting. 1 % stays a brightness step.
- **The brightness curve stays** (owner, on 7350c82): at first the
  low steps looked flat (1 % to 15 % the same), and the owner chose
  even ratio steps. After more tests on the S16 the owner found that it
  works: the flat low steps come from the effect and the colours (the
  default idle blue is only 0x41, so it reaches the LED's lowest value
  early), not from the curve. The ratio steps were stopped and not
  built.
- **The LED brightness** (owner, round 18): 10 % is too bright. A
  gamma curve on the brightness, finer steps at the low end (1, 2, 3,
  5, 7, 10, 15, 20, 30, …), and zen as a fixed low level, not a tenth.
  Built (builder choices, for the owner to confirm in the next round;
  [§7.4](design/configuration.md#74-hotkeys-and-the-fn-key) "The
  brightness"):
  - The curve is CIE L*, not gamma 2.2: L* is linear near 0, so the
    low steps still give light (gamma 2.2 gives 0 below about 8 %).
    A table of 101 entries, integer math, in the brightness stage only.
  - The colour channels get no curve: a colour is the LED value at
    100 %.
  - A lit key stays lit: when all channels round to 0, the strongest
    channel shows 1.
  - The steps are 0, 1, 7, 10, 15, 20, 30, 40 … 100. 2, 3 and 5 are
    out: with 8-bit channels they look the same as 1.
  - Zen is a fixed 1 %, never more than the setting.
  - The factory brightness is 67 (37 % of the light: the M1 and M2
    colours). Not a wire change; two golden fixtures change by one
    byte.
- **Rumble blinks** (owner, round 18 R1): the static dim is not the
  idea; rumble blinks the lights, as the turbo blink does. New
  `rumble_leds` options next to `off`, `dim` and `colour` (their codes
  stay): blink off (on and off), blink dim (full and dim in the same
  colours), blink colour (the lights' colours and another colour set or
  one colour), and a fast effect while the rumble lasts (Rainbow,
  Chase, Ripple). The rumble strength changes the blink rate and the
  depth; a setting picks rate, depth or both. The default is **blink
  off**. Built with the split (builder choices, for the owner to
  confirm in round 20; [§7.1](design/configuration.md#71-schema)
  "Rumble blinks"):
  - The codes: `[3, by]` blink off, `[4, by]` blink dim, `[5, by, rgb]`
    blink colour, `[6, by, set]` blink set, `[7, effect]` fast effect;
    `by` is 0 both, 1 rate, 2 depth. The colour and the set are
    required, as in `[2, rgb]`.
  - The rate goes from 4 to 12 blinks a second with the strength; with
    `depth` only, a fixed 8. The depth goes from 96 to 255 of 255; with
    `rate` only, 255. A rumble starts in the other half, so a short one
    shows.
  - Blink dim goes three quarters of the depth: a quarter of the light
    stays at full rumble.
  - A fast effect runs at speed 100 over the lights' colours, with no
    press shown; Ripple then starts a ring each 250 ms from the keys in
    the chase order. `Pressed` and `Static` are refused.
  - While a blink or a fast effect runs, a frame comes each 8 ms.
  - `Dim` is written as `[1]`; unset is blink off. A profile saved with
    `Dim` before (no field) now blinks: the owner's default.
- **The effect and the colours are two choices** (owner, after round
  18's L1–L6). The effect is how the lights move (Pressed, Static,
  Rainbow, Chase, Ripple); the colours are which colours they use
  (Default, a colour set, or a custom preset). Any effect runs with any
  colours: Ripple in Lavender, Chase in Brick. A custom preset becomes
  colours only (a colour per key and a pressed colour): the effect and
  the speed are chosen next to it. Rainbow cycles the colour set's
  colours (the full rainbow with Default). Profiles and the global
  setting get the two as separate fields; old values still decode.
  Built (builder choices, for the owner to confirm in round 20;
  [§7.1](design/configuration.md#71-schema) "As built, the effect and
  the colours"):
  - New fields: profile 13 `led_effect` and 14 `led_colours`; global 15
    and 16 (unset: each profile's own), 17 `effect_fallback` and 18
    `colours_fallback`. The old fields (profile 10, global 11 and 12)
    are read only; their numbers are not used again.
  - The speed is in the effect's value, `[effect, speed]`.
  - `LedEffect` keeps the codes 0–4; the colour sets are a new type,
    `ColourSet`, with their codes of before (16–28).
  - An old colour set (`[0, 16–28]`) reads as `Pressed` with the set,
    not `Static`: the old sets tinted a pressed key, so the look stays.
    (The manager's example said Static + Lavender.)
  - An old preset (`[1, slot]`) reads as the preset's colours with its
    old effect (`Static` at 50 when it has none). That effect has no
    new encoding, so a save writes it back as the old `[1, slot]`.
  - With colours: `Pressed` tints a pressed key (a preset's pressed
    colour first; white with the default colours); `Chase` lights its
    head at the key's brightest colour, the others at a quarter of it;
    `Ripple` lights a key in its pressed colour as the ring passes;
    `Rainbow` cycles the set's colours (the body first), a shell's
    colour and a quarter of it, or a preset's named keys by x.
  - The factory global no longer writes the old fields, so two
    fixtures change; the factory profile and its hash do not.
  - The menu's LEDs page has three rows: effect, colours, brightness.
    A speed row does not fit: padctl and gamepadii set the speed, and
    the menu keeps it. The colour quick functions (`Col-`, `Col+`)
    step the global colours, as `Efx` steps the effect.
- **Ripple's frame time** (round 18 T1, builder): the old ring state
  kept each key's ring for 60 s and computed every ring's radius for
  each key with a software division: about 256 divisions a frame at
  rest. Now at most the newest 8 rings, a ring goes once it has passed
  every key, and one radius per ring a frame. The `Rainbow` blend has
  no division per key either. The target is under 1 ms for every
  effect; round 20 T1 measures it.
- The colour sets (`Four Colours`, `Symbols`) colour a key by the
  logical button it gives in the active profile, not by its place.
- `Rainbow` and `Chase` follow the model's key positions, not the LED
  chain order.
- Rumble as light is a profile field `rumble_leds`: `off`, `dim` (the
  default) or `colour`. No "another effect" option.
- The default rumble colour is a soft teal (`0x40C0B0`), not red:
  saturated red hurts the eyes. Not indigo: it is near the idle blue
  of `Pressed`. A profile can set another colour.
- On the wire (builder, wave 1): profile field 12, `[0]` off, `[1]`
  dim, `[2, rgb]` colour, with the colour required (one encoding for
  each value). ([§7.1](design/configuration.md#71-schema))
- Colour sets inspired by classic consoles (owner): shells (one
  colour, as a case: the translucent GBAs) and full themes (a body and
  button colours). One console can give both (the SNES: a purple shell,
  and the PAL and Japanese face colours). Neutral names. The list is in
  the [M3 plan](m3-plan.md#console-colour-sets).
- Every colour set of the plan's table is in M3 (owner). Each set has
  its own `LedEffect` code from 18 up (16 and 17 stay). The colours are
  a first guess in one table (`pad-lights`, `sets.rs`); a hardware
  round checks them. On the North American SNES, B (south) and A
  (east) are dark purple, X (north) and Y (west) lavender.
- The proposed names `Pocket` and `Cube` are parts of product names:
  the sets are `Dot Matrix` and `Indigo` (builder, wave 1; the owner
  can rename them before gamepadii shows them).
- `Ripple`: the key-to-key distances come from the model once, into a
  table. Proposals 2 (`Static`) and 6 (the Caps Lock mark) are built
  as written.
- The owner accepts five wave 1 choices for now, and decides again
  after round 18: the names `Dot Matrix` and `Indigo`; only `Pressed`
  reacts to a press; `Primary` has no yellow keys; `Static` is the idle
  blue; the Caps Lock mark is on its own key only.
- The polished main screen (part F) waits; the lights come first.
- Wave 2 (builder, parts C to E; the owner can change each): the
  `LedEffectCycle` quick function steps the global LED setting through
  the menu's list ("From profile", then each built-in effect). The
  menu's LEDs entry previews the effect too, not only the brightness.
  While a turbo key is held the lights make a frame each 8 ms (25 ms
  otherwise), so the blink keeps up at 30/s. The Caps Lock mark goes
  only on a key that sends Caps Lock: the default keymap has none, so
  today no key shows it. The old red for rumble is gone; the profile's
  `rumble_leds` decides. ([§6.5](design/architecture.md#65-the-cores-and-the-tasks-pad-rp),
  [M3 plan](m3-plan.md#as-built-wave-2-parts-c-d-and-e))
- padctl writes the LED settings for round 18 (owner): gamepadii's LED
  support can take a long time, so the round does not wait for it.
  padctl gets `get profile`, `set profile` (`leds`, `rumble_leds`),
  `set global` `leds` and `led_fallback`, and `preset list`, `get`,
  `put` and `clear`. A slot number is 0-based, as on the wire; the
  screen shows slot + 1. No wire change.
  (`tools/padctl/README.md`,
  [M3 rounds](m3-rounds.md#round-18-the-lights-run-pad-lights))

## 2026-10-25

**M1**

- Boot keys, held at plug-in: B1 Switch (HORI), B2 XInput, B3 HID
  gamepad, R2 keyboard; nothing held, the profile default (XInput); two
  held, the default. The keys GP2040-CE uses for the same modes.
  ([§7.4](design/configuration.md#74-hotkeys-and-the-fn-key))
- R3 held at plug-in gives the learn mode (button *n* is GPIO *n*, for
  the learn wizard). It is a common key of the COSMOX board and outside
  the keys GP2040-CE reads at boot.
- The S16 keys are `measured` by the learn wizard; the positions stay
  the drawn ones, which are right on the OLED (the wizard's 12 mm grid
  is too coarse).
- M2 (2026-10-26): the theme is a global setting, set from gamepadii (and
  the OLED menu in M4); no quick function by default, a user can assign
  one. Changes on the pad stay in RAM until the save
  key; an unsaved icon (not text) shows it. ([M2 plan](m2-plan.md))
- GP2040-CE import (2026-10-26, owner in the gamepadii session): a
  protobuf decoder for raw `picotool save` dumps goes in gamepadii's
  `gp2040` backend, behind a feature, never in the firmware. Our flash
  tool refuses, or warns, until gamepadii has a backup it can import.
  ([§8.10](design/control-channel.md))
- USB IDs (owner, 2026-10-26): XInput and the console identities
  borrow; HID, keyboard, learn and config keep the test PIDs, and we ask
  pid.codes when public (their decision). A pad is recognised by its
  vendor interface signature and `Hello`, not by its ID.
  ([§8.6](design/control-channel.md), [§8.11](design/control-channel.md))
- A profile can have an input mode, read only at plug-in (boot key, then
  the starting profile's mode, then the global default). A different
  mode is pending, shown by an icon, and "apply now" in the system layer
  re-enumerates. (2026-10-26, [§7.4](design/configuration.md))
- A small OLED menu in M2 (2026-10-26): theme, default input mode, LEDs
  (Left/Right the effect, Up/Down the brightness), BOOTSEL, each with
  the picker line. The rest of the menu
  stays in M4. ([M2 plan](m2-plan.md))
- LED themes (2026-10-26): per profile ("From profile", the default in the
  LED menu entry), built-in effects and console-inspired presets in the
  firmware, custom presets from gamepadii (a colour per key), brightness
  global. Effects in M3, including a ripple that spreads from a pressed
  key by distance. The schema fields come in M2. Preset names avoid
  trademarks. ([roadmap](roadmap.md))
- A profile switch with unsaved changes asks on the OLED first: A2
  saves, the same switch again discards. No automatic save, no silent
  loss. (2026-10-26, [M2 plan](m2-plan.md) part E)
- Deleting a custom LED preset that a profile or the global setting
  still uses is refused (216). gamepadii can offer to reset those users
  first. (owner, 2026-10-26, [§8.10](design/control-channel.md))
- OLED icons (2026-10-26): the menu has an icon per entry. Theme: a
  display (Cozette U+F108); default input mode: our gamepad; LEDs: our
  sun; BOOTSEL: a chip (Cozette U+F2DB). Status: unsaved is a
  hand-drawn floppy, mode pending an hourglass (Cozette U+F254).
  Cozette is MIT.
- The system layer's fixed keys (owner, 2026-10-26, changed from §7.4's
  first table): Start confirms and opens (the menu, an entry, keep a
  choice, hold 2 s for BOOTSEL); Home exits the layer from any page;
  Back goes back one level; Capture saves.
- The Fn entry points (owner, 2026-10-26, after round 8, renamed the
  same day): Fn held 3 s or Fn + Home opens the main menu; Fn + Start
  the quick settings layer (LEDs, SOCD, D-pad, mode: what helps while
  gaming); Fn + Select the user layer (customizable: the owner picks a
  function per key); Fn + Capture the profiles layer. Fn
  with any other key toggles turbo on that key (the GP2040-CE habit;
  owner, the same day), in place of the shift layer as the default.
  The turbo engine moves into M2 for this. The four special keys
  (Start, Select, Home, Capture) are only for the menu and the layers,
  never turbo. A Turbo tap alone: see the zen mode below. The
  default rate follows the fork's default (10 presses per second), a
  setting in the main menu.
- A Turbo tap alone cycles a zen mode (owner, 2026-10-26): zen (a
  minimal OLED, the LEDs at 10 %), then off (the OLED and the LEDs
  off), then back to normal. The state is not saved (a plug-in starts
  normal); zen shows only the profile name and the mode icon (no pixel
  shift: the owner sees no burn-in risk on this panel); Turbo + a
  special key still opens its layer from any zen state. A tap is
  Turbo pressed and released within about 300 ms with no other key.
- A change from the PC shows on the pad (owner, 2026-10-27): a
  control-channel request that changed something (a write applied, a
  save, a revert, a profile switch, a mode set, a rename or a clear)
  shows a 1.5 s banner, `PC` / `saved` and so on, in every state: in
  zen over the zen screen, in off the panel lit for the banner and off
  again (the LEDs stay off). The zen state does not change. The reads
  show nothing. ([§7.4](design/configuration.md), round 16)
- The Theme page's unset Bar and Sidebar value (the theme's own choice)
  reads `Auto`, not `Theme` (owner, 2026-10-27).
  ([§6.8.3](design/screen.md))
- **Xbox and XInput++** (owner, 2026-10-27; replaces the "Xbox mode, to
  build when needed" of 2026-10-26). Windows refused the XInput identity
  with the channel's fifth interface: xusb22 matches 045e:028e itself,
  takes the whole device despite the MS OS 2.0 CCGP feature, and fails
  (Code 10). So:
  - *Xbox* (today's XInput mode, the default): 045e:028e with the four
    interfaces of a real 360 pad only, as in M0. Works on Windows,
    Linux (xpad), Steam and adapters. The channel stays on EP0, so
    padctl and gamepadii work on Linux; on Windows they need HID mode.
    The pad's label changes from XInput to Xbox with XInput++.
  - *XInput++* (M4, Windows): our own pid.codes ID, a composite device
    (class 0), the gamepad interface with the `XUSB10` compatible ID so
    Windows loads xusb22 on interface 0 alone, and the channel with
    WinUSB. Linux's xpad matches by vendor, so it would not bind there:
    a Windows mode. Needs a Windows round.
  A real 360 console still needs authentication, which the pad cannot
  give.
- 8BitDo pads are out of scope: closed firmware. Pill-shaped keys come
  with the Haute42 Emotion-17 in M4. ([roadmap](roadmap.md))
- The default SOCD is **last wins** (the screen shows `SOCD:L`).
- The HORI identity works on the Switch 1 and the Switch 2 (round 4).
  The Switch 2 Pro identity stays in M4 because the owner wants its
  extras (the C button, GL/GR, wake, the Pro prompts), not as a fallback.
  ([roadmap](roadmap.md))

**M0 closed**

- Embassy: **go**. embassy-rp and embassy-usb carry the firmware: the S16
  works as XInput on Linux and Windows; key edge → host took the report
  is a mean of about 0.7 ms (injected presses 0.6 ms); one input pass is
  about 6 µs; 32 KB of flash and 12 KB of RAM.
  ([M0 results](spike-m0.md#results-2026-10-25-the-s16-on-linux-xpad))
- The XInput default keeps all four interfaces of a wired Xbox 360 pad.
  The smaller sets (gamepad only; gamepad and security) work on Windows,
  and the second on Linux too, but Steam and games are not tested with
  them, and the four interfaces cost nothing. They stay build options
  (`xinput-if0`, `xinput-if01`). ([descriptor test](spike-m0.md#the-xinput-descriptor-test))

**Process**

- The screen comes earlier: an OLED smoke test in M0, a basic status
  screen in M1, the system layer (§7.4) with its OLED labels in M2, the
  polished main screen in M3, the full OLED menu in M4.
  ([roadmap](roadmap.md))
- Reports go out on change: the input loop scans each 50 µs, arms a
  report when the state changes, and never waits for the host. Key edge
  → taken on the S16: 0–1.1 ms (was a mean of 3.8 ms).
  ([§9.6](design/hard-parts.md#96-measuring-input-latency),
  [M0 results](spike-m0.md#results-2026-10-25-the-s16-on-linux-xpad))
- Input latency is measured: synthetic tests now (self-timing, injected
  presses, usbmon report rate and jitter); an external tester on a spare
  Pico before a public announcement. Eager debounce; sample late in the
  USB frame if it measures better.
  ([§9.6](design/hard-parts.md#96-measuring-input-latency))
- Working model: the main session manages; subagent builders work in
  local worktrees; everything is local, no GitHub. Tests: host tests,
  a virtual USB pad on Linux, and hardware rounds by the owner with
  `tools/hwtest`. ([How we work](process.md))
- Priorities: PC and Nintendo Switch 1 and 2 first. PlayStation, Xbox,
  authentication and the host port are parked: no work until there is a
  console to test on. The design keeps room for them.
  ([§5](design/platforms.md))
- Wireless (Bluetooth, 2.4 GHz) is parked. If it comes back, the first
  target is a Pico W style board (CYW43439). Identities stay free of any
  transport. ([§5.1](design/platforms.md#51-wireless-parked))
- An identity must work on its host; it does not need to copy GP2040-CE.
  XInput uses the smallest descriptors that pass on Windows, Linux and
  Steam (M0 kept the four interfaces for now, see "M0 closed").
  ([§5](design/platforms.md))
- The Switch (HORI) identity moves into M1, with a test on the Switch 1
  and the Switch 2. The Switch 2 Pro identity comes in M4 only if HORI is
  not enough. ([roadmap](roadmap.md))
- The GP2040-CE fork is frozen at control channel 1.16; new features only
  when essential. ([fork assessment](fork-assessment.md))
- GP2040-CE is a reference that we read with skepticism. We design our own
  architecture for the same goals.
- gamepadii is a sister project. The two projects agree on changes in a
  joint session. Public gamepadii text does not name this project.
- Tool scope: the tools in this repository flash the right UF2, give
  essential diagnostics, and bring a pad back to a working state. The
  user experience (profiles, import, model choice) is gamepadii's.
- Rust 1.99 everywhere: the toolchain is pinned, every crate declares
  `rust-version = "1.99"`, and gamepadii uses the same version. The two
  projects raise it together. ([§10.8](design/rust-stack.md#108-tooling-and-tests))

**Boards and models** ([§6.7](design/boards-and-models.md))

- Three layers: board (the PCB, one UF2), model (the case, stored as
  `model_id`), profile (key → action).
- Model files have key IDs, positions in mm, a face (top, front, side),
  printed labels per platform (which can be empty), and
  `source: measured | unverified`.
- The model data and the learn wizard (a TUI) are in this repository. The
  learn identity (HID button *n* = GPIO *n*) lets the wizard work in M1.
- A new pad starts with the model unset. A press on a key that the model
  does not have flags the model as wrong. Until the model is confirmed,
  the BOOTSEL and configuration combos use only the keys that all models
  of the board have.
- Scope: the COSMOX family. The S16 is the only `measured` model; the
  others are `unverified`. HauteBox Zero/One are out of scope.

**The screen** ([§6.8](design/screen.md))

- Main screen: the profile alone on top; the key map on the left and a
  status sidebar (mode, SOCD, D-pad, LEDs) on the right; a short input
  history at the bottom, with arrows and the printed labels, keys held
  together joined with `+`. Numpad notation maybe later, as an option.

**Configuration** ([§7](design/configuration.md))

- The Fn key (the turbo key on the S16) is tap-hold: Fn + Start (the
  keys at the two ends of the top row) or a long hold (5 s default,
  adjustable) opens the global system layer; a short hold with
  other keys is the per-profile shift layer; a tap is assignable (turbo
  by default). Profiles cannot change the system layer.
- The system layer: the function keys have fixed actions (proposal:
  Start closes, Back goes back, Guide/PS opens the menu, Capture/Touchpad
  saves to flash); the large keys are global quick functions (favorite
  profiles, LED colour and brightness, SOCD, D-pad mode). The host sees a
  neutral report while the layer is open.
  ([§7.4](design/configuration.md#74-hotkeys-and-the-fn-key))
- Default quick functions: favorites 1–4 on the right top row; LED
  colour and brightness on the right bottom row; input mode picker,
  SOCD (cycle), D-pad mode (cycle), LEDs on/off and LED effect on the
  left hand. Only keys that the S13 also has. A mode change uses a
  picker, lasts one boot, and the save key makes it the default.
  ([§7.4](design/configuration.md#74-hotkeys-and-the-fn-key))
- Up to 16 profile slots on the pad; the cycle hotkey uses only the
  enabled ones; the RAM-only game slot is extra.
- CBOR with `minicbor` for the flash records and the channel messages.
- No GP2040-CE import. Profiles move through the gamepadii library
  (`gamepadii library pull`); global settings are set again.
- The firmware does not keep the old GP2040-CE config. It formats that
  flash range at the first boot. The user backs up before the first
  flash.

**Control channel** ([§8](design/control-channel.md))

- USB IDs: pid.codes test PIDs `1209:0001`–`0004` (HID, keyboard,
  learn, config) while the project is private; our own PIDs when it goes
  public. ([§8.6](design/control-channel.md#86-usb-ids))
- The EP0 channel is the main transport, in every mode. A bulk config
  identity comes in M4.
- The setup packet and HELLO keep the shape of the fork's v1, so one
  probe finds both firmwares.
- Direct reads (Hello, Status, Events, InputState) take one IN transfer.
  Writes and slow work use submit-then-collect, with safe retries by seq.
- CBOR with a CDDL spec (RFC 8610) in `pad-proto`, checked in CI against
  golden fixtures, so clients in other languages are possible.
- Capabilities are a CBOR set. Logical buttons use the Linux gamepad
  names (`south`, `east`, …).
- `ListProfiles` returns a hash for each profile, computed by the pad;
  gamepadii stores it and does not compute its own.
- `InputState` resyncs after lost events. Input events carry the key ID
  and the logical result.
- Version guardrails: the firmware describes itself and validates every
  write; gamepadii selects the backend, gates features, and keeps a
  minimal deny list of bad releases by `build_id`.
  ([§8.7](design/control-channel.md#87-version-guardrails-who-does-what))

## 2026-10-18

- Continue the GP2040-CE fork for what gamepadii needs; start this
  firmware in parallel. ([fork assessment](fork-assessment.md))
- Console authentication is low priority; it is the last milestone (M6).
  ([§5](design/platforms.md))
- The roadmap: milestones M0 to M6, each with an exit test on hardware.
  ([roadmap](roadmap.md))
- embassy-rp and embassy-usb for the draft, to confirm in M0.
  ([§10](design/rust-stack.md))
- **Versions are year.week.fix** (owner, 2026-10-27), from the pre-release
  phase on: `2026.44` is the release of ISO week 44 of 2026, and
  `2026.44.1` its first hotfix. The week has no leading zero (`2026.5`),
  as semver needs. Cargo needs three numbers, so the crates carry
  `2026.44.0` for `2026.44`; the tag and the Info page show `2026.44`.
  Take the year and the week from the ISO week (`date +%G.%V`): at the
  turn of the year they differ from the calendar year (2027-01-01 is in
  `2026.53`).
