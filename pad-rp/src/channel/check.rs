//! Pass 1 of `Apply`: each staged section decodes and validates, and
//! nothing changes yet (design §8.10).

use super::Env;
use padii_config::{
    Global, LedPresetRecord, ModelRecord, ProfileMetaRecord, ProfileRecord, SectionId, Slot, decode_section,
    resolve_model,
};
use padii_proto::error::{Code, Error};
use padii_proto::msg::SectionRef;

/// Pass 1 of `Apply` for one staged section.
pub(super) fn check(section: SectionRef, bytes: &[u8], env: &Env, has: &impl Fn(u8) -> bool) -> Result<(), Error> {
    let codec = |e: padii_config::CodecError| Error::from_codec(&e);
    let cfgerr = |e: padii_config::ConfigError| Error::from_config(&e);
    match section {
        SectionRef::Global => {
            let g: Global = decode_section::<padii_config::GlobalRecord>(bytes)
                .map_err(codec)?
                .resolve(env.model)
                .map_err(cfgerr)?;
            g.check_presets(has).map_err(cfgerr)
        }
        SectionRef::ProfileMeta(n) => {
            decode_section::<ProfileMetaRecord>(bytes).map_err(codec)?.resolve(n).map_err(cfgerr).map(|_| ())
        }
        SectionRef::Profile(n) => {
            let p = decode_section::<ProfileRecord>(bytes).map_err(codec)?;
            let p = p.resolve(Slot::Stored(n), env.model).map_err(cfgerr)?;
            p.check_presets(SectionId::Profile(n), has).map_err(cfgerr)?;
            // A rumble code this build does not know is refused on a write
            // (2026-10-29); a stored one plays Blink.
            p.check_codes(SectionId::Profile(n)).map_err(cfgerr)
        }
        SectionRef::GameSlot => {
            let p = decode_section::<ProfileRecord>(bytes).map_err(codec)?;
            let p = p.resolve(Slot::Game, env.model).map_err(cfgerr)?;
            p.check_presets(SectionId::GameSlot, has).map_err(cfgerr)?;
            p.check_codes(SectionId::GameSlot).map_err(cfgerr)
        }
        SectionRef::LedPreset(n) => {
            decode_section::<LedPresetRecord>(bytes).map_err(codec)?.resolve(n, env.model).map_err(cfgerr).map(|_| ())
        }
        SectionRef::ModelId => {
            let m = decode_section::<ModelRecord>(bytes).map_err(codec)?;
            resolve_model(&m, env.board).map_err(cfgerr).map(|_| ())
        }
        SectionRef::Model => Err(Error::with_text(Code::BadSection)),
        // `Service::check_macros` checks them (`macros.rs`).
        SectionRef::Macros(_) | SectionRef::GameMacros => Ok(()),
        // `Service::check_variants` checks them (`variants.rs`).
        SectionRef::Variant(_) => Ok(()),
        // `Service::check_images` checks them (`images.rs`).
        SectionRef::Labels(_)
        | SectionRef::GameLabels
        | SectionRef::Screen(_)
        | SectionRef::GameScreen
        | SectionRef::Splash(_)
        | SectionRef::GameSplash => Ok(()),
    }
}
