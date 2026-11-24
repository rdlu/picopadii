# The control channel, version 2: a reference

This page is a summary for a host author. The authority is the code of
this crate, `padii-proto.cddl` and the golden fixtures in
`tests/fixtures/`. Where this page and the code disagree, the code is
correct. The test `tests/protocol_doc.rs` checks the tables of this page
against the code. The config sections are in padii-config's `FIELDS.md`.

## Constants

| Name | Value | Meaning |
|---|---|---|
| `MAJOR` | `2` | The protocol's major version. The vendor interface's protocol byte is the same. |
| `MINOR` | `2` | Goes up by one at a release with wire changes (2026-11-13; minor 1 is release 2026.46, minor 2 is release 2026.48). A host uses the capabilities, not the minor. |
| `HELLO_MAGIC` | `0x50414450` | `PADP` in ASCII, field 0 of the Hello reply. |
| `HEADER_LEN` | `8` | The frame header. |
| `MAX_FRAME_LEN` | `512` | The longest frame, header included, on both transports. |
| `HOST_READ_LEN` | `576` | The length of a host's read on the interrupt IN endpoint. |
| `CHUNK_LEN` | `448` | The most section bytes in one `Put` or one `SectionData`. |
| `PACKET_LEN` | `64` | The interrupt endpoints' packet size (interval 1 ms). |
| `MAX_EVENTS` | `16` | The most events in one `EventBatch`. |
| `MAX_IGNORED` | `8` | The most paths in `Done.ignored`. |
| `MAX_CAPS` | `64` | The most capabilities in the Hello reply. |

## Transports

| Transport | Where | Requests | Replies |
|---|---|---|---|
| EP0 | Every identity but learn | Vendor control requests (below) | The IN data stage. A slow request answers `Pending` until it is done. |
| The vendor interface | The `hid` and `keyboard` identities only | One frame on the interrupt OUT endpoint (`0x07`) | One frame on the interrupt IN endpoint (`0x87`). Events are pushed there too, after a `Hello` on that interface. |

On the interrupt endpoints a frame is a set of 64-byte packets. A short
packet ends the frame. A frame whose length is a multiple of 64 ends
with a zero-length packet. A host reads `HOST_READ_LEN` bytes at a time,
so one read is one frame. A host ignores an empty read.

## Framing

A frame is an 8-byte header, then one CBOR message `[id, body]`. All
header fields are little-endian. The frame has no CRC of its own: USB
checks each packet.

| Offset | Field | Type | Meaning |
|---|---|---|---|
| 0 | `token` | `u32` | The client's token from `Hello`. 0 in a direct read, its reply and an event push. |
| 4 | `seq` | `u16` | The request's number. The reply has the same number. Never 0 in a submitted request. |
| 6 | `flags` | `u16` | The flags below. |

| Flag | Name | Meaning |
|---|---|---|
| `1` | `FLAG_REPLY` | The frame comes from the pad. |
| `2` | `FLAG_PENDING` | The work is not done. The frame has no message. EP0 only. |
| `4` | `FLAG_EVENT` | An `EventBatch` that the pad pushed. Token 0, seq 0. |

The pad refuses a request with any other flag bit, or with the reply
bit, with `106`. A reply's header has the token and the seq of its
request (`Header::answers`). A host takes a reply only when both agree.

The body is a CBOR map keyed by field index. A reply has the ID of its
request, or 0 for an `Error`. Bytes after the message make `100`.

## EP0 requests

`bRequest` is `0x70`. `bmRequestType` is `0xC0` (IN) or `0x40` (OUT).
`wLength` is 512 or more for an IN request. The pad stalls a request
that is not the channel's.

| `wIndex` | Direction | `wValue` | What |
|---|---|---|---|
| `0x7001` | IN | the host's nonce | `Hello` |
| `0x7002` | IN | 0 | `Status` |
| `0x7003` | IN | the first slot | `ListProfiles` |
| `0x7004` | IN | `since` seq | `Events` |
| `0x7005` | IN | 0 | `InputState` |
| `0x7014` | IN | the first slot | `ListLedPresets` |
| `0x7015` | IN | the kind, the first entry × 256 | `ListChoices` |
| `0x7020` | OUT | 0 | Submit: one request frame |
| `0x7021` | IN | seq | Collect: the reply frame, or a Pending frame |

A direct read is answered at once from RAM. Its reply has token 0 and
seq 0. A submitted request is done later. The host collects its reply
with Collect until the frame is not Pending. While the EP0 inbox holds a
request, a second Submit stalls, and `Status.last_result` is `300`.

## Session and safe retries

- **Hello.** Each `Hello` starts a new client and gives it a token. A
  token is never 0, and the pad never gives the same token twice in one
  USB session. Every token stays valid until a bus reset or a new
  configuration. The nonce comes back in the reply, so the host knows
  that the reply is its own.
- **What needs what.** `Hello` and `Status` need nothing. The other
  direct reads need a `Hello` first (else `101`), but no token. A
  submitted request needs a valid token (else `101` or `102`) and a seq
  other than 0 (else `109`).
- **Seq.** A host starts its seq at a random value. It never uses 0, and
  65535 wraps to 1 (`session::Seq`).
- **The reply cache.** The pad keeps the last reply of each of 2 clients
  (`session::CLIENTS`). The cache key is the token, the seq and the
  CRC-32 of the whole request frame. The same key again is a retry: the
  pad sends the cached reply and does not do the work again. So a host
  that timed out sends the same bytes with the same seq again.
- **One request at a time.** A new request while another is in work
  gets `300 Busy`.
- **Eviction.** A new client takes a free slot or the least recently
  used slot with no request in work. The pad keeps a marker for the
  last 4 evicted replies (`session::EVICTED`). A Collect or a retry of
  an evicted request gets `306`: the result is unknown, so read
  `Status` and the section. `103` means that the pad has no request
  with that seq.
- **Collect on EP0** has the seq only. When two clients use the same
  seq, the pad sends the most recently used one's reply. A host that
  gets another token's frame submits its request again (a retry) and
  collects again.

## Messages

Kind `direct`: a direct read, on EP0 or on the vendor interface.
Kind `submit`: on EP0 a Submit and a Collect; on the vendor interface
one frame each way. The Confirm column names the field that takes the
token of the error in brackets.

| ID | Request | Reply | Kind | Confirm |
|---|---|---|---|---|
| 1 | `Hello { nonce }` | `HelloReply` | direct | |
| 2 | `Status {}` | `StatusReply` | direct | |
| 3 | `ListProfiles { first }` | `ProfileList { entries: [ProfileEntry], next }` | direct | |
| 4 | `Events { since }` | `EventBatch { events: [{ seq, time_us, kind }], next, more }` | direct | |
| 5 | `InputState {}` | `InputStateReply { keys, buttons, dpad, event_seq }` | direct | |
| 6 | `GetSection { section, offset }` | `SectionData { section, offset, total, bytes, crc, config_gen }` | submit | |
| 7 | `Begin { expect_config_gen }` | `Done` | submit | |
| 8 | `Put { section, offset, bytes }` | `Done` | submit | |
| 9 | `Apply { len, crc }` | `Done` | submit | |
| 10 | `Save { force }` | `Done` | submit | `force` (302) |
| 11 | `Revert {}` | `Done` | submit | |
| 12 | `ClearProfile { slot }` | `Done` | submit | |
| 13 | `SetProfileMeta { slot, name, enabled }` | `Done` | submit | |
| 14 | `SetProfile { slot, persist, confirm }` | `Done` | submit | `confirm` (307) |
| 15 | `ClearGameSlot {}` | `Done` | submit | |
| 16 | `SetMode { mode, one_boot }` | `Done` | submit | |
| 17 | `Restart { into }` | `Done` | submit | |
| 18 | `FactoryReset { confirm_token }` | `Done` | submit | `confirm_token` (305) |
| 19 | `ClearLedPreset { slot }` | `Done` | submit | |
| 20 | `ListLedPresets { first }` | `LedPresetList { entries: [{ slot, name, hash }], next }` | direct | |
| 21 | `ListChoices { kind, first }` | `ChoiceList { kind, total, entries: [{ code, name, params, rgb, colour, key }], next }` | direct | |
| 22 | `PutSecret { kind, bytes }` | `Done` | submit | |
| 23 | `EraseSecret { kind }` | `Done` | submit | |
| 24 | `SecretStatus { kind }` | `SecretStatusReply` | submit | |
| 25 | `HostPort {}` | `HostPortReply` | submit | |
| 26 | `HostSend { bytes }` | `HostSendReply` | submit | |
| 27 | `HostControl { request_type, request, value, index, length, data }` | `HostControlReply` | submit | |
| 28 | `HostSwitch { rumble, auto }` | `HostSwitchReply` | submit | |
| 29 | `GetCapture { offset }` | `CaptureData` | submit | |
| 30 | `ClearCapture {}` | `Done` | submit | |
| 31 | `ArmCapture {}` | `Done` | submit | |
| 32 | `ListVariants { first }` | `VariantList { entries: [[id, len, hash]], next, storage }` | submit | |
| 33 | `SelectVariant { id }` | `Done` | submit | |
| 34 | `RelayDelay { reset }` | `RelayDelayReply` | submit | |

