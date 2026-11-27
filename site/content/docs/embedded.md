+++
title = "Embedded builds"
description = "sml-kit on a microcontroller: no std, no allocator, a caller-owned buffer and no panic path."
weight = 30
+++

## No std, no allocator, no dependencies

```toml
sml-kit = { version = "0.1", default-features = false }
```

The crate has no dependencies and never allocates, with or without `std`. The `std`
feature only adds `std::error::Error` for `Error`.

## Memory

The decoder assembles each frame in a buffer you own. Size it to the largest frame you
accept: a basic meter's telegram is typically a few hundred bytes. A larger frame is
reported as `Error::BufferFull` and skipped; the decoder carries on with the next one.

```rust
static mut BUF: [u8; 512] = [0; 512];   // or a field of your driver struct
let mut decoder = Decoder::new(&mut buf);
```

Messages and list entries are parsed lazily over the frame: each `ListEntry` borrows
from the buffer, so nothing is copied.

## No panic path

The library denies `panic!`, `unwrap`, `expect` and indexing by lint. CI builds it for
`thumbv7em-none-eabihf` in release mode and fails if any panic symbol is linked in. A
decoder that can abort firmware on a malformed telegram would be a denial-of-service
bug, since anyone can shine an infrared LED at a meter's reading head.

## Targets checked in CI

- `thumbv7em-none-eabihf` (Cortex-M4/M7)
- `riscv32imac-unknown-none-elf` (e.g. ESP32-C3)
- `wasm32-unknown-unknown`
