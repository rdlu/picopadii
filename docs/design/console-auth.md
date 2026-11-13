---
title: "Console authentication"
weight: 9
---

## 5.3 Console authentication: the wire protocols

Status: draft (owner, 2026-10-30). The basis of M6, console
authentication through relays ([roadmap](../roadmap.md)). Nothing on
this page is checked against a capture or a console yet.

This page describes what goes on the wire. It does not describe how
GP2040-CE is built. An implementer writes the state machines from this
page and from captures.

**Source and trust.** All values come from a reading of GP2040-CE
(commit `8013b41f`, 2026-10-14). No value is verified on a console or
against a capture. Each value is a claim to test. A capture or a
console decides (`CLAUDE.md`, "The consoles are the oracle").

## 0. Words

- **Console**: the USB host that asks the pad to prove that it is a
  licensed controller.
- **Challenge**: the data that the console sends (a nonce, or an
  encrypted packet).
- **Answer**: the data that the pad sends back.
- **Signer**: the part that makes the answer. It is either a local
  signer (keys or an algorithm in the pad) or a dongle.
- **Dongle**: a licensed controller or adapter on the pad's USB host
  port. The pad sends the challenge to it and returns its answer.
- **Relay**: the pad as a go-between for the console and a dongle.

## 1. The common pattern

All four protocols have the same shape:

1. The console sends the challenge in one or more packets.
2. The console polls a "ready" state. The pad says "busy" until the
   answer is ready.
3. The console reads the answer in one or more packets.

The console waits. So the signer can be slow (RSA on a Cortex-M0+, or a
dongle on the host port). The pad must answer each poll at once with
"busy", and it must never block a USB callback to wait for the signer.

| Console | Transport | Local signer possible | Dongle |
|---|---|---|---|
| PS4 | HID feature reports 0xF0–0xF3 | yes, with the keys of a DS4 that the user owns | a PS4-licensed adapter or categorized stick; a DS4 is not proven (GP2040-CE lists it as not supported, §5.3.8) |
| PS5 (PS4 identity) | as PS4 | no | a PS5-capable PS4-protocol dongle |
| PS5 ("general" identity) | feature reports, and each input report | no | one specific adapter (§3) |
| Xbox 360 | vendor control requests on EP0 | yes (XSM3, §4.4) | a wired 360 controller |
| Xbox One / Series | GIP packets on the interrupt endpoints | no | an Xbox One controller or adapter |

## 2. PS4 (and PS5 with the PS4 identity)

### 2.1 The identity parts that matter for authentication

- Report 0x03 (the controller definition, a feature report of 48 data
  bytes) has the controller type at data byte 4 (the bytes after the
  report ID). Type 0 is a gamepad. Type 7 is an arcade stick.
- The PS5 accepts a PS4-protocol device only as a "PS4 arcade stick"
  (type 7), and only with a dongle that the PS5 accepts. PS4-only
  dongles sign without an error, but the PS5 refuses the answer. The pad
  cannot see this refusal.
- Without authentication, the PS4 accepts input for about 8 minutes
  (design §5).

### 2.2 The feature reports

All the auth reports are 64 bytes on the wire (the report ID and 63 data
bytes), except 0xF2 and 0xF3. The CRC32 is the standard one (IEEE,
reflected polynomial 0xEDB88320, initial value 0xFFFFFFFF, final XOR
0xFFFFFFFF; the same as zlib). It covers all bytes before it, the report
ID included. It is little-endian.

| ID | Direction | Size on the wire | Content |
|---|---|---|---|
| 0xF0 | console → pad (SET) | 64 | `F0, nonce_id, page, 0x00, data[56], crc32[4]` |
| 0xF1 | pad → console (GET) | 64 | `F1, nonce_id, page, 0x00, data[56], crc32[4]` |
| 0xF2 | pad → console (GET) | 16 | `F2, nonce_id, status, 0x00 ×9, crc32[4]` |
| 0xF3 | pad → console (GET) | 8 | `F3, 00 38 38 00 00 00 00` |

- **0xF0** carries the nonce in pages 0–4. Pages 0–3 have 56 bytes.
  Page 4 has 32 bytes and 24 zero bytes. The nonce is 256 bytes.
  Page 0 sets the nonce ID. A page with another nonce ID is an error.
