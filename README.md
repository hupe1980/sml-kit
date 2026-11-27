# sml-kit

**SML (Smart Message Language) for Rust: read German smart meters with a sans-I/O, `no_std`, allocation-free core.**

[![CI](https://github.com/hupe1980/sml-kit/actions/workflows/ci.yml/badge.svg)](https://github.com/hupe1980/sml-kit/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](#license)
[![unsafe](https://img.shields.io/badge/unsafe-forbidden-success)](https://github.com/hupe1980/sml-kit/blob/main/src/lib.rs)

**[Documentation](https://hupe1980.github.io/sml-kit/) · [API reference](https://docs.rs/sml-kit)**

> 🚧 **Pre-release, not yet checked against real meters.** The decoder agrees with its own
> encoder and survives malformed input. Agreement with real meters is the first roadmap
> item: two wire details (the CRC byte order and 4-byte-aligned escapes) are assumptions
> until a capture corpus confirms them. If you have a capture, please open an issue.

German electricity meters speak SML: on the optical interface of a basic meter
(*moderne Messeinrichtung*), and on the local metrological network (LMN) between a
meter and its smart-meter gateway. sml-kit turns those bytes into exact readings:

```rust
use sml_kit::{Body, Decoder, Obis, messages};

fn on_bytes(bytes_from_the_optical_head: &[u8]) {
    let mut buf = [0u8; 1024];
    let mut decoder = Decoder::new(&mut buf);
    decoder.push_slice(bytes_from_the_optical_head, |frame| {
        let Ok(frame) = frame else { return };
        for message in messages(frame).flatten() {
            if let Body::GetListResponse(list) = message.body {
                if let Some(q) = list.get(Obis::ENERGY_IMPORT).and_then(|e| e.quantity()) {
                    println!("A+ = {q}"); // e.g. "A+ = 12345678.9 Wh", exact, never a float
                }
            }
        }
    });
}
```

## What it does

| Layer | Status |
|---|---|
| **Transport v1**: start and end sequences, escaping, padding, frame CRC | ✅ sans-I/O `Decoder` over a caller buffer, `encode_frame` |
| **TL encoding**: octet strings, booleans, integers and unsigned of 1–8 bytes, lists, multi-byte TL | ✅ `Reader`, `Writer` |
| **Messages**: `SML_Message`, message CRC, end of message | ✅ |
| **Bodies**: `OpenResponse`, `GetListResponse`, `CloseResponse`, `Attention` | ✅ typed; every other body kept raw |
| **Values**: OBIS names, DLMS units, scaler, `SML_Time` | ✅ exact `Quantity` |
| **Simulator**: write a meter telegram for tests and simulators | ✅ `sim::Telegram` |
| Requests (`OpenRequest`, `GetListRequest`), profiles, process parameters | Planned |
| Optical head / serial I/O shell (std, tokio) | Planned |
| Real-meter capture corpus and differential tests | **Next** |

## Design

- **Sans-I/O.** No sockets, serial ports or clocks inside. Feed bytes from an optical head,
  a gateway's meter bus or a capture file.
- **`no_std`, no allocator, no dependencies.** The release build for a Cortex-M contains
  no panic path. CI checks it.
- **Exact.** Readings are `mantissa × 10^scaler` with their unit, never floats. A meter
  reading is evidence for an invoice.
- **Strict by default.** Both CRCs are checked. `CrcCheck::Lenient` accepts either byte
  order for meters that disagree; `CrcCheck::Off` is for damaged captures only.
- **Never panics on input.** Malformed, truncated and random bytes are errors. Fuzz
  targets cover the transport and the message layer.

## Try it

```sh
cargo run --example readout                        # a simulated telegram, decoded
xxd -p capture.bin | cargo run --example decode    # a capture from your meter
```

## Part of Open Utility Stack

sml-kit is a protocol crate for the
[Open Utility Stack](https://hupe1980.github.io/open-utility-stack/): the meter side of
[imsys](https://github.com/hupe1980/imsys) (gateway administration) and the optical
reader input of [ems](https://github.com/hupe1980/ems) (home energy management). Its
sibling for meters is [dlms-cosem-kit](https://github.com/hupe1980/dlms-cosem-kit); an
M-Bus/OMS crate is planned.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option.

Not affiliated with the BSI or any meter manufacturer. SML is specified in BSI
TR-03109-1, Annex IV.
