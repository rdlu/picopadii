//! The `Hello` reply: what this build and this pad can do.

use super::*;

/// What `Hello` says about this build and this pad.
#[derive(Clone, Copy)]
pub struct HelloInfo<'a> {
    pub build_id: &'a str,
    pub board_uid: [u8; 8],
}

/// The `Hello` reply in the front, kept up to date with the pad's name
/// (2026-11-02): [`HelloName::publish`] encodes it again when the global
/// `name` is not the one of the published reply. So a rename (`Apply`,
/// `Revert`, a factory reset) shows in the next `Hello`, with no
/// restart. The other fields do not change in a boot.
#[derive(Default)]
pub struct HelloName {
    /// The set name of the published reply; `None`: nothing published.
    published: Option<heapless::String<{ padii_config::PAD_NAME_LEN }>>,
}

impl HelloName {
    pub const fn new() -> Self {
        Self { published: None }
    }

    /// Publishes the `Hello` reply if the pad's name changed since the
    /// last one (or at the first call). True when it published.
    pub fn publish<L: FrontLock>(&mut self, front: &L, env: &Env, info: &HelloInfo<'_>, cfg: &Config) -> bool {
        if self.published.as_ref() == Some(&cfg.global.name) {
            return false;
        }
        let name = padii_config::effective_name(&cfg.global.name, env.model, &info.board_uid);
        let mut b = [0u8; MAX_FRAME_LEN];
        let Some(n) = hello_message(env, info, &name, &mut b) else { return false };
        if !front.with(|f| f.publish_hello(&b[..n])) {
            return false;
        }
        self.published = Some(cfg.global.name.clone());
        true
    }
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
        // The game screen's sections (2026-11-06).
        Cap::GameScreen,
        // The macros' sections (2026-11-10).
        Cap::Macros,
        // The capture log (2026-11-11): every build has it, and its arm
        // marker.
        Cap::Capture,
        Cap::CaptureArm,
        // The variants (2026-11-11).
        Cap::Variants,
        // The key map overlay of a variant (2026-11-24).
        Cap::VariantLayouts,
    ] {
        c = c.with_cap(cap);
    }
    if env.vendor {
        c = c.with_cap(Cap::VendorInterface).with_cap(Cap::EventPush);
    }
    // The secrets (2026-11-04): in every mode, so the user can load the
    // key material in any mode; the signer runs in XInput only.
    #[cfg(feature = "xsm3")]
    {
        c = c.with_cap(Cap::Secrets);
    }
    // The host port (2026-11-06): a build with the `host-port` feature.
    #[cfg(feature = "host-port")]
    {
        c = c
            .with_cap(Cap::HostPort)
            .with_cap(Cap::HostSend)
            .with_cap(Cap::HostControl)
            .with_cap(Cap::HostSwitch)
            .with_cap(Cap::RelayDelay);
    }
    c
}

/// The `Hello` reply message (`[1, {…}]`) with nonce `0xFFFF` and token
/// `0xFFFF_FFFF`, for [`crate::front::Front::publish_hello`].
/// `name` is the pad's effective name (`padii_config::effective_name`).
pub fn hello_message(env: &Env, info: &HelloInfo<'_>, name: &str, out: &mut [u8]) -> Option<usize> {
    let mut modes = List::new();
    for m in Mode::ALL {
        let _ = modes.push(config::input_mode_of(m));
    }
    let r = HelloReply {
        magic: padii_proto::HELLO_MAGIC,
        major: padii_proto::MAJOR,
        minor: padii_proto::MINOR,
        nonce: 0xFFFF,
        token: 0xFFFF_FFFF,
        capabilities: capabilities(env),
        build_id: info.build_id,
        board_uid: info.board_uid,
        board: env.board.id,
        board_name: env.board.name,
        model_id: env.model.id,
        model_hash: padii_proto::model_hash(env.board, env.model),
        key_count: env.model.keys.len() as u8,
        modes,
        slot_count: MAX_PROFILES as u8,
        name_len: padii_config::PROFILE_NAME_LEN as u8,
        staging_len: STAGING_LEN as u16,
        led_preset_count: MAX_LED_PRESETS as u8,
        unsaved_sections: Some(super::OVERLAY as u8),
        staged_sections: Some(super::STAGED_SECTIONS as u8),
        name: Some(name),
        // The name limits (2026-11-11): each one fits a u8.
        profile_name: Some(NameLimit {
            chars: padii_config::PROFILE_NAME_CHARS as u8,
            bytes: padii_config::PROFILE_NAME_LEN as u8,
        }),
        variant_name: Some(NameLimit {
            chars: padii_config::VARIANT_NAME_CHARS as u8,
            bytes: padii_config::VARIANT_NAME_LEN as u8,
        }),
        macro_name_len: Some(padii_config::MACRO_NAME_LEN as u8),
        variant_short_len: Some(padii_config::VARIANT_SHORT_LEN as u8),
    };
    Reply::Hello(r).encode(out).ok()
}
