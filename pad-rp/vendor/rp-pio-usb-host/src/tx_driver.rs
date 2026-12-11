use crate::pio_instance::UsbPioInstance;
use crate::tx_pio::{TX_START_INSTR_J_HIGH_ON_HIGHER, TX_START_INSTR_J_HIGH_ON_LOWER};
use crate::tx_pio::{usb_tx_j_high_on_higher_program, usb_tx_j_high_on_lower_program};
use crate::line::EndStep;
use crate::{chip, ram};
use embassy_rp::pio::{
    Common, Config, FifoJoin, LoadedProgram, Pin, ShiftConfig, ShiftDirection, StateMachine,
};
use embassy_usb_driver::Speed;

/// TX state-machine clock, full speed. The player spends 4 SM cycles per NRZI symbol:
/// 48 MHz / 4 = 12 MHz symbol rate = 12 Mb/s.
const TX_CLOCK_HZ_FS: u32 = 48_000_000;
/// TX state-machine clock, low speed. FS / 8 ⇒ 1.5 Mb/s.
const TX_CLOCK_HZ_LS: u32 = 6_000_000;

/// TX state-machine IRQ bit raised by the EOP instruction.
const IRQ_TX_EOP_BIT: u8 = 1 << 0;

/// Busy-wait timeout for each of the two loops of [`TxDriver::wait`].
///
/// picopadii patch (2026-11-07, the long-packet fix): 150 µs (was 50). A
/// token and a 64-byte DATA packet in one stream are at most about 57 µs at
/// full speed, and the EOP flag comes at the token's EOP, near the start. A
/// token and an 8-byte DATA packet at low speed are at most about 105 µs. It
/// bounds a fault only: a normal send ends at its EOP.
const TX_WAIT_TIMEOUT_US: u32 = 150;

/// TX FIFO capacity when the state machine uses [`FifoJoin::TxOnly`].
const TX_FIFO_DEPTH: usize = 8;

/// PIO `exec` instruction: drive D+/D- as outputs.
const SET_PINDIRS_OUT: u16 = 0xE083; // set pindirs, 0b11 (both outputs)
/// PIO `exec` instruction: drive SE0 (`D+ = D- = 0`).
const SET_PINS_SE0: u16 = 0xE000; // set pins, 0b00     (both low = SE0)
/// PIO `exec` instruction: release D+/D- to inputs.
const SET_PINDIRS_IN: u16 = 0xE080; // set pindirs, 0b00  (both inputs = release bus)

/// Transmit-side PIO state machine and speed-dependent configuration.
///
/// SM0 is a symbol player: software supplies pre-encoded 2-bit J/K/SE0/COMP
/// symbols, and the PIO program turns them into D+/D- side-set values. Packet
/// encoding, CRC generation, NRZI, and bit-stuffing are handled by
/// [`crate::encoding`].
pub struct TxDriver<'a, PIO: UsbPioInstance> {
    /// PIO state machine 0, used exclusively for transmit.
    tx_sm: StateMachine<'a, PIO, 0>,
    /// Loaded TX program kept alive for embassy-rp's PIO ownership model.
    _tx_loaded: LoadedProgram<'a, PIO>,
    /// Reusable state-machine configuration; updated for the current speed.
    txcfg: Config<'a, PIO>,
    /// Speed-specific `exec` instruction used to jump to the player's start slot.
    tx_start_instr: u16,
    /// Whether logical D+ is the lower GPIO in the adjacent physical pair.
    dp_is_lower: bool,
    /// picopadii patch (2026-11-09): idle J drives the lower GPIO high at the
    /// current speed (set by [`Self::set_speed`]); K is the other way.
    j_high_on_lower: bool,
    /// picopadii patch (2026-11-09, the carried session's reset): the
    /// `SMx_CLKDIV` value of the current speed, and of the resume's EOP
    /// ([`crate::line::EOP_CLOCK_HZ`]). Set by [`Self::set_speed`].
    bus_clkdiv: u32,
    /// See [`Self::bus_clkdiv`].
    eop_clkdiv: u32,
    /// The pin mask to wait for after transmitting
    ///
    /// This is used to check if the pins are released after transmitting a frame.
    /// The mask is 1 << local_dp_pin | 1 << local_dm_pin
    /// where the pin numbers are based on the GPIO base (pin - 16 for the high bank
    /// on RP235xB).
    tx_pin_mask: u32,
}

