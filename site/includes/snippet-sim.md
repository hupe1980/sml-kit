```rust
use sml_kit::sim::{Reading, Telegram};
use sml_kit::{Obis, Unit, encode_frame};

let readings = [Reading::Number {
    obis: Obis::ENERGY_IMPORT, unit: Unit::WH,
    scaler: -1, value: 123_456_789,
}];
let t = Telegram { server_id, file_id: b"F1", readings: &readings };
let n = t.write(&mut payload)?;
let m = encode_frame(&payload[..n], &mut wire)?;
```
