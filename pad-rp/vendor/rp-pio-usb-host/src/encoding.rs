use crate::crc::{calc_crc5, calc_crc16};

/// Maximum DATA payload handled by this host for control, bulk, and interrupt endpoints.
///
/// Low-/full-speed endpoint maximum packet sizes for the transfer types this
/// crate implements are at most 64 bytes (USB 2.0 chapters 5.5, 5.7, and 5.8).
pub(crate) const MAX_DATA_PAYLOAD_BYTES: usize = 64;
/// Maximum raw packet buffer: SYNC, PID, DATA payload, and CRC16.
pub(crate) const MAX_DATA_PACKET_BYTES: usize = MAX_DATA_PAYLOAD_BYTES + 4;
/// Worst-case encoded symbol bytes for a token and a 64-byte DATA packet in
/// one stream ([`build_token_data`]).
///
/// Bit stuffing inserts at most one bit after every six consecutive one bits
/// (USB 2.0 §7.1.9). The DATA packet: 68 bytes, 544 bits, at most 90 stuff
/// bits and its SE0. The token: 32 bits, at most 5 stuff bits and its SE0.
/// Then the idle J between them, COMP and the alignment: at most 680
/// symbols, 170 bytes (picopadii patch: was 160, one DATA packet); 2
/// symbols more with 4 bits of idle J (2026-11-09), still below 176.
pub(crate) const MAX_ENCODED_PACKET_BYTES: usize = 176;
/// FIFO words required by [`MAX_ENCODED_PACKET_BYTES`].
pub(crate) const MAX_DATA_PACKET_WORDS: usize = 44;

/// 2-bit TX symbols = `out pc` jump targets into the `usb_tx` player
/// (`usb_tx.pio`): SE0=0, idle-J=1, COMP=2, K=3.
/// Single-ended-zero symbol; the player drives both lines low.
const SYM_SE0: u8 = 0;
/// Logical idle-J symbol for the currently selected TX PIO program.
const SYM_J: u8 = 1;
/// Completion symbol; the player releases D+/D- to inputs after EOP.
const SYM_COMP: u8 = 2;
/// Logical K symbol for the currently selected TX PIO program.
const SYM_K: u8 = 3;

/// picopadii patch (2026-11-07, the long-packet fix): the symbol writer of
/// [`encode_tx_data`], so that one stream can hold two packets
/// ([`encode_tx_pair`]).
///
/// USB transmits each byte LSB-first, uses NRZI where zero bits cause a
/// transition (USB 2.0 §7.1.8), and inserts a stuff bit after six consecutive
/// one bits (§7.1.9). The resulting line symbols are packed four per byte,
/// most-significant symbol first, because the PIO player consumes bits from the
/// MSB end of each FIFO word.
struct Symbols<'o> {
    out: &'o mut [u8],
    bit_idx: usize,
}

impl<'o> Symbols<'o> {
    fn new(out: &'o mut [u8]) -> Self {
        Self { out, bit_idx: 0 }
    }

    /// Append a 2-bit symbol at the current bit position.
    #[inline(always)]
    fn put(&mut self, sym: u8) -> Option<()> {
        let slot = self.out.get_mut(self.bit_idx >> 2)?;
        *slot = (*slot << 2) | sym;
        self.bit_idx += 1;
        Some(())
    }

    /// One packet from idle J: its bits in NRZI with bit stuffing, then the
    /// SE0 of its EOP. The player follows the SE0 with one bit time of J (the
    /// end of the EOP, USB 2.0 §7.1.7.2), so the line is J after it.
    fn packet(&mut self, buffer: &[u8]) -> Option<()> {
        let mut state_j = true; // current NRZI line state
        let mut stuffing: i32 = 6;
        for &data_byte in buffer {
            for b in 0..8 {
                if data_byte & (1 << b) != 0 {
                    // '1' → no transition; emit the symbol for the current state.
                    stuffing -= 1;
                } else {
                    // '0' → transition.
                    state_j = !state_j;
                    stuffing = 6;
                }
                self.put(if state_j { SYM_J } else { SYM_K })?;

                if stuffing == 0 {
                    // Insert a stuff bit (forced transition).
                    state_j = !state_j;
                    self.put(if state_j { SYM_J } else { SYM_K })?;
                    stuffing = 6;
                }
            }
        }
        self.put(SYM_SE0)
    }

    /// `n` more bit times of idle J.
    fn idle(&mut self, n: usize) -> Option<()> {
        for _ in 0..n {
            self.put(SYM_J)?;
        }
        Some(())
    }

