//! The pure modules of the firmware, compiled for the host: the same
//! files as in `pad-rp/src`, so the tests in `tests/` check what the
//! firmware builds. They have no hardware types; the rest of `pad-rp`
//! (embassy, the PAC) builds only for the thumb targets.

#![no_std]

#[path = "../../src/board.rs"]
pub mod board;
#[path = "../../src/boot2.rs"]
pub mod boot2;
#[path = "../../src/build_info.rs"]
pub mod build_info;
#[path = "../../src/carry.rs"]
pub mod carry;
#[path = "../../src/channel/mod.rs"]
pub mod channel;
#[path = "../../src/config.rs"]
pub mod config;
#[path = "../../src/front.rs"]
pub mod front;
#[path = "../../src/game_view.rs"]
pub mod game_view;
#[path = "../../src/handoff.rs"]
pub mod handoff;
#[path = "../../src/host_enum.rs"]
pub mod host_enum;
#[path = "../../src/host_record.rs"]
pub mod host_record;
#[path = "../../src/host_switch.rs"]
pub mod host_switch;
#[path = "../../src/host_trace.rs"]
pub mod host_trace;
#[path = "../../src/host_view.rs"]
pub mod host_view;
#[path = "../../src/image_sector.rs"]
pub mod image_sector;
#[path = "../../src/layer.rs"]
pub mod layer;
#[path = "../../src/lights_input.rs"]
pub mod lights_input;
#[path = "../../src/menu.rs"]
pub mod menu;
#[path = "../../src/merge.rs"]
pub mod merge;
#[path = "../../src/mode.rs"]
pub mod mode;
#[path = "../../src/oled_flush.rs"]
pub mod oled_flush;
#[path = "../../src/pace.rs"]
pub mod pace;
#[path = "../../src/profile.rs"]
pub mod profile;
/// The capture proxy's queue and its rule (stage 2, 2026-11-11).
#[path = "../../src/proxy/queue.rs"]
pub mod proxy_queue;
#[path = "../../src/relay.rs"]
pub mod relay;
#[path = "../../src/relay_delay.rs"]
pub mod relay_delay;
#[path = "../../src/report_in.rs"]
pub mod report_in;
#[path = "../../src/stack_mark.rs"]
pub mod stack_mark;
#[path = "../../src/stall.rs"]
pub mod stall;
#[path = "../../src/sticks.rs"]
pub mod sticks;
#[path = "../../src/suspend.rs"]
pub mod suspend;
#[path = "../../src/wake.rs"]
pub mod wake;
/// The XSM3 exchange on EP0 (the `xsm3` feature's; it needs no xsm3
/// crate, so the tests include it in every build).
#[path = "../../src/xsm3/exchange.rs"]
pub mod xsm3_exchange;
#[path = "../../src/zen.rs"]
pub mod zen;

// The host port driver's packet encoder (the vendored rp-pio-usb-host;
// the long-packet fix, 2026-11-07). Its paths are `crate::crc` and
// `crate::pid`, and its items are crate-private: `pio_usb` gives them to
// the tests. `rustfmt::skip`: the vendored files keep their own format.
#[allow(dead_code, reason = "the driver's other packets; the tests use some")]
#[rustfmt::skip]
#[path = "../../vendor/rp-pio-usb-host/src/crc.rs"]
mod crc;
#[allow(dead_code, reason = "the driver's other packets; the tests use some")]
#[rustfmt::skip]
#[path = "../../vendor/rp-pio-usb-host/src/encoding.rs"]
mod encoding;
#[allow(dead_code, reason = "the driver's other PIDs; the tests use some")]
#[rustfmt::skip]
#[path = "../../vendor/rp-pio-usb-host/src/pid.rs"]
mod pid;
// The `exec` instructions of a reset and a resume (2026-11-09).
#[rustfmt::skip]
#[path = "../../vendor/rp-pio-usb-host/src/line.rs"]
mod line;

/// The host port driver's packet encoder and CRC16, for the tests
/// (`tests/pio_usb.rs`, `tests/pio_rx.rs`).
pub mod pio_usb {
    use crate::pid;

