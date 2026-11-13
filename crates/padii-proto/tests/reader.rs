//! A host joins the parts of a section (`SectionReader`).

mod common;

use common::*;
use padii_proto::*;

/// The parts of `bytes` as the pad sends them, with `config_gen`.
fn parts(section: SectionRef, bytes: &[u8], config_gen: u32) -> Vec<SectionData<'_>> {
    let crc = crc32(bytes);
    let total = bytes.len() as u16;
    if bytes.is_empty() {
        return vec![SectionData { section, offset: 0, total, bytes, crc, config_gen }];
    }
    bytes
        .chunks(CHUNK_LEN)
        .enumerate()
        .map(|(i, b)| SectionData { section, offset: (i * CHUNK_LEN) as u16, total, bytes: b, crc, config_gen })
        .collect()
}

#[test]
fn the_model_data_joins_from_two_parts() {
    let model = model_data_bytes();
    let mut buf = [0u8; model::MAX_MODEL_DATA_LEN];
    let mut r = SectionReader::new(SectionRef::Model, &mut buf);
    let p = parts(SectionRef::Model, &model, 42);
    assert_eq!(p.len(), 2);
    for d in &p {
        assert_eq!(r.next(), Some(GetSection { section: SectionRef::Model, offset: d.offset }));
        r.push(d).unwrap();
    }
    assert_eq!(r.next(), None);
    assert_eq!(r.bytes(), Some(&model[..]));
    assert_eq!((r.config_gen(), r.crc()), (Some(42), Some(crc32(&model))));
}

#[test]
fn an_empty_slot_is_whole_at_once() {
    let mut buf = [0u8; 16];
    let mut r = SectionReader::new(SectionRef::LedPreset(9), &mut buf);
    assert_eq!(r.push(&parts(SectionRef::LedPreset(9), &[], 7)[0]), Ok(true));
    assert_eq!(r.bytes(), Some(&[][..]));
}

#[test]
fn a_change_between_parts_starts_over() {
    let model = model_data_bytes();
    let mut buf = [0u8; model::MAX_MODEL_DATA_LEN];
    let mut r = SectionReader::new(SectionRef::Model, &mut buf);
    let p = parts(SectionRef::Model, &model, 42);
    r.push(&p[0]).unwrap();
    // config_gen moved on between the two parts.
    let later = SectionData { config_gen: 43, ..p[1] };
    assert_eq!(r.push(&later), Err(ReadError::Changed));
    assert_eq!(r.next().unwrap().offset, 0);
    // Another total or CRC: the same.
    r.push(&p[0]).unwrap();
    assert_eq!(r.push(&SectionData { crc: 1, ..p[1] }), Err(ReadError::Changed));
    r.push(&p[0]).unwrap();
    assert_eq!(r.push(&SectionData { total: p[1].total + 1, ..p[1] }), Err(ReadError::Changed));
}

#[test]
fn bad_parts_are_refused() {
    let model = model_data_bytes();
    let p = parts(SectionRef::Model, &model, 1);
    let mut buf = [0u8; model::MAX_MODEL_DATA_LEN];
    let mut r = SectionReader::new(SectionRef::Model, &mut buf);
    assert_eq!(r.push(&p[1]), Err(ReadError::BadOffset));
    assert_eq!(r.push(&SectionData { section: SectionRef::Global, ..p[0] }), Err(ReadError::OtherSection));
    // Bytes that do not match the CRC.
    let mut bad = model.clone();
    bad[500] ^= 1;
    let q = parts(SectionRef::Model, &bad, 1);
    r.push(&SectionData { crc: p[0].crc, ..q[0] }).unwrap();
    assert_eq!(r.push(&SectionData { crc: p[1].crc, ..q[1] }), Err(ReadError::BadCrc));
    assert_eq!(r.bytes(), None);
    // An empty part before the end.
    r.push(&p[0]).unwrap();
    assert_eq!(r.push(&SectionData { bytes: &[], ..p[1] }), Err(ReadError::Empty));
    // A section larger than the buffer.
    let mut small = [0u8; 100];
    let mut r = SectionReader::new(SectionRef::Model, &mut small);
    assert_eq!(r.push(&p[0]), Err(ReadError::TooLong));
    // A done reader takes no more.
    let mut buf = [0u8; model::MAX_MODEL_DATA_LEN];
    let mut r = SectionReader::new(SectionRef::Model, &mut buf);
    for d in &p {
        r.push(d).unwrap();
    }
    assert_eq!(r.push(&p[1]), Err(ReadError::BadOffset));
}
