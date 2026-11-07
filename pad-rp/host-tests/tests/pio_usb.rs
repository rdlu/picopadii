//! The host port driver's packet encoder (the vendored rp-pio-usb-host,
//! §10.3.1 "The long packets"): the FIFO words through a model of its TX
//! PIO program (`src/tx_pio.rs`) give the line, bit time by bit time. A
//! decoder of the line (NRZI, bit stuffing, CRC; USB 2.0 §7.1.8, §7.1.9,
//! §8.3.5) reads the packets back.
//!
//! The expected CRC bytes come from the USB CRC paper and from captures,
//! not from the encoder: the standard `GET_DESCRIPTOR` SETUP data
//! `80 06 00 01 00 00 40 00` has the CRC16 bytes `DD 94`, and the one with
//! `wLength` 18 has `E0 F4` (USB analyser captures). The CRC paper's token
//! examples: address 15h, endpoint Eh gives the CRC5 bits `10111` as sent;
//! address 3Ah, endpoint Ah gives `11100`.

use pad_rp_host_tests::pio_usb::{
    ACK, INTER_PACKET_IDLE_BITS, USB_PID_ACK, USB_PID_DATA0, USB_PID_DATA1, USB_PID_IN, USB_PID_OUT, USB_PID_SETUP,
    USB_PID_SOF, USB_SYNC, crc5, crc16, sof, token, token_data,
};

/// The level on D+/D- for one bit time.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Line {
    J,
    K,
    Se0,
    /// Released: the PIO drives nothing (the device's pull-up gives J).
    Free,
}

/// The TX program (`tx_pio.rs`), 4 SM cycles for each bit time: from the
/// start instruction (`jmp 4`) until the FIFO is empty. Each FIFO word
/// gives 16 symbols, the most significant first (`out pc, 2`, shift left).
/// Returns the line for each SM cycle.
fn play(words: &[u32]) -> Vec<Line> {
    let mut symbols = words.iter().flat_map(|w| (0..16).rev().map(move |i| (w >> (2 * i)) & 3));
    let mut cycles = Vec::new();
    let mut driven = false;
    let out = |cycles: &mut Vec<Line>, driven: bool, side: Line, n: usize| {
        for _ in 0..n {
            cycles.push(if driven { side } else { Line::Free });
        }
    };
    let mut pc = 4u32;
    loop {
        match pc {
            // irq 0, side SE0 [7]: the EOP.
            0 => {
                out(&mut cycles, driven, Line::Se0, 8);
                pc = 1;
            }
            // out pc, 2, side J [3].
            1 => {
                out(&mut cycles, driven, Line::J, 4);
                let Some(s) = symbols.next() else { break };
                pc = s;
            }
            // set pindirs 0, side J [3]: COMP, the bus is released.
            2 => {
                driven = false;
                out(&mut cycles, driven, Line::J, 4);
                pc = 3;
            }
            // out pc, 2, side K [3].
            3 => {
                out(&mut cycles, driven, Line::K, 4);
                let Some(s) = symbols.next() else { break };
                pc = s;
            }
            // start: set pindirs 0b11, side J; then the wrap to 1.
            4 => {
                driven = true;
                out(&mut cycles, driven, Line::J, 1);
                pc = 1;
            }
            _ => unreachable!(),
        }
    }
    cycles
}

/// One packet as the line carried it.
#[derive(Debug)]
struct Packet {
    /// The bytes after NRZI and bit stuffing: SYNC, PID, ...
    bytes: Vec<u8>,
    /// The bit times of SE0 at its end.
    se0_bits: usize,
    /// The bit times of J after the SE0, before the next packet or the
    /// release.
    j_after: usize,
}

