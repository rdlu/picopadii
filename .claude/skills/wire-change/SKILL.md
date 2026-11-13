---
name: wire-change
description: Checklist for a change that gamepadii can see - a config field, a code, an identity, or a fixture in a shared crate. Use when a change touches padii-proto, padii-config, padii-boards or padii-core's wire data, padii-client's API, padii-screen's or padii-lights' public API, or a USB identity.
---

# A wire change

gamepadii uses padii-proto, padii-config, padii-boards, padii-core, padii-client,
padii-screen and padii-lights as a git dependency fixed to a commit.
Everything it reads must agree. A change to a public type of padii-screen
or padii-lights (a new field in a struct literal) breaks its build: tell
it what changed.

**A new config field:**
- the schema and its default in `padii-config` (sparse: not written at
  its default);
- the CDDL;
- `known_fields` in `crates/padii-proto/src/ignored.rs` (otherwise the pad
  reports the field as ignored on a write);
- padctl's `get`/`set global` and its README;
- a golden fixture and a test; re-bless the fixtures that change, and
  say which;
- update `crates/padii-config/FIELDS.md` (its test `fields_doc` fails
  until the page has the field).

**A new code** (QuickFn, mode, request, capability): the enum, the CDDL,
the name tables, the tests that list every value.

**Every wire change:** update `crates/padii-proto/PROTOCOL.md` /
`crates/padii-config/FIELDS.md` in the same change. Their tests
(`protocol_doc`, `fields_doc`) check the IDs, names, indexes and codes.

**A USB identity change:** `padii_identity`, `padii_proto::usb::IDENTITIES`
and its test, padii-client's `Identity` and `verdict` (the probe policy;
padctl's `tools/padctl/src/find.rs` reads its inputs), the vpad
tests (`mise run vpad-test`, needs dummy_hcd and raw_gadget loaded).
XInput keeps four interfaces (Windows).

**Then:**
- `mise run check:changed` (it runs `tools/check-shared-crates.sh`).
- Tell the gamepadii session: the commit to use, and each change in a
  short list (field number, type, default; new codes; changed
  fixtures; a changed padii-client type or function). The shared crates
  have `[lints] workspace = true` and `.workspace = true` dependencies:
  a git dependency reads them from this workspace's root `Cargo.toml`.