    /// COMP (the player releases the bus after the EOP), then idle-J until
    /// byte-aligned. Returns the number of encoded bytes.
    fn finish(mut self) -> Option<usize> {
        self.put(SYM_COMP)?;
        loop {
            self.put(SYM_J)?;
            if self.bit_idx & 0x03 == 0 {
                break;
            }
        }
        Some(self.bit_idx >> 2)
    }
}

/// Encode a raw USB packet into the 2-bit symbols consumed by the TX PIO player.
///
/// Appends the low-/full-speed EOP sequence (§7.1.7.2) as `SE0` then `COMP`
/// and pads with idle-J symbols to a byte boundary. Returns the number of
/// encoded bytes written to `out`.
///
/// `out` must have room for two encoded bits per input bit, worst-case stuffing,
/// EOP, and up to three alignment symbols. Its initial contents are irrelevant.
fn encode_tx_data(buffer: &[u8], out: &mut [u8]) -> Option<usize> {
    let mut s = Symbols::new(out);
    s.packet(buffer)?;
    s.finish()
}

/// picopadii patch (2026-11-07, the long-packet fix): the idle J between the
/// two packets of [`encode_tx_pair`], after the EOP's own bit of J.
///
/// The inter-packet delay is 1 + 4 = 5 bit times: more than the 2 that USB
/// 2.0 §7.1.18.1 asks of a host, and far below the 16 bit times after which
/// a device stops waiting for the next packet (the bus turn-around timeout,
/// §7.1.19.1). 2026-11-09: was 1 + 2 = 3, the least that a device must
/// take. A genuine Pro Controller at a failed plug-in did not answer two
/// token-and-DATA pairs (a SETUP, a status OUT) while it answered the IN
/// tokens of the same transfer: 5 bit times give its receiver more time.
pub(crate) const INTER_PACKET_IDLE_BITS: usize = 4;

/// picopadii patch (2026-11-07, the long-packet fix): the two packets of one
/// transaction (a token, then its DATA packet) in one symbol stream: the
/// first packet and its EOP, [`INTER_PACKET_IDLE_BITS`] of idle J, the second
/// packet and its EOP, then COMP.
///
/// The PIO player sends the stream with no gap of its own, so the stream
/// sets the delay between the token and the DATA packet, not the CPU. Before
/// this patch the CPU loaded the DATA packet after the token's EOP: at
/// 120 MHz that took about 15 to 18 bit times, more with each FIFO word, and
/// the device lost the DATA packet of an OUT longer than about 8 bytes.
fn encode_tx_pair(first: &[u8], second: &[u8], out: &mut [u8]) -> Option<usize> {
    let mut s = Symbols::new(out);
    s.packet(first)?;
    s.idle(INTER_PACKET_IDLE_BITS)?;
    s.packet(second)?;
    s.finish()
}

/// Repack the encoder's MSB-first symbol **bytes** into big-endian u32 **words**
/// for the TX FIFO. With `shift_out` = Left + `auto_fill` threshold 32, `out pc,
/// 2` consumes bits \[31:30\] first, so byte 0 (which holds the first 4 symbols in
/// its top bits) must sit in bits \[31:24\]: `word = b0<<24 | b1<<16 | b2<<8 | b3`.
/// The tail is padded with `0x55` (four idle-J symbols) — harmless trailing Js
/// after EOP, since COMP has already released the bus. Returns the word count.
fn repack_for_fifo(encoded: &[u8], words: &mut [u32]) -> Option<usize> {
    let n_words = encoded.len().div_ceil(4);
    if n_words > words.len() {
        return None;
    }
    for (w, slot) in words.iter_mut().enumerate().take(n_words) {
        let mut group = [0x55u8; 4]; // idle-J symbol padding (0b01 ×4) for the partial tail
        let start = w * 4;
        let avail = (encoded.len() - start).min(4);
        group[..avail].copy_from_slice(&encoded[start..start + avail]);
        *slot = u32::from_be_bytes(group);
    }
    Some(n_words)
}

/// Encode one USB packet into FIFO `words`, returning the word count.
fn encode<const N: usize>(pkt: &[u8], scratch: &mut [u8; N], words: &mut [u32]) -> Option<usize> {
    let n = encode_tx_data(pkt, scratch)?;
    repack_for_fifo(&scratch[..n], words)
}

/// FIFO-ready encoding of `[SYNC, ACK]`.
pub(crate) const ACK_PACKET: [u32; 2] = [0xdddf5d7f, 0x25555555];

/// FIFO-ready low-speed keep-alive packet.
///
/// The empty packet encodes to the EOP sequence plus idle padding; at the
/// low-speed TX clock the SE0 interval is exactly two low-speed bit times, the
/// keep-alive form required by USB 2.0 §11.8.4.1.
pub(crate) const LS_KEEPALIVE_PACKET: [u32; 1] = [0x25555555];

