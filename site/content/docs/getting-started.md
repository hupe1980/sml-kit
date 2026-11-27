+++
title = "Getting started"
description = "Add sml-kit, feed it bytes from a meter, and read exact values."
weight = 10
+++

## Where SML comes from

German electricity meters send SML in two places:

- **The optical interface (INFO-DSS) of a basic meter** (*moderne Messeinrichtung*,
  mME). An infrared reading head on the front of the meter receives a telegram roughly
  every second, typically at 9600 baud, 8N1. This is how most home energy managers
  read a meter.
- **The local metrological network (LMN)** between a meter and its smart-meter gateway,
  where the gateway reads the meter.

Either way the bytes are the same SML transport frames, and sml-kit does not care where
they come from: it never opens a port.

## Add the crate

```toml
[dependencies]
sml-kit = "0.1"
```

For a microcontroller, turn off the default `std` feature. Nothing else changes:

```toml
sml-kit = { version = "0.1", default-features = false }
```

## Read a meter

```rust
use sml_kit::{Body, Decoder, Obis, messages};

let mut buf = [0u8; 1024];          // the largest frame you accept
let mut decoder = Decoder::new(&mut buf);

// Call this with whatever your serial port, IR head or capture file returns.
decoder.push_slice(bytes, |frame| {
    let frame = match frame {
        Ok(f) => f,
        Err(e) => { eprintln!("bad frame: {e}"); return; }
    };
    for message in messages(frame) {
        let Ok(message) = message else { break };
        if let Body::GetListResponse(list) = message.body {
            for entry in list.entries.into_iter().flatten() {
                if let Some(q) = entry.quantity() {
                    println!("{} = {q}", entry.obis); // 1-0:1.8.0*255 = 12345678.9 Wh
                }
            }
        }
    }
});
```

The decoder skips noise before a start sequence and checks the frame CRC; `messages`
checks each message CRC. Both are strict by default. See [Status](@/docs/status.md) for
why `CrcCheck::Lenient` exists.

## Use the value

`entry.quantity()` returns a `Quantity { mantissa, exponent, unit }`. It is exact:

```rust
let q = entry.quantity().unwrap();
q.to_string();           // "12345678.9 Wh"
q.to_scale(-3);          // Some(12345678900): milli-Wh as an integer
q.to_scale(0);           // None: 12345678.9 is not a whole number of Wh
```

## Common OBIS codes

| OBIS | `Obis::` | Meaning |
|---|---|---|
| `1-0:1.8.0*255` | `ENERGY_IMPORT` | Active energy imported (A+), total |
| `1-0:1.8.1*255` | `ENERGY_IMPORT_T1` | A+, tariff 1 |
| `1-0:2.8.0*255` | `ENERGY_EXPORT` | Active energy exported (A−), total |
| `1-0:16.7.0*255` | `POWER` | Active power, all phases |
| `1-0:36.7.0*255` … `76.7.0` | `POWER_L1` … `POWER_L3` | Active power per phase |
| `1-0:0.0.9*255` | `DEVICE_ID` | Server ID |
| `129-129:199.130.3*255` | `MANUFACTURER` | Manufacturer |

Many basic meters show power and full-precision energy only after the PIN is entered
on the meter. Without it, they send the energy register with reduced precision.

## Try it without a meter

```sh
cargo run --example readout                        # a simulated telegram
xxd -p capture.bin | cargo run --example decode    # a capture from your meter
```