impl<'a, PIO: UsbPioInstance> TxDriver<'a, PIO> {
    /// Load the TX program, configure SM0, and leave the bus released.
    pub fn init(
        pio_common: &mut Common<'a, PIO>,
        tx_sm: StateMachine<'a, PIO, 0>,
        dp: &Pin<'a, PIO>,
        dm: &Pin<'a, PIO>,
        gpio_high_window: bool,
    ) -> Self {
        let dp_is_lower = dp.pin() < dm.pin();
        let (lower, higher) = if dp_is_lower { (dp, dm) } else { (dm, dp) };
        let tx_pin_mask = 1 << chip::pio_local_pin(lower.pin(), gpio_high_window)
            | 1 << chip::pio_local_pin(higher.pin(), gpio_high_window);

        let tx_loaded = pio_common.load_program(&usb_tx_j_high_on_lower_program());

        let mut txcfg = Config::default();
        txcfg.use_program(&tx_loaded, &[lower, higher]);
        txcfg.set_set_pins(&[lower, higher]);
        txcfg.set_out_pins(&[lower, higher]);
        // picopadii patch (2026-12-11): `clock_divider_x256` (embassy-rp main).
        txcfg.clock_divider_x256 = crate::clock::pio_clkdiv_for(TX_CLOCK_HZ_FS);
        txcfg.fifo_join = FifoJoin::TxOnly;
        txcfg.shift_out = ShiftConfig {
            threshold: 32,
            direction: ShiftDirection::Left,
            auto_fill: true,
        };

        let mut this = Self {
            tx_sm,
            _tx_loaded: tx_loaded,
            txcfg,
            tx_start_instr: TX_START_INSTR_J_HIGH_ON_LOWER,
            dp_is_lower,
            j_high_on_lower: dp_is_lower,
            bus_clkdiv: 0,
            eop_clkdiv: 0,
            tx_pin_mask,
        };
        this.set_speed(Speed::Full);
        this
    }

    /// Switch the TX player between full-speed and direct-root low-speed signalling.
    ///
    /// Low-speed uses the same physical D+/D- pin order but a different PIO program
    /// whose side-set constants encode low-speed J/K polarity. The state machine is
    /// left enabled and parked with D+/D- released as inputs.
    pub fn set_speed(&mut self, speed: Speed) {
        self.tx_sm.set_enable(false);
        // picopadii patch (2026-11-09): release the pins first. `set_config`
        // below runs `jmp` to the origin with side-set 0: with the pins
        // still driven, that is SE0 until the release at the end, through
        // code from the flash. The callers release the pins already; this
        // keeps it so.
        unsafe {
            self.tx_sm.exec_instr(SET_PINDIRS_IN);
        }

        let j_high_on_lower = match speed {
            Speed::Low => !self.dp_is_lower,
            _ => self.dp_is_lower,
        };
        self.j_high_on_lower = j_high_on_lower;
        let prog = if j_high_on_lower {
            usb_tx_j_high_on_lower_program()
        } else {
            usb_tx_j_high_on_higher_program()
        };
        for (addr, instr) in prog.code.iter().enumerate() {
            PIO::REGS.instr_mem(addr).write(|w| w.set_instr_mem(*instr));
        }
        self.tx_start_instr = if j_high_on_lower {
            TX_START_INSTR_J_HIGH_ON_LOWER
        } else {
            TX_START_INSTR_J_HIGH_ON_HIGHER
        };

        self.txcfg.clock_divider_x256 = crate::clock::pio_clkdiv_for(if speed == Speed::Low {
            TX_CLOCK_HZ_LS
        } else {
            TX_CLOCK_HZ_FS
        });
        // The register layout of `set_config` (16.8 in bits 31:8). picopadii
        // patch (2026-12-11): the 16.8 value is a u32 (embassy-rp main).
        self.bus_clkdiv = self.txcfg.clock_divider_x256 << 8;
        self.eop_clkdiv = crate::clock::pio_clkdiv_for(crate::line::EOP_CLOCK_HZ) << 8;
        self.tx_sm.set_config(&self.txcfg);
        self.tx_sm.set_enable(true);
        unsafe {
            self.tx_sm.exec_instr(SET_PINDIRS_IN); // release the bus to inputs while idle
        }
    }