/// Build a FIFO-ready SOF packet for an 11-bit frame number.
///
/// SOF token format and the 11-bit frame number are defined in USB 2.0 §8.4.3.
/// SOF packets encode to 9 or 10 symbol-bytes after bit-stuffing, so they always
/// fit in exactly three FIFO words.
pub(crate) fn build_sof(frame: u16) -> [u32; 3] {
    let f = frame & 0x7ff;
    let crc5 = calc_crc5(f);
    let pkt =
        [crate::pid::USB_SYNC, crate::pid::USB_PID_SOF, (f & 0xff) as u8, (((f >> 8) & 0x07) as u8) | (crc5 << 3)];
    let mut scratch = [0u8; 12];
    let mut words = [0x55555555u32; 3];
    let n = match encode(&pkt, &mut scratch, &mut words) {
        Some(n) => n,
        None => unreachable!("SOF packet fits fixed TX buffers"),
    };
    debug_assert_eq!(n, words.len());
    words
}

/// The raw token packet `[SYNC, PID, ADDR/ENDP, ENDP/CRC5]` (USB 2.0 §8.4.1).
fn token_packet(pid: u8, addr: u8, ep: u8) -> [u8; 4] {
    let dat: u16 = (((ep & 0x0f) as u16) << 7) | (addr & 0x7f) as u16;
    let crc5 = calc_crc5(dat);
    [crate::pid::USB_SYNC, pid, (dat & 0xff) as u8, (crc5 << 3) | (((dat >> 8) & 0x1f) as u8)]
}

/// Build a FIFO-ready token packet.
///
/// `pid` is IN, OUT, or SETUP; `addr` is the 7-bit device address and `ep` the
/// 4-bit endpoint number. Token packet format is defined in USB 2.0 §8.4.1.
///
/// Token packets encode to 9 or 10 symbol-bytes after bit-stuffing, so they
/// always fit in exactly 3 FIFO words.
pub(crate) fn build_token(pid: u8, addr: u8, ep: u8) -> [u32; 3] {
    let pkt = token_packet(pid, addr, ep);
    let mut scratch = [0u8; 12];
    let mut words = [0x55555555u32; 3];
    let n = match encode(&pkt, &mut scratch, &mut words) {
        Some(n) => n,
        None => unreachable!("token packet fits fixed TX buffers"),
    };
    debug_assert_eq!(n, words.len());
    words
}

/// Build the raw `[SYNC, DATAx, payload, CRC16]` packet before line encoding.
fn build_data_packet(pid: u8, payload: &[u8], out: &mut [u8]) -> Option<usize> {
    if payload.len() > MAX_DATA_PAYLOAD_BYTES || out.len() < payload.len() + 4 {
        return None;
    }
    out[0] = crate::pid::USB_SYNC;
    out[1] = pid;
    let mut len = 2;
    for &b in payload {
        out[len] = b;
        len += 1;
    }
    let crc = calc_crc16(payload);
    out[len] = (crc & 0xff) as u8;
    out[len + 1] = (crc >> 8) as u8;
    Some(len + 2)
}

/// picopadii patch (2026-11-07, the long-packet fix): a FIFO-ready token
/// (OUT or SETUP) and its DATA0/DATA1 packet in one symbol stream
/// ([`encode_tx_pair`]), in place of a token and a separate DATA packet.
///
/// DATA packet format and CRC16 placement are defined in USB 2.0 §8.4.4 and
/// §8.3.5. `data_pid` must be `USB_PID_DATA0` or `USB_PID_DATA1`.
///
/// `packet` must be at least `payload.len() + 4` bytes. `scratch` must be large
/// enough for the encoded symbol bytes, and `words` must be large enough for the
/// FIFO words. Returns the initialized part of `words`.
#[allow(clippy::too_many_arguments, reason = "the token's fields, the DATA packet's, and three buffers")]
pub(crate) fn build_token_data<'w, const N: usize>(
    token_pid: u8,
    addr: u8,
    ep: u8,
    data_pid: u8,
    payload: &[u8],
    packet: &mut [u8],
    scratch: &mut [u8; N],
    words: &'w mut [u32],
) -> Option<&'w [u32]> {
    let token = token_packet(token_pid, addr, ep);
    let n = build_data_packet(data_pid, payload, packet)?;
    let n = encode_tx_pair(&token, &packet[..n], scratch)?;
    let n = repack_for_fifo(&scratch[..n], words)?;
    Some(&words[..n])
}
