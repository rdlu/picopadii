---
title: "Goals"
weight: 1
---

## 1. The question

Can we take the goals and the intent of GP2040-CE, and write a clean
firmware in Rust that:

- runs on the RP2040 and the RP2350,
- supports the Haute42 COSMOX pads first (S16 tested, the other models
  built),
- keeps the pad working on PC (XInput and DInput) and on the Nintendo
  Switch 1 and 2 (PlayStation and Xbox are parked, §5),
- has no web UI, and uses gamepadii as the only configuration tool?

Short answer: yes. The one large risk was the USB host port for console
authentication. Authentication was made low priority (2026-10-18), and
then PlayStation and Xbox were parked (2026-10-25, §5), so that risk is
off the plan. Console tests need the consoles; the user has a Switch 1
and a Switch 2. The rest is well understood work. The current firmware is
about 50,000 lines of C++ plus large C libraries; the new one can be much
smaller because we remove the network stack, the web server, the web
app, and about half of the input modes and add-ons.

## 2. What GP2040-CE wants to be (goals and intent)

These are the goals we keep. They are the reason the project exists.

1. **One input frame per USB poll.** The pad reads the buttons, cleans the
   input, and sends a report at the host's rate (1 kHz on most modes).
   Nothing may add latency to this path.
2. **One logical pad, many USB identities.** The buttons map to a
   platform-free logical state (B1–B4, L1/R1/L2/R2, S1/S2, L3/R3, A1/A2,
   the D-pad, two sticks, two triggers). Each platform gets its own USB
   identity and report format.
3. **Correct direction cleaning.** SOCD modes (up priority, neutral, last
   wins, first wins, bypass), 4-way mode, D-pad as left or right stick, and
   axis inversion.
4. **Profiles and hotkeys.** Several pin maps on the pad, switched live by
   a button combo, with no restart.
5. **Boot-time choices.** Hold a button at plug-in to choose the input
   mode; a hotkey or a button at plug-in to enter configuration or the
   bootloader.
6. **Feedback to the player.** Per-button RGB LEDs with animations, an OLED
   that shows the layout and the state, player LEDs, rumble.
7. **Extra inputs.** Analog sticks (ADC), turbo, macros, focus mode, dual
   directional, tilt, rotary encoders, external ADCs, retro pads, a USB
   keyboard or a USB gamepad plugged into the pad.
8. **Console authentication.** PS4/PS5 and Xbox One demand a signed
   handshake. GP2040-CE forwards it to a real controller or a dongle on a
   second USB port (the "host port").
9. **Configuration without code.** A board config at build time, and a
   web UI at run time that reads and writes every setting.
10. **Many boards.** 58 board configs, most of them one header file.

For our firmware, goals 1–6 and 8 are the core. Goal 7 is partial
(see §5). Goal 9 changes: the board config stays, the web UI becomes
gamepadii. Goal 10 shrinks to RP2040 and RP2350 boards, Haute42 first.