Notes on the requests:

- **The transaction.** `Begin` fails with `301` when `config_gen` is
  not `expect_config_gen` (an optimistic lock). Each `Put` must start
  where the staged bytes of its section end (else `210`). `Apply` checks
  the length and the CRC-32 of all `Put` bytes in the order the pad took
  them (`209`, `208`), decodes and validates each section, and makes
  them live in RAM. A failed `Apply` changes nothing and ends the
  transaction. Only `Save` writes the flash; it never writes the game
  slot. `Revert` reloads the RAM config from the flash.
- **The game slot's lifetime.** RAM only. A profile switch, `Revert`,
  `ClearGameSlot`, a change on the pad, BOOTSEL or a plug-out clears
  it. A restart into another mode keeps it, active as before, unless an
  LED preset that it names is gone after the restart. Its `mode` field
  starts no restart.
- **`SetProfile`.** `persist` also sets the global `default_profile` in
  RAM. A switch away from unsaved changes fails with `307`.
- **`SetMode`.** Without `one_boot`, it sets the global `default_mode`
  in RAM. Learn mode is refused (`200`) unless `one_boot` is true.
- **`Restart { into }`.** `0` the pad, `1` the config identity (`500`
  for now), `2` BOOTSEL. The pad restarts after the host collected the
  reply, or after 100 ms. It takes no confirm token.
- **`ClearProfile`** of the active slot fails with `200`.
  **`ClearLedPreset`** fails with `216` while a field names the slot.
- **`ListChoices { kind, first }`** (2026-10-29): the pad describes its
  choices, so a host builds its menus from the pad and a new choice is
  a firmware change only. `kind` is an open code: `0` the rumble
  effects (profile field 16, part 0), `1` the rumble colours (part 1).
  Each entry has the `code` that the field takes and the `name` to
  show. Kind 0 adds `params` (bit flags: `1` the effect uses the
  colour, `2` `blink_by`, `4` the rumble speed) and `colour` (the
  effect's own solid-colour code, when it has one; an effect with the
  colour flag and no own colour also has "no colour" as a choice). Kind
  1 adds `rgb`. Every entry has a `key`: a stable kebab-case string
  (`blink-dim`, `glacier-melt`, `teal`) that a host keeps in its files;
  it never changes once it is out, and the `name` can. At most 8
  entries in a reply; `next` is the first entry not sent. A kind that the pad does not have gives `total` 0 and
  no entries, not an error. Later kinds (the LED effects, the colour
  sets) take new codes.
- **The secrets** (2026-11-04, capability `Secrets`): the data that
  a local signer needs to answer a console (console authentication
  §4.4). The user loads it from a file of their own; no firmware image
  has it. `PutSecret` writes it to the flash at once (no `Save`). It is
  not in the config: no section, no `GetSection`, no config backup, no
  `config_gen` and no unsaved mark. A firmware flash keeps it; a
  `FactoryReset` erases it. **Write only:** no request sends the bytes
  back. `SecretStatus` gives the CRC-32 of the stored bytes, so a host
  can compare it with its file. The signer takes a new or erased secret
  at the next boot. `PutSecret` of a kind that the pad does not know
  fails with `207`, of a wrong length with `209`. `EraseSecret` of a
  secret that the pad does not have is not an error. A build without a
  signer does not list the capability and answers `500`.
- **The host port** (2026-11-06, capability `HostPort`): what the
  pad saw on its USB host port since the boot. Read only. The device
  fields are of the last device that was attached: they stay after a
  detach, until the next attach. A build without the host port does not
  list the capability and answers `500`. Since 2026-11-07 (fields 17 to
  23) it also has the retries of an enumeration, the input reports that
  the pad reads from the device, and the longest delay of the tasks on
  the host port's core.
- **The send** (2026-11-07, capability `HostSend`): `HostSend` sends
  the host's bytes (at most 64) to the device on the host port. The pad
  sends them as one interrupt OUT transaction on `out_endpoint`: the
  first interrupt OUT endpoint of the interface whose reports the pad
  reads. The pad does not look at the bytes. It tries again after each
  NAK, at the endpoint's `bInterval`, for about 100 ms; then the result
  is `nak-timeout`. The reply comes when the send ends. Since 2026-11-07
  (the long-packet fix) the reply counts the NAKs, the tries with no
  answer and the bad handshakes apart (fields 3 to 5), and the last
  try's answer picks the result: `nak-timeout`, `no-answer` or
  `bad-handshake`. A build with the
  host port lists the capability; a build without it answers `500`. The
  record (fields 24 to 28) has the endpoint, the time of the last report,
  and a log of the last 8 events: attach, enumerated, detach, the first
  report, and each send, each with its time in ms since the boot.
- **The control transfer** (2026-11-07, capability `HostControl`):
  `HostControl` sends one control transfer to the device on the host
  port, on EP0: the host's SETUP fields and, for an OUT data stage, at
  most 64 bytes. An IN reads at most 255 bytes. The pad does not look at
  the request. The host task runs it between two polls, as a send; a
  stage that the device NAKs is polled again after a frame, until 500 ms
  (50 ms with no data stage). The reply comes when the transfer ends,
  with the IN data. The record's log has each transfer that went on the
  bus, with its time, its result and its `wValue`.
- **The Switch host** (2026-11-07, capability `HostSwitch`): after the
  enumeration of a Switch Pro device (`057e:2009`), the pad runs the
  Switch handshake by itself and decodes the controller's full reports
  (`HostSwitchReply`). `HostSwitch` reads that record. With `rumble` (8
  bytes, as in a report `0x10`) the pad sends that rumble to the
  controller while it streams: each 50 ms while it is not neutral, once
  when it is neutral. With `auto` it turns the automatic handshake on or
  off (on at the boot); off stops a handshake that runs, and the polls go
  on for `HostSend` and `HostControl` by hand. The reply comes at once.
  Since 2026-11-08 the reply also has the relay's part (`relay`).
- **The capture log** (2026-11-11, capability `Capture`): what a USB
  host did to the pad's device side, from the boot on, when the user
  armed a capture at plug-in. The pad keeps the log on its flash, so it
  stays after a power cut. `GetCapture` reads it in parts of at most
  `CHUNK_LEN` bytes from `offset`; `total` is the log's length, 0 when
  the pad has no log. `offset` past `total` is `210`. A host joins the
  parts and checks the whole log (its magic, version and CRC-32,
  padii-proto's `capture::Capture::parse`); the format is in padii-proto's
  `capture.rs`. A new capture overwrites the log. `ClearCapture` erases
  it and the arm marker (a flash write, about 0.4 s); `GetCapture` then
  gives `total` 0.
- **The arm marker** (2026-11-11, capability `CaptureArm`):
  `ArmCapture` writes a marker to the last flash page of the capture
  area. At the next plug-in the pad records a capture in the mode of
  that boot (not in learn mode, not after a restart or a crash), and
  the arming erases the marker. `CaptureData.armed` is true while the
  marker is on the flash. The last log stays readable until then, but
  a log that reaches the marker's page (a log of a firmware before
  2026-11-11) is erased by the arm.
  While the capture of this boot records (and while its save runs),
  `total` is 0 and `CaptureData.recording` gives its entries so far.
  The pad saves it about 30 s after the host configures it.
  The config, `Save` and `FactoryReset` do not touch the log.
- **The capture proxy's log** (2026-11-11, stage 2): the host-port
  build, a Switch Pro boot with `added` at relay and an armed capture.
  The log then also has the entries of the pad's host port: bit 7 of
  an entry's kind (`capture::HOST_PORT`), and header byte 6, bit 1
  (`capture::FLAG_PROXY`). The version stays 1: a log with no host
  port entries is as before. `capture::Entry` has a field `side`.
- **The game screen's sections** (2026-11-06, capability
  `GameScreen`): the labels, the icons and the zen logo, and the splash
  of each slot and of the game slot (padii-config's `FIELDS.md`, "Game
  screen"). They are not config records. `Apply` writes a stored
  slot's to the flash at once (one sector erase and up to 10 page
  programs for each slot, about 50 ms), outside `Save` and `Revert`.
  They never make the config unsaved. The game slot's stay in RAM: a
  clear of the game slot, a restart or a plug-out loses them. An empty
  section clears its part: a `Put` of 0 bytes. A slot must hold a
  profile after the `Apply` (else `212`); the game slot must be set
  (else `212`). `Apply` checks the labels with padii-screen's
  `check_labels`: `200` with the error's name in the text and the
  action's path (`labels[3].actions[5]`). A `labels` or `screen` that
  does not decode is `213`; a splash that is not 0 or 1024 bytes is
  `209`; an image of the wrong length is `200` (`screen[3].icon_10`). A
  label font that the pad does not know is `207`. The `Save` of a
  cleared slot also clears its images; a factory reset erases them. A
  profile write never changes them.
