# padii-identity fixtures

The expected bytes of the identity tests. Each one comes from a capture
or a spec, never from the code under test.

## The channel's sets (`*-channel*.bin`, `config*.bin`, `../channel.rs`)

The expected bytes of the identities with the channel: the HID
gamepad, the keyboard, XInput++ (`xinput-plus-channel*.bin`) and the
config identity (`config*.bin`). Each set is written by the firmware's
code and checked in the same test against the specs, field by field:
USB 2.0 §9.6 (the device, configuration, interface and endpoint
descriptors), the Microsoft OS 2.0 Descriptors Specification (the set,
its subsets, the compatible ID and registry property descriptors, the
BOS platform capability), and the WebUSB API spec (the WebUSB platform
capability). XInput++'s interface 0 is the bytes of the capture
`xinput-s16-gp2040.bin`. Only the compatible ID `XUSB10` comes from
community notes (`src/channel.rs`, `XUSB_COMPATIBLE_ID`). Rewrite them
on a deliberate change with `PAD_IDENTITY_BLESS=1 cargo test -p
padii-identity --test channel`.

## Switch 2 Pro (`switch2-pro-ndeadly.bin`, `../switch2_pro.rs`)

`switch2-pro-ndeadly.bin` is 195 bytes: the device descriptor (18) and
the configuration descriptor (80) of a real Switch 2 Pro Controller,
`057E:2069`, then its HID report descriptor (97). Design §5.2 has the
links and the dates.

- **The device and configuration descriptors:** S2, ndeadly's USB
  capture of a console with a Pro Controller 2
  (`switch2_controller_research`, `captures/usb/rumble-procon-gccon.pcapng.gz`,
  Cynthion, Packetry 0.5.0): the console's GET_DESCRIPTOR replies of
  device address 7, read with `tshark`.
- **The report descriptor:** S1, `descriptors.md`, "Pro Controller 2",
  typed from the notes' parsed listing. S2's HID descriptor gives the
  same length (97).

The command tests (`../switch2_pro.rs`) write S2's commands and the
real controller's replies by hand, in the console's order. The pairing
test uses S1's example (`commands.md`, the `15 04` and `15 02` rows;
`bluetooth_interface.md`). The report tests use S1's `hid_reports.md`
for the button bits and S2's reports for the bytes it shows.

## Switch Pro (`switch-pro-tmk.bin`, `../switch_pro.rs`)

`switch-pro-tmk.bin` is 262 bytes: the device descriptor (18), the
configuration descriptor (41) and the HID report descriptor (203) of a
real Nintendo Switch Pro Controller, `057E:2009`.

- **Source:** tmk, gist `tmk/9725596c6726b561ad2bf1f1e07e1523`, file
  `ProCon.desc` (revision `f6734337`): `lsusb -v` and a raw dump
  (`USB_desc_dump`) of the controller. The bytes are the raw dump's hex
  lines. The `lsusb -v` parse in the same file agrees with them.
- **Strings** (not in the file): manufacturer `Nintendo Co., Ltd.`,
  product `Pro Controller`, serial `000000000001`.

The handshake tests write their expected bytes by hand, from these
specs:

| Test | Source |
|---|---|
| `81 01` status reply, `81 02` and `81 03` | `USB-HID-Notes.md` (the sample `81 01 00 02 57 30 ea 8a bb 7c`, with type 3 for the Pro) |
| No reply to `80 04` | the kernel, `hid-nintendo.c`, `joycon_init` ("This doesn't send a response") |
| The report layout, the button bits, the 12-bit sticks | `bluetooth_hid_notes.md`, "Standard input report" |
| Device info (`02`) | `bluetooth_hid_subcommands_notes.md`, subcommand 0x02 (the sample `03 48 … 7C BB 8A EA 30 57 01 01`); the kernel reads the type at data byte 2 |
| SPI read (`10`), the reply's echo | `bluetooth_hid_subcommands_notes.md`, subcommand 0x10 (the `0x6080`, length `0x18` example) |
| The SPI image: the stick packing, `0x6080`, the stick parameters, the user calibration magic | `spi_flash_notes.md` |
| The calibration parse | the kernel, `joycon_read_stick_calibration` |
| The other ACK bytes (`83`, `B0`, `D0`, `80 xx 03`) | `bluetooth_hid_subcommands_notes.md` |
| The rumble bytes and the amplitude steps | `bluetooth_hid_notes.md` ("Rumble data"), `rumble_data_table.md` (its example and its amplitude table) |
| The MCU configuration reply (`21 21`), provisional | joycontrol (`mart1nro/joycontrol`, `joycontrol/protocol.py`, `_command_set_nfc_ir_mcu_config`, read 2026-11-11): the data `01 00 FF 00 08 00 1B 01`, zeros, `C8` at report byte 48. The test checks the CRC-8 of the RE notes against byte 48 |

