---
title: "Settings from a web page"
weight: 6
description: "Change the settings of the pad from a web page in Chrome, through WebUSB, while you play: the browsers, the systems and the modes that work."
keywords: [WebUSB, web page, Chrome, Edge, browser, gamepadii, WinUSB, XInput++, udev, control channel]
---

A web page in the browser can read and change the settings of the pad
through **WebUSB**. It uses the same control channel as padctl, so it
works while you play. The page does not come from the pad: the pad has
no web server. gamepadii, the configuration program, has such a page.

## The browsers

WebUSB is in the browsers that come from Chromium: Chrome, Edge, Opera,
Brave and Vivaldi. Firefox and Safari do not have it.

The browser asks you to select the device the first time. Select the
pad in the list. The page cannot see a device that you did not select.

## The systems and the modes

The pad must be in a mode that the browser can open. A console mode is
for a console, so it does not matter there.

| Mode | Linux | Windows | macOS |
|---|---|---|---|
| HID | Yes | Yes | Not tested |
| XInput++ | Yes | Yes | Not tested |
| Keyboard | Yes | Yes | Not tested |
| Xbox | Yes | **No** | Not tested |

- **Xbox on Windows:** Windows gives the whole pad to its Xbox 360
  driver, and Chrome cannot open a device with that driver. Use
  XInput++: it is the same Xbox pad for games, and it has the channel.
  Hold <kbd>R1</kbd> while you connect the pad, or see
  [the boot keys](../guide/boot-keys.md).
- **Xbox on Linux:** WebUSB can open the pad, but gamepadii's page does
  not offer the Xbox mode yet. Use XInput++ or HID.
- **Windows** needs no driver install. The pad tells Windows to use its
  WinUSB driver for the channel.
- **Linux** needs the udev rule, as padctl does: see
  [the udev rule](padctl.md#the-udev-rule).

## If the page does not find the pad

1. Make sure the browser is one from the list above.
2. Make sure the mode is in the table, with a "Yes" for your system.
3. On Linux, install the udev rule, then connect the pad again.
4. Close the other tabs with the page, then reload the page.

More: [design §8.1, the transports](../design/control-channel.md#81-two-transports-one-protocol).
