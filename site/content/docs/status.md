+++
title = "Status"
description = "What sml-kit implements, what it assumes, and what a real meter still has to confirm."
weight = 80
+++

## Implemented

| Area | Supported |
|---|---|
| Transport | Version 1: start and end sequences, escaping, padding, frame CRC; noise before a frame is skipped |
| Encoding | Octet strings, booleans, integers and unsigned values of 1–8 bytes, lists, multi-byte TL |
| Messages | `SML_Message` with message CRC and end-of-message check |
| Bodies | `OpenResponse`, `GetListResponse`, `CloseResponse`, `Attention` typed; all others kept as raw bytes |
| Values | OBIS names, DLMS unit codes, scaler, `SML_Time` (sec index, timestamp, local timestamp) |
| Writing | TL `Writer`, `encode_frame`, `sim::Telegram` |

## Assumed, not yet confirmed

These two details are implemented as the specification is understood, but **no real
meter capture has confirmed them yet**:

1. **CRC byte order.** Both CRCs are taken to be transmitted low byte first, as in HDLC.
   If your meter decodes only with `CrcCheck::Lenient`, it disagrees. Please open an
   issue with the capture.
2. **Aligned escapes.** Escape sequences are taken to start on 4-byte boundaries after
   the start sequence, which is why the payload is padded.

A corpus of real captures from several manufacturers is the next milestone. Until it
exists, sml-kit agrees with itself and survives malformed input, and nothing more is
claimed.

## Not yet implemented

- Requests: `OpenRequest`, `GetListRequest`, `CloseRequest` (for bidirectional use)
- `GetProfilePack`, `GetProfileList`, `GetProcParameter`, `SetProcParameter`
- Signature verification (`valueSignature`, `listSignature`, `globalSignature`)
- Transport version 2
- An I/O shell for serial reading heads (std and Tokio)

## Verification

- Unit tests for every layer, an end-to-end telegram test, truncation at every byte and
  a mutation test over random bytes, all in `cargo test`
- Fuzz targets for the transport and the message layer, run in CI
- A panic-symbol scan of the `no_std` release build, in CI
