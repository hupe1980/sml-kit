# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project adheres to
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- SML transport protocol version 1: a sans-I/O `Decoder` over a caller-provided buffer
  (start/end sequences, escaping, padding, CRC-16/X-25) and `encode_frame`.
- The TL encoding: `Reader` and `Writer` for octet strings, booleans, integers and
  unsigned values of 1–8 bytes, lists and multi-byte TL fields.
- `SML_Message` with message CRC; typed `OpenResponse`, `GetListResponse`,
  `CloseResponse` and `Attention` bodies; every other body kept as raw bytes.
- `ListEntry` with OBIS name, unit, scaler and value; exact `Quantity` (never a float).
- `CrcCheck::{Strict, Lenient, Off}` for frame and message CRCs.
- `sim::Telegram`, a meter telegram writer for tests and simulators.
- Examples `readout` (simulated) and `decode` (hex capture on stdin).