- **The macros** (2026-11-10, capability `Macros`, decision
  2026-11-10): the macros of each slot (`[0x70, n]`) and of the game
  slot (`[0x71]`), padii-config's `MacrosRecord` (`FIELDS.md`, "Macros").
  They are config sections, not images: a stored slot's wait in RAM
  until `Save` writes them, and `Revert` drops them, as a profile's
  content. They make the slot unsaved (`unsaved_profiles`). A switch to
  another slot does not drop them. The game slot's stay in RAM: a clear
  of the game slot, a restart or a plug-out loses them, and a write of
  the game slot's profile clears them unless the same transaction
  writes them. An empty section (a `Put` of 0 bytes) or one with no
  macro removes them. A slot must hold a profile after the `Apply`
  (else `212`); the game slot must be set (else `212`). `ClearProfile`
  also removes the slot's macros. `Apply` checks each macro: a macro
  with no step is `200`, an unknown `again` code or input bit is `207`,
  a hold of 0 is `203`; the path names the macro or the step
  (`macros[3][2].steps[5]`). A section that does not decode is `213`;
  one over 512 bytes is `209`. The pad keeps the canonical encoding of
  what it decoded, so a `GetSection` may differ from the bytes written
  (no `null`s at the end of the list). Not the EP0 request `0x70`: that
  is a control transfer's `bRequest`, this a section code in a frame.
  Tournament mode (M9, not built) will turn the macros off: a macro key
  does nothing, and a macro that plays stops.
- **The variants** (2026-11-11, capability `Variants`, configuration
  §7.1.2): a variant is a named list of up to 16 macros with an ID
  (0–255) that the host gives: section `[0x72, id]`, padii-config's
  `VariantRecord` (`FIELDS.md`, "Variant"). It is not a config section.
  `Apply` saves it at once in the variants' flash area (128 KB, about
  124 KB of records), outside `Save` and `Revert`; it never makes the
  config unsaved. An empty section (a `Put` of 0 bytes) deletes the
  variant; the delete of a variant that the pad does not have is no
  error. A `GetSection` of a variant that is not there gives `total` 0.
  `Apply` checks each variant: no name is `200`, a name or a short name
  that is too long is `204`, a macro or a step as for the macros
  section, with the path `variant[7][2].steps[5]`. One that does not
  decode is `213`; one over 1024 bytes is `209`. The pad keeps the
  canonical encoding of what it decoded. One `Apply` can hold a profile
  and its variants (the staging buffer is 4096 bytes); the variants go
  to the flash first, then the config sections go live. A full area is
  `400`; the variants before it in the `Apply` are saved.
  A profile names the variants that it can use (its field 18) and its
  favourites (field 19). A profile can name a variant that is not on
  the pad, and a variant can be deleted while a profile names it: that
  variant gives no macros.
- **`ListVariants { first }`** (2026-11-11): the variants on the pad from
  the ID `first` on, in ID order, at most 32 in a reply; `next` is the ID
  to ask from for the rest. Each entry is `[id, len, hash]`: the length
  and the CRC-32 of the section bytes as the pad keeps them, so a host
  compares them with its library and reads no bytes. `storage` is the
  area's use (`variant-use`, below). The first list after a boot can
  take longer: the pad reads each variant once for its hash.
- **`SelectVariant { id }`** (2026-11-11): picks the active variant of
  the running profile (the game slot's, when it is set), in RAM: no
  flash write. `id` must be in the profile's `variants` list (else
  `200`); not set: no variant. A profile switch, a new game slot,
  `Revert` and a plug-in start with the profile's default variant: the
  first of its list. `Status` fields 19 and 20 show the pick.
- **The relay's delays** (2026-11-12, capability `RelayDelay`): a
  build with the host port times each copy that the relay sends, from
  the arrival of the controller's report on the host port. `to_endpoint`
  ends when the device side gives the copy to its IN endpoint;
  `to_host` ends when the host took it (the pad sees that at its next
  input pass, at most one pass late). `reset` starts both again before
  the reply; the reply then has the counts before the reset. A pad with
  no relay running answers with zero counts. Latest wins (2026-11-12):
  a newer copy takes the place of a copy that waits on the IN endpoint;
  `replaced` counts them.
- **Hashes.** A profile's hash is padii-config's `Profile::content_hash`.
  A preset's hash, an image section's hash, a macros section's hash and
  a variant's hash are the CRC-32 of the section bytes. A host stores the pad's hash and never computes one
  for a profile.

**Sections** (`SectionRef`, `[code]` or `[code, slot]`, slot 0–15):
`[0]` global, `[1, n]` slot meta, `[2, n]` slot content, `[3]` game
slot (RAM only), `[4]` model data (read only), `[5]` model ID, `[6, n]`
custom LED preset; the game screen's (2026-11-06) `[0x40, n]` labels,
`[0x41]` the game slot's labels, `[0x50, n]` the icons and zen logo,
`[0x51]` the game slot's, `[0x60, n]` the splash, `[0x61]` the game
slot's; the macros (2026-11-10) `[0x70, n]`, `[0x71]` the game slot's;
the variants (2026-11-11) `[0x72, id]`, `id` 0–255.
An empty slot reads with `total` 0. A host joins the
parts of a `GetSection` with `SectionReader`: the same `total`, `crc`
and `config_gen` in each part, else start again from offset 0.

## HelloReply

| Index | Field | Type | Meaning |
|---|---|---|---|
| 0 | `magic` | `u32` | `HELLO_MAGIC`. Indexes 0–3 are the same in every major version (`HelloHead`). |
| 1 | `major` | `u16` | `MAJOR` |
| 2 | `minor` | `u16` | `MINOR` |
| 3 | `nonce` | `u16` | The host's nonce, echoed. |
| 4 | `token` | `u32` | The client's token. |
| 5 | `capabilities` | `[u16]` | Sorted, no duplicates, at most 64. |
| 6 | `build_id` | text, ≤ 32 B | The git hash, `+` when the tree had changes. Opaque. |
| 7 | `board_uid` | 8 bytes | The flash unique ID. |
| 8 | `board` | text, ≤ 24 B | The board's ID. |
| 9 | `board_name` | text, ≤ 32 B | The board's name. |
| 10 | `model_id` | text, ≤ 24 B | The model's ID. |
| 11 | `model_hash` | `u32` | The CRC-32 of the model data (section `[4]`). |
| 12 | `key_count` | `u8` | The model's key count. |
| 13 | `modes` | `[input-mode]` | The input modes of this build. |
| 14 | `slot_count` | `u8` | Profile slots: 16. |
| 15 | `name_len` | `u8` | The longest profile name in bytes: 96 (16 before 2026-11-11). |
| 16 | `staging_len` | `u16` | The most bytes one transaction can stage. |
| 17 | `led_preset_count` | `u8` | Custom LED preset slots: 16. |
| 18 | `unsaved_sections` | `u8`, optional | The most changed sections that the RAM config holds unsaved: 16. Not set: an older pad. |
| 19 | `staged_sections` | `u8`, optional | The most sections in one transaction: 40. Not set: an older pad. |
| 20 | `name` | text, ≤ 40 B, optional | The pad's effective name: the global `name` (field 19), or the default name, the model's name, a space and the short serial (`Haute42 S16 9AB9`). A rename shows here after its `Apply`, with no restart. Not set: an older pad. |
| 21 | `profile_name` | name-limit, optional | The longest profile name: `[24, 96]`, 24 characters and 96 bytes of UTF-8 (2026-11-11). Not set: an older pad (16 bytes). |
| 22 | `variant_name` | name-limit, optional | The longest variant name: `[20, 80]` (2026-11-11). Not set: a pad with no variants. |
| 23 | `macro_name_len` | `u8`, optional | The longest macro name in bytes: 12 (2026-11-11). |
| 24 | `variant_short_len` | `u8`, optional | The longest short name of a variant in bytes: 6 (2026-11-11). |

**name-limit** (2026-11-11) is an array `[chars, bytes]`: at most `chars`
Unicode characters and `bytes` bytes of UTF-8. A name must keep both.

## StatusReply