- **0xF2 status**: 0 means "the answer is ready". 16 means "busy". A
  dongle can also answer 1, "signing failed".
- **0xF1** gives the answer in pages 0–18, 56 bytes each: 1064 bytes in
  all. Page *k* holds answer bytes `56k … 56k+55`.
- **0xF3** resets the exchange. The console reads it before a new nonce.
  The two 0x38 bytes are probably the page sizes (56). This is a guess.

Other GET reports that the console reads (not part of the signature):
0x02 (calibration), 0x03 (definition), 0x12 (MAC addresses and the BT
device class), 0xA3 (firmware date and version). GP2040-CE answers them
with fixed bytes. Take these bytes from a capture of a licensed stick,
not from GP2040-CE.

### 2.3 The sequence

```
console                               pad
  GET  0xF3  ───────────────────────▶  reset; answer 00 38 38 …
  SET  0xF0 page 0..4 (nonce_id n) ─▶  store the nonce; after page 4, start the signer
  GET  0xF2  ───────────────────────▶  16 (busy) … until 0 (ready)
  GET  0xF1 page 0..18 ─────────────▶  the 1064-byte answer, 56 bytes at a time
```

The console repeats this exchange from time to time with a new nonce.

### 2.4 The answer block (1064 bytes)

| Offset | Size | Content |
|---|---|---|
| 0 | 256 | RSA-PSS signature of the nonce |
| 256 | 16 | the device serial |
| 272 | 256 | the device public key: N, big-endian |
| 528 | 256 | the device public key: E, big-endian, left-padded with zeros |
| 784 | 256 | Sony's signature over the device key (from the key material) |
| 1040 | 24 | zeros |

### 2.5 The local signer (keys)

- **Key material.** It comes from a DS4 that the user owns: the serial
  (16 bytes), Sony's signature (256), N (256), E (up to 4), P and Q
  (128 each). The pad must keep it as a secret. It is the only secret
  material in this page that the user supplies.
- **Signature.** Hash the 256-byte nonce with SHA-256, then sign the
  hash with RSASSA-PSS (SHA-256, MGF1 with SHA-256). The salt length is
  probably 32 bytes (the mbedtls default); confirm it with a capture or
  with a check of the console's acceptance.
- **The salt must be random.** GP2040-CE fills only one byte of it from
  `rand()` after `srand(0)`. Use the hardware RNG (the ROSC on the
  RP2040; the TRNG on the RP2350).
- **Timing.** RSA-2048 with CRT on an RP2040 takes a large part of a
  second. The console polls 0xF2, so this is acceptable. Run it away
  from the input path.

### 2.6 The dongle relay

- **Finding a dongle.** A HID interface whose report descriptor has a
  vendor usage page 0xFFF0 and report 0xF3. Keep all candidate
  interfaces. A device can have two of them (the Magic-X has two).
- **After the dongle connects,** GP2040-CE reads its report 0x03 once
  (48 bytes). It does not record why. Test without this read.
- **The exchange with the dongle** is the console's exchange, with the
  pad as the host:
  1. GET 0xF3 (8 bytes).
  2. SET 0xF0 for pages 0–4, with the console's nonce ID. Calculate the
     CRC32 again for each page.
  3. GET 0xF2 (16 bytes) until the status is 0. GP2040-CE polls each
     10 ms. Status 1 is an error: drop this nonce.
  4. GET 0xF1 for pages 0–18 (64 bytes each). Copy the 56 data bytes of
     each page into the answer block.
- **Failures.** A transfer with no completion after 500 ms is lost.
  After 3 lost transfers, or 2 signing errors, try the next dongle.
  Try each dongle at most once for each nonce.
- **The order matters.** While the pad reads 0xF1 from the dongle, it
  overwrites the nonce. A retry after that point must wait for the
  console's next nonce.

## 3. PS5 with the "general" identity (low confidence)

This is a different protocol. GP2040-CE has it from one adapter. Treat
all of it as unverified.

- **The dongle** is one adapter, found by its USB ID. GP2040-CE has two
  different values: `28B1:0101` in the descriptor and `2B81:0101` in the
  dongle check. One of them is a typo. A capture must decide.
