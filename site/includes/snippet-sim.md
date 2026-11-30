```rust
use sml_kit::{ListEntry, Obis, Unit, encode_frame, sim::Telegram};

let entries = [
    ListEntry::bytes(Obis::MANUFACTURER, b"SIM"),
    ListEntry::unsigned(Obis::ENERGY_IMPORT, Unit::WH, -1, 123_456_789),
];
let t = Telegram { server_id, file_id: b"F1", entries: &entries };
let n = t.write(&mut payload)?;
let m = encode_frame(&payload[..n], &mut wire)?;
```