    /// Start driving root-port reset SE0.
    ///
    /// The caller owns the reset duration. USB 2.0 §7.1.7.5 requires at least
    /// 10 ms of reset SE0 before release.
    pub fn drive_reset_se0(&mut self) {
        self.tx_sm.set_enable(false);
        unsafe {
            self.tx_sm.exec_instr(SET_PINDIRS_OUT);
            self.tx_sm.exec_instr(SET_PINS_SE0);
        }
    }

    /// picopadii patch (2026-11-09): start driving resume K (USB 2.0
    /// §7.1.7.7). The caller owns the duration (at least 20 ms).
    ///
    /// The second patch of 2026-11-09: the levels go in the side-set too
    /// (`line.rs`). The side-set wins over `set pins` (RP2040 datasheet
    /// §3.5.1), so the first patch drove SE0 here: a 25 ms reset. The
    /// levels go first, with the pins still inputs; then the pins become
    /// outputs at K, with no SE0 between.
    pub fn drive_resume_k(&mut self) {
        let k = crate::line::k_levels(self.j_high_on_lower);
        self.tx_sm.set_enable(false);
        unsafe {
            self.tx_sm.exec_instr(crate::line::set_pins(k));
            self.tx_sm.exec_instr(crate::line::drive(k));
        }
    }

    /// picopadii patch (2026-11-09): end resume K with a low-speed EOP (USB
    /// 2.0 §7.1.7.7), then idle J; the TX player waits at its `out`.
    ///
    /// The second patch (2026-11-09, the carried session's reset): the PIO
    /// times the SE0, not the CPU ([`crate::line::resume_end`]). The state
    /// machine runs the EOP slot of its program at the low-speed clock: SE0
    /// for 8 cycles, 1.33 µs, then J. The patch before drove SE0 and J with
    /// two `exec` writes, with a wait on the timer between them, in code
    /// from the flash. The J write was in an XIP cache line of its own,
    /// which only this code uses: a miss there (about 1.5 µs with boot2 03h)
    /// made the SE0 about 2.5 µs or more, over the 2.5 µs that a device may
    /// take as a reset (USB 2.0 §7.1.7.5). In RAM, with this core's
    /// interrupts off for about 2 µs: no flash fetch and no interrupt
    /// between the steps. The caller holds the bus lock, so the frame
    /// interrupt does not touch the state machine.
    #[unsafe(link_section = ".data.ram_func")]
    #[inline(never)]
    pub fn end_resume(&mut self) {
        let k = crate::line::k_levels(self.j_high_on_lower);
        let (eop_clkdiv, bus_clkdiv) = (self.eop_clkdiv, self.bus_clkdiv);
        let primask = ram::irq_save();
        for step in crate::line::resume_end(k) {
            match step {
                EndStep::Stop => ram::pio_sm_disable::<PIO, 0>(),
                EndStep::Restart => {
                    ram::pio_sm_clear_fifos::<PIO, 0>();
                    ram::pio_sm_restart::<PIO, 0>();
                }
                EndStep::EopClock => ram::pio_sm_set_clkdiv::<PIO, 0>(eop_clkdiv),
                EndStep::Exec(instr) => ram::pio_sm_exec_instr::<PIO, 0>(instr),
                EndStep::Run => ram::pio_sm_enable::<PIO, 0>(),
                EndStep::WaitEop => {
                    let start = ram::now_us();
                    while ram::pio_sm_addr::<PIO, 0>() != crate::line::IDLE_ADDR
                        && ram::now_us().wrapping_sub(start) <= crate::line::EOP_WAIT_US
                    {}
                }
                EndStep::BusClock => ram::pio_sm_set_clkdiv::<PIO, 0>(bus_clkdiv),
            }
        }
        ram::irq_restore(primask);
    }