- **The auth reports** are 0xF0, 0xF1 and 0xF2, as in §2, but the pad
  relays them one at a time:
  - The pad sends each SET 0xF0 to the dongle (64 bytes).
  - Data byte 0 of 0xF0 (the step) tells what follows: step 1 with byte
    2 equal to 3, step 2 or step 3 means "poll 0xF2 after 500 ms". Step
    1 means 4 reads of 0xF1. Step 3 means 1 read.
  - A GET from the console gets the dongle's last answer. Then the pad
    fetches the next answer from the dongle. So the answers lag by one
    request.
- **Each input report is signed.** The pad sends each new input report
  to the dongle on its interrupt OUT endpoint. The dongle returns a
  64-byte input report, and the pad sends that report to the console.
  GP2040-CE sends each changed report, then the same report 4 more
  times.

## 4. Xbox 360 (XSM3)

### 4.1 Transport

The pad receives vendor control requests on EP0 with the recipient
"interface", wIndex `0x0103`. The low byte is interface 3, the security
interface (class 0xFF, subclass 0xFD, protocol 0x13). The pad already
has this interface in its four-interface 360 layout.

These request codes do not collide with the pad's own EP0 codes
(0x01, 0x4D, 0x70, 0x72).

| bRequest | Direction | wValue | Length | Content |
|---|---|---|---|---|
| 0x81 | IN | 0x5B17 | 29 | the identification packet |
| 0x82 | OUT | 0x0003 | 34 | the challenge init |
| 0x83 | IN | 0x5C28 or 0x5C10 | 46 or 22 | the answer to 0x82 or to 0x87 |
| 0x84 | IN | 0x0003 | 0 | keep-alive ("all good") |
| 0x86 | IN | 0x0000 | 2 | the state, a u16: 1 busy, 2 ready |
| 0x87 | OUT | 0x0003 | 22 | the challenge verify |

For 0x81 and 0x83, wValue is `(0x5B or 0x5C) << 8 | (length − 6)`.

If the pad has no answer yet, it stalls 0x81 or 0x83.

### 4.2 The sequence

```
console                         pad
  IN  0x81 ───────────────────▶  identification (29)
  OUT 0x82 (34) ──────────────▶  start the init answer
  IN  0x86 ───────────────────▶  1 … until 2
  IN  0x83 ───────────────────▶  init answer (46)
  IN  0x84 ───────────────────▶  (no data)
  OUT 0x87 (22) ──────────────▶  start the verify answer
  IN  0x86 ───────────────────▶  1 … until 2
  IN  0x83 ───────────────────▶  verify answer (22)
```

The console repeats the verify step from time to time.

### 4.3 The packet format

Each packet is a 5-byte header, a payload, and a 1-byte checksum.

- Header: two magic bytes, two bytes that are not known, and the
  payload length in byte 4. The pad's packets start with `49 4B` (the
  identification) or `49 4C` (the answers).
- Checksum: the XOR of all the payload bytes. It is the last byte.

| Packet | Payload |
|---|---|
| identification (0x81) | 23 bytes: serial (12), unknown (2), category (1), VID (2), PID (2), unknown (4) |
| init (0x82) | 24 encrypted bytes (16 console random, 8 console ID), then 4 MAC bytes |
| init answer (0x83) | 32 encrypted bytes, then an 8-byte ACR |
| verify (0x87) | 8 encrypted bytes, then an 8-byte MAC |
| verify answer (0x83) | 8 encrypted bytes, then an 8-byte MAC |

### 4.4 The local responder (XSM3)

The algorithm comes from libxsm3 (LGPL-2.1, InvoxiPlayGames). It needs
four 16-byte keys from the 360's key vault, a 256-byte S-box and a
128-byte table. **This page does not copy them.** They are Microsoft's
data. See §7 for the decision that this needs.

Primitives:

- **Crypt(K, data)**: two-key triple DES (K1, K2, K1) in CBC mode with
  IV 0. The key bytes get DES parity first.
- **Mac(K, salt, data)**: a retail MAC.
  1. `t` = 0. With a salt: add 1 to the salt as a big-endian u64, store
     it back (it is a counter), and set `t` = DES(K1, salt).
  2. For each 8-byte block: `t` = DES(K1, `t` XOR block).
  3. `t[0]` XOR= 0x80.
  4. The output is 3DES(K1, K2, K1) of `t`.
