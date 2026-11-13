//! The game slot (the section `[3]`, a `ProfileRecord` in RAM only) for
//! `padctl game`: a minimal tool for the hardware round "the game slot
//! through a mode restart" (docs/m3-rounds.md). gamepadii is the real
//! client: a game launcher puts the game slot at each game start.
//!
//! - `game put profile N`: slot `N`'s record (`GetSection`) becomes the
//!   game slot, in one transaction.
//! - `game put FILE`: the file's bytes (the CBOR of a `ProfileRecord`)
//!   become the game slot.
//! - `game get`: the game slot's fields, or "not set".
//! - `game clear`: `ClearGameSlot`.
//!
//! The game slot is never saved: `Save` does not write it. A profile
//! switch, `Revert`, a change from the pad's keys, BOOTSEL or a plug-out
//! clears it; a restart in another mode keeps it (2026-10-29).

use crate::global::{explain, model_of};
use crate::profile;
use padii_boards::{Board, Model};
use padii_client::{Client, Ep0, PadInfo, done_of};
use padii_proto::Request;
use padii_proto::msg::{Cap, ClearGameSlot, SectionRef};
use padii_proto::padii_config::{ProfileRecord, Slot};
use padii_proto::session::Seq;

/// Where the game slot comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// A profile slot of the pad, 0-based.
    Profile(u8),
    /// A file with the CBOR of a `ProfileRecord`.
    File(std::path::PathBuf),
}

/// `put profile N` or `put FILE`.
pub fn source(words: &[&str]) -> Result<Source, String> {
    match words {
        ["profile", n] => Ok(Source::Profile(profile::slot(n)?)),
        [file] => Ok(Source::File(file.into())),
        _ => Err("game put: give `profile N` or a file with a ProfileRecord's CBOR".into()),
    }
}

/// padii-config's validation as the pad's `Apply` does it for the game
/// slot (the LED preset slots aside: `Apply` checks those).
pub fn validate(rec: &ProfileRecord, board: &Board, model: &Model) -> Result<(), String> {
    rec.resolve(Slot::Game, model).map(|_| ()).map_err(|e| format!("{}", e.named(board)))
}

fn need_cap(info: &PadInfo) -> Result<(), String> {
    if info.has(Cap::GameSlot) { Ok(()) } else { Err("the pad has no game slot (no GameSlot capability)".into()) }
}

/// The game slot's record and the `config_gen` it was read at; `None`
/// when it is not set.
pub fn read<T: Ep0>(c: &mut Client<T>, info: &PadInfo, seq: &mut Seq) -> Result<(Option<ProfileRecord>, u32), String> {
    need_cap(info)?;
    let s =
        c.get_section(info, seq, SectionRef::GameSlot).map_err(|e| format!("GetSection(GameSlot): {}", explain(&e)))?;
    if s.bytes.is_empty() {
        return Ok((None, s.config_gen));
    }
    Ok((Some(profile::decode(&s.bytes)?), s.config_gen))
}

/// `game put`: reads the source, validates it, writes it in one
/// transaction, and reads the game slot back. Nothing is sent when the
/// source does not decode or validate.
pub fn put<T: Ep0>(
    c: &mut Client<T>,
    info: &PadInfo,
    seq: &mut Seq,
    src: &Source,
    log: &mut dyn FnMut(String),
) -> Result<ProfileRecord, String> {
    need_cap(info)?;
    let (board, model) = model_of(&info.board, &info.model_id)?;
    let rec = match src {
        Source::Profile(n) => {
            let (rec, _) = profile::read(c, info, seq, *n)?;
            rec.ok_or_else(|| format!("slot {n} holds no profile (profile {} on the screen): nothing sent", n + 1))?
        }
        Source::File(path) => {
            let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            profile::decode(&bytes)?
        }
    };
    validate(&rec, board, model).map_err(|e| format!("not sent: {e}"))?;
    let bytes = profile::encode(&rec)?;
    let (_, config_gen) = read(c, info, seq)?;
    let done = c
        .write(info, seq, config_gen, &[(SectionRef::GameSlot, &bytes)])
        .map_err(|e| format!("the write (Begin, Put, Apply): {}", explain(&e)))?;
    let hash = done.game_hash.map_or("?".into(), |h| format!("{h:08x}"));
    log(format!("applied ({} bytes, game hash {hash}): the game slot runs, RAM only", bytes.len()));
    let (back, _) = read(c, info, seq)?;
    back.ok_or_else(|| "the game slot reads empty after the write".into())
}

/// `game clear`: `ClearGameSlot`. The active profile runs again.
pub fn clear<T: Ep0>(c: &mut Client<T>, info: &PadInfo, seq: &mut Seq) -> Result<(), String> {
    need_cap(info)?;
    let f = c
        .call(info.token, seq, &Request::ClearGameSlot(ClearGameSlot {}))
        .map_err(|e| format!("ClearGameSlot: {}", explain(&e)))?;
    done_of(&f, padii_proto::envelope::id::CLEAR_GAME_SLOT).map_err(|e| format!("ClearGameSlot: {}", explain(&e)))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sources() {
        assert_eq!(source(&["profile", "3"]), Ok(Source::Profile(3)));
        assert_eq!(source(&["game.cbor"]), Ok(Source::File("game.cbor".into())));
        assert!(source(&["profile", "16"]).is_err());
        assert!(source(&["profile"]).is_ok_and(|s| s == Source::File("profile".into())));
        assert!(source(&[]).is_err());
    }
}