The RE notes are dekuNukem et al.,
`github.com/dekuNukem/Nintendo_Switch_Reverse_Engineering` (read
2026-10-30). The kernel is `torvalds/linux`, `drivers/hid/hid-nintendo.c`
(read 2026-10-30).

**To check against a capture.** The RE notes are the only source of
these values. The owner's captures of the 8BitDo Pro, Pro 2, Pro 3 and
Ultimate in Switch mode will replace or confirm them
(`docs/m4-plan.md`, part A):

- the battery and connection byte (`0x81`) and the vibrator byte (`0x70`);
- the firmware version in the device info (`03 48`);
- the ACK bytes `0x83` (trigger times) and `0xA0` (MCU config), and
  the MCU config's 34 data bytes (joycontrol's since 2026-11-11; the
  capture round, stage 2, gets a genuine Pro Controller's);
- the pairing replies (subcommand `01`);
- the SPI write and erase status (1, write protected);
- the IMU calibration, the IMU horizontal offsets and the stick
  parameters in the SPI image;
- when a real pad starts to send full reports (after `80 04`).

## PS3, DualShock 3 (`ds3-gimx-lsusb.bin`, `../ps3.rs`)

`ds3-gimx-lsusb.bin` is 207 bytes: the device descriptor (18), the
configuration descriptor (41) and the HID report descriptor (148) of a
DualShock 3, `054C:0268`. No raw dump of a real pad was public that we
could find, so the file joins two sources (design §5.4 has the links):

- **The device and configuration descriptors:** written by hand from
  an `lsusb -v` of a real DualShock 3 (bbs.archlinux.org, topic
  150236): `bcdUSB` 2.00, class 0, EP0 64, `054C:0268`, `bcdDevice`
  1.00, strings 1 and 2, no serial; 41 bytes, bus powered, 500 mA; one
  HID interface, `bcdHID` 1.11, a report descriptor of 148 bytes;
  interrupt OUT 0x02, then IN 0x81, 64 bytes, `bInterval` 1.
- **The report descriptor:** GIMX, `GIMX-firmwares/EMUPS3/Descriptors.c`
  (matlo), the `Report` array. GP2040-CE's `ps3_report_descriptor` has
  the same 148 bytes. The Linux kernel (`hid-sony.c`, v3.10) checks the
  length (148) and byte 83 (`0x75`) of a real pad's descriptor.

The report and feature tests write their expected bytes by hand:

| Test | Source |
|---|---|
| The report length (49), byte 1, the battery byte 30, the motion offset 41 (big endian), L2 and R2 pressure at 18 and 19 | `hid-sony.c`: `sixaxis_raw_event`, `sixaxis_mapping` |
| The button bits | `hid-sony.c`: `sixaxis_keymap`; GIMX `ds3.c`: `build_report` |
| The pressure bytes 14–25 | GIMX `ds3.h` (`s_report_ds3`), vivid `vivid-private.h` |
| The neutral report: sticks, status bytes 29–40, motion | GIMX `ds3.c`: `default_report` |
| 0xF2: 17 bytes, the address at 4 | `hid-sony.c` (`SIXAXIS_REPORT_0xF2_SIZE`, `sony_check_add`); the bytes GIMX `emu.c` `report_f2`, vivid `f2_reply` |
| 0xF5: `01 00` and the host's address | `hid-sony.c` (8 bytes); vivid (the example `01 00 F8 2F A8 68 9D CB`) |
| 0xEF and 0xF8: the selector | GIMX `emu.c` (`byte_6_ef`), vivid (`ef_request`) |
| 0x01, 0xF7 | GIMX `emu.c`; vivid's 0x01 for the cross-check |
| The output report | `hid-sony.c`: `sixaxis_output_report`, `sixaxis_send_output_report` |

GIMX is `github.com/matlo/GIMX` and `github.com/matlo/GIMX-firmwares`
(GPLv3: values read, no code taken). vivid is `github.com/isage/vivid`
(MIT). The kernel is `torvalds/linux`, `drivers/hid/hid-sony.c` (master
and the tags v3.10 and v4.5, read 2026-11-06).

**To check against a capture or the console.** A capture of a real
DualShock 3 on a PS3 would confirm or replace: byte 4 of 0x01 and 0xEF
(GIMX `0x07`, vivid `0x0B`); the calibration bytes of 0xEF; all of
0xF7 and 0xF8; the status bytes 29–40 of the input report.