- **Acr(console ID, identification, key)**: an 8-byte value made by a
  custom byte cipher ("parve", with the S-box) and a "chain and sum"
  MAC over the 128-byte table. Port it from the reference and test it
  with known vectors.

The init (0x82):

1. Check the checksum. Decrypt the 24 bytes with the vault key "1D".
   This gives the console random `Rc` (16 bytes) and the console ID
   (8 bytes).
2. Check the MAC with the vault key "1E": the last 4 bytes of the MAC
   must equal the 4 bytes after the encrypted data.
3. Make two keys from the console ID. Let `H` = SHA-1(console ID).
   `KA` = Crypt(root key "23", `H[0..16]`).
   `KB` = Crypt(root key "24", `H[4..20]`).
4. `E1` = Crypt(`KA`, `Rc`). `E2` = Crypt(`KB`, the two halves of `Rc`
   swapped).
5. Make a random `Rp` (16 bytes) with the hardware RNG.
6. Let `P` = `Rp ‖ Rc` (32 bytes). Keep `S` = SHA-1(`P`).
7. The answer payload is Crypt(`E1`, `P`), then
   Acr(console ID, identification, Mac(`E2`, no salt, the encrypted bytes)).
8. Change the state for the verify step: `Rc[0..4]` = `Rp[12..16]` and
   `Rc[4..8]` = `Rc[12..16]`.

The verify (0x87):

1. Check the checksum. Decrypt the 8 bytes with key `Rp`. Put the
   result in `Rc[8..16]`.
2. Check the MAC: Mac(`S[0..16]`, salt `Rc[0..8]`, the 8 encrypted
   bytes) must equal the 8 MAC bytes. This step adds 1 to the salt.
3. Let `A` = Acr(console ID, identification, `Rc[8..16]`).
4. The answer payload is Crypt(`E1`, `A`), then
   Mac(`E2`, salt `Rc[0..8]`, Crypt(`E1`, `A`)). This step adds 1 to the
   salt again.

The identification packet: GP2040-CE uses the one of an official wired
controller. It replaces the serial with 12 letters made from the chip's
unique ID, and it sets VID `045E` and PID `028E`.

#### 4.4.1 As built (M6, 2026-11-04)

The algorithm is in the `xsm3` crate (`~/Projects/xsm3`, a local
project with no remote). The firmware uses it only in a build with the
`xsm3` feature (`mise run uf2:xsm3`). The default build and CI do not
change: Cargo resolves the optional dependency to a stub
(`pad-rp/xsm3-stub`), and the xsm3 build replaces the stub with a
`--config` patch.

