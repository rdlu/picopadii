---
title: "Glossary"
weight: 11
---

## 12. Glossary (new words for this design)

| Term | Meaning |
|---|---|
| identity | One USB device personality for one platform: the descriptors, the report format, the feedback format, the control requests. GP2040-CE calls it an input mode driver. |
| frame | The logical state of the pad after the pipeline, for one pass: buttons, D-pad, sticks, triggers, aux. |
| pin sample | The debounced state of every GPIO as one 64-bit mask. |
| pin map | One profile: the action of each GPIO. |
| latched key | A key that is held when the maps change (a profile switch, an edit of the active profile). It keeps its old action, turbo and invert until it is released (§6.4). |
| latch | To keep the held keys' actions over a change of the maps (§6.4). |
| queued_us | The time, in µs, that an input edge waited in the pad: from the input pass that saw it to the encode of its event (§8.10). |
| stage | One step of the input pipeline. It changes a frame and nothing else. |
| storage use | How much of the settings map the saved sections take, and the longest section that a save surely stores now (configuration §7.2.2). `Status` field 18 and the Stats page's `Storage` row show it. |
| high-water mark | The most of a stack that its core used since the boot: the lowest word that does not hold the boot's paint. The Stats page's `Stack 0` and `Stack 1` rows show it (screen §6.8.3). |
| static RAM | The RAM that the linker gives to the firmware's code in RAM, `.data`, `.bss` and `.uninit`; the rest is core 0's stack. The Stats page's `RAM` row shows it. |
| live record | The newest record of a key in the settings map. The older records of the key, and the removed ones, are dead: a collection frees them. |
| macro | A list of steps that the pad plays for one key press (configuration §7.1.1). A profile has up to 16. Not a C macro. |
| step | One part of a macro: the inputs that the pad presses, for how long (`hold_ms`), and the pause after them (`wait_ms`). A step with no inputs is a pause. |
| again | A macro's rule for a press of its key while it plays: `ignore` (the default) or `queue` (one more play after it ends). |
| macro key | A key whose action is `Macro(n)` in the key map or the shift layer. It starts macro *n*; the host gets no input from the key itself (§6.4). |
| macro entry | A history entry that a macro started: every input that started it came from the macro player, and no live key gave it too. The OLED draws its mark dashed (§6.8.1). |
| step event | Core 0's record of the time that a macro step starts: the macro's buttons and direction, in ms. Each step event is a macro entry of its own in the history (§6.8.1). |
| play | One run of a macro's steps, from the first step to the last. A `repeat` macro plays again and again while its key is held (§6.4). |
| intent | A small value a stage emits when the pad must do something outside the frame, for example load profile 3 or restart. |
| feedback | Data the host sends to the pad: rumble, player number, light bar colour. |
| snapshot | The frame plus the feedback plus the mode and the profile, published from core 0 to core 1. |
| service | A task on core 1 that consumes snapshots and drives an output: lights, screen, rumble, storage. GP2040-CE calls these add-ons too. |
| lights | The list of LEDs on the pad with their positions and types. One LED frame is the RGB value for each. |
| board file | The data file that describes one PCB: pins, peripherals, boot defaults, and the models the UF2 carries. It replaces the electrical part of `BoardConfig.h`. |
| model | One case that uses a board: which keys exist, where they are, the LED chain. Chosen by the user and kept in the config, because the firmware cannot detect it. |
| key | One physical switch on a model. It has a key ID that is stable within a board, a GPIO, a face, a position in mm and a label. |
| face | The side of the case where a key is: top, front or side. |
| key shape | The outline of a key on its face: round (the default) or pill. The key size stays the diameter, or the width of a pill (§6.7). |
| pill | A key shape: two half circles joined by straight sides (a capsule). It has a length and an angle of its long axis (§6.7). |
| pill trim | On the OLED: how much shorter than the model's length a pill is drawn, in steps of 2 px. The layout's last resort when keys touch (§6.8.1). |
| analog stick | A stick on two ADC pins of the board, one for each axis, which gives a position, not a press. It is not a key (§6.7). |
| dead zone | The area around an analog stick's centre where the stick sends the centre. Here a circle of a radius in ADC counts (§6.4). In the merge, a circle of a radius in % of the full scale (`added_dead_zone`): inside it the added controller's stick sends nothing, and the pad's own stick counts (§10.3.8). |
| burst | One round-robin pass of the ADC over the stick channels, one value for each, read from its FIFO in channel order (§6.4). |
| hysteresis | On an analog stick axis: the value changes only when the ADC moves more than a number of counts away from it, so noise does not move the stick (§6.4). |
| boot centre | The centre of an analog stick that the firmware finds at boot: the mean of its first values (§6.4). |
| lever | A digital arcade stick: four switches (up, down, left, right) under one handle. The format has no lever yet; its switches are keys (§6.7). |
| learn identity | A HID identity where button *n* is GPIO *n*. The learn wizard uses it to find which GPIO each key is on. |
| learn wizard | The TUI in this repository that makes a model file from a real pad. |
| record | One stored config section in the flash map: a key, the CBOR bytes, a CRC. |
| section | One top-level part of the config (gamepad options, a profile, the lights, …). The channel reads and writes whole sections. |
| config identity | The USB identity the pad uses in the configuration boot mode: a vendor interface with bulk endpoints, no network. It replaces web-config. |
| WebUSB page | A static web page, not served by the pad, that reads and changes the config through the browser's WebUSB API and the control channel. Chromium browsers only. |
| oracle | The source of the expected result in a test. The console is the final oracle. A capture from a GP2040-CE pad is the next best one. The C++ source itself is a reference for quirks, not an oracle. |
| host port | The USB-A port on the right side of the pad (S16), driven by PIO, where a dongle or a controller for authentication is plugged in. |
| enumeration | What a USB host does when a device is plugged in: it reads the device and configuration descriptors, gives the device an address and sets its configuration (USB 2.0 §9.1). On the host port, one core 1 task does it (§10.3.1). |
| keep-alive | The signal that a USB host sends each 1 ms so that a device does not suspend: a start-of-frame packet at full speed, an EOP at low speed. |
| host port record | What the pad saw on its host port since the boot: the attaches, the failures, the retries, the last device's ID, class and interfaces, its input reports, the timing of the frame clock, and the host port log. `padctl host` reads it (`HostPort`). |
| host port log | The last 8 events of the host port record, each with its time in ms since the boot: attach, enumerated, detach, the first report after an attach, each send, and each host control transfer (2026-11-07). `padctl host --watch` prints the new ones. |
| host send | One OUT report that the PC chooses, sent by the pad to the device on its host port as one interrupt OUT transaction (`HostSend`, 2026-11-07). The host-port build only. |
| host control transfer | One control transfer that the PC chooses, sent by the pad to the device on its host port, on EP0: the SETUP fields and an OUT data stage of at most 64 bytes, or an IN data stage of at most 255 bytes (`HostControl`, 2026-11-07). The host-port build only. |
| handshake packet | The one-byte packet that answers a USB transaction: ACK, NAK or STALL (USB 2.0 §8.4.5). Not a handshake (the requests before a host uses a pad). |
| no answer | No handshake packet came back before the turn-around timeout. A send counts it apart from a NAK (2026-11-07). |
| bad handshake | A packet in the place of a handshake packet that is not ACK, NAK or STALL: a bad PID byte, or one byte only. A send counts it and keeps its PID byte (2026-11-07). |
| turn-around timeout | The longest time that a USB host or device waits for the answer to a packet: 16 to 18 bit times at full speed (USB 2.0 §7.1.19.1). After it, the transaction failed. |
| inter-packet delay | The idle time on the bus between two packets of one transaction: at least 2 bit times, and less than the turn-around timeout (USB 2.0 §7.1.18.1). On the host port, 3 bit times between a token and its data packet since 2026-11-07. |
| masked transaction | A transaction of the host port that core 1 runs with its interrupts off (PRIMASK), after the frame guard: the token, the data packet and the handshake packet with no gap that an interrupt can make (§10.3.1, the long-packet fix). Core 0 does not wait. |
| USB frame | The 1 ms time slot of a low- or full-speed USB bus (USB 2.0 §8.4.3.1). The host starts each one with a keep-alive. Not the pad's input frame. |
| frame clock | The part of the host port that starts each USB frame on a fixed 1 ms grid: an alarm of the hardware timer interrupts core 1 10 µs before each frame start (`LEAD_US`; 30 µs until 2026-11-12), and a transfer starts the frame itself before a transaction that could run over it (§10.3.1, 2026-11-07). |
| frame gap | The time between two USB frame starts on the host port, both with a keep-alive to an attached device (2026-11-12: the frames with no device do not count). The host port record keeps the longest (`longest_gap_us`). |
| core 1 wait | The time between two runs of a 1 ms task on core 1's executor. The host port record keeps the longest and the place markers at that time (`longest_wait_us`, `late_places`). |
| core 1 lock | The lock of the state that only core 1's thread mode uses (`pad-rp/src/core1_lock.rs`, since 2026-12-11): a flag, with no critical section and no hardware spinlock. A lock from core 0, from an interrupt, or inside the same lock panics (§10.1). embassy-sync's `ThreadModeRawMutex` did this until 2026-12-11. |
| stack guard | The 32 bytes at the bottom of core 1's stack that embassy-rp's MPU region protects. A store there is a HardFault (§10.9.1). |
| deepest chain | The largest sum of stack frames along one chain of direct calls on core 1: from its entry and from each of its tasks. `tools/stack-frames.py` checks it against core 1's stack (§10.9.1). |
| retry (host port) | A new enumeration try of the same attach, after a back-off and a bus reset. At most four tries for each attach (§10.3.1). |
| back-off | The wait before a retry: 250 ms, then 500 ms, then 1000 ms. |
| input endpoint | The interrupt IN endpoint that the host port polls for input reports: the first one of the first HID or Xbox 360 input interface (`ff/5d/01`) at alternate setting 0. |
| busy stage | A control transfer's data or status stage that the device answers with NAK. The patched host driver polls it again after a USB frame, with no new SETUP (§10.3.1). |
| added controller | A controller on the host port (M6 part 3). The global `added` sets what the pad does with it: off, merge or relay. Not a passthrough: the pad reads the controller and sends its own report. The guide page "An added controller" is for players (2026-11-13). |
| merge (added controller) | The value `merge` of `added`: the added controller's buttons, sticks, gyro and rumble join the pad's own keys in one report, in the pad's own mode. The profile's `added_*` fields set what joins (§10.3.8, 2026-11-13). |
| merge record | The added controller's decoded input that core 1 writes for core 0 in the merge: the buttons by position, the D-pad, the calibrated sticks, the IMU bytes and the time. A seqlock of 14 words (§10.3.8). |
| buttons by position | The merge's button map: a controller button goes to the pad's button at the same place in the diamond (B south, A east, Y west, X north), not to the button with the same name. |
| host-port build | The firmware with the Cargo feature `host-port`: the host port, the Switch host, the relay and the Controller menu entry, at 132 MHz. `mise run uf2:host-port` makes `pad-rp-rp2040-m1-host-port.uf2`. Not the default build until the host-port gates pass. |
| sync button | The button on an 8BitDo receiver or adapter, and on a controller, that starts a new Bluetooth link between the two. The 8BitDo USB Adapter 2 needs a press on both at each connection. |
| Switch host | The part of the host-port build that runs the Switch Pro USB handshake with a `057e:2009` device on the host port by itself, decodes its full reports and sends it rumble (§10.3.2, 2026-11-07). The pad acts as a Switch toward the device. |
| full report | The Switch Pro input report `0x30`: the timer, the battery, the buttons, both sticks and three IMU samples (§10.3.2). |
| automatic handshake | The Switch host starts the handshake by itself after a `057e:2009` device enumerates. On at the boot; `padctl host handshake off` turns it off (§10.3.2). |
| first read | The root port's first request after the reset: a 64-byte read of the device descriptor on address 0, as Linux does, before a second reset and the enumeration (§10.3.1, 2026-11-07). |
| controller relay | M6 part 3: the pad sends an added controller's input alone to the host, with its own keys idle. Since step 2a (2026-11-08): an exact copy of each full report, in the pad's Switch Pro identity, with the setting `added` at `relay` (§10.3.3). In the code and in padctl, "relay" names it. Not the same as a relay (a console's authentication through a dongle). |
| relay boot | A boot as a Switch Pro that the controller relay started. The hand-off keeps the mode to go back to when the relay goes off (§10.3.3). |
| seqlock | A handoff with one writer: a sequence number, odd while the writer writes the words. A reader that sees an odd or a changed number drops the read and never waits (§10.3.3). |
| torn read | A read of a seqlock that a write cut: the reader drops it. |
| fresh report | A full report of the added controller that came less than 100 ms ago. With no fresh report, the controller relay sends neutral reports (§10.3.3). |
| neutral report | A full report with no button, the sticks at the centre and no IMU (§10.3.3). |
| pace | The start times of core 0's input passes: one each 50 µs, with one wait before each pass also when the pass was late (`pace.rs`, §10.3.3). |
| quiet channel | The control channel with no served request for 300 ms. The relay's restart waits for it, at most 2 s (§10.3.3). |
| host mark | The word in the sidebar's last row that shows the host port's state: `USB`, `Pad`, `Pad+`, `RLY` or `Pad!`, with a battery while a controller streams. It blinks while a controller links (§6.8.9). |
| relay screen | The OLED page in place of the main screen while the controller relay runs: the bar `RELAY`, the live view and the product in the main part, and the status column (§6.8.9). No key map since 2026-11-09. |
| status column | The relay screen's narrow column on the right: the link (`Live` or `Wait`), the battery and the report rate (§6.8.9). |
| warm attach | A device on the host port that was there at the driver's first line sample after the boot: it kept its power through the pad's restart. Its attach starts with a resume before the reset, or with a resume and no reset for a carried session (§10.3.3, §10.3.4). |
| capture proxy | The S16 between a USB host and a device, which logs what passes. Stage 1 (2026-11-11): the S16 alone logs what the host does to its device side, in Switch Pro mode first, in every mode but learn mode since the second step. Stage 2 (2026-11-11): a Switch Pro device on the host port; the S16 passes each report between the Switch and that device, and logs both sides (M6 plan, "Stage 2"). |
| proxy boot | A boot that runs the capture proxy's stage 2: the host-port build, a Switch Pro with `added` at `relay`, and a capture armed at the plug-in. |
| host port entry | An entry of the capture log for the pad's host port: bit 7 of its kind, `h-` in `padctl capture get` (configuration §7.2.3). |
| capture log | The log of a capture: each SETUP packet, each data stage, each packet on the other endpoints and each bus event, with its time in µs since the boot. 32 KB in RAM, then on the flash (configuration §7.2.3). `padctl capture get` prints it. |
| empty report | The two bytes `00 00` that a Switch 1 sends on a Switch Pro device's OUT endpoint before its USB commands (three times; no reply). The host port sends them too (§10.3.2). |
| first commands | In the Switch host's handshake: the steps up to the USB command `80 02` (the empty reports, `80 05`, `80 01`, `80 02`). A device that does not take or answer one makes the host wait, not stop (§10.3.2, 2026-11-12). |
| wait (the Switch host) | The state `waiting` of the Switch host: a device took no OUT report of the first commands, or gave no reply to one. The host sends the step again each 1 s, with no attempt limit, until the device answers or detaches (§10.3.2, 2026-11-12). |
| relay note | The relay screen's line in the product's place: the capture's mark (`REC 123`), or `Wait for link` or `Press a button` for a device that does not answer yet (§6.8.9, 2026-11-12). |
| step gap | In the Switch host's handshake: the least time from the first send of the step before to the first send of a step. Each gap is the time of a Switch 1 in the capture (§10.3.2). |
| Switch 1 order | The enumeration and the handshake of a real Switch 1 with a Switch Pro device, as the capture round, stage 1 logged them (2026-11-11). The host port copies them (§10.3.1, §10.3.2). |
| arm (a capture) | To start a capture for one boot: L3 (the key above X) held at plug-in, with a boot key or alone, or the arm marker on the flash. The OLED shows `REC` and the entry count in place of the profile name. |
| arm marker | 16 bytes on the last page of the capture area: the next plug-in arms a capture in its mode, and the arming erases them. `ArmCapture` and the menu's Maintenance → Capture write it; the OLED shows `REC next` (configuration §7.2.3). |
| stream report | A report that the pad sends at each poll while the host streams: each mode names its own (the Switch Pro's `0x30`, XInput's input report, every report of the HID gamepad). The capture log keeps the first 4 after each bus reset, then counts the rest (a `skipped` event). |
| repeated OUT packet | In the capture log: an OUT packet on an endpoint other than EP0 that is the same as the last one there. The log counts it (a `repeated` event) and keeps only the first in full. |
| attach trace | The host port's record of the early boot: the first line sample, the resumes, and up to 8 steps (the carry record of the boot before, attach, adopt, failed read, enumerated, detach, old-address probe) with their times and the fault of each failed control transfer. `HostSwitchReply` field 28; `padctl host` shows it (§10.3.3). |
| session end | Before the relay's restart, the host task ends the Switch session of a `057e:2009` device on the host port: the end command, a port reset, and one read of the device descriptor (§10.3.3, 2026-11-09). Replaced the same day by the carried session. |
| end command | The USB command of the session end: `80 05`, the end of the USB-only mode (`80 06` in the fallback build) (§10.3.3). |
| end note | The steps of the session end, kept in the hand-off region through the restart. The next boot puts them first in the attach trace (§10.3.3). Not in the build since the carried session. |
| relay delay | The time that a report of the added controller waits in the pad from its arrival on the host port: to the IN endpoint (to endpoint) and to the host's read (to host). `RelayDelay`, `padctl host delay` (§10.3.3, 2026-11-12). |
| latest wins | The relay's rule for the IN endpoint (§10.3.3, 2026-11-12): a newer copy of the controller's report takes the place of a full report that waits in the buffer, so the host reads the newest. A reply never gives its place. |
| revoke | To take back an IN buffer that is armed and not read yet (the RP2040's `EP_ABORT`), so that another report goes in its place (§10.3.3). |
| host-port gate | One of the six conditions for the host port in the default build (decision 2026-11-07): the input latency, core 1's rates, no cost with an empty port, a way off, a soak, the clock. The host-port gates round measures them (§10.3.3). |
| carried session | The USB session of the device on the host port, kept across a restart of the pad: no reset and no enumeration after it. The device suspends in the restart and resumes after it (§10.3.4; the relay's restart since 2026-11-09, every restart into the firmware since 2026-11-13). |
| carry record | What the host task keeps in the hand-off region for the carried session: the address, the speed, the descriptors, the data toggles and what the Switch host learned (§10.3.4). |
| adopt | To use a resumed device at its carried address, with the carried endpoints and data toggles, after a check of its device descriptor there (§10.3.4). |
| data toggle | The DATA0 or DATA1 PID of a data packet, which changes after each ACKed transaction of an endpoint (USB 2.0 §8.6). The carried session keeps it (§10.3.4). |
| side-set | Bits of a PIO instruction that drive pins in the same cycle as the instruction. It takes priority over a `set pins` to the same pin (RP2040 datasheet §3.5.1; §10.3.3). |
| EOP | End of packet: SE0 for 2 bit times, then J (USB 2.0 §7.1.7.2). A low-speed EOP (about 1.33 µs of SE0) also ends a resume. SE0 for more than 2.5 µs may be a reset. On the host port the PIO times each EOP (§10.3.4). |
| XIP cache miss | A fetch of code or data from the flash that is not in the RP2040's 16 KB cache. It reads an 8-byte line from the flash: about 1.5 µs with boot2 03h at 132 MHz (the SPI clock at 66 MHz), about 2.7 µs in the 144 MHz test build (36 MHz). Code with a timing of µs runs from RAM (§10.3.4). Both cores share the cache: core 1's work evicts core 0's lines (§10.3.5). |
| code in RAM | The functions that the linker puts in RAM (`.ram_text`), with their load image in the flash; `main` copies them at the boot. Core 0's input pass, the executor, the timers and the host port's 1 ms paths (§10.3.5, 2026-11-12). |
| long-branch thunk | A few instructions that the linker adds for a call between the flash and RAM, which a Thumb `bl` cannot reach. `tools/stack-frames.py` counts a call through it as a call of its target (§10.3.5). |
| fractional divider | A PIO clock divider with fraction bits (16.8 fixed point): 2.75 makes PIO cycles of 3, 3, 3 and 2 clk_sys cycles. The mean rate is exact, each cycle has a jitter of one clk_sys cycle (§10.3.1). |
| whole divider | A PIO clock divider with no fraction: each PIO cycle is the same number of clk_sys cycles. 144 MHz gives the host port's send program a whole divider, 3 (§10.3.1). |
| skew (D+ and D-) | The time between an edge of D+ and the edge of D- that goes with it, at the RP2040's pins. The host port's receive programs follow the edges of D- and read D+: a D+ edge about 17 ns early at 132 MHz gives a wrong bit (§10.3.7). |
| early EOP | An EOP that the host port's edge detector finds inside a packet: a short SE0 at an edge, when D+ and D- do not change at the same time. The packet ends there and fails its CRC16 (§10.3.7). |
| drain timeout | The receive loop's limit of 7 µs with no byte and no EOP after a byte; the packet then counts as bad (§10.3.7). |
| old-address probe | One device-descriptor read at address 1 after a warm attach's first read gets no answer at address 0: it shows whether the device kept the address of the last boot (§10.3.3). |
| cut transfer | An I2C write to the OLED that stopped before its end, with no STOP: a timeout dropped it. The screen task aborts it and sends every page again (§6.8.6). |
| live view | The added controller drawn in its layout: the shoulders, the D-pad and face-button diamonds, two stick circles with a dot each, the small buttons and the gyro bar, from its last full report. On the relay screen and the menu's Test page (§6.8.9). |
| pad shape | Where the live view puts the D-pad and the left stick: `Symmetric` (the D-pad top left, both sticks lower in the middle: the 8BitDo Pro 3) or `Offset` (the left stick top left, the D-pad lower: the Pro Controller). The firmware uses `Symmetric` (§6.8.9). |
| peak hold | The gyro bar shows the largest rate since the last view, or its last level less a tenth, whichever is larger: a short peak stays visible for up to 0.5 s (§6.8.9). |
| buzz | A short rumble (300 ms) of the added controller that the menu's Controller Test page sends when you press A (§6.8.9). |
| listen time | Removed 2026-11-09. Was: the first 1 s after the enumeration of a `057e:2009` device, in which the Switch host sent nothing and waited for an unprompted `81 01`. The handshake now starts at the enumeration (§10.3.2). |
| placeholder | The `057e:2009` device that the 8BitDo USB Adapter 2 shows while no controller is linked. It sends an unprompted `81 01` and detaches after about 0.6 s. The placeholder rule (send it nothing) is removed since 2026-11-09: a genuine Pro Controller sends an unprompted `81 01` too, and the rule blocked it. The placeholder now gets the handshake (§10.3.2). |
| bad packet | A reply to an IN poll on the host port that is longer than a DATA packet of 64 bytes (no end of packet in time) or has a PID that does not belong there. The host does not ACK it, so the device sends its data again; the polls go on. `in_bad_packets` counts them (2026-11-09, §10.3.2). |
| tail-chain | On a Cortex-M core: when an interrupt is pending at the end of an interrupt, the core runs it next, with no instruction of thread mode between the two. |
| livelock | A fault where code runs but makes no progress. In the step 2 host port, the frame interrupt ran again and again (tail-chains), and core 1's thread mode never ran (§10.3.1, "The core 1 stall"). |
| give-up (frame) | The frame interrupt stops looking at a frame that a transfer holds the bus for, and sets the alarm for the next frame on the grid (§10.3.1). |
| overdue frame | A USB frame whose start time has passed and that nothing started yet. Since step 2b the holder of the bus lock starts it when it releases the lock. |
| dongle | A USB device that answers a console's authentication challenge: a real controller or a product made for that. |
| challenge | The data that a console sends to make the pad prove that it is a licensed controller: a nonce or an encrypted packet (§5.3). |
| answer | The data that the pad sends back for a challenge (§5.3). |
| signer | The part that makes an answer: a local signer (keys or an algorithm in the pad) or a dongle (§5.3). |
| secret | Bytes that the user loads into the pad's flash for a local signer, for example the XSM3 key material. Not config: the channel writes it and never reads it back (control channel §8.10). |
| key material | The bytes a local signer needs. For XSM3: four key vault keys, an S-box and a table, 448 bytes, from the user, never in this repository (console authentication §4.4). |
| responder | The local signer of the Xbox 360: the pad answers the console's XSM3 requests itself with the key material (console authentication §4.4). |
| relay | The pad as a go-between for the console and a dongle on the host port: it passes the challenge and the answer (§5.3). |
| DualShock 3 | Sony's PS3 controller, `054C:0268`. The PS3 identity is a wired DualShock 3 (§5.4). |
| feature report | A HID report that the host reads with GET_REPORT or writes with SET_REPORT (type 3) on EP0, not on an endpoint. The PS3 reads and writes the DualShock 3's feature reports by ID: 0x01, 0xEF, 0xF2, 0xF4, 0xF5, 0xF7, 0xF8 (§5.4). |
| pressure (PS3) | A DualShock 3 byte for each button and D-pad direction that tells how hard it is pressed, 0 to 0xFF. The pad sends 0 or 0xFF (§5.4). |
| tier | A group of identities with the same cost and the same hardware need (§5). |
| LED composer | The pure code (`padii-lights`) that makes one LED frame from the model, the pressed keys, the time and the LED choice (M3). |
| rumble as light | The lights show the host's rumble level: a profile's rumble effect is off, dim (the LEDs go darker), a colour, a rumble blink, a fast effect, or an effect with a look of its own (configuration §7.1). |
| rumble blink | The lights blink while the host rumbles: in the other half of each blink they go off, dim, or to a colour. The rumble strength sets the blink rate, the depth, or both. |
| blink depth | How far a rumble blink goes from the lights' colour toward its other state, 0 to 255: 255 is all the way. |
| fast effect | A rumble effect: the rainbow or the chase runs fast, over the lights' colours, while the rumble lasts (Earthquake has the fast ripple). The rumble speed sets how fast. |
| rumble speed | A profile's `rumble_speed`, 0–100 %: how fast the rumble effects go (the rate band of the blinks, the speed of the fast effects and of the others) (configuration §7.1). |
| rumble effect | A profile's field 16 part 0: what the lights do while the host rumbles (Off, Dim, Colour, the blinks, the fast effects, Earthquake, Lightning, Fire, Glacier melt). An open code (configuration §7.1). |
| solid colour | One of the eleven fixed colours of a rumble effect (Teal, White, Red …), a code. An exact colour (`0xRRGGBB`) can take its place (configuration §7.1). |
| own colour | The colour a rumble effect has when the profile names none: teal for Colour, white for Lightning; the blink has none (it goes dark). |
| open code | A code of the wire that can get new values in a later firmware. A code is never used again for another thing. A pad keeps a stored code that it does not know, and refuses a write with one (configuration §7.1). |
| choice list | The pad's list of the values of an open code, with each code, key, name and parameters: `ListChoices` (control channel §8.10). A host builds its menus from it. |
| choice key | The stable kebab-case string of a choice or of any value of a settings enum (`glacier-melt`, `last-wins`, `dpad-up`): a host's files and padctl use it. It never changes once it is out; the name can (padii-config `Keyed`). |
| frame time | The time that core 1 takes to make one LED frame: the composer's input and the composer, not the write to the LEDs. In µs (architecture §6.5). |
| off half | The half of a turbo period in which the report does not have the turbo key's button. The key's LED is dark then (the turbo blink). |
| golden frame | An LED frame in a test, written from the effect's rule by hand, not from the composer's output. |
| effect | How the lights move: `Pressed`, `Static`, `Rainbow`, `Chase` or `Ripple`, with a speed. Since round 18 a choice of its own, next to the colours. |
| colours | Which colours the lights use: the default colours, a colour set, or a custom preset's colours. Any effect runs with any colours. |
| default colours | The colours of the M1 lights: the idle blue `000041` on each key and white under a pressed key. |
| colour set | A built-in set of colours (code 16 and up) that colours each key by the logical button it gives in the active profile. It is a shell, a clear shell or a full set. Before round 18 it was an effect of its own. |
| key colours | A profile's own colours (profile field 17): for each key, a colour and a brightness step at rest and when pressed, and a default entry for the other keys. They paint over the profile's colours. A game profile carries its colours in them. |
| brightness step | One value of the brightness ladder (0, 1, 7, 10, 15, 20, 30 … 100 %) from the global brightness. The brightness keys and the menu's brightness row go to it, and a key's colours can move its own level by -3 to 3 steps (configuration §7.4). |
| custom preset | A user's colours in a preset slot: a colour per key and a pressed colour. Since round 18 it has no effect; an old preset keeps its old effect for old settings. |
| old field | A config field from before a schema change that still decodes, with the same meaning, and that a save writes no more (the LED fields of before round 18). |
| brightest colour | A key's colour scaled until its strongest channel is 255. `Chase` shows it on its head. |
| shell | A colour set with one colour on every key, as a console's case. |
| clear shell | A colour set with a faint colour of low saturation on every key and a bright, near-white glow of it under a pressed key: light through a translucent case. |
| glow | The pressed colour of a clear shell. It is also the `Ripple` ring. |
| retired code | A code that the firmware does not use now and never uses again. It reads as an unknown code: "not set". |
| full set | A colour set with a body colour and a colour for some logical buttons. |
| body colour | The colour of a key that has no colour of its own in a colour set. |
| tint | The colour of a pressed key with a colour set or a preset with no pressed colour: each channel halfway from the key's colour to 255. |
| ripple ring | The circle that a key press starts in the `Ripple` effect (at most the newest 8; a ring goes when it has passed every key). It grows from the key at the effect's speed, and a key lights while the ring passes it. |
| chase order | The keys with an LED, by x, then y: the order in which the `Chase` effect lights them. |
| stored keys | The keys that have a value in the settings storage. `padii-store` finds them with one pass over the map at each open; a load of any other key answers "none" with no flash read (configuration §7.2). |
| perceived brightness | The brightness as the eye sees it, in percent: 10 looks like a tenth of full. `led_brightness` is a perceived brightness; a curve (CIE L*) gives the share of the LED light for it (configuration §7.4). |
| unsaved section | A config section in RAM that differs from the flash: the globals, the model ID, a profile slot (name, cycle flag or content) or an LED preset slot. `Status` names each one (§8.10). |
| variant | A named list of up to 16 macros that a profile can use; the player changes the variant (for example the character) during play (configuration §7.1.2). The **favourites** are up to 6 of a profile's variants on the variant layer's keys (Fn + Select). Not a "pad set" (gamepadii: the profiles of a pad's slots). |
| favourite (variant) | One of up to 6 of a profile's variants on the variant layer's keys B3, B4, R1, L1, B1, B2. A profile setting: the Variant page's Y key or `favourites=` changes it (configuration §7.1.2). |
| recent variant | One of the two variants that were active before the active one, in RAM since the plug-in: R2 and L2 in the variant layer. A change of the running profile clears them (configuration §7.1.2). |
| Variant page | The menu's page with the running profile's variants by name: Start picks one, Y adds a favourite or takes it out. Up in the variant layer and the menu's Variants entry open it (configuration §7.1.2). |
| variant layer | The layer that Fn + S1 opens (2026-11-11): the favourite and the recent variants on their keys, and Up for the Variant page (configuration §7.1.2). |
| list key | The big thumb Up in the profiles layer and the variant layer, labelled "List" (2026-11-11). It opens the menu's Profiles page or Variant page; Back on that page goes back to the layer (configuration §7.4). |
| mode at plug-in | The input mode a boot starts in when no boot key is held: the active profile's mode, else the global `default_mode`. It is never learn mode. |
| menu order | The order in which a list shows the input modes to the user: the best supported and recommended first (`InputMode::MENU_ORDER`, §7.4). Learn mode is not in it. The codes do not follow it. |
| one-boot mode | A mode that a `SetMode { one_boot: true }` sets for the next boot only. The boot after that uses the mode at plug-in again. |
| next mode | The mode that a channel `Restart { Pad }` would start now: the one-boot mode if one waits, else the mode at plug-in (`Status.next_mode`). |
| vertical list | A menu page that shows one value or entry on each line, five lines at a time (four in the theme list), with a frame on the selected line: the list of entries, a list page, a value list. |
| theme list | The value list of the Theme row: a font picker. Each theme's name is in that theme's bar font, four lines at a time (screen §6.8.3). |
| value list | The vertical list that A (B1) opens on a menu row with many values (the LEDs' effect and colours, the rumble effect and colour, the theme). It shows every value of the row; A or Start picks one and keeps it at once (2026-10-29; screen §6.8.3). |
| group | A menu entry that opens a page. L1 and R1 go from one group's page to the previous or next one; Save, Maintenance and the layers' entries are not groups. |
| canvas | A target that padii-screen draws on (the trait `Canvas`): an embedded-graphics draw target that also takes bitmaps of rows or columns. The frame buffer writes them a page byte at a time (screen §6.8.6). |
| blit | To draw a small bitmap on a canvas in one call: its set bits get one colour, the others stay as they are (screen §6.8.6). |
| column table | The columns of each glyph of a shipped font, made at compile time, bit 0 on the glyph's top row. The frame buffer draws a glyph from it (screen §6.8.6). |
| golden frames | The hashes of the frames that the padii-screen tests draw, made by the code before a change. A change of the drawing must give the same frames (screen §6.8.6). |
| dim warning | A triangle with a "!" that the OLED shows before an LED brightness of 1 % to 19 %: on the LEDs page and in the brightness banner, not in zen (configuration §7.4). |
| rumble style | Old: the profile's `rumble_leds` (field 12, read only since 2026-10-29), now the rumble effect and its colour. |
| rumble preview | The lights show the Rumble page's effect, colour and speed as under a rumble of 75 %, while the page shows. No host rumble is faked (configuration §7.4). |
| padii | The family name of gamepadii and picopadii. The library crates under `crates/` are `padii-*` (`padii-core`, `padii-proto`, ...); the name does not name either project (2026-11-13). |
| shared crate | A crate that gamepadii uses as a git dependency fixed to a commit: `padii-proto`, `padii-config`, `padii-boards`, `padii-core`, `padii-client`. It does not name this project and depends only on the other shared crates and crates.io. |
| host client | `padii-client`: the code that a host tool uses to talk to the pad over EP0 (Hello, Submit and Collect, the section read and write) and to choose which device gets a request. It is blocking and does no printing (§8.11). |
| probe policy | The rule that decides, before any request, which device gets the channel's `Hello`: from the identity, the vendor interface and the serial number mark (`padii_client::verdict`, §8.11). |
| transport error | How a control transfer failed, in the host client's own terms: a stall, a timeout, a device that left the bus, or another failure of the host's USB layer (§8.11). |
| menu page (L2/R2) | The lines that a vertical list shows at once (five). L2 and R2 move the cursor and the window by this number and stop at the ends. |
| handshake | The requests that a host sends before it uses a pad, and the pad's replies. On the Switch Pro identity: the `0x80` USB commands, then the subcommands (§5). |
| subcommand | A request of the Switch Pro protocol in output report `0x01`, with a one-byte ID. The pad answers in input report `0x21` (§5). |
| SPI image | The bytes that the Switch Pro identity gives for reads of the controller's SPI flash: the calibration, the colours; `0xFF` elsewhere. Read only (§5). |
| HD rumble | The Switch's rumble data: two frequency bands with an amplitude each, for each of the two actuators. The pad shows its strength as light (§5). |
| player lights | The four lights of a Switch pad that show the player number. The host sets them with subcommand `0x30` (§5). |
| sticky Home | A Home (Guide) press stays in the reports until the host has taken one report with Home in it, so a short tap is never lost behind an older report. Not a latch: a latch keeps a held key's action over a change of the maps (§5). |
| wake sign | What the pad shows for 1.5 s when it sends the resume signal, when the signal is refused, or when Home in a suspend cannot wake the host: a banner on the OLED and white blinks of the Home keys (§5). |
| wake counters | Counts in RAM, from power-on, of what the host does at a sleep and a wake: suspends, resumes, enables, resume signals, bus resets, configurations, init starts. The Stats page shows them (§5). |
| remote wakeup | A device that the host suspended sends the resume signal on the bus, so the host wakes. The host must enable it (SET_FEATURE DEVICE_REMOTE_WAKEUP), and the device descriptor must declare it. On the pad, only Home or Guide does it (§5). |
| stateful identity | An identity whose next report depends on what the host sent before, not only on the frame: the Switch Pro (its handshake) and the Switch 2 Pro (its init). The input loop asks its state machine for each report. Only a power-on clears the state; a suspend, a resume and a bus reset keep it (§5). |
| bus reset | The USB reset signal from the host. The device goes back to address 0 and is not configured. The host then enumerates it again, but the pad stays powered (§5). |
| full report | The Switch Pro's input report `0x30`: the buttons, the sticks and the IMU (zeros here), sent while the host streams (§5). |
| XInput++ | The input mode with the Xbox 360 gamepad interface and the channel's vendor interface under our own ID (`1209:0005`), for Windows. The plain XInput mode is called Xbox on the pad (§5, §8.11). |
| composite device | A USB device with class 0 (or `EF/02/01`), more than one interface and one configuration. Windows loads its generic parent driver (usbccgp) and gives each interface its own child device. |
| compatible ID | A string that Windows uses to find a driver when no INF matches the device's own ID. An MS OS 2.0 set can give one to a device or to one function (`WINUSB`, `XUSB10`). |
| WinUSB | The generic USB driver of Windows. The pad's MS OS 2.0 descriptors ask Windows to bind it to the channel's vendor interface, with no driver install. Chrome's WebUSB on Windows opens a device only through WinUSB. |
| WebUSB platform capability | The BOS descriptor that tells a browser that a page can use the device through WebUSB: a vendor code and an optional landing page (the config identity). |
| stream | Of the Switch Pro: the pad sends full reports without a request, after `80 04` or subcommand `03 30`, until `80 05` (§5). |
| Switch 2 Pro | The input mode that shows the pad as a Nintendo Switch 2 Pro Controller (`057E:2069`): a HID interface for the reports and a bulk interface for the commands (§5.2). Sw2Pro on the OLED. |
| command (Switch 2) | A request of the Switch 2 controllers' protocol: an 8-byte header (command, `0x91`, transport, subcommand, data length) and its data. On USB it goes on the bulk OUT endpoint, and the reply comes on bulk IN (§5.2). |
| interface association descriptor (IAD) | A configuration descriptor item that groups interfaces into one function. The Switch 2 Pro identity has one in front of each interface, with device class `EF/02/01`. |
| factory data | The controller's own flash block at `0x13000` on the Switch 2 controllers: the serial, the VID and PID, the colours, the calibration after it. The console reads it on EP0 and with commands (§5.2). |
| pairing key (LTK) | The Bluetooth long-term key that a Switch 2 console and its controller share: the XOR of the console's key and the controller's fixed key. The controller proves it has the key with AES-128 of the console's challenge. It is not an authentication (§5.2). |
| C, GL, GR | The three extra buttons of the Switch 2 Pro Controller: C (the chat button, under Home) and GL and GR (the grip buttons at the back). Logical buttons 14, 15 and 16, with the Linux names `c`, `gripl` and `gripr`. Only the Switch 2 Pro mode sends them; a profile map gives them to a key (§5.2). |
| firmware information | The reply to the Switch 2 command `10 01`: the controller's firmware version (major, minor, patch), its type, and a DSP version. The console offers a controller update when it takes the version as old (§5.2). |
| short serial | Four uppercase hex digits that tell two pads of one model apart: the CRC-16/CCITT-FALSE of the 8 bytes of the flash unique ID (`9AB9` on the S16). Not the ID's last bytes (§7.1). |
| default name | The name of a pad with no name set: the model's name, a space and the short serial (`Haute42 S16 9AB9`). |
| effective name | The name that a pad shows: its set name (the global field 19), else its default name. In `Hello`, on the boot splash and as the USB product string of our own identities (§7.1). |
| stall watch | The `core1-watch` test feature: core 0 checks core 1's heartbeat and the channel's inboxes, and panics when core 1 stops, so a hang ends in the crash record (§6.5.1). |
| heartbeat | A counter that a core 1 task moves each 100 ms. When it stops, core 1's executor is stuck (§6.5.1). |
| place marker | One `AtomicU32` for each core 1 task: the part of the task that runs now and the task's pass count. The stall watch puts the markers in the crash message (§6.5.1). |
| About page | The menu's read-only page of the firmware, the device, the state now and the credits (owner, 2026-11-03). Since 2026-11-10 it is two pages in the Maintenance submenu: the Stats page and the Credits page (§6.8.3). |
| Stats page | The first line of the menu's Maintenance submenu (owner, 2026-11-10): a read-only page with the groups Firmware, Device and Now (the mode, the USB state, the uptime, the wake counters) (§6.8.3). |
| Credits page | The second line of the menu's Maintenance submenu (owner, 2026-11-10): a read-only page with the groups Fonts, Code and Thanks. The planned Konami code of the "Fun" games goes here (§6.8.3). |
| uptime | The time since the pad started, `h:mm:ss` on the Stats page; `Status.uptime_ms` on the control channel. |
| build ID | The git hash of a build (12 hex digits), with `+` when the tree had changes, or `unknown` without git. `Hello.build_id` and the binary info's version (§10.11). |
| binary info | The Raspberry Pi metadata in an image, which `picotool info` reads from the pad or from a UF2 file: the name, the version, the date, the target entry (§10.11). |
| target entry | The binary info entry that names the image's board, model and chip, as `board=… model=… chip=…` (§10.11). gamepadii reads it before a flash. |
| SPDX ID | A short standard name of a licence, from the SPDX licence list (for example `MIT`, `OFL-1.1`). A `LicenseRef-` ID is a local name for a licence that is not on the list (§6.8.2). |
| combo trainer | A planned mode (roadmap M10) where the pad shows the steps of a combo from a game, lights their keys, and judges the timing of each step. |
| combo | In the combo trainer: a series of inputs from a game, each with a timing window, a name and the game. gamepadii supplies it as data. |
| overlay (combo trainer) | The combo trainer during play: the pad stays a normal controller, and the OLED judges the combo. Opposite: practice, a page of the menu with no game. |
| config backup | A file with every config section that the channel reads and writes (the global section, the profile slots with their game screens and macros, the LED presets), with the model and the config hash. Not a flash backup, which copies the whole flash in BOOTSEL (§8.12). |
| config hash | The CRC-32 of a config backup's sections, encoded in the canonical order. A restore reads the config back and compares it with the file's (§8.12). |
| batch (restore) | One transaction and its clears, then one `Save`, in a config restore. One batch: all or nothing (§8.12). |
| overlay (variant) | The key map overlay: keys 4 and 5 of a variant. While the variant is active, each entry replaces the profile's action for that key, in the key map or the shift layer (§7.1.2). |
| overlay (config) | The firmware's RAM copy of the changed sections of the slots that are not active, and of the LED presets, until a `Save` (at most 16) (§8.12). |
| mode host | The host that an input mode is made for (`InputMode::host`): PC, Switch or Switch 2. Another host can take the mode too (§7.4). |
| short name (mode) | The name of an input mode on the OLED's sidebar, at most 6 characters (`InputMode::short_name`): `Kbd`, `SwPro`, `XIn++`, `Sw2Pro`, `PS3` (§7.4). |
| crash page | The OLED page at boot after a crash (2026-11-04): the crash record's count, kind, uptime, PC and LR, and all of its message, for 8 s in place of the boot splash. The record stays for the host (§6.8.7). |
| mount (site) | A rule in `site/hugo.toml` that puts a file or a directory of the repository at a place on the docs site. The file stays where it is (M5 plan). |
| stub page | A docs page that has only its title and one line, until a later part of M5 writes it (M5 plan). |
| feature card | A box on the home page of the docs site with a title, an icon, one or two lines, and a link (M5 plan). |
| game profile | A profile with action labels or a game icon. It shows the game screen in place of the main screen (screen §6.8.8; passed on the S16 2026-11-06). |
| game screen | The main screen of a game profile: the icon and the name in the bar, the mode at the right, the label area, the history band; no sidebar and no key map (screen §6.8.8). |
| action label | The name of a game action: a short label of 1 to 4 capitals (`JUMP`) on the game screen and a long label of at most 16 characters (`Dream Nail`) (screen §6.8.8). |
| active variant | The variant whose macros the running profile plays: the pick of `SelectVariant` while it is in the profile's `variants` list, else the profile's default (the first ID). A switch, the game slot, `Revert` and a plug-in drop the pick (configuration §7.1.2). |
| label area | The room for the label boxes on the game screen: 128 × 34 px, the same in every theme. Each theme centres it in its own free room. A position is relative to it (screen §6.8.8). |
| label box | The box of one action label: the ink of 4 characters, a 1 px pressed box and a 1 px gap. Its size comes from the label font (screen §6.8.8). |
| flow (labels) | The rule that places action labels with no positions: the largest label font whose flow grid has a box for each action, then the boxes in list order, row by row (screen §6.8.8). |
| history-only action | An action of a game profile that shows in the input history only, with its long label, not on the game screen (screen §6.8.8). |
| image section | One of the game screen's three sections of a slot on the channel: `labels[n]`, `screen[n]` or `splash[n]` (codes 0x40, 0x50, 0x60), or of the game slot (0x41, 0x51, 0x61). `Apply` writes a stored slot's to the image region, outside `Save` and `Revert` (§8.10). |
| input number | The number that names an action's input in a `labels` section: a `Button` code (0 to 31), or 32 + a `Direction` code. The codes of the key map's outputs (screen §6.8.8). |
| image region | 64 KB of flash below the settings storage, one 4 KB sector for each profile slot. A sector keeps the slot's game screen images: the labels, the screen part (the icons and the zen logo) and the splash. A sector with a bad CRC has no images (configuration §7.2.1). |
| splash (profile) | A profile's 128 × 64 image (`splash[n]`), not the boot splash. The pad shows it full screen for 1.5 s at a switch to the profile, and when it changes; a key press ends it. A put of the game slot never shows it (screen §6.8.8). |
| zen logo | A game profile's 64 × 32 image. The zen screen shows it above the name and the mode (screen §6.8.8). |

Words from the gamepadii glossary keep their meaning here: control
channel, capability, profile, input mode, boot mode, BOOTSEL, UF2, fork,
stock, HELLO, STALL, RAM only, OLED, LED.

Words not to use: driver (say identity for USB, or HAL driver for a
peripheral), add-on (say stage or service), web-config (say config
identity, or configuration mode).

### Words of the docs (M5)

The words that the Guide, Advanced and Developers pages use, in
alphabetic order.

| Term | Meaning |
|---|---|
| banner | A message on the OLED for 1.5 s: a title and a value, for example `SOCD` / `last wins`. The Guide calls it a message (§6.8.3). |
| boot key | A key that you hold while you connect the pad. It selects the input mode for that connection only (B1 Switch Pro, B2 Xbox, B3 HID, L2 Switch (HORI), R1 XInput++, R2 keyboard, R3 learn on the S16) (§7.4). |
| BOOT button | The small button on the bottom of the S16: the BOOTSEL button of the RP2040. Held at plug-in, it starts BOOTSEL with any firmware, also one that does not start. Other Haute42 models: not known. |
| BOOTSEL hotkey | S1 + S2 + A1 held for 2 s while the pad runs: the pad restarts in BOOTSEL. S1 + S2 at plug-in does the same (the board file's `[bootsel]`). |
| borrowed ID | The USB vendor and product ID of a real product that an identity uses, so the host loads its driver: `045E:028E`, `0F0D:0092`, `057E:2009`, `057E:2069`, `054C:0268`. Only `Hello` proves the pad (§8.11). |
| common keys | The keys that every model of a board has (the board file's `common_keys`). The BOOTSEL combos use only these, so a wrong model cannot lock the user out of BOOTSEL. |
| control channel | The pad's request and answer link to a program on the computer (padctl, gamepadii), on EP0 or a vendor interface. It works next to the controller, so the settings change while the pad plays (§8). |
| crash record | 128 bytes in RAM (`0x20040000` on the RP2040) that a panic or a HardFault writes before the reset. A reset and BOOTSEL keep it; a power loss clears it. `mise run pad:crash` reads it. |
| dark state | The LEDs off and the OLED panel off, 1.5 s after the host suspends the bus. A resume or a bus reset brings both back (§5, remote wakeup). |
| default mode | The global `default_mode`: the input mode for a plug-in with no boot key and a profile with no mode. Factory: Xbox (XInput) (§7.4). |
| default profile | The global `default_profile`: the profile slot that is active at plug-in. Factory: P1. padctl counts the slots from 0 (§7.1). |
| default UF2 | `pad-rp-rp2040-m1.uf2`: the firmware for the RP2040 with no test feature. `mise run uf2:default` makes it. |
| factory reset | The pad erases its config storage, the XSM3 key material and the image region, and restarts with the factory config. Two ways: the menu's Factory reset entry in Maintenance (Start held 5 s), or the control channel's `FactoryReset` with its confirm token (`padctl factory-reset --yes`) (§7.4). |
| flash backup | A copy of the whole flash, made with picotool in BOOTSEL (`mise run pad:backup`). It holds the firmware, the config and the XSM3 key material. Not a config backup (§8.12). |
| Fn key | The key that opens the layers and the menu, and toggles turbo (`TURBO` on the S16). It sends nothing to the host (§7.4). |
| Fn layer | What each key does while the Fn key is held, and the Fn tap: a part of the profile (its `shift` map and `fn_tap`) (§7.4). |
| Fn tap | A press and a release of the Fn key alone within 0.3 s. Factory: the next zen state. A profile can make it a button press (§7.4). |
| full gates | The gates at a milestone: `mise run check`, `mise run firmware`, `mise run uf2` and `mise run vpad-test`. |
| game slot | A profile in RAM that a host program puts on the pad for one game. It runs in place of the active profile. It is never saved, and a plug-out clears it (`padctl game`). |
| gates | The checks that must pass before a commit: `mise run check:changed` between milestones (fmt, clippy, the tests of the changed crates and their users, and the docs links). |
| hardware round | A test of a build on the real pad, with the owner's OK. The owner does the steps; the results go into a rounds page. |
| history (OLED) | The bottom line of the main screen: the last inputs, the newest at the right, with the names that the host gets. Keys pressed within 50 ms are one entry (§6.8.3). |
| icon sidebar | The sidebar of the main screen with small pictures in place of words: a gamepad for the mode, arrows for SOCD, a cross for the D-pad, a sun for the LEDs (§6.8.3). |
| key file (XSM3) | A text file that holds the XSM3 key material: six named parts in hex, one on each line. `padctl xsm3 load` writes it to the pad. |
| Maintenance (menu) | The menu's last entry (owner, 2026-11-05): a submenu of the entries that you do not use frequently, BOOTSEL and Factory reset. Back goes from an entry to it, and from it to the menu (§7.4, §6.8.3). Not the same as a maintenance round, a hardware round between milestones. |
| menu hold | The time that the Fn key must be held alone to open the menu: the global `fn_hold_ms`, 0.5 to 10 s, factory 3 s (§7.4). |
| mode picker | The page of the quick settings layer (UP2) that shows an input mode on each boot key. A key restarts the pad in that mode and makes it the default mode, unsaved (§6.8.3). |
| passive mark | What shows, with no request, that a device can be the pad: the vendor interface of the control channel, or the serial mark. padctl sends no request to a device with a borrowed ID and no mark (§8.11). |
| pending mode | The active profile's input mode when it is not the running mode. It starts at the next plug-in. The OLED shows an hourglass after the mode. |
| profiles layer | The layer that Fn + A2 opens: each key is one profile slot, and a key press switches to that profile (§6.8.3). |
| quick settings | The layer that Fn + S2 opens: each key changes one setting (the SOCD mode, the D-pad mode, the LEDs, the zen state), opens the mode picker, or saves (§7.4). |
| rounds page | A docs page that records the hardware rounds of a milestone or of the time between milestones: the build, the steps, the results. |
| serial mark | The USB serial number that starts with `PADP` (`usb::SERIAL_MARK`): the passive mark of the identities with no vendor interface (Xbox, Switch Pro, Switch 2 Pro) (§8.11). |
| status (board file) | How sure a part of a board or model file is: `verified` (checked on a pad in a hardware round), `measured` (measured on a pad with the learn wizard), or `unverified` (from photos, product pages or GP2040-CE data). |
| test build | A UF2 with a Cargo test feature (`measure`, `inject`, `stall-test`, `panic-test` …) for one hardware round. `mise run uf2` makes them; `tools/build-uf2.sh` lists them. |
| theme (OLED) | The look of the screen: its fonts and its style. There are 8 (Mac, DOS, Unix, Modern A, Modern B, Commodore, Tiny8, Arcade); the factory theme is Modern B (§6.8.2). |
| udev rule | A file in `/etc/udev/rules.d/` that gives the user at the seat access to the pad's device nodes (`TAG+="uaccess"`). The pad's rule is `tools/udev/70-picopadii.rules`. |
| unsaved | Different from the copy of the settings in the flash. The OLED shows a floppy disk; a save or a revert clears it (§8.10). |
| user layer | The layer that Fn + S1 opened before 2026-11-11. The variant layer replaced it. |
| virtual pad (vpad) | A USB pad made of software: the firmware's identities on the Linux PC through `dummy_hcd` and `raw_gadget`, for tests with the kernel's own drivers and no pad. |
| web-config mode | GP2040-CE's mode for its configuration web page: the pad restarts as a USB network device, not as a controller. picopadii has no such mode. |
| which-key view | The OLED page while a layer is open: the pad, with the label of each key's function at the key's place (§6.8.3). |
| zen mode | The quiet mode of the screen and the LEDs. It has three zen states: Normal, Zen (only the profile name and the mode, the LEDs at 10 %) and Off (the screen and the LEDs off). It is not saved (§7.4). |
| zen state | One of the three states of the zen mode: Normal, Zen or Off. The Fn tap goes to the next one. |
