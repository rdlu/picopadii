# padii-client

The host client of the control channel on EP0 (design §8.10, §8.11).
Every host tool uses it, so the EP0 flow is written one time.

- `Ep0`: the transport trait. Blocking control transfers; the host
  implements it on its USB layer (usbfs, nusb, libusb).
- `Client`: `Hello`, `Status`, Submit and Collect until the reply is not
  Pending (with the header match), the restart, the section read and
  write, `Save`, `Revert`, `SetMode` and the LED presets.
- `verdict`: the probe policy. A pure function of the identity, the
  vendor interface and the serial number. The host reads these inputs
  its own way.
- `Backup` (`backup.rs`): the config backup file. A CBOR map with the
  board, the model, the firmware build, the config hash and the config
  sections as `GetSection` gives them. The spec is `config-backup.cddl`;
  the golden fixtures are `tests/fixtures/config-backup-v1.cbor` and
  `config-backup-v3.cbor` (format 3: the macros).
  `Backup::from_bytes` checks the magic, the format and the hash.
- `Client::backup`, `Client::restore` (`restore.rs`): read the config
  into a `Backup`; write one back in one transaction (batches only when
  `RestoreOptions::batches` allows them), read it back, compare the
  config hash, then `Save`, or `Revert` on a failure. `RestoreError`
  says what the flash holds (`FlashState`). `restore::plan` is the pure
  batch plan. `Client::factory_reset` sends `FactoryReset` with the
  pad's confirm token.
- `ClientError`, `TransportError`: typed errors. Each kind is an enum
  variant, with a stable name from `kind()`, so a host can report it as
  data.

## The rules

- std, but small: no CLI parsing, no printing, no C library.
- Blocking. No async runtime. A `Send` transport makes a `Send` client,
  so a GUI can run it on a worker thread.
- The transport error is the crate's own. The host maps its stall,
  timeout and "device gone" errors to `TransportError`; each rule that
  depends on a stall uses `TransportError::Stall`.
- The host finds and opens the device. This crate reads no sysfs and no
  descriptors.
- A shared crate: no local paths; it depends only on the other shared
  crates and crates.io.
- The events that the pad pushes on the interrupt endpoint get a second
  trait later (the crate doc has the plan). `Ep0` does not change for
  them.

## Tests

`cargo test -p padii-client`: a scripted `Ep0` against padii-proto's golden
fixtures (`../padii-proto/tests/fixtures`), the probe policy rule by
rule, and the config backup file against its golden fixture and the
CDDL. The restore runs against the firmware's channel code in a host
tool's tests (the virtual pad).
