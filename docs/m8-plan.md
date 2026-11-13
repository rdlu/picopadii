---
title: "M8 plan"
weight: 3
---

The plan for M8, **the WebUSB page** ([roadmap](roadmap.md)). Open,
2026-11-05. **The firmware's part is done (2026-11-12): the page and its
exit test are gamepadii's (owner, [decisions](decisions.md#2026-11-12)).** The goal: a web page in Chrome reads, changes and saves the
pad's config through WebUSB, while the user plays. The exit test: the
page reads, changes and saves the S16 config in Chrome on Linux and
Windows, in HID mode and in the XInput++ mode.

## What is there already

- **The page is gamepadii's.** It is the web surface of the gamepadii
  GUI (gamepadii D13, D14): a Leptos page (`mise run gui:web` in
  gamepadii). gamepadii runs padii-client, unchanged, in a Web Worker. A
  JS bridge (`ep0-bridge.js`) gives each control transfer to the page's
  async WebUSB, and the worker waits with `Atomics.wait`. The page must
  be cross-origin isolated (COOP and COEP). gamepadii tests it on the
  virtual pad with `mise run test:web-ep0`: Hello, Status, a backup,
  global writes, Revert, Save and a restore.
- **The firmware needs no change for the page.** The channel uses
  vendor requests with the device as the recipient (`0xC0` and `0x40`,
  design §8.10). Chrome always allows these, also on a device with a
  HID interface. The PC modes have the vendor interface with the MS OS
  2.0 set (WinUSB and `DeviceInterfaceGUIDs`), which Chrome on Windows
  needs. A frame is 512 bytes at most; WinUSB's limit is 4 KB.
- **Linux:** the udev rule (`tools/udev/70-picopadii.rules`) gives the
  user access (`uaccess`) to each identity, as Chrome needs.

## Chrome's rules (research, 2026-11-05)

From the Chromium source (`main`, 2026-11-05) and the WebUSB spec:

| Rule | Effect on the pad |
|---|---|
| A vendor request to the device needs no claimed interface, and no protected class blocks it. | The channel works in every mode where Chrome can open the device. |
| On Windows, Chrome opens a composite device only through a WinUSB function, or a device that has WinUSB as a whole. | HID, Keyboard and XInput++ work (the vendor interface has WinUSB). |
| A device whose whole driver is xusb22 is "unsupported": `open()` fails. | **The Xbox mode (`045E:028E`) cannot use the page on Windows.** On Linux it works. |
| Chrome lists a device with no WebUSB BOS capability. | The capability is not necessary. It adds only the landing-page notice: "go to <url>" when the pad is connected. |
| The HID class is protected: no claim of the HID interface. | The page never claims it; it uses EP0 only. |
| Blink sends a control transfer with no timeout. | The firmware must answer or stall each request; it does (design §8.10). |
| macOS | Not checked: no source settles it. The page is expected to work; a test on a Mac decides. |

## The parts

| Part | What it covers | Status |
|---|---|---|
| A | **padii-client on wasm32.** `random_u16()` reads `SystemTime`, which panics on `wasm32-unknown-unknown`. The caller gives the nonce, or a wasm32 form has no clock. gamepadii's pin does not need to move for it (gamepadii has its own nonce). | Done 2026-11-05: on `wasm32`, `random_u16` does not exist (a web host gives its own nonce to `hello`), and the default `pause` does not wait. The gates build padii-client for `wasm32-unknown-unknown` (`check:changed`, `check`). |
| B | **The landing page** (owner decision): the WebUSB platform capability with `iLandingPage` in the modes with a WinUSB function, so Chrome shows "go to gamepadii.dlu.one" at plug-in. A descriptor change: gamepadii must know. | Not done: the owner decided "never" (2026-11-05). Users open the page by hand. |
| C | **The config identity as a boot mode** (owner decision; from M4): bulk endpoints and WinUSB for the whole device. The page does not need it. It is the way for an Xbox-mode user on Windows, and for a fast firmware transfer later. | Moved (owner, 2026-11-05): later, with gamepadii's firmware update. XInput++ covers Windows for the page. |
| D | **The guide**: a page on the web page: Chrome only, the modes that work on each system, the udev rule on Linux. A milestone is done only when the guides cover it (roadmap, M5). | Done 2026-11-05: [Settings from a web page](advanced/web-page.md) in Advanced. |
| E | **The exit test** (a hardware round): the owner opens gamepadii's page in Chrome on Linux, then on Windows, in HID mode and in XInput++ mode. Read, change and save a setting; the pad shows it; a restart keeps it. Then the Xbox mode on Linux. The page writes the config, so the round needs the owner's OK and a config backup first. | After A and D |

## The order

A and D are done. E needs gamepadii's page on a URL the owner can open (a local `mise run gui:web` is enough on Linux;
Windows needs the page on a host or on the LAN with HTTPS or
`localhost`, because WebUSB needs a secure context).

## The exit test, round 1 (Linux, 2026-11-05 and 2026-11-06)

The owner opened gamepadii's page (`mise run gui:web`, `localhost:1430`)
in Chrome on Linux. The S16 ran build `b093ec5f82f1`.

| Step | Mode | What to do | Result |
|---|---|---|---|
| 1 | XInput++ | Connect, select the pad | Fail at first: "Unable to claim interface". A gamepadii bug: the page claimed the first vendor-class interface, which is XInput (the `xpad` driver holds it). Fixed in gamepadii `5348e61` and `3ec7f62`. Then pass. |
| 2 | XInput++ | Open Pad settings | Pass: the page shows the pad's settings. |
| 3 | XInput++ | Change a setting, Review and write, Write and save | Not done. |
| 4 | XInput++ | Read again, then reconnect | Not done. |
| 5 | HID | Steps 1 to 4 | Not done. |
| 6 | Xbox | Connect | Not offered: gamepadii's page leaves the Xbox mode out of its device filter. |

After the round, `pad:get` showed the same settings as before it. The
owner stopped the round to fix other gamepadii issues first. The next
round does steps 3 to 5, then the Windows part.
