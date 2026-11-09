//! The RP2040's second-stage boot loader (boot2) of the 144 MHz test
//! build (`clk-144`, 2026-11-09; design §10.3.1): the generic `03h`
//! loader of `rp2040-boot2` with another SPI clock divider.
//!
//! **Why.** boot2 sets the flash's SPI clock to `clk_sys` ÷ `BAUDR`. The
//! `rp2040-boot2` 0.3.0 blobs are assembled with
//! `PICO_FLASH_SPI_CLKDIV=2` (its `build.rs`), not the source's default
//! of 4. So the default build reads the flash at 62.5 MHz, and the 132
//! MHz host-port build at 66 MHz. At 144 MHz, ÷ 2 gives 72 MHz: a rate
//! that no build of this pad ran. This build uses ÷ 4, 36 MHz.
//!
//! **How.** [`with_divider`] finds the one `movs r1, #div` that comes
//! before `str r1, [r3, #SSI_BAUDR_OFFSET]`, writes the new divider, and
//! writes the CRC32 again. The boot ROM checks that CRC before it runs
//! boot2 (RP2040 datasheet §2.8.1.3: CRC-32 with the polynomial
//! `0x04C11DB7`, initial value `0xFFFFFFFF`, no reflection, no final
//! XOR, over the first 252 bytes; the CRC is the last word, little
//! endian). The evaluation is at compile time: a blob that does not
//! match fails the build. embassy-rp's flash driver runs the same
//! boot2 again after each erase or program, so the divider holds then
//! too.
//!
//! The text is pure: the host tests include this file.

/// The size of boot2 in flash.
pub const SIZE: usize = 256;

/// The offset of the CRC word (the last 4 bytes).
const CRC_AT: usize = SIZE - 4;

/// `str r1, [r3, #0x14]`, little endian: Thumb STR (immediate) T1,
/// `0b01100 imm5 Rn Rt` with imm5 = 0x14 / 4 = 5, Rn = r3, Rt = r1, so
/// `0x6159`. `0x14` is `SSI_BAUDR_OFFSET` (RP2040 datasheet, the SSI registers).
const STR_R1_BAUDR: [u8; 2] = [0x59, 0x61];

/// The second byte of `movs r1, #imm8` (Thumb MOVS T1, `0b00100 Rd
/// imm8` with Rd = r1: `0x21`, then imm8 in the low byte).
const MOVS_R1: u8 = 0x21;

/// The CRC-32 that the RP2040 boot ROM checks over boot2 (see the module
/// text).
pub const fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    let mut i = 0;
    while i < data.len() {
        crc ^= (data[i] as u32) << 24;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 0x8000_0000 != 0 { (crc << 1) ^ 0x04C1_1DB7 } else { crc << 1 };
            bit += 1;
        }
        i += 1;
    }
    crc
}

/// The CRC word stored at the end of `blob`.
pub const fn stored_crc(blob: &[u8; SIZE]) -> u32 {
    u32::from_le_bytes([blob[CRC_AT], blob[CRC_AT + 1], blob[CRC_AT + 2], blob[CRC_AT + 3]])
}

/// Whether the CRC word of `blob` is the CRC of its first 252 bytes.
pub const fn crc_ok(blob: &[u8; SIZE]) -> bool {
    let (body, _) = blob.split_at(CRC_AT);
    crc32(body) == stored_crc(blob)
}

/// The offset of the `movs r1, #div` byte (the immediate) that sets
/// `BAUDR`. Panics (fails the build) unless there is exactly one.
pub const fn divider_at(blob: &[u8; SIZE]) -> usize {
    let mut found = None;
    let mut i = 0;
    while i + 4 <= CRC_AT {
        if blob[i + 1] == MOVS_R1 && blob[i + 2] == STR_R1_BAUDR[0] && blob[i + 3] == STR_R1_BAUDR[1] {
            assert!(found.is_none(), "boot2 sets BAUDR more than once");
            found = Some(i);
        }
        i += 2;
    }
    match found {
        Some(at) => at,
        None => panic!("boot2 has no `movs r1, #div; str r1, [r3, #BAUDR]`"),
    }
}

/// The SPI clock divider that `blob` sets.
#[allow(dead_code, reason = "the host tests use it")]
pub const fn divider(blob: &[u8; SIZE]) -> u8 {
    blob[divider_at(blob)]
}

/// `blob` with the SPI clock divider `div` and a new CRC. `div` must be
/// even and at least 2 (the SSI ignores bit 0 of `SCKDV`: RP2040
/// datasheet, `BAUDR`). Panics (fails the build) on a blob with a bad
/// CRC.
pub const fn with_divider(blob: [u8; SIZE], div: u8) -> [u8; SIZE] {
    assert!(div >= 2 && div.is_multiple_of(2), "the SSI divider must be even and at least 2");
    assert!(crc_ok(&blob), "the boot2 blob has a bad CRC");
    let mut out = blob;
    out[divider_at(&blob)] = div;
    let (body, _) = out.split_at(CRC_AT);
    let crc = crc32(body).to_le_bytes();
    out[CRC_AT] = crc[0];
    out[CRC_AT + 1] = crc[1];
    out[CRC_AT + 2] = crc[2];
    out[CRC_AT + 3] = crc[3];
    out
}

/// The SPI clock divider of the 144 MHz test build: 144 / 4 = 36 MHz.
pub const DIVIDER_144: u8 = 4;

/// The boot2 of the 144 MHz test build, in its section. embassy-rp has
/// `boot2-none` in this build, so this is the only `.boot2`.
#[cfg(target_os = "none")]
#[unsafe(link_section = ".boot2")]
#[used]
static BOOT2: [u8; SIZE] = with_divider(rp2040_boot2::BOOT_LOADER_GENERIC_03H, DIVIDER_144);