| Index | Field | Type | Meaning | Since |
|---|---|---|---|---|
| 0 | `mode` | input-mode | The input mode now. | 2.0 |
| 1 | `profile` | `u8` | The active stored slot. | 2.0 |
| 2 | `flags` | `u32` | The status flags below. | 2.0 |
| 3 | `uptime_ms` | `u64` | | 2.0 |
| 4 | `config_gen` | `u32` | Goes up at each change of the RAM config. | 2.0 |
| 5 | `profiles_gen` | `u32` | Goes up when a profile's name, slot or content changes. | 2.0 |
| 6 | `last_result` | `u16` | The code of the last submitted request's reply; 0: it worked. | 2.0 |
| 7 | `event_seq` | `u16` | The seq of the next event. | 2.0 |
| 8 | `unsaved_profiles` | `u16`, optional | Bit *n*: profile slot *n* has unsaved changes. | 2026-10-28 |
| 9 | `unsaved_presets` | `u16`, optional | Bit *n*: LED preset slot *n* has unsaved changes. | 2026-10-28 |
| 10 | `next_mode` | input-mode, optional | The mode of a `Restart { Pad }` now. | 2026-10-28 |
| 11 | `default_mode` | input-mode, optional | The global `default_mode` in RAM. Never learn. | 2026-10-28 |
| 12 | `presets_gen` | `u32`, optional | Goes up when a preset's slot, name or content changes. | 2026-10-28 |
| 13 | `channel_gen` | `u32`, optional | `config_gen` after the last channel request that changed the config. | 2026-10-28 |
| 14 | `game_labels_hash` | `u32`, optional | The CRC-32 of the game slot's labels (`[0x41]`). Not set: none. | 2026-11-06 |
| 15 | `game_screen_hash` | `u32`, optional | The CRC-32 of the game slot's icons and zen logo (`[0x51]`). | 2026-11-06 |
| 16 | `game_splash_hash` | `u32`, optional | The CRC-32 of the game slot's splash (`[0x61]`). | 2026-11-06 |
| 17 | `game_macros_hash` | `u32`, optional | The CRC-32 of the game slot's macros (`[0x71]`). Not set: none. | 2026-11-10 |
| 18 | `storage` | storage-use, optional | The use of the pad's storage (below). Not set: the pad does not know it now. | 2026-11-10 |
| 19 | `variant` | `u8`, optional | The active variant of the running profile. Not set: the profile has no `variants` list, or no variant is picked. | 2026-11-11 |
| 20 | `variant_hash` | `u32`, optional | The CRC-32 of the active variant's section. Not set: no active variant, it is not on the pad, or the pad has not read it yet. | 2026-11-11 |
| 21 | `variants` | variant-use, optional | The use of the variants area (below). Not set: the pad does not know it now. | 2026-11-11 |

**storage-use** (2026-11-10) is an array `[used, capacity, largest,
image_slots]`:

- `used` (`u32`): the bytes of the settings map's live records. Each
  saved section counts its bytes and 10 bytes of record header.
- `capacity` (`u32`): the bytes that the map can hold: 14 pages of 4094
  bytes (57 316). The map keeps one more page free.
- `largest` (`u16`): the longest section, at most 1024 bytes, that a
  `Save` surely stores now. A longer one can also fit, but it can fail
  with `400` (storage full). 0: any save can fail.
- `image_slots` (`u8`): the slots, of 16, with game screen images. The
  image region has one sector for each slot, so it never fills up.

The pad computes it after each change of the storage, from its index of
the stored keys: a `Status` reads no flash.

**variant-use** (2026-11-11) is an array `[used, capacity, largest,
count]` for the variants area, as `storage-use` for the settings map:
`used` (`u32`) the bytes of its live records (each variant's bytes and
10 bytes of record header), `capacity` (`u32`) what it can hold (30
pages of 4094 bytes: 122 820), `largest` (`u16`) the longest variant
(at most 1024 bytes) that a write surely stores now, and `count`
(`u16`) the variants on the pad.

A pad built before 2026-10-28 sends no field 8–13 and no flag 64–256.
A host then reads `None` and uses `UNSAVED` alone. `config_gen` above
`channel_gen` means that the pad itself changed the config since the
last channel change.

## ProfileEntry

One slot of `ProfileList`. A change of any field moves `profiles_gen`.

| Index | Field | Type | Meaning | Since |
|---|---|---|---|---|
| 0 | `slot` | `u8` | The slot, 0–15. | 2.0 |
| 1 | `name` | text, ≤ 24 characters, ≤ 96 B | The slot's name (16 B before 2026-11-11). | 2.0 |
| 2 | `enabled` | `bool` | In the profile cycle. | 2.0 |
| 3 | `hash` | `u32` | `Profile::content_hash` of the content. | 2.0 |
| 4 | `labels_hash` | `u32`, optional | The CRC-32 of the slot's labels (`[0x40, n]`). Not set: none, or an older pad. | 2026-11-06 |
| 5 | `screen_hash` | `u32`, optional | The CRC-32 of the slot's icons and zen logo (`[0x50, n]`). | 2026-11-06 |
| 6 | `splash_hash` | `u32`, optional | The CRC-32 of the slot's splash (`[0x60, n]`). | 2026-11-06 |
| 7 | `macros_hash` | `u32`, optional | The CRC-32 of the slot's macros (`[0x70, n]`) in RAM, saved or not. Not set: none, or an older pad. | 2026-11-10 |

With every hash set and a name of 96 bytes an entry is at most 134
bytes, so a `ListProfiles` reply holds at least 3 entries (9 with names
of 16 bytes) and sets `next` for the rest.

## Status flags

A host ignores a bit that it does not know.

| Value | Name | Meaning | Since |
|---|---|---|---|
| 1 | `UNSAVED` | The RAM config differs from the flash. | 2.0 |
| 2 | `SYSTEM_LAYER` | The system layer is open. | 2.0 |
| 4 | `NEWER_CONFIG` | A stored record comes from a newer firmware. | 2.0 |
| 8 | `GAME_SLOT` | The game slot is the active profile. | 2.0 |
| 16 | `RESTART_PENDING` | A change waits for a restart. | 2.0 |
| 32 | `TRANSACTION` | A transaction is open. | 2.0 |
| 64 | `UNSAVED_GLOBAL` | The global section differs from the flash. | 2026-10-28 |
| 128 | `UNSAVED_MODEL` | The model ID section waits for a save. | 2026-10-28 |
| 256 | `ONE_BOOT` | A `SetMode { one_boot: true }` waits; `next_mode` is that mode. | 2026-10-28 |

## SecretStatusReply