    pub const INTER_PACKET_IDLE_BITS: usize = crate::encoding::INTER_PACKET_IDLE_BITS;
    pub const MAX_DATA_PACKET_WORDS: usize = crate::encoding::MAX_DATA_PACKET_WORDS;
    pub const USB_SYNC: u8 = pid::USB_SYNC;
    pub const USB_PID_SOF: u8 = pid::USB_PID_SOF;
    pub const USB_PID_SETUP: u8 = pid::USB_PID_SETUP;
    pub const USB_PID_IN: u8 = pid::USB_PID_IN;
    pub const USB_PID_OUT: u8 = pid::USB_PID_OUT;
    pub const USB_PID_DATA0: u8 = pid::USB_PID_DATA0;
    pub const USB_PID_DATA1: u8 = pid::USB_PID_DATA1;
    pub const USB_PID_ACK: u8 = pid::USB_PID_ACK;
    /// The levels of SE0, and the `exec` instructions of a reset and a
    /// resume (`line.rs`, 2026-11-09).
    pub const SE0: u8 = crate::line::SE0;
    pub const fn set_pins(levels: u8) -> u16 {
        crate::line::set_pins(levels)
    }
    pub const fn drive(levels: u8) -> u16 {
        crate::line::drive(levels)
    }
    pub const fn k_levels(j_high_on_lower: bool) -> u8 {
        crate::line::k_levels(j_high_on_lower)
    }
    /// The resume's end, timed by the PIO (`line.rs`, the carried
    /// session's reset, 2026-11-09).
    pub use crate::line::EndStep;
    pub const EOP_ADDR: u8 = crate::line::EOP_ADDR;
    pub const IDLE_ADDR: u8 = crate::line::IDLE_ADDR;
    pub const EOP_CYCLES: u32 = crate::line::EOP_CYCLES;
    pub const EOP_CLOCK_HZ: u32 = crate::line::EOP_CLOCK_HZ;
    pub const EOP_WAIT_US: u32 = crate::line::EOP_WAIT_US;
    pub const fn jmp(addr: u8, levels: u8) -> u16 {
        crate::line::jmp(addr, levels)
    }
    pub const fn clkdiv_bits(clk_sys_hz: u32, target_hz: u32) -> u64 {
        crate::line::clkdiv_bits(clk_sys_hz, target_hz)
    }
    pub const fn eop_ns(clk_sys_hz: u32, div_bits: u64) -> u64 {
        crate::line::eop_ns(clk_sys_hz, div_bits)
    }
    pub const fn resume_end(k: u8) -> [EndStep; 7] {
        crate::line::resume_end(k)
    }

    /// The FIFO words of a token and its DATA packet in one stream, and
    /// their count.
    pub fn token_data(
        token_pid: u8,
        addr: u8,
        ep: u8,
        data_pid: u8,
        payload: &[u8],
    ) -> Option<([u32; MAX_DATA_PACKET_WORDS], usize)> {
        let mut packet = [0u8; crate::encoding::MAX_DATA_PACKET_BYTES];
        let mut scratch = [0u8; crate::encoding::MAX_ENCODED_PACKET_BYTES];
        let mut words = [0u32; MAX_DATA_PACKET_WORDS];
        let n = crate::encoding::build_token_data(
            token_pid,
            addr,
            ep,
            data_pid,
            payload,
            &mut packet,
            &mut scratch,
            &mut words,
        )?
        .len();
        Some((words, n))
    }

    /// The FIFO words of a token alone (IN).
    pub fn token(pid: u8, addr: u8, ep: u8) -> [u32; 3] {
        crate::encoding::build_token(pid, addr, ep)
    }

    /// The FIFO words of a SOF.
    pub fn sof(frame: u16) -> [u32; 3] {
        crate::encoding::build_sof(frame)
    }

    /// The FIFO words of the host's ACK.
    pub const ACK: [u32; 2] = crate::encoding::ACK_PACKET;

    /// The CRC16 of a DATA payload (USB 2.0 §8.3.5).
    pub const fn crc16(data: &[u8]) -> u16 {
        crate::crc::calc_crc16(data)
    }

    /// The receive path's running CRC16 (`rx_driver.rs`, `receive`): one
    /// more byte, with no final XOR.
    pub const fn crc16_update(crc: u16, byte: u8) -> u16 {
        crate::crc::crc16_update(crc, byte)
    }

    /// The value that the receive path's running CRC16 must have at the
    /// EOP, after the payload and its CRC16 bytes.
    pub const CRC16_RESIDUE: u16 = crate::crc::USB_CRC16_RESIDUE;

    /// The CRC5 of a token's 11 bits (USB 2.0 §8.3.5).
    pub const fn crc5(bits: u16) -> u8 {
        crate::crc::calc_crc5(bits)
    }
}