    /// Release the bus after reset by driving idle J and re-enabling the TX player.
    pub fn release_reset(&mut self) {
        unsafe {
            self.tx_sm.exec_instr(self.tx_start_instr);
        }
        self.tx_sm.set_enable(true);
    }

    /// Release D+/D- to inputs so the device or pull-up can drive the bus.
    #[inline(always)]
    pub fn release_bus(&mut self) {
        ram::pio_sm_exec_instr::<PIO, 0>(SET_PINDIRS_IN);
    }

    /// Load the initial words of a pre-encoded packet without starting SM0.
    ///
    /// `words` must fit in the joined eight-word TX FIFO. This function is called
    /// from RAM-resident paths and therefore only uses crate-local
    /// `#[inline(always)]` PAC helpers.
    #[inline(always)]
    fn prepare_tx_packet(&mut self, words: &[u32]) {
        debug_assert!(words.len() <= TX_FIFO_DEPTH);
        let start_instr = self.tx_start_instr;
        ram::pio_sm_disable::<PIO, 0>();
        ram::pio_sm_clear_fifos::<PIO, 0>();
        ram::pio_sm_restart::<PIO, 0>();
        ram::pio_sm_exec_instr::<PIO, 0>(start_instr);
        for w in words {
            ram::pio_sm_push_tx::<PIO, 0>(*w);
        }
        PIO::REGS.irq().write(|w| w.set_irq(IRQ_TX_EOP_BIT));
    }

    /// Preload an ACK handshake and release the bus for a device DATA packet.
    ///
    /// Used by the IN receive path so the host ACK can be sent immediately at EOP.
    #[inline(always)]
    pub(crate) fn prepare_ack_and_release_bus(&mut self) {
        self.prepare_tx_packet(&crate::encoding::ACK_PACKET);
        self.release_bus();
    }

    /// Enable SM0 to start a packet that was already loaded into the FIFO.
    #[inline(always)]
    pub fn start_tx(&mut self) {
        ram::pio_sm_enable::<PIO, 0>();
    }

    /// Wait until the PIO player has emitted EOP and reached its released-bus slot.
    #[inline(always)]
    pub fn wait(&mut self) {
        let start = ram::now_us();
        while PIO::REGS.irq().read().irq() & IRQ_TX_EOP_BIT == 0 {
            if ram::now_us().wrapping_sub(start) > TX_WAIT_TIMEOUT_US {
                break;
            }
        }
        let start = ram::now_us();
        while PIO::REGS.dbg_padoe().read() & self.tx_pin_mask != 0 {
            if ram::now_us().wrapping_sub(start) > TX_WAIT_TIMEOUT_US {
                break;
            }
        }
    }

    /// Transmit a pre-encoded packet from RAM-resident code.
    #[unsafe(link_section = ".data.ram_func")]
    #[inline(never)]
    pub fn transmit(&mut self, words: &[u32]) {
        let (initial, remaining) = words.split_at(words.len().min(TX_FIFO_DEPTH));
        self.prepare_tx_packet(initial);
        if remaining.is_empty() {
            self.start_tx();
        } else {
            // Once SM0 starts, prevent a long interrupt from draining the FIFO
            // before software has queued the rest of the packet.
            //
            // picopadii patch (2026-11-07, the long-packet fix): this core's
            // interrupts only (`ram::irq_save`), not `critical_section`: that
            // also took hardware spinlock 31, so the other core could wait
            // for the whole packet (about 50 µs), and its acquire ran from
            // the flash. The transactions of `Bus` already run with the
            // interrupts off; this covers the other callers.
            let primask = ram::irq_save();
            self.start_tx();
            for word in remaining {
                while ram::pio_sm_tx_full::<PIO, 0>() {}
                ram::pio_sm_push_tx::<PIO, 0>(*word);
            }
            ram::irq_restore(primask);
        }
        self.wait();
    }
}
