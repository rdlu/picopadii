//! The `Hello` reply: what this build and this pad can do.

use super::*;

/// What `Hello` says about this build and this pad.
#[derive(Clone, Copy)]
pub struct HelloInfo<'a> {
    pub build_id: &'a str,
    pub board_uid: [u8; 8],
}

/// The capabilities of this build in `env`'s identity.
pub fn capabilities(env: &Env) -> CapSet {
    let mut c = CapSet::new();
    for cap in [
        Cap::Ep0,
        Cap::Reads,
        Cap::Transactions,
        Cap::Slots,
        Cap::GameSlot,
        Cap::SetMode,
        Cap::Restart,
        Cap::RestartBootsel,
        Cap::FactoryReset,
        Cap::ModelData,
        Cap::LedPresets,
        Cap::Choices,
    ] {
        c = c.with_cap(cap);
    }
    if env.vendor {
        c = c.with_cap(Cap::VendorInterface).with_cap(Cap::EventPush);
    }
    c
}

/// The `Hello` reply message (`[1, {…}]`) with nonce `0xFFFF` and token
/// `0xFFFF_FFFF`, for [`crate::front::Front::publish_hello`].
pub fn hello_message(env: &Env, info: &HelloInfo<'_>, out: &mut [u8]) -> Option<usize> {
    let mut modes = List::new();
    for m in Mode::ALL {
        let _ = modes.push(config::input_mode_of(m));
    }
    let r = HelloReply {
        magic: pad_proto::HELLO_MAGIC,
        major: pad_proto::MAJOR,
        minor: pad_proto::MINOR,
        nonce: 0xFFFF,
        token: 0xFFFF_FFFF,
        capabilities: capabilities(env),
        build_id: info.build_id,
        board_uid: info.board_uid,
        board: env.board.id,
        board_name: env.board.name,
        model_id: env.model.id,
        model_hash: pad_proto::model_hash(env.board, env.model),
        key_count: env.model.keys.len() as u8,
        modes,
        slot_count: MAX_PROFILES as u8,
        name_len: pad_config::NAME_LEN as u8,
        staging_len: STAGING_LEN as u16,
        led_preset_count: MAX_LED_PRESETS as u8,
        unsaved_sections: Some(super::OVERLAY as u8),
        staged_sections: Some(super::STAGED_SECTIONS as u8),
    };
    Reply::Hello(r).encode(out).ok()
}