/// The packets on the line: NRZI from J, a stuff bit dropped after six
/// ones, LSB first, each packet up to its SE0.
fn decode(cycles: &[Line]) -> (Vec<Packet>, Vec<Line>) {
    // The start instruction's cycle, then whole bit times.
    let bits: Vec<Line> = cycles[1..].chunks(4).map(|c| c[0]).collect();
    for c in cycles[1..].chunks(4) {
        assert!(c.iter().all(|&l| l == c[0]), "a level changed inside a bit time: {c:?}");
    }
    let mut packets = Vec::new();
    let mut i = 0;
    while i < bits.len() {
        if bits[i] != Line::K {
            assert!(matches!(bits[i], Line::J | Line::Free), "bit {i}: {:?} outside a packet", bits[i]);
            i += 1;
            continue;
        }
        let (mut prev, mut ones, mut acc, mut n) = (Line::J, 0, 0u8, 0);
        let mut bytes = Vec::new();
        while bits[i] != Line::Se0 {
            let l = bits[i];
            assert!(matches!(l, Line::J | Line::K), "bit {i}: {l:?} inside a packet");
            let bit = u8::from(l == prev);
            prev = l;
            i += 1;
            if ones == 6 {
                assert_eq!(bit, 0, "bit {i}: no stuff bit after six ones");
                ones = 0;
                continue;
            }
            ones = if bit == 1 { ones + 1 } else { 0 };
            acc |= bit << n;
            n += 1;
            if n == 8 {
                bytes.push(acc);
                (acc, n) = (0, 0);
            }
        }
        assert_eq!(n, 0, "a packet ended inside a byte");
        let se0 = bits[i..].iter().take_while(|&&l| l == Line::Se0).count();
        i += se0;
        let j = bits[i..].iter().take_while(|&&l| l == Line::J).count();
        i += j;
        packets.push(Packet { bytes, se0_bits: se0, j_after: j });
    }
    (packets, bits)
}

/// The CRC16 of `data` and its two bytes on the wire are correct: the
/// residue of USB 2.0 §8.3.5 (the CRC over data and CRC, reflected: B001).
fn crc16_good(data_and_crc: &[u8]) -> bool {
    let mut c: u16 = 0xffff;
    for &b in data_and_crc {
        c ^= u16::from(b);
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xA001 } else { c >> 1 };
        }
    }
    c == 0xB001
}

#[test]
fn the_crcs_against_captures_and_the_crc_paper() {
    assert_eq!(crc16(&[0x80, 0x06, 0x00, 0x01, 0x00, 0x00, 0x40, 0x00]).to_le_bytes(), [0xDD, 0x94]);
    assert_eq!(crc16(&[0x80, 0x06, 0x00, 0x01, 0x00, 0x00, 0x12, 0x00]).to_le_bytes(), [0xE0, 0xF4]);
    // The 5 bits as sent, LSB first: 15h/Eh → 1 0 1 1 1, 3Ah/Ah → 1 1 1 0 0.
    let sent = |c: u8| (0..5).map(|i| (c >> i) & 1).collect::<Vec<_>>();
    assert_eq!(sent(crc5(0x15 | (0xE << 7))), [1, 0, 1, 1, 1]);
    assert_eq!(sent(crc5(0x3A | (0xA << 7))), [1, 1, 1, 0, 0]);
}

/// The fixed ACK words are the ACK handshake with its EOP.
#[test]
fn the_ack_packet() {
    let (p, bits) = decode(&play(&ACK));
    assert_eq!(p.len(), 1);
    assert_eq!(p[0].bytes, [USB_SYNC, USB_PID_ACK]);
    assert_eq!((p[0].se0_bits, p[0].j_after), (2, 1));
    assert_eq!(*bits.last().unwrap(), Line::Free);
}

/// A token alone: SYNC, PID, the 11 bits, CRC5, then the EOP (2 bit
/// times of SE0, 1 of J) and the release.
#[test]
fn a_token_alone() {
    for (pid, addr, ep) in [(USB_PID_IN, 1, 1), (USB_PID_IN, 0x15, 0xE), (USB_PID_OUT, 0x7F, 0xF), (USB_PID_IN, 0, 0)] {
        let (p, bits) = decode(&play(&token(pid, addr, ep)));
        assert_eq!(p.len(), 1);
        let dat = u16::from(addr) | (u16::from(ep) << 7);
        let b = &p[0].bytes;
        assert_eq!(b[..2], [USB_SYNC, pid]);
        assert_eq!(u16::from(b[2]) | (u16::from(b[3] & 0x07) << 8), dat);
        assert_eq!(b[3] >> 3, crc5(dat));
        assert_eq!((p[0].se0_bits, p[0].j_after), (2, 1));
        assert_eq!(*bits.last().unwrap(), Line::Free);
    }
    let (p, _) = decode(&play(&sof(0x710)));
    assert_eq!(p[0].bytes[..2], [USB_SYNC, USB_PID_SOF]);
}

