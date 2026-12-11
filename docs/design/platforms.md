---
title: "Platforms and tiers"
weight: 3
---

## 5. Platform scope and the priorities

**Priorities (decided 2026-10-25): PC and Nintendo Switch first.** The
user's daily platforms are the PC, a Switch 1 and a Switch 2. The user
owns no PlayStation and no Xbox, so those identities are **parked**: no
work and no milestone until there is a need (design room only, see
below).

**Update (owner, 2026-10-30):** the PlayStation and Xbox identities are
no longer parked. They are M6, console authentication through relays,
with the wire protocols in [§5.3](console-auth.md). The owner borrows
or buys the consoles. The PS5's own identity and wireless stay parked.

**The goal of an identity is to work on its host, not to copy another
firmware.** The test of the XInput identity is Windows (xusb22), Linux
(xpad) and Steam/SDL, not a byte-for-byte match with GP2040-CE. We use
descriptors that pass on those hosts. M0 found that the smaller XInput
sets work on Windows and Linux, but kept the four interfaces of a wired
Xbox 360 pad as the default until Steam and games are tested with less
([decisions](../decisions.md)). A GP2040-CE capture is a reference, not
a requirement.

| Priority | Identity | USB class | Needs | Difficulty |
|---|---|---|---|---|
| 1 | XInput (for the PC) | vendor 0xFF/0x5D | the gamepad interface, maybe the security interface for Windows (M0 decides); 20-byte report; rumble and LED input | medium |
| 1 | HID gamepad (DInput) | HID | 9-byte report: 14 buttons, hat, two sticks, two analog triggers; `1209:0001` | small |
| 1 | Keyboard | HID boot keyboard | 8-byte boot report, 6 keys and the modifiers (6KRO); an NKRO bitmap and media keys only if a profile needs them; `1209:0002` | small |
| 1 | Switch (HORI Pokken) | HID | 8-byte report in, 8 out, 1 ms; `0F0D:0092`. Test on the Switch 1 **and** the Switch 2 | small |
| 2 | Switch 2 Pro | HID (+ bulk) | the C button, GL/GR, the controller image. Wanted (owner, 2026-10-25), in M4; the HORI identity already works on the Switch 2. GP2040-CE added it on 2026-10-11, partly a draft | medium-large |
| 3 | Switch Pro (Switch 1) | HID | handshake, subcommands, SPI flash emulation, 5 ms rate rule. A hitbox gains little: rumble and the Pro layout | medium-large |
| 3 | SInput | HID | an open protocol that SDL 3 knows | later, if wanted |
| M6 part 1 | PS3 | HID | 49-byte report, canned feature reports, Linux quirk. Built 2026-11-06, not tested on a PS3 (§5.4, [PS3 notes](ps3-notes.md)) | medium |
| parked | PS4 / PS5 | HID | 64-byte report, feature reports 0xF0–0xF3, authentication through the host port (PS5: mandatory), 5 ms keep-alive | large |
| parked | Xbox 360 (the console) | as XInput | XSM3 authentication (LGPL reference) or a real 360 pad on the host port | large, licence question |
| parked | Xbox One / Series (GIP) | vendor 0xFF/0x47/0xD0 | GIP framing, authentication relay through the host port | large |

Priority 1 needs no host port and no cryptography.

**What parked means.** The design keeps room, at almost no cost: the
host port's PIO block and pins stay reserved in the board file, and the
`Identity` trait keeps its `tick` and `control` hooks (§6.6, §9.1). No
code is written. A parked identity comes back if the user gets the
console, or if a friend's console makes a test worth it. A quick win for
a test evening: the PS4 identity without authentication works for about
8 minutes, which is enough for a check.

What each platform gets:

| Platform | Now | Parked work would add |
|---|---|---|
| PC (Windows, Linux, macOS, Steam) | full: XInput, DInput, keyboard | — |
| Nintendo Switch 1 | full, with the HORI identity | Switch Pro: rumble and the Pro layout |
| Nintendo Switch 2 | the HORI identity (works, M1 round 4) | Switch 2 Pro: the C button, GL/GR |
| PlayStation 3 | no | full |
| PlayStation 4 | no | about 8 minutes without authentication; full with a dongle |
| PlayStation 5 | no | full, through a dongle |
| Xbox 360 | no (the PC XInput identity does not pass the console's authentication) | with a real 360 pad as the dongle |
| Xbox One / Series | no | full, through a dongle |

### The HID identities (M1)

The three HID identities are in `crates/padii-identity` (`hid_gamepad`,
`keyboard`, `hori`); each module comment gives the report layout and the
source of each byte. In short:

- **HID gamepad** (`1209:0001`). Button usages are picked so that Linux
  `hid-input` gives each logical button the evdev code that xpad gives an
  Xbox 360 pad (`BTN_SOUTH`… `BTN_THUMBR`, Misc1 as
  `BTN_TRIGGER_HAPPY1`), and the axes are xpad's too (sticks `ABS_X/Y`,
  `ABS_RX/RY`; triggers `ABS_Z/RZ`). So SDL's evdev guess maps it with no
  database entry. Checked through hid-generic on the virtual pad. Not
  checked yet: the button numbers that Windows shows (the usages skip 3,
  6 and 16).
