//! The macros' sections (2026-11-10): `macros[n]` of a slot
//! (`SectionRef::Macros(n)`) and of the game slot
//! (`SectionRef::GameMacros`). The pad needs `Cap::Macros`.
//!
//! A slot's macros are a config section: a write is unsaved until a
//! `Save`, and a `Revert` drops it. The slot must hold a profile after
//! the `Apply` (else `212`). The game slot's macros stay in the pad's RAM
//! until the game slot is cleared or gets a new profile.
//!
//! A config backup of format 3 holds the stored slots' macros, and a
//! restore of it writes them (`restore.rs`). A file of format 1 or 2
//! holds none: a restore of it leaves the pad's macros as they are. The
//! game slot's macros are never in a backup.

use crate::client::{Client, PadInfo};
use crate::error::ClientError;
use crate::transport::Ep0;
use padii_proto::msg::{Cap, Done, SectionRef};
use padii_proto::session::Seq;

impl<T: Ep0> Client<T> {
    /// The bytes of a macros section; empty: no macros.
    pub fn get_macros(&mut self, info: &PadInfo, seq: &mut Seq, section: SectionRef) -> Result<Vec<u8>, ClientError> {
        if !info.has(Cap::Macros) {
            return Err(ClientError::NoCap(Cap::Macros));
        }
        Ok(self.get_section(info, seq, section)?.bytes)
    }

    /// Writes macros sections in one transaction (an empty one removes the
    /// macros). With them, the transaction can hold the slot's profile.
    pub fn put_macros(
        &mut self,
        info: &PadInfo,
        seq: &mut Seq,
        sections: &[(SectionRef, &[u8])],
    ) -> Result<Done, ClientError> {
        if !info.has(Cap::Macros) {
            return Err(ClientError::NoCap(Cap::Macros));
        }
        let config_gen = self.status()?.config_gen;
        self.write(info, seq, config_gen, sections)
    }
}