/// The fix: a token and its DATA packet in one stream, for every length
/// from 0 to 64 bytes and payloads with no stuff bits, many stuff bits and
/// the Switch Pro's `80 02` padded with zeros. The DATA packet follows the
/// token's EOP after exactly 1 + INTER_PACKET_IDLE_BITS bit times of J:
/// at least 2 (USB 2.0 §7.1.18.1), and far below the 16 to 18 bit times
/// after which a device stops waiting for it (§7.1.19.1). The bus is
/// released only after the DATA packet's EOP.
#[test]
fn a_token_and_its_data_packet_in_one_stream() {
    let gap = 1 + INTER_PACKET_IDLE_BITS;
    assert!((2..=6).contains(&gap));
    let fill: [fn(usize) -> u8; 4] = [|_| 0x00, |_| 0xFF, |i| (i * 37 + 11) as u8, |i| [0x80, 0x02][i.min(2) % 2]];
    for len in 0..=64 {
        for f in fill {
            let payload: Vec<u8> = (0..len).map(f).collect();
            for (tpid, dpid) in
                [(USB_PID_OUT, USB_PID_DATA0), (USB_PID_OUT, USB_PID_DATA1), (USB_PID_SETUP, USB_PID_DATA0)]
            {
                let (words, n) = token_data(tpid, 3, 2, dpid, &payload).expect("64 bytes fit");
                let (p, bits) = decode(&play(&words[..n]));
                assert_eq!(p.len(), 2, "{len}");
                let (t, d) = (&p[0], &p[1]);
                let dat: u16 = 3 | (2 << 7);
                assert_eq!(t.bytes, [USB_SYNC, tpid, dat.to_le_bytes()[0], (crc5(dat) << 3) | dat.to_le_bytes()[1]]);
                assert_eq!((t.se0_bits, t.j_after), (2, gap), "{len}: the gap");
                assert_eq!(d.bytes[..2], [USB_SYNC, dpid]);
                assert_eq!(d.bytes[2..2 + len], payload[..], "{len}");
                assert_eq!(d.bytes.len(), len + 4);
                assert!(crc16_good(&d.bytes[2..]), "{len}: CRC16");
                assert_eq!((d.se0_bits, d.j_after), (2, 1), "{len}");
                // No release before the DATA packet's EOP.
                let first_free = bits.iter().position(|&l| l == Line::Free).unwrap();
                let last_se0 = bits.iter().rposition(|&l| l == Line::Se0).unwrap();
                assert!(first_free > last_se0, "{len}: released inside the transaction");
            }
        }
    }
}

/// The longest stream: a token and 64 bytes of ones (the most stuff
/// bits) fit the word buffer, and last at most about 57 µs at full speed:
/// below the driver's wait limit (150 µs) and the frame guard (100 µs).
#[test]
fn the_longest_stream() {
    let (words, n) = token_data(USB_PID_OUT, 127, 15, USB_PID_DATA1, &[0xFF; 64]).expect("fits");
    let bits = (play(&words[..n]).len() - 1) / 4;
    let us = bits as f64 / 12.0;
    assert!(us < 60.0, "{bits} bit times, {us} µs");
    // The CPU fills the FIFO (8 words) while the PIO sends: the longest
    // stream needs more than the FIFO holds.
    assert!(n > 8 && n <= 44, "{n} words");
    assert!(token_data(USB_PID_OUT, 1, 1, USB_PID_DATA0, &[0; 65]).is_none());
}