- **Keyboard** (`1209:0002`). The boot report of HID 1.11, 6KRO with
  `ErrorRollOver`, the keys of a keymap (a default until the profile
  gives one). NKRO is not worth it now: with SOCD cleaning, a profile needs
  seven keys at once only for a seven-button chord, and an NKRO report
  needs a second interface to keep the boot report for BIOS and KVMs.
- **Switch (HORI)** (`0F0D:0092`, "HORI CO.,LTD." / "POKKEN
  CONTROLLER"). No public byte dump of a real pad was found. The 86-byte
  report descriptor is the widened one (16 buttons) of
  progmem/Switch-Fightstick, which Switch 1 consoles take since 2017; SDL's
  reader for this ID agrees on every byte of the report; GP2040-CE has the
  same descriptor. Our choices: 1 ms endpoints (Switch-Fightstick: 5 ms),
  no serial. On Linux it binds hid-generic (checked on the virtual pad).
  **The Switch 1 and the Switch 2 must confirm it** (M1 hardware round).

### The Switch identities across a sleep (2026-10-30)

The Switch Pro and the Switch 2 Pro are stateful identities: the
handshake (or the init), the report mode, the player lights and, for
the Switch 2 Pro, the pairing key are state on the pad. **Only a
power-on clears that state.** A plug-in is a power-on, because the pad
takes its power from the bus.

A console sleep can suspend the bus, resume it, or reset it. What
embassy-usb 0.7 calls for each bus event (`Handler`, `device/mod.rs`;
the same calls as 0.6):

| Bus event | embassy-usb calls | The Switch state |
|---|---|---|
| Suspend | `suspended(true)` | stays |
| Resume | `suspended(false)` | stays |
| Bus reset | `reset()`, then `set_alternate_setting(i, 0)` | stays; the Switch Pro's waiting reply goes |
| SET_CONFIGURATION 1 (also a second time) | `configured(true)` | stays |
| SET_CONFIGURATION 0 | `configured(false)` | stays; the Switch Pro's waiting reply goes |

Since embassy-usb 0.7 (2026-12-11) a `SET_CONFIGURATION` also clears
the halts and starts each data toggle at DATA0 (design §10.2).

A bus reset disables the endpoints (embassy-rp). The input loop then
sends nothing until the host configures the pad again. When the host
polls again, the pad streams at once, with no new handshake.

The pad does not decide that the host starts over. The host shows it:
it sends the first handshake command again (the Switch Pro's `80 01`
or `80 02`; the Switch 2 Pro's `03 0D`). The state machines take each
command at any time, also in the middle of the stream. A waiting reply
goes before the next report.

The control channel's session (`Front::reset`) still ends at a bus
reset and at a lost configuration (§8). The consoles do not use the
channel.

What is known of the real controllers:

- **Switch Pro.** Linux's `hid-nintendo` calls `joycon_init` again at
  each resume of a USB controller. The patch that added it (2023,
  "reinitialize USB Pro Controller after resuming from suspend") says
  that a real Pro Controller on USB "will lose its internal status"
  while the computer suspends. So a host that suspends the bus must
  expect a new handshake. The pad takes it.
- **Switch 2 Pro.** Linux's resume does nothing for the Switch 2
  controllers. There is no public capture of a sleep.

Before 2026-10-30, the pad cleared the state at each bus reset and
lost configuration. After the console woke, the pad worked, but the
console showed "Synchronized" in both modes. The owner's 8BitDo in
Switch mode did not show it. Whether the old reset caused the message
is not known: the round decides ([M4 rounds](../m4-rounds.md)).

### What a Switch 1 does to a Pro Controller (2026-11-11)

The capture round, stage 1 ([M6 rounds](../m6-rounds.md#the-capture-round-stage-1-2026-11-11-pass))
logged a Switch 1 with the S16 in Switch Pro mode. The order is the
console's, so both sides of the pad use it:

- **The enumeration:** the device descriptor (18 bytes), a suspend and
  a second reset; the device descriptor (8, then 18 bytes), the address,
  the configuration (9, then 41 bytes), string 0, the configuration
  value 1, the configuration again, the HID report descriptor, string 0
  again, strings 1 to 3. No `SET_IDLE`, no `SET_REPORT`, no
  `GET_STATUS`.
- **The handshake,** 1.5 s later: `00 00` twice, `80 05`, `00 00`,
  `80 01`, `80 02`, then the subcommands about 16 ms apart, from `03
  30` to `40 01` (with seven SPI reads and `01 04`, the console's
  pairing data); 0.6 s later `48 01`, `21 21`, a rumble report and
  `30 01`. No `80 03`. Then a rumble report each 64 ms.
- **A device side finding:** the Switch repeats `21 21` (the MCU
  configuration) each 16 ms, because the S16 answers it with zeros. A
  genuine controller's reply is the fix (stage 2).

The host port copies the order toward a real controller
([§10.3.1](rust-stack.md#1031-the-choice-m6-2026-11-06),
[§10.3.2](rust-stack.md#1032-the-switch-host-m6-part-3-step-1-2026-11-07)).

### Remote wakeup (2026-11-03)

A press of Home (the Switch Pro) or Guide (XInput, XInput++) wakes a
host that suspended the bus, as a real Pro Controller wakes the Switch
with Home. Three conditions:

- **The identity declares it.** The device descriptor sets the remote
  wakeup bit (`bmAttributes` `0xA0`): XInput, XInput++ and the Switch
  Pro, as their captures do. The Switch 2 Pro's capture (S2) does not
  (`0xC0`), and the HID, keyboard, HORI and learn identities do not.
  A change of these bits is an identity change.
- **The host enabled it** with SET_FEATURE DEVICE_REMOTE_WAKEUP before
  the suspend. embassy-usb keeps this; a bus reset clears it.
- **Home went down while the bus is suspended.** Home held into the
  suspend is not a press. One wake for each suspend. No other key wakes
  the host: a bumped pad must not wake a PC (decision 2026-11-03).

How it runs (`pad-rp/src/wake.rs`, `main.rs`):

1. embassy-usb's handler calls (`suspended`, `remote_wakeup_enabled`,
   `reset`) keep the bus state in one byte. The USB task is its only
   writer.
2. The input loop reads it at each pass and decides with `Wake::pass`
   (host tests: `pad-rp/host-tests/tests/wake.rs`). It signals the USB
   task and does not wait.
3. The USB task runs embassy-usb's `run_until_suspend` and
   `wait_resume` itself. While the bus is suspended, it waits for the
   host's resume or the signal. On the signal it waits until 5 ms after
   the suspend (USB 2.0 §7.1.7.7), then calls `remote_wakeup`.
4. The patched embassy-rp sets SIE_CTRL.RESUME (§10.1). The controller
   drives the resume signal and clears the bit.

**Sticky Home (2026-11-04).** The owner's round on build 61dcdcf: the
Switch 1 woke only after about 10 Home presses, the Switch 2 (Switch 2
Pro mode) after 5 to 7. The cause: the input loop arms one report at a
time. In a sleep, the last report from before the sleep stays armed,
and a Home press cannot replace it. At the wake the console reads that
old report, sees no Home, and sleeps again. A tap that ends before the
next read is lost. Now a Home press stays in the reports until the host
has taken one report with Home in it (`wake::StickyHome`):

- A Home edge (up to down) sets it. The reports have Home also after
  the key is released.
- When the host takes a report with Home in it, it clears. Then the
  real state applies: a held Home stays, a released one goes.
- A bus reset drops the armed report: the press stays for the first
  report after the reset.
- The system layer's neutral pass clears it: the layer's reports stay
  neutral. Home inside the layer gives a neutral frame, so no edge.
- No timeout. If the host does not take a report, the press waits: a
  host that resumes late still gets the press it woke for.
- Only Home, in every mode, in a sleep or not. The timing does not
  change: the press clears at the pass that sees its report taken,
  which is the first pass that can arm a new report. So a press longer
  than one read gives the same reports as before (host test).
- A Switch Pro `81` reply has no state, so it does not carry the press;
  the next state report does.

**The wake counters (2026-11-04).** In RAM, from power-on, for the next
round. The menu's Stats page (Maintenance; the About page before
2026-11-10) shows them in its Now group:

| Row | Value | What it counts |
|---|---|---|
| Sleep | `3/2` | the host's suspends / the suspends the host ended itself (a resume or a bus reset) |
| Wakeup | `On 2` | the host's remote wakeup enable now / its SET_FEATURE DEVICE_REMOTE_WAKEUP requests |
| Home | `2/1` | the Home presses in a suspend that asked for a wake / that could not (no enable, or the identity does not declare it) |
| Signal | `2/0` | the resume signals sent / refused by embassy-usb |
| Reset | `4` | the bus resets |
| Config | `4/0` | SET_CONFIGURATION with a configuration / with 0 |
| Init | `4` | the Switch 2 Pro's init starts (`03 0D`); 0 in the other modes |

A count above 999 shows as `999+`, so the font of the page never
changes. Each counter has one writer on core 0 (the USB task, the input
task, or the Switch 2 Pro's command task); core 1 reads them. The
counts tell whether a console re-enumerates (Reset, Config) or starts
the identity's init again (Init) at each wake. padctl does not show
them: that is a wire change, and the owner reads them on the pad.

**Dark in a suspend (owner, 2026-11-04: "the gamepad should minimize
the energy consumption on console sleep").** 1.5 s after the host
suspends the bus (`suspend::GRACE_MS`, so a short suspend does not
flicker), the LEDs go off and the OLED panel gets its display-off
command (the zen off rule, `zen::Panel`). Core 1's lights task writes one
dark frame and then no frames; the screen sends no frames. At the
resume (the host's, the pad's own signal, or a bus reset) both come
back as they were. Before this, the firmware did nothing at a suspend.
Core 0's input loop keeps running, so Home is seen; embassy's executor
already sleeps the core between its ticks (WFE), and a lower clock is
not worth its risk. The USB 2.0 suspend limit is 2.5 mA: the pad does
not reach it (the RP2040, the RP2350 and the panel draw more). So this
is "as low as cheap", not the spec's suspend current.

**The wake sign (owner, 2026-11-04: "the 8bitdo blinks the home
button").** For 1.5 s after the pad sends the resume signal, after
embassy-usb refuses it, or after Home goes down in a suspend with no
wake possible, the pad shows a sign over everything, the dark state
too:

- The OLED shows the banner "Wake / sent", "Wake / refused" or
  "Wake / off".
- The keys that send Home and have an LED blink white 3 times in
  600 ms. With no such key, every key blinks, the same 3 times: the
  S16's Home key (A1) has no LED (owner, 2026-11-04: "it does not have
  led!"), and Home can come from the shift layer only. Over the effect while the pad is awake and in normal; in zen,
  zen off or a suspend the other keys are dark and the blink shows at
  the brightness setting. A brightness setting of 0 (the owner's LEDs
  off) shows no blink.

Core 1 starts the sign from a change of the counts (sent, refused,
off). There is no other path between the cores. After the sign the pad
is dark again if the host still sleeps.

**Linux.** The kernel lets a USB device wake the PC only when its
`power/wakeup` file says `enabled`; for most devices the default is
`disabled`. The file exists only for a device that declares remote
wakeup. To test (as root):

```sh
# Find the pad: its idVendor and idProduct (045e 028e for XInput).
grep -l 028e /sys/bus/usb/devices/*/idProduct
echo enabled > /sys/bus/usb/devices/<pad>/power/wakeup
systemctl suspend
```

The kernel enables remote wakeup on the pad before the suspend. The
USB controller and its PCI port must also be allowed to wake the PC
(`/proc/acpi/wakeup`, the firmware setup). A udev rule can write
`power/wakeup` at each plug-in.

### 5.1 Wireless (parked)

Parked 2026-10-25. Wireless is mainly a question of transports and
protocols. The RP2040 and the RP2350 have no radio, and the Haute42
COSMOX boards (the S16 too) have none, so those pads stay wired. The
first target, if this comes back, is a Pico W style board: an RP2040 or
RP2350 with the Infineon CYW43439 (Wi-Fi, Bluetooth Classic and LE).
embassy has a driver for it (`cyw43`) and a Rust BLE host (`trouble`);
their Bluetooth maturity is not checked yet.

| Transport | Hosts | Notes |
|---|---|---|
| Bluetooth LE HID (HID over GATT) | PC, Steam, phones | the connection interval is at least 7.5 ms, often more and less steady than USB |
| Bluetooth Classic as a Switch Pro Controller | Switch 1 (Switch 2 not checked) | the Switch does not accept generic Bluetooth gamepads; it needs the Switch Pro protocol (§5, priority 3) |
| 2.4 GHz radio with a USB dongle | every host | the dongle is a normal USB pad and can use our identities; two devices and a custom radio link |

Wired USB gives a report each 1 ms, so a fighting-game pad stays wired
first. The design keeps room at no cost:

- identities are free of any transport: `padii-identity` turns a frame
  into bytes, so a Bluetooth HID transport can reuse the report encoders;
- the board file can declare a radio later, as it declares the LED pin
  or the host port.

The Haute42 defaults today are: boot with B4 held gives PS5, R1 held gives
Xbox One, both with USB authentication through the USB-A host port. An
S16 user who moves to our firmware loses these two boot buttons. gamepadii
should say so when it installs the firmware.
