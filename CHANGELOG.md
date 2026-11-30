# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project adheres to
[Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.1.2] - 2026-11-30

### Added

- `ListEntry::unsigned`: an energy register as `Unsigned` on the wire, `const` like
  `number`.
- `SmlValue::as_integer`: the exact `i128` of an `Int` or `Uint`.
- `ProfileValue::new`: a packed-profile value without a signature.
- `Unit::M3_CORRECTED` (14) and `Unit::M3_PER_H_CORRECTED` (16) for gas; `Unit::M3` is
  found by searching the docs for `CUBIC_METRE`.

## [0.1.1] - 2026-11-28

### Changed

- README and docs: install with `cargo add`; shorter crate description.

## [0.1.0] - 2026-11-28

The first release: SML for Rust, from the transport frame to exact readings, in both
directions.

### Reading a meter

- `Decoder`: SML transport protocol version 1 (start and end sequences, escaping,
  padding, frame CRC) as a sans-I/O state machine over an owned (`[u8; N]`, `Vec<u8>`)
  or borrowed (`&mut [u8]`) buffer. Noise before a frame is skipped; `reset` drops a
  half-received frame.
- `readout` / `readout_with`: a frame's readings in one call, with
  `GetListResponse::get` and `quantity`.
- `Quantity`: exact `mantissa × 10^scaler` with its unit, never a float;
  `to_scale` rescales only when the result is exact. `Display` prints the decimal.
- `Obis` (parse from `1-0:1.8.0*255`, `1.8.0`; names and constants for the common
  codes), the complete DLMS unit table, `SML_Time` with ISO 8601 `Display`, and
  `ServerId` displayed as printed on the meter (`1 ISK00 75126084`).
- `GetListResponse::direction` and `signed_power`: import or export from the status word
  of `1.8.0`, in the layout the meter uses (`StatusWord::Edl`, bit 5;
  `StatusWord::Mme`, bit 11), for meters that send power without a sign.
- `io::FrameReader` (`std`): a blocking frame iterator over any `std::io::Read`.
  Async reading needs no feature: the same `Decoder` works in Embassy, Tokio or any
  other runtime.

### Real meters

- Tested against every CRC-valid frame of the public libsml-testing collection (216
  frames, 8 manufacturers), fetched at a pinned commit, plus redistributable captures in
  `tests/corpus/`.
- `ParseOptions` names each deviation a real meter needs, off by default:
  `CrcCheck::Lenient` (Holley CRC-16/KERMIT, either byte order), `bare_time` (Holley
  `SML_Time` without its choice tag), `dzg_power` (the DZG DVS74 power sign bug).
  `ParseOptions::lenient()` presets the first two.
- The `decode` example: reads a capture (hex or binary), prints the readings and names
  the option a meter needs; it confirms the DZG sign bug from the status word.

### Talking to a meter

- Every message body a client or gateway exchanges, typed, read and written: Open,
  Close, GetList, Get/SetProcParameter, GetProfileList and GetProfilePack (requests and
  responses), Attention. COSEM bodies are kept as raw bytes.
- `Tree`, all five `ProcParValue` choices, `PeriodEntry`, `TupelEntry`; packed profiles
  as `ProfileColumn` / `ProfilePeriod` with `GetProfilePackResponse::quantity`.
- `SmlFile`: a whole request file (open, requests, close) in one call, with unique
  transaction IDs and every CRC.
- `Writer`, `Message::write`, `encode_frame`, and `sim::Telegram` for tests and
  simulators.

### Safety

- `no_std`, no allocator, no dependencies, `#![forbid(unsafe_code)]`. Panics, `unwrap`
  and indexing are denied by lint; CI checks the `no_std` release build for panic
  symbols and fuzzes the transport, the message layer and OBIS parsing.
- Parameter trees are depth-bounded; a decoded packed profile must have one value per
  column.
- `Debug` never prints a request password or payload bytes.
- Signatures are exposed as bytes and never verified (not yet implemented).
- Transport version 2 is not implemented: no device sends it, and FNN requires
  version 1.

[Unreleased]: https://github.com/hupe1980/sml-kit/compare/v0.1.2...HEAD
[0.1.2]: https://github.com/hupe1980/sml-kit/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/hupe1980/sml-kit/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/hupe1980/sml-kit/releases/tag/v0.1.0
