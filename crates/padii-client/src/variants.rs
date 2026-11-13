//! The variants (2026-11-11, configuration §7.1.2): named lists of up to
//! 16 macros in the pad's variants area, by ID (0–255). The pad needs
//! `Cap::Variants`.
//!
//! A variant is not a config section. `Apply` writes it to the flash at
//! once: no `Save`, and `Revert` does not undo it. An empty section
//! deletes it. A profile names its variants in its `variants` list; the
//! first one is its default. `SelectVariant` picks the running
//! profile's variant in RAM until a switch, a new game slot, `Revert` or
//! a plug-in.
//!
//! A config backup of format 4 holds the variants (`backup.rs`), and its
//! restore writes them (`restore.rs`).

use crate::client::{Client, PadInfo, done_of, unexpected};
use crate::error::ClientError;
use crate::transport::Ep0;
use padii_proto::envelope::id;
use padii_proto::msg::{Cap, Done, SectionRef};
use padii_proto::session::Seq;
use padii_proto::{
    Incoming, ListVariants, Reply, Request, SelectVariant, VariantEntry, VariantList, decode_reply_frame,
};

impl<T: Ep0> Client<T> {
    fn need_variants(info: &PadInfo) -> Result<(), ClientError> {
        if info.has(Cap::Variants) { Ok(()) } else { Err(ClientError::NoCap(Cap::Variants)) }
    }

    /// `ListVariants { first }`: at most 32 variants from ID `first` on,
    /// with `next` for the rest and the area's use.
    pub fn list_variants(&mut self, info: &PadInfo, seq: &mut Seq, first: u8) -> Result<VariantList, ClientError> {
        Self::need_variants(info)?;
        let f = self.call(info.token, seq, &Request::ListVariants(ListVariants { first }))?;
        match decode_reply_frame(&f) {
            Ok(Incoming::Reply(_, Reply::ListVariants(l))) => Ok(l),
            other => Err(unexpected("ListVariants", &other)),
        }
    }

    /// Every variant on the pad: `ListVariants` until `next` is `None`.
    pub fn all_variants(&mut self, info: &PadInfo, seq: &mut Seq) -> Result<Vec<VariantEntry>, ClientError> {
        let mut out = Vec::new();
        let mut first = 0;
        loop {
            let l = self.list_variants(info, seq, first)?;
            out.extend(l.entries.iter().copied());
            match l.next {
                Some(n) if n > first => first = n,
                Some(_) | None => return Ok(out),
            }
        }
    }

    /// The bytes of the variant `id` (a padii-config `VariantRecord`);
    /// empty: no such variant.
    pub fn get_variant(&mut self, info: &PadInfo, seq: &mut Seq, id: u8) -> Result<Vec<u8>, ClientError> {
        Self::need_variants(info)?;
        Ok(self.get_section(info, seq, SectionRef::Variant(id))?.bytes)
    }

    /// Writes variants in one transaction, to the flash at once (an empty
    /// one deletes the variant). The pad checks each one first, and writes
    /// none when one fails. `expect_config_gen`: as [`Client::write`].
    pub fn put_variants(
        &mut self,
        info: &PadInfo,
        seq: &mut Seq,
        expect_config_gen: u32,
        variants: &[(u8, &[u8])],
    ) -> Result<Done, ClientError> {
        Self::need_variants(info)?;
        let sections: Vec<(SectionRef, &[u8])> = variants.iter().map(|(n, b)| (SectionRef::Variant(*n), *b)).collect();
        self.write(info, seq, expect_config_gen, &sections)
    }

    /// Deletes the variant `id` (no error when there is none).
    pub fn delete_variant(
        &mut self,
        info: &PadInfo,
        seq: &mut Seq,
        expect_config_gen: u32,
        id: u8,
    ) -> Result<Done, ClientError> {
        self.put_variants(info, seq, expect_config_gen, &[(id, &[])])
    }

    /// `SelectVariant { id }`: the running profile's variant, in RAM.
    /// `id` must be in the profile's `variants` list (else `200`);
    /// `None`: no variant.
    pub fn select_variant(&mut self, info: &PadInfo, seq: &mut Seq, id: Option<u8>) -> Result<Done, ClientError> {
        Self::need_variants(info)?;
        let f = self.call(info.token, seq, &Request::SelectVariant(SelectVariant { id }))?;
        done_of(&f, id::SELECT_VARIANT)
    }
}