- **The key material** is a [secret](glossary.md): the user loads it
  with `padctl xsm3 load FILE` (the channel's `PutSecret`). It is 448
  bytes in this order: `k_1d`, `k_1e`, `k_root_23`, `k_root_24` (16
  each), the S-box (256), the table (128) (`padii-proto/PROTOCOL.md`,
  "The XSM3 secret"). It is one value of the settings storage, key
  `0x0100`. A firmware flash keeps it. It is not config: no section,
  no config backup, no `config_gen`, no unsaved mark. A factory reset
  erases it. The channel never sends it back: `SecretStatus` gives
  "stored" and its CRC-32 only.
- **At boot, on core 0**, before core 1 starts: in XInput only (not
  XInput++, not another mode), the pad reads the key material into a
  static `KeyMaterial`. A load or an erase takes effect at the next
  plug-in. With no key material, the pad logs it once, and every
  request below stalls, as before.
- **The identification packet** is the crate's, with VID `045E`, PID
  `028E` and a serial of 12 letters `A` to `Z`: the 64 bits of the
  flash's unique ID in base 26. The USB serial string stays `PADP`.
- **Core 0, EP0** (`pad-rp/src/xsm3/exchange.rs`): the vendor requests
  to the interface with wIndex `0x0103`, in XInput only. Core 0 only
  copies:
  - 0x81: the identification packet.
  - 0x82 (34 bytes), 0x87 (22 bytes): copy the challenge, set the
    state to busy, and wake core 1. Another length stalls.
  - 0x86: the state, 2 when the answer to the last challenge is there,
    else 1 (at connect too), as GP2040-CE (2026-11-04).
  - 0x83: the last answer (46 or 22 bytes). It stalls while the state
    is busy or before the first answer.
  - 0x84: no data.
  - `wValue` is not checked. The data length is the answer's, cut to
    `wLength`.
- **Core 1** (`pad-rp/src/xsm3/mod.rs`): a task that owns the
  `Session`. For an init it takes 16 random bytes from the ROSC. It
  computes the step, then publishes the answer and sets the state to
  ready. An init takes about 5 to 7 ms and a verify 2 to 3 ms on the
  RP2040 (the crate's estimate). The step does not yield, so the
  lights and the screen wait for it once; core 0's input pass does not.
- **A refused step** (a bad checksum, a bad length, a bad MAC, a verify
  before an init): the pad logs it with defmt, keeps the state busy,
  stalls 0x83, and counts it. `padctl xsm3 status` shows the counts
  and the last refusal. Wrong key material shows as a `mac` refusal
  of the init: the crate cannot see wrong keys in another way.
- **A bus reset** ends the connection: the next challenge gets a new
  session, and an answer of the old connection is dropped. A new
  challenge before the answer replaces the old one in the same way.
- **The cost** (2026-11-04, RP2040): the xsm3 build has 20,032 bytes
  more flash and 2,576 bytes more RAM than the default build. The
  channel's `Service::run` frame grows by 528 bytes to 9,324 (the limit
  is 16,384).

The console round is the owner's ([M6 rounds](../m6-rounds.md)).

### 4.5 The relay to a 360 controller

The pad sends the same requests to the controller on the host port
(interface recipient, wIndex `0x0103`):

1. On connection: read 0x81 (the controller's identification). Give it
   to the console.
2. On a console 0x82: send it to the controller, poll 0x86 until it is
   2 (GP2040-CE polls each 100 ms, at most 60 times), then read 0x83
   (46 bytes) and send 0x84.
3. On a console 0x87: the same, with a 22-byte 0x83.
4. Keep the console's 0x82. If the controller reconnects, send it again.

## 5. Xbox One / Series (GIP)

### 5.1 Transport

- One vendor interface: class 0xFF, subclass 0x47, protocol 0xD0. One
  interrupt IN endpoint and one interrupt OUT endpoint, 64 bytes each.
- Windows asks for the MS OS 1.0 extended compatible ID. The answer is
  `XGIP10`.
- Every message in both directions is a GIP packet.

### 5.2 The packet

| Byte | Content |
|---|---|
| 0 | command |
| 1 | flags: bits 0–3 client ID, 0x10 "ACK requested", 0x20 system message, 0x40 first chunk, 0x80 chunked |
| 2 | sequence number (1–255; 0 is skipped) |
| 3… | payload length, a varint |
| … | chunked only: the chunk offset, a varint |
| … | payload |

**The varint** has 7 bits in each byte, least significant first. Bit 7
set means "one more byte". GP2040-CE does not know this. It uses
`| 0x80` and `+ 0x100` arithmetic that gives the same bytes. Decode
varints in general form. A real device can use the shortest form.

**Chunks** carry a message that is larger than one packet:

- At most 58 (0x3A) payload bytes are in each chunk.
- The first chunk has flags 0x80 | 0x40. Its offset field is the total
  message length.
- The other chunks have the offset of their first byte in the message.
- An end packet follows the last chunk: payload length 0, and the offset
  field is the total length.
- GP2040-CE always makes the length and offset varints fill bytes 3–5
  together. It writes the length in two bytes (`len | 0x80, 0x00`) when
  the offset needs only one byte. The payload then starts at byte 6.
- GP2040-CE asks for an ACK on the first chunk, on each fifth chunk, and
  on the last chunk.

**The ACK** (command 0x01, flags 0x20, the sequence of the packet that
it acknowledges, length 9):

| Payload byte | Content |
|---|---|
| 0 | 0x00 |
| 1 | the command that is acknowledged |
| 2 | 0x20 |
| 3–4 | the bytes received so far, u16 little-endian |
| 5–6 | 0x00 0x00 |
| 7–8 | chunked only: the bytes still to come, u16 little-endian |

The sender waits for an ACK before it continues. GP2040-CE gives up the
wait after 2 s.

### 5.3 Commands

| Code | Name | Notes |
|---|---|---|
| 0x01 | ACK | §5.2 |
| 0x02 | ANNOUNCE | device → host. Payload: device address (6 bytes), unknown (2), VID (2), PID (2), firmware and hardware versions |
| 0x03 | keep-alive / status | device → host each 15 s, payload `80 00 00 00` |
| 0x04 | descriptor | host asks with length 0; device answers in chunks |
| 0x05 | power mode | host → device; `00` = on |
| 0x06 | auth | both directions; relay only |
| 0x07 | virtual key | Guide: `01 5B` press, `00 5B` release, system flag |
| 0x09 | rumble | host → device |
| 0x0A | LED | host → device: mode, brightness |
| 0x1E | auth (second kind) | both directions; relay only |
| 0x20 | input report | device → host |

### 5.4 The start of a connection (the pad as the device)

1. About 500 ms after the USB reset, the pad sends ANNOUNCE.
2. The console asks for the descriptor (0x04). The pad sends its
   descriptor in chunks. The descriptor is a fixed blob. Take it from a
   capture of a licensed controller.
3. The console sends power-on (0x05) and LED (0x0A).
4. The console starts authentication (0x06 / 0x1E packets). The pad
   relays them (§5.5).
5. Until authentication is done, the pad sends only neutral input
   reports.

**When is it done?** GP2040-CE says "done" when the console sends a
0x06 packet whose whole payload is `01 00`. This is a guess from
observation. A capture must confirm it.

**The console authenticates once per connection.** If the dongle
arrives after the console has started, the pad must disconnect from USB
and connect again (GP2040-CE waits 250 ms) to start a new
authentication.

### 5.5 The relay

There is no local signer: the secret is in a chip in the controller.
There are two ways to relay. The dongle decides which one it needs.

- **Raw relay** (a real controller; GP2040-CE finds it by a manufacturer
  string "Microsoft", "Brook" or "PowerA"). The pad copies each auth
  packet (0x06, 0x1E, and the ACKs of these) as it is, in both
  directions. The controller makes its own ACKs.
- **Rebuilt relay** (Mayflash and MagicBoots adapters; USB VID 0x0079,
  or ANNOUNCE vendor 0x33DF). The pad receives the whole message,
  acknowledges it itself, and sends it again on the other side with its
  own chunks, sequence numbers and ACK waits.

Keep the dongle list in data, not in code (a table or the board/model
files), because new adapters come out.

### 5.5a Compared with the PS4 relay

Both are relays, but the work is different.

| | PS4 relay | Xbox One relay |
|---|---|---|
| Shape | one nonce in, one signature out; the pad drives the dongle with feature-report requests | a handshake of several round trips; messages go in both directions on the interrupt endpoints, the same endpoints as the input |
| Framing | fixed 64-byte pages with a CRC32 | GIP: sequence numbers, varint lengths, chunks, ACKs |
| Dongle start | plug in and use | the pad starts the dongle as a GIP host (§5.6) |
| Dongle kinds | one behaviour | two: raw relay and rebuilt relay (§5.5) |
| Repeats | the console sends a new nonce from time to time | once for each connection; a late dongle needs a USB reconnect (§5.4) |
| End of the exchange | the console reads the last page | not clear; the `01 00` test is a guess (§5.4) |
| Local signer | possible with the user's DS4 keys | not possible |

So the Xbox One relay is a message pump with GIP framing on both sides,
not a request-and-answer loop. It has more protocol logic than the PS4
relay, but no secrets and no key question.

Two points to check with a capture:

- GP2040-CE's comments say "console (or Windows)". Windows can also
  start the auth handshake. A capture on a PC can show it. A PC is
  easier to get than a console.
- The pad's USB identity on the Xbox. GP2040-CE announces the Mayflash
  vendor ID (0x33DF). This is a choice for the owner, not a protocol
  rule.

### 5.6 The start of a dongle (the pad as the host)

1. Wait for the dongle's ANNOUNCE. Answer it with a descriptor request
   (`04 20 01 00`). If no ANNOUNCE comes within 250 ms, send the request
   anyway (PowerA pads and the first Xbox One pad do not announce).
2. When the descriptor ends, send power-on (0x05, payload `00`), LED on
   (0x0A, `00 01 14`) and the rumble enable (0x09,
   `00 0F 00 00 00 00 FF 00 EB`). GP2040-CE also sends a 15-byte power
   packet whose meaning is not known; test without it.
3. Acknowledge each dongle packet that asks for an ACK.
4. The dongle is now ready. Only now send ANNOUNCE to the console.

## 6. What the implementation must not copy

These are GP2040-CE habits. The protocols do not need them.

- No sleep and no blocking transfer on the input core. A deadline is a
  time value that a state machine checks.
- One owner of the USB host stack. Other code sends it messages.
- No shared mutable struct between the cores. Use a channel or a
  one-writer cell (as `zen.rs` does).
- A protocol state machine has no USB calls. It takes events and gives
  actions, so the host tests can feed it captured exchanges.
- An explicit "failed" state, separate from "idle". The OLED and the
  logs can show it.
- No heap in the steady state.
- A save that must wait for authentication says so. It does not fail
  without a message.

## 7. Decisions and open points

**Decided (owner, 2026-10-30):**

- The Xbox 360 gets both forms:
  1. A local responder: a Rust port of libxsm3 in its own LGPL-2.1+
     crate and repository (`~/Projects/xsm3`). It is published only
     after the key question is clear (`libxsm3-notes.md` §6).
  2. The relay to a real wired 360 controller on the host port. The
     owner gets a controller later.
- The Xbox One / Series is relay only (§5.5a).

**Open:**

1. **XSM3 key material.** The local responder needs Microsoft key vault
   keys and tables. The crate takes them as a value from the caller, so
   the question does not block the code. The owner decides before the
   publication where the keys come from. **Decided for the firmware
   (owner, 2026-11-04):** the user loads them into the pad's flash with
   padctl; no repository has them (§4.4.1). The publication of the
   crate is still open.
2. **The order of the work.** All three relays (PS4/PS5, Xbox 360, Xbox
   One) need the same USB host port on PIO, owned by one embassy task.
   That port is the main risk. The PS4 relay is the simplest first test
   of it. The `xsm3` crate is the only part that needs no host port and
   no hardware.
3. **PS4 key material.** The keys of the user's DS4 are a secret in the
   pad's flash. Decide where they live (the config schema or their own
   area) and whether `padctl get` or a backup can read them.
4. **The USB host port.** All relays need it. This is the risk of design
   §9.1 and §10.
5. **Captures to make** before the code: a licensed PS4 stick (0x02,
   0x03, 0x12, 0xA3, and one full auth exchange), a wired 360 pad (one
   full XSM3 exchange), and an Xbox One controller (ANNOUNCE, the
   descriptor, and one full auth exchange with its chunks and ACKs; on
   a console, and on a Windows PC to see if Windows authenticates).
6. **The Xbox One USB identity** that the pad presents (§5.5a).

## 8. The signer to buy (research, 2026-10-30)

A research for the owner's buying decision. No value is tested.

- **A DualSense cannot sign for the pad.** The PS5 authenticates a wired
  DualSense (feature reports 0xF0, 0xF1, 0xF2, 0xF4, 0xF5), and each
  input report has an 8-byte MAC that only the signer can make. A stock
  DualSense signs only its own inputs. No public project relays it.
  GP2040-CE lists the DualShock 4, the DualSense and the DualSense Edge
  as not supported on its host port. Sources: the GP2040-CE console FAQ
  (2026-02-25), GP2040-CE PR #1808 (2026-10-27), GIMX issue #672.
- **A DualShock 4 on a PS5** works only in PS4 games (Sony, PlayStation
  Blog, 2020-08-03). A PS4-protocol pad works in PS5 games only as a
  licensed "categorized" device (arcade stick, wheel, flight stick), in
  the games that allow them, and only with a categorized signer. A
  DS4 signer is not categorized.
- **The PS5 devices that work**, by protocol:
  - *DualSense path* (§3): the Mayflash MagicBoots S5 and the Besavior
    P5General. The dongle signs each input report. All PS5 games (the
    P5General with no rumble). The S5 needs a DES unlock first; its
    GP2040-CE support is an open PR.
  - *Categorized PS4 path* (§2): a licensed PS4 arcade stick, wheel or
    flight stick, or the Mayflash MagicBoots v1.1 (discontinued). PS4
    games, and the PS5 games that allow specialty controllers (most
    fighting games).
- **Risks:** Sony changed the rules in firmware updates before
  (2021, 2024); the dongles can stop working after an update.