| Index | Field | Type | Meaning |
|---|---|---|---|
| 0 | `kind` | secret-kind | The kind asked for. |
| 1 | `stored` | `bool` | The flash has the secret. |
| 2 | `crc` | `u32`, optional | The CRC-32 of the stored bytes. Not set: not stored. |
| 3 | `in_use` | `bool` | The signer runs with the secret in this boot. `false` with `stored`: an input mode that does not use it, or a secret put after the boot. |
| 4 | `answered` | `u32` | The console's challenges that the signer answered since the boot. |
| 5 | `refused` | `u32` | The challenges that the signer refused since the boot. |
| 6 | `last_refusal` | `u8`, optional | The reason of the last refusal (the kind's codes below). Not set: none. |
| 7 | `longest_us` | `u32`, optional | The signer's longest step since the boot, in µs: its compute only, not the USB transfers. Not set: no step yet. |

## Secret kinds

An open code. A code is never used again.

| Code | Name | Length | What |
|---|---|---|---|
| 0 | `xsm3` | 448 | XSM3, the check of a wired Xbox 360 controller. The signer runs in the `xinput` identity only. |

### The XSM3 secret

The bytes are six parts, in this order. The names are the field names
of the key file that `padctl xsm3 load` reads.

| Bytes | Part |
|---|---|
| 0–15 | `k_1d` |
| 16–31 | `k_1e` |
| 32–47 | `k_root_23` |
| 48–63 | `k_root_24` |
| 64–319 | `sbox` |
| 320–447 | `table` |

### XSM3 refusals

| Code | Reason |
|---|---|
| 1 | `checksum` |
| 2 | `length` |
| 3 | `mac` |
| 4 | `no-init` |

`mac` on the init step is also what wrong key material gives: the
signer cannot tell a bad challenge from a wrong secret.

## HostPortReply

The counts are since the boot. A device field that is not set: no
device since the boot, or the enumeration stopped before it.

| Index | Field | Type | Meaning |
|---|---|---|---|
| 0 | `attached` | `bool` | A device is on the port now. |
| 1 | `attaches` | `u32` | The attaches. |
| 2 | `detaches` | `u32` | The detaches. |
| 3 | `enumerated` | `u32` | The attaches that enumerated: the device and configuration descriptors read, the configuration set. |
| 4 | `failures` | `u32` | The enumeration tries that failed. Each retry counts (2026-11-07). |
| 5 | `last_failure` | host-failure, optional | The reason of the last failure of an enumeration try or of a poll. Not set: no failure. |
| 6 | `speed` | host-speed, optional | The device's speed. |
| 7 | `vid` | `u16`, optional | `idVendor`. |
| 8 | `pid` | `u16`, optional | `idProduct`. |
| 9 | `class` | `u8`, optional | `bDeviceClass`. |
| 10 | `subclass` | `u8`, optional | `bDeviceSubClass`. |
| 11 | `protocol` | `u8`, optional | `bDeviceProtocol`. |
| 12 | `bcd_usb` | `u16`, optional | `bcdUSB`. |
| 13 | `max_packet0` | `u8`, optional | `bMaxPacketSize0`. |
| 14 | `config_len` | `u16`, optional | `wTotalLength` of the configuration descriptor. |
| 15 | `interfaces` | `[HostInterface]` | At most 8, alternate setting 0, in the descriptor's order. Empty: no configuration descriptor yet. |
| 16 | `longest_gap_us` | `u32`, optional | The longest time in µs between two frame starts of the host port in a row that both sent a keep-alive, since the boot: the gaps that an attached device sees. A full-speed device wants a keep-alive each 1 ms; with none for 3 ms it suspends. Since 2026-11-12 the frames with no device, a reset or a resume do not count (before, an empty port's frames counted too). Not set: no gap yet. |
| 17 | `retries` | `u32` | The enumeration tries after the first of an attach since the boot. Each comes after a back-off and a bus reset. |
| 18 | `report_interface` | `u8`, optional | The interface whose input reports the pad reads (`bInterfaceNumber`): the first HID interface or Xbox 360 input interface (`ff/5d/01`) with an interrupt IN endpoint. Not set: none, or no enumeration yet. |
| 19 | `report_endpoint` | `u8`, optional | That interface's IN endpoint (`bEndpointAddress`, bit 7 set). |
| 20 | `reports` | `u32` | The input reports read from the device since its attach. |
| 21 | `last_report` | `bstr`, optional | The last input report, at most 64 bytes. Not set: none since the attach. |
| 22 | `longest_wait_us` | `u32`, optional | The longest delay in µs of the firmware's tasks on the host port's core since the boot: the time between two runs of a 1 ms task. Not set: not measured yet. |
| 23 | `late_places` | `[u32]` | At most 4: the place markers of that core's tasks at the longest delay, in the firmware's order. Empty: no delay measured. |
| 24 | `out_endpoint` | `u8`, optional | The first interrupt OUT endpoint of the interface in `report_interface` (`bEndpointAddress`, bit 7 clear): where `HostSend` sends (2026-11-07). Not set: none, or no enumeration yet. |
| 25 | `last_report_ms` | `u32`, optional | When the last input report came, in ms since the boot. Not set: none since the attach. |
| 26 | `sends` | `u32` | The sends that went on the bus since the boot. |
| 27 | `events` | `u32` | The events since the boot. The last event in `log` has this number, so a host sees which events are new. |
| 28 | `log` | `[HostEvent]` | The last 8 events, the oldest first. |
| 29 | `in_bad_crc` | `u32` | The IN DATA packets with a bad CRC16 since the boot: not ACKed, so the device sends them again (2026-11-07). |
| 30 | `in_toggle_drops` | `u32` | The IN DATA packets of the wrong data toggle since the boot: ACKed and dropped as a repeat (2026-11-07). |
| 31 | `in_bad_packets` | `u32` | The replies to an IN poll that were bad packets since the boot: longer than a DATA packet of 64 bytes (no end of packet in time), or a PID that does not belong there. Not ACKed, so the device sends its data again; the polls go on (2026-11-09). |

### HostEvent

| Index | Field | Type | Meaning |
|---|---|---|---|
| 0 | `kind` | host-event-kind | What happened. |
| 1 | `time_ms` | `u32` | When, in ms since the boot. The steps of the session end (`end-*`): since the boot before the restart. |
| 2 | `vid` | `u16`, optional | The device's `idVendor`: on `enumerated`, and on `detach` after an enumeration. |
| 3 | `pid` | `u16`, optional | The device's `idProduct`, as `vid`. |
| 4 | `result` | host-send-result, optional | The result of a `send`. |
| 5 | `control` | host-control-result, optional | The result of a `control` (2026-11-07). |
| 6 | `value` | `u16`, optional | The `wValue` of a `control` (2026-11-07). |

### Host event kinds

An open code. A code is never used again.

| Code | Name | Meaning |
|---|---|---|
| 0 | `attach` | A device came. No ID yet. |
| 1 | `enumerated` | The enumeration worked. |
| 2 | `detach` | The device went away. |
| 3 | `first-report` | The first input report after the attach. |
| 4 | `send` | A `HostSend` went on the bus. Refused sends (`no-device`, `busy`, `too-large`) are not in the log. |
| 5 | `control` | A `HostControl` went on the bus (2026-11-07). Refused ones (`no-device`, `busy`, `bad-request`) are not in the log. |

### HostInterface

| Index | Field | Type | Meaning |
|---|---|---|---|
| 0 | `number` | `u8` | `bInterfaceNumber`. |
| 1 | `class` | `u8` | `bInterfaceClass`. |
| 2 | `subclass` | `u8` | `bInterfaceSubClass`. |
| 3 | `protocol` | `u8` | `bInterfaceProtocol`. |

### Host speeds

An open code.

| Code | Name |
|---|---|
| 0 | `low` |
| 1 | `full` |

### Host failures

An open code. A code is never used again.

| Code | Name | Meaning |
|---|---|---|
| 0 | `timeout` | The device did not answer in time, or not after the retries. |
| 1 | `stall` | The device stalled a request. |
| 2 | `bad-packet` | A packet with a bad CRC, a wrong data toggle or too much data. |
| 3 | `disconnected` | The device went away during the enumeration. |
| 4 | `bad-descriptor` | A descriptor that does not parse. |
| 5 | `too-large` | The configuration descriptor is longer than the pad's buffer. |
| 6 | `no-pipe` | No free address or pipe on the pad's side. |
| 7 | `other` | Any other error of the USB host stack. |

## HostSendReply

| Index | Field | Type | Meaning |
|---|---|---|---|
| 0 | `result` | host-send-result | What the send did. |
| 1 | `time_ms` | `u32` | When the send ended, in ms since the boot (the clock of the record's log). |
| 2 | `naks` | `u16` | The tries that the device answered with a NAK. Before 2026-11-07 (the long-packet fix) also the tries with no answer. |
| 3 | `no_answers` | `u16` | The tries with no answer: no handshake came back (2026-11-07). |
| 4 | `bad_handshakes` | `u16` | The tries whose answer was not an ACK, a NAK or a STALL (2026-11-07). |
| 5 | `bad_pid` | `u8` | The PID byte of the last bad handshake; 0: the packet had none. Not set: no bad handshake. |

### Host send results

An open code. A code is never used again.

| Code | Name | Meaning |
|---|---|---|
| 0 | `sent` | The device took the bytes (an ACK). |
| 1 | `no-device` | No device that the pad reads reports from: none attached, not enumerated yet, or its polls stopped. |
| 2 | `no-out-endpoint` | The interface has no interrupt OUT endpoint. |
| 3 | `busy` | Another send is not done yet. |
| 4 | `nak-timeout` | The device did not take the bytes in about 100 ms; the last try got a NAK. |
| 5 | `stall` | The device stalled the endpoint. |
| 6 | `too-large` | More bytes than the endpoint's `wMaxPacketSize`. |
| 7 | `failed` | Any other failure: a bad packet, a detach during the send, or an error of the USB host stack. |
| 8 | `no-answer` | The device did not take the bytes in about 100 ms; the last try got no answer (2026-11-07). |
| 9 | `bad-handshake` | The device did not take the bytes in about 100 ms; the last try got a packet that is not a handshake (2026-11-07). |

## HostControlReply

| Index | Field | Type | Meaning |
|---|---|---|---|
| 0 | `result` | host-control-result | What the transfer did. |
| 1 | `time_ms` | `u32` | When the transfer ended, in ms since the boot (the clock of the record's log). |
| 2 | `data` | `bstr`, optional | The IN data stage, at most 255 bytes. Not set: an OUT transfer or no data. |

### Host control results

An open code. A code is never used again.

| Code | Name | Meaning |
|---|---|---|
| 0 | `done` | The transfer ended with its status stage. |
| 1 | `no-device` | No device that the pad reads reports from: none attached, not enumerated yet, or its polls stopped. |
| 2 | `busy` | Another control transfer is not done yet. |
| 3 | `stall` | The device stalled the request. |
| 4 | `timeout` | The device did not complete a stage in time: 500 ms with a data stage, 50 ms without. |
| 5 | `bad-request` | The request does not fit: an IN `wLength` over 255, OUT data over 64 bytes or not `wLength` long, or data with an IN. |
| 6 | `failed` | Any other failure: a bad packet, a detach during the transfer, or an error of the USB host stack. |

## HostSwitchReply

The Switch host's record (2026-11-07): the last Switch Pro device
(`057e:2009`) on the host port. After its enumeration the pad runs the
Switch handshake by itself (the automatic handshake, on at the boot) and
decodes its full reports `0x30`. `HostSwitch { rumble, auto }` sets the
rumble and the automatic handshake first; with no field it only reads.
The counts are since the device's attach.

| Index | Field | Type | Meaning |
|---|---|---|---|
| 0 | `state` | switch-state | Where the Switch host is. |
| 1 | `stop` | switch-stop, optional | Why the handshake stopped (`stopped` only). |
| 2 | `step` | `u16`, optional | The step that the handshake is at, or where it stopped: `0x03nn` the read of string `nn`, `0x0000` the empty report `00 00`, `0x80cc` a USB command, `0x01ii` a subcommand, `0x1000` the rumble report, `0x3000` the wait for the first full report; `0x8101` the wait for the status reply (not sent since 2026-11-11). Not set: streaming, or no handshake. |
| 3 | `attempts` | `u8` | The handshakes that started. A stopped one starts again after 1 s, 3 at most. A wait (`waiting`) is not a new handshake. |
| 4 | `auto` | `bool` | The automatic handshake is on. |
| 5 | `mac` | `bstr`, optional | The MAC address of the status reply `81 01`, 6 bytes in the order of the reply. |
| 6 | `firmware` | `bstr`, optional | The device info's firmware version: major, minor. |
| 7 | `kind` | `u8`, optional | The device info's controller type: 3 is a Pro Controller. |
| 8 | `product` | `bstr`, optional | String 2, one byte for each UTF-16 unit, at most 32. |
| 9 | `reports` | `u32` | The full reports. |
| 10 | `rate` | `u16` | The full reports in the last whole second; 0 when none came for a second. |
| 11 | `gaps` | `u32` | The times over 50 ms between two full reports while streaming. |
| 12 | `bad` | `u32` | The `0x30` reports too short to decode. |
| 13 | `last_ms` | `u32`, optional | When the last full report came, in ms since the boot. |
| 14 | `buttons` | `u32`, optional | Bytes 3 to 5 of the last full report as one little-endian value. |
| 15 | `sticks` | `[int]` | The sticks of the last full report, calibrated: left X, Y, right X, Y, each -32767 to 32767, up and right positive. Empty: no report. |
| 16 | `raw_sticks` | `[u16]` | The same, raw 12-bit. |
| 17 | `accel` | `[int]` | The accelerometer of the latest IMU sample, raw: X, Y, Z. |
| 18 | `gyro` | `[int]` | The gyro of the latest IMU sample, raw: X, Y, Z. |
| 19 | `battery` | `u8`, optional | Byte 2: the battery (high nibble) and the connection (low nibble). |
| 20 | `timer` | `u8`, optional | Byte 1: the report's timer. |
| 21 | `stick_cal` | `bool` | The controller's SPI stick calibration is valid and in use; else the centre default. |
| 22 | `imu_cal` | `bstr`, optional | The IMU factory calibration (SPI `0x6020`, 24 bytes), as read. Not applied. |
| 23 | `rumble` | `bstr`, optional | The rumble that the PC set last (8 bytes). Not set: neutral. |
| 24 | `rumbles` | `u32` | The rumble reports (`0x10`) sent. |
| 25 | `resends` | `u32` | The steps sent again after a timeout. |
| 26 | `send_failures` | `u32` | The OUT reports that the device did not take. |
| 27 | `relay` | host-relay, optional | The relay (2026-11-08): below. Not set: a pad with no relay. |
| 28 | `trace` | host-trace, optional | The host port's attach trace (2026-11-09): below. Not set: a pad with no trace. |

### Host relay

The relay's part (2026-11-08, M6 part 3 step 2a). With the global
`added` at `relay`, the pad restarts as a Switch Pro Controller for that
boot and sends a copy of each full report of the controller; the timer
byte is the pad's own. With no full report for 100 ms it sends neutral
reports. The PC's rumble goes to the controller.

| Index | Field | Type | Meaning |
|---|---|---|---|
| 0 | `added` | added, optional | The global `added`. Not set: a value that this host does not know. |
| 1 | `active` | `bool` | The relay runs: `added` is relay and the pad is a Switch Pro Controller in this boot. |
| 2 | `fresh` | `bool` | The last full report is younger than 100 ms. |
| 3 | `age_ms` | `u32`, optional | The age of the last full report given to the relay. Not set: none since the boot. |
| 4 | `relayed` | `u32` | The copies of the controller's report that the pad sent. |
| 5 | `neutral` | `u32` | The neutral reports that the pad sent in place of a copy. |
| 6 | `rumbles` | `u32` | The rumble changes from the PC that went to the controller. |
| 7 | `rumble` | `bstr`, optional | The PC's last rumble, 8 bytes. Not set: neutral. |

### Host trace

The host port's attach trace (2026-11-09): the first steps of the
attaches since the boot, with the cause of each failed try. It is for a
warm attach: a device that stayed on the port through the pad's restart.
The log of `HostPortReply` keeps the last events; the trace keeps the
first `MAX_TRACE_STEPS` (8) and then counts the
others. It is here because `HostPortReply` is near the frame's limit.

| Index | Field | Type | Meaning |
|---|---|---|---|
| 0 | `first_line` | host-line, optional | The line at the first sample after the boot. Not set: not sampled yet. |
| 1 | `empty_samples` | `u16` | The samples with no device before the first attach. One of them makes the first attach a plug-in: no resume. |
| 2 | `resumes` | `u16` | The warm attaches that got a resume before their reset. |
| 3 | `steps` | `[host-step]` | The first 8 steps since the boot. |
| 4 | `dropped` | `u16` | The later steps, not kept. |

### Host step

One step of the trace: a CBOR **array**, not a map, so that eight steps
fit the frame. A field that does not apply is null; nulls at the end are
left out. A newer pad can add items at the end.

| Index | Field | Type | Meaning |
|---|---|---|---|
| 0 | `kind` | host-step-kind | What the step is. |
| 1 | `time_ms` | `u32` | When, in ms since the boot. The steps of the session end (`end-*`) and `carry-saved`: since the boot before the restart. |
| 2 | `value` | `u16`, optional | An attach: 1 if it got a resume (a warm attach), else 0. A failed try: the time from the try's start (after its reset) to the failure, in ms. An enumeration: the `idProduct`. `end-command`: the command's two bytes (`8005`). `end-reply`: the reply's first two bytes (`8105`). `end-reset`: the `idProduct`, when the device answered. `carry-saved` and `adopted`: the `idProduct`. `adopt-failed`: a [host adopt failure](#host-adopt-failures) code. `first-report`: the IN packets dropped for a wrong data toggle since the boot. |
| 3 | `failure` | host-failure, optional | A failed try: its failure. |
| 4 | `addr` | `u8`, optional | The failed control transfer: the device address. `carry-saved` and `adopted`: the carried address. |
| 5 | `request` | `u8`, optional | Its `bRequest`: 6 `GET_DESCRIPTOR`, 5 `SET_ADDRESS`, 9 `SET_CONFIGURATION`. |
| 6 | `value_hi` | `u8`, optional | The high byte of its `wValue`: for `GET_DESCRIPTOR`, the type (1 device, 2 configuration). |
| 7 | `stage` | host-stage, optional | The stage that failed. |
| 8 | `answer` | host-answer, optional | The device's last answer in that stage. |
| 9 | `bad_pid` | `u8`, optional | The PID byte of a bad packet. |
| 10 | `setups` | `u8`, optional | The SETUP packets of the transfer, at most 255. A SETUP with no answer goes again until the time limit. |

### Host lines

An open code.

| Code | Name | Meaning |
|---|---|---|
| 0 | `empty` | No device: SE0. |
| 1 | `full` | A full-speed device: D+ high. |
| 2 | `low` | A low-speed device: D- high. |

### Host step kinds

An open code. A code is never used again.

| Code | Name | Meaning |
|---|---|---|
| 0 | `attach` | A device came. |
| 1 | `first-read` | The first read of the device descriptor on address 0 failed. |
| 2 | `enumeration` | The enumeration failed after the first read. |
| 3 | `enumerated` | The enumeration worked. |
| 4 | `detach` | The device went away. |
| 5 | `old-address` | A read of the device descriptor on address 1 (the last session's), once in a boot, after a failed first read of a warm attach with no answer to its SETUP. A device that answers there did not take the reset. |
| 6 | `end-command` | The session end before a restart (2026-11-09; no build sends it since the carried session), in the boot before it: the USB command on the OUT endpoint. `failure` and `answer`: the device did not take it. |
| 7 | `end-reply` | The session end: the device's reply to the command came. |
| 8 | `end-reset` | The session end: the port reset, then a read of the device descriptor on address 0. With `failure`: the read failed, as a failed first read. |
| 9 | `carry-saved` | The carried session (2026-11-09), in the boot before the restart: the polls stopped and the carry record went into the RAM that the restart keeps. |
| 10 | `adopted` | The carried session: after the resume, the device answered on its old address with the carried descriptor. No reset, no enumeration. |
| 11 | `adopt-failed` | The carried session was not used (`value`: why). A reset and an enumeration follow. |
| 12 | `first-report` | The first input report after the adopt. |

### Host adopt failures

The `value` of an `adopt-failed` step. An open code. A code is never
used again.

| Code | Name | Meaning |
|---|---|---|
| 0 | `cold` | The attach was not warm: the line was empty at the first sample, or the device came later. |
| 1 | `speed` | The device's speed is not the carried one. |
| 2 | `check` | The read of the device descriptor on the old address failed: `failure` and the fields of a failed try. |
| 3 | `other-device` | Another device answered: its descriptor is not the carried one. |
| 4 | `no-pipe` | The driver could not make a pipe. |
| 5 | `no-data` | The check got NAKs, and no input report came in the time limit. |
| 6 | `poll` | A poll of the input endpoint failed (`failure`). |

### Host stages

An open code.

| Code | Name | Meaning |
|---|---|---|
| 0 | `setup` | The SETUP transaction (with the OUT data of a control write). |
| 1 | `data` | The IN data stage. |
| 2 | `status` | The status stage. |

### Host answers

An open code. A code is never used again.

| Code | Name | Meaning |
|---|---|---|
| 0 | `no-answer` | No packet came back. |
| 1 | `nak` | A NAK until the time limit: the device was busy. |
| 2 | `stall` | A STALL. |
| 3 | `bad-pid` | A packet with a PID that does not fit (`bad_pid`). |
| 4 | `bad-crc` | A DATA packet with a bad CRC16. |
| 5 | `toggle` | A DATA packet of the wrong data toggle. |
| 6 | `overflow` | More data than the buffer. |

### Switch states

An open code. A code is never used again.

| Code | Name | Meaning |
|---|---|---|
| 0 | `idle` | No Switch Pro device since the attach. |
| 1 | `off` | A Switch Pro device; the automatic handshake is off. |
| 2 | `strings` | The reads of strings 1, 2 and 3. |
| 3 | `status` | The wait for the status reply `81 01`. Not sent since 2026-11-11: the order of a Switch 1 has no such wait. |
| 4 | `usb` | The pause after the string reads, and the USB commands `80 xx`. |
| 5 | `subcommands` | The subcommands. |
| 6 | `wait-stream` | The wait for the first full report. |
| 7 | `streaming` | Full reports come. |
| 8 | `stopped` | The handshake stopped. |
| 9 | `listen` | The first second after the enumeration: the host sends nothing and listens. Not sent since 2026-11-09 (the placeholder rule is gone). |
| 10 | `placeholder` | A status reply `81 01` came in that second: a placeholder of the USB Adapter 2. Not sent since 2026-11-09: a genuine Pro Controller sends that reply too. |
| 11 | `waiting` | The device took no OUT report of the first commands (up to `80 02`), or gave no reply to one (2026-11-12). The host waits for the device: it sends the step (`step`) again each 1 s, with no attempt limit, until the device answers or detaches. The 8BitDo USB Adapter 2 with no linked controller. |

### Switch stops

An open code. A code is never used again.

| Code | Name | Meaning |
|---|---|---|
| 0 | `no-reply` | A needed step got no reply after its tries. |
| 1 | `no-stream` | Every step was answered, but no full report came in 1 s. |
| 2 | `detached` | The device went away. |

## CaptureData

| Index | Field | Type | Meaning |
|---|---|---|---|
| 0 | `total` | `u32` | The log's length with its header, in bytes; 0: no log on the pad. |
| 1 | `offset` | `u32` | Where `bytes` start in the log. |
| 2 | `bytes` | `bstr` | At most `CHUNK_LEN` bytes of the log. |
| 3 | `armed` | `bool` | The arm marker is on the flash: the next plug-in records a capture (2026-11-11). Not set: false. |
| 4 | `recording` | `u32` | A capture of this boot is not on the flash yet: it records, or its save runs. The entries in its log now (2026-11-11). Not set: no such capture. |

## VariantList

The reply to `ListVariants` (2026-11-11).

| Index | Field | Type | Meaning |
|---|---|---|---|
| 0 | `entries` | `[[id, len, hash]]` | At most 32 variants from `first` on, in ID order: the ID (`u8`), the length of the section bytes (`u16`) and their CRC-32 (`u32`). |
| 1 | `next` | `u8`, optional | The ID to ask from for the rest. Not set: no more. |
| 2 | `storage` | variant-use, optional | The use of the variants area (`StatusReply`). Not set: the pad does not know it now. |

## RelayDelayReply

The reply to `RelayDelay` (2026-11-12): the counts since the boot or the
last `reset`.

| Index | Field | Type | Meaning |
|---|---|---|---|
| 0 | `to_endpoint` | delays | From the report's arrival on the host port to the copy on the IN endpoint. |
| 1 | `to_host` | delays | From the report's arrival on the host port to the host's read of the copy. |
| 2 | `since_ms` | `u32` | The time since the reset or the boot. |
| 3 | `replaced` | `u32`, optional | The copies that a newer copy replaced on the IN endpoint before the host read them (2026-11-12, latest wins). Each one counts in `to_endpoint`, not in `to_host`. Not set: the pad does not replace copies. |

### Delays

A histogram with fixed edges. Bucket *i* counts the delays below the
*i*-th edge and at or over the edge before it: 250, 500, 1000, 2000,
4000, 8000, 16000 µs; the last bucket counts 16000 µs and over. A
percentile is the upper edge of its bucket (padii-proto's
`Delays::percentile_us`).

| Index | Field | Type | Meaning |
|---|---|---|---|
| 0 | `count` | `u32` | The copies timed. |
| 1 | `sum_us` | `u64` | The sum of the delays, in µs. |
| 2 | `max_us` | `u32` | The longest delay, in µs. |
| 3 | `buckets` | `[u32]` | 8 counts, one for each bucket. |

## Done

The reply to IDs 7–19, 22, 23, 30, 31 and 33. A field is set only when it means something.

| Index | Field | Type | Set by |
|---|---|---|---|
| 0 | `effect` | effect | All but `Put`. |
| 1 | `ignored` | `[field-path]` | `Apply`, when the write held fields this firmware does not know. |
| 2 | `config_gen` | `u32` | All but `Put` and `Restart` and `FactoryReset`. |
| 3 | `profiles_gen` | `u32` | As `config_gen`, but not `Begin`. |
| 4 | `hashes` | `[{ slot, hash }]` | `Apply`: each stored profile that it wrote. |
| 5 | `game_hash` | `u32` | `Apply`, when it wrote the game slot. |
| 6 | `staged` | `u16` | `Put`: the bytes staged so far. |
| 7 | `ignored_more` | `bool` | `Apply`: more unknown fields than `ignored` lists. |

| Effect | Name | Meaning |
|---|---|---|
| 0 | `Live` | Running now. |
| 1 | `NeedsRestart` | Runs after a restart (`SetMode`). |
| 2 | `Reenumerates` | The pad leaves the bus and comes back (`Restart`, `FactoryReset`). |

## Error codes

`Error { 0: code, 1: text (≤ 48 B), 2: path (≤ 32 B), 3: confirm_token }`
has the reply ID 0. A host that does not know a code uses its hundreds:
1xx transport, 2xx validation, 3xx state, 4xx storage, 5xx capability.
A code is never used again. 104 and 108 are not used.

| Code | Name | When |
|---|---|---|
| 100 | `BadFrame` | Shorter than the header, not `[id, body]`, or bytes after it. |
| 101 | `NoSession` | A request before a `Hello`. |
| 102 | `BadToken` | The token is not one of this session. |
| 103 | `UnknownSeq` | A Collect for a seq with no request. |
| 105 | `UnknownMessage` | An unknown message ID. |
| 106 | `UnknownFlags` | An unknown header flag. |
| 107 | `BadMessage` | The body does not decode. |
| 109 | `BadSeq` | Seq 0 in a submitted request. |
| 200 | `Invalid` | Not valid; the text says why (for example learn mode at plug-in). |
| 201 | `KeyNotOnModel` | A key that the model does not have. |
| 202 | `KeySetTwice` | A key set twice in one map. |
| 203 | `OutOfRange` | A value out of range; the text has the range. |
| 204 | `TooLong` | A text over its limit. The pad never cuts a text. |
| 205 | `TooMany` | Too many entries. |
| 206 | `UnknownModel` | Not a model of this board. |
| 207 | `UnknownCode` | An enum code that the request needs and the pad does not know: a mode in `SetMode`, a rumble effect or colour in a written profile (the text has the path). |
| 208 | `BadCrc` | `Apply`: the CRC-32 is not the host's. |
| 209 | `BadLength` | `Apply`: the length is not the host's, or a section is too long. |
| 210 | `BadOffset` | A `Put` out of order, or a `GetSection` past the end. |
| 211 | `BadSection` | A section that the request cannot use (a `Put` of the model data). |
| 212 | `BadSlot` | A slot out of range, or a switch to an empty slot. |
| 213 | `BadRecord` | Staged bytes that do not decode as the section's record. |
| 214 | `StagingFull` | Over Hello's `staging_len`. |
| 215 | `BootselLockout` | Kept for a write that would lock out BOOTSEL. |
| 216 | `NoPreset` | A field names an empty LED preset slot. |
| 300 | `Busy` | Another request is in work. |
| 301 | `ConfigChanged` | `Begin`: `config_gen` changed. |
| 302 | `NewerConfig` | `Save` over a newer firmware's record. Has a confirm token. |
| 303 | `NeedsRestart` | Not possible until a restart. |
| 304 | `NoTransaction` | `Put` or `Apply` with no `Begin`. |
| 305 | `ConfirmNeeded` | `FactoryReset` without the right token. Has a new token. |
| 306 | `ReplyEvicted` | The reply was evicted; the result is unknown. |
| 307 | `UnsavedChanges` | `SetProfile` would drop unsaved changes. Has a confirm token. |
| 400 | `StorageFull` | No room in the config storage. |
| 401 | `WriteFailed` | A flash write or erase failed. |
| 402 | `ReadFailed` | A stored record could not be read. |
| 500 | `NotSupported` | A known message that this build, identity or transport does not do. |
| 501 | `TooLarge` | A frame over 512 bytes, or a reply over the reply cache. |

A path names the field: `global.fn_hold_ms`, `profile[3].map[18]` (a key
ID), `led_preset[2].colours[5]`, or `profile[3].#9` for an unknown index.

## Capabilities

A host uses a message or a behaviour only when `Hello` lists its number.

| Number | Name | Covers |
|---|---|---|
| 0 | `Ep0` | The channel on EP0. |
| 1 | `VendorInterface` | The vendor interface. |
| 2 | `EventPush` | Events pushed on the vendor interface. |
| 3 | `Reads` | `Status`, `ListProfiles`, `Events`, `InputState`, `GetSection`. |
| 4 | `Transactions` | `Begin`, `Put`, `Apply`, `Save`, `Revert`. |
| 5 | `Slots` | `ClearProfile`, `SetProfileMeta`, `SetProfile`. |
| 6 | `GameSlot` | The game slot section and `ClearGameSlot`. |
| 7 | `SetMode` | `SetMode`. |
| 8 | `Restart` | `Restart { into: Pad }`. |
| 9 | `RestartBootsel` | `Restart { into: Bootsel }`. |
| 10 | `RestartConfigIdentity` | `Restart { into: ConfigIdentity }`. |
| 11 | `FactoryReset` | `FactoryReset`. |
| 12 | `ModelData` | `GetSection` of section `[4]`. |
| 13 | `LedPresets` | Section `[6, n]`, `ClearLedPreset`, `ListLedPresets`. |
| 14 | `Choices` | `ListChoices`. |
| 15 | `Secrets` | `PutSecret`, `EraseSecret`, `SecretStatus`. |
| 16 | `HostPort` | `HostPort`. |
| 17 | `GameScreen` | Sections `[0x40, n]` to `[0x61]`, their hashes in `ProfileEntry` and `StatusReply`. |
| 18 | `HostSend` | `HostSend`. |
| 19 | `HostControl` | `HostControl`. |
| 20 | `HostSwitch` | `HostSwitch`. |
| 21 | `Macros` | Sections `[0x70, n]` and `[0x71]`, their hashes in `ProfileEntry` and `StatusReply`, the key action `[11, i]`. |
| 22 | `Capture` | `GetCapture`, `ClearCapture`. |
| 23 | `CaptureArm` | `ArmCapture`, `CaptureData.armed`. |
| 24 | `Variants` | Section `[0x72, id]`, `ListVariants`, `SelectVariant`, `StatusReply` fields 19 to 21, `HelloReply` fields 22 to 24, a profile's fields 18 and 19. |
| 25 | `RelayDelay` | `RelayDelay`. |
| 26 | `VariantLayouts` | Keys 4 and 5 of section `[0x72, id]`: the key map overlay of a variant. |

## Events

An event is `{ 0: seq, 1: time_us, 2: kind }`. `seq` wraps at 65536.
`time_us` is the pad's clock and wraps after about 71 minutes. It never
goes back in `seq` order (2026-11-03): an input event that is older than
the event before it gets that event's time. An input event's
`queued_us` stays exact. A first
seq after the `since` that the host asked for is a gap: read
`InputState`. The pad pushes the same `EventBatch` on the vendor
interface with `FLAG_EVENT`.

| Code | Kind | Argument |
|---|---|---|
| 0 | `Input` | `{ 0: key ID, 1: down, 2: key action (optional), 3: queued_us (optional) }` |
| 1 | `ProfileChanged` | The active stored slot. |
| 2 | `ModeChanged` | The input mode for the next boot. |
| 3 | `SystemLayer` | `true`: open. |
| 4 | `ConfigChanged` | The new `config_gen`. |
| 5 | `GameSlotSet` | None. |
| 6 | `GameSlotCleared` | None. |
| 7 | `RestartPending` | None. |

In an `Input` event, `action` is the logical result. An up edge has
the action of its down edge: a key held over a profile change keeps its
old action until it is released (a latched key), and its up edge names
that action. `queued_us` is how long the edge waited in the pad, in µs:
from the input pass that saw it (`time_us`) to the encode of the event.
65535 means that or more. Not set: the pad does not measure it.

`InputStateReply.buttons` bit *n* is padii-config's `Button` code *n*;
`buttons` and `dpad` are the report's: a latched key gives its old
action there too.

`dpad` bit *n* is its `Direction` code *n*. Indexes 4–9 are kept for
the sticks and the triggers, and 10 for a key list.

## Evolution rules

- A field index, a message ID, a code and a capability number are never
  used again.
- A peer skips a field that it does not know.
- A field added after minor 0 is optional. A missing field decodes as
  "not set".
- An enum code that a peer does not know reads as "not set". An event
  of an unknown kind keeps its seq.
- A new message or behaviour gets a new capability. The minor goes up,
  but a host decides by the capabilities.
- A new major can change anything but the `HelloReply` indexes 0–3. A
  host that does not know the major reads `HelloHead` at most.
- **The ignored-fields report.** On a write, `Done.ignored` lists what
  the firmware did not apply, the first 8: an unknown field index
  (`profile[3].#9`), a key-map entry with an unknown code
  (`profile[3].map[18]`), and a field with an unknown code
  (`profile[3].socd`). `ignored_more` is `true` when there were more.
  The host warns its user.
- **Records from a newer firmware.** `Save` over a record from a newer
  firmware fails with `302` and a confirm token, and `Status` sets
  `NEWER_CONFIG`.

## USB identities

| VID | PID | Name | Vendor interface |
|---|---|---|---|
| `045E` | `028E` | `xinput` | no |
| `1209` | `0001` | `hid` | yes |
| `1209` | `0002` | `keyboard` | yes |
| `0F0D` | `0092` | `switch` | no |
| `1209` | `0003` | `learn` | no |
| `1209` | `0004` | `config` | no |
| `057E` | `2009` | `switch-pro` | no |
| `1209` | `0005` | `xinput-plus` | yes |
| `057E` | `2069` | `switch2-pro` | no |
| `054C` | `0268` | `ps3` | no |

- **The vendor interface:** class `0xFF`, subclass `0x70`, protocol
  `0x02` (the major), interface string `pad-proto control channel`. On
  Windows, WinUSB binds it through the MS OS 2.0 descriptors (vendor
  code `0x71`), with the device interface GUID
  `{322E3D9D-9982-41F8-9303-AB4256016C2F}`. `0x72` is kept for WebUSB.
- **XInput++** (`xinput-plus`) is a composite device (class 0) with
  two interfaces: the gamepad interface of a wired Xbox 360 pad
  (interface 0, class `0xFF`, subclass `0x5D`, protocol `0x01`) and the
  vendor interface (interface 1). Its MS OS 2.0 set gives interface 0
  the compatible ID `XUSB10` and interface 1 WinUSB. It has no serial.
  The test PID `1209:0005` is provisional until a public release.
- **The serial mark.** The `xinput` identity has the four interfaces of
  a real Xbox 360 pad and no vendor interface. The `switch-pro` identity
  has the one interface of a real Pro Controller. The `switch2-pro`
  identity (M4, unverified) has the two interfaces of a real Pro
  Controller 2: HID and a bulk command interface (class `0xFF`, subclass
  `0x00`: not the vendor interface). Their serial number string is
  `PADP` (`usb::SERIAL_MARK`). A host may treat a `045E:028E`,
  `057E:2009` or `057E:2069` device with that serial as a likely pad
  and send the EP0 `Hello`. Only `Hello` proves it.
- **The PS3 identity** (`ps3`, M6, unverified) has the one HID
  interface of a real DualShock 3 and no serial, as the `switch`
  identity: a host finds it by the EP0 `Hello` only.
- `045E:028E`, `0F0D:0092`, `057E:2009`, `057E:2069` and `054C:0268`
  are borrowed IDs of real products. The
  `learn` identity has no channel.
- **The config identity** (`config`, M4) is not in the firmware yet.
  Its descriptors are in `padii_identity::config`: one interface, class
  `0xFF`, subclass `0x71`, protocol `0x02`, string `pad-proto config
  channel`, bulk IN `0x81` and bulk OUT `0x01` of 64 bytes. WinUSB
  binds the device through the MS OS 2.0 descriptors (vendor code
  `0x71`, the same device interface GUID). The BOS also has the WebUSB
  platform capability (vendor code `0x72`, no landing page). The frames
  are those of the vendor interface. All of these are provisional.
