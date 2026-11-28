```rust
use sml_kit::{Decoder, Obis, readout};

let mut decoder = Decoder::new([0u8; 1024]);     // once per meter
loop {
    let n = port.read(&mut chunk)?;              // a frame may span several reads
    decoder.push_slice(&chunk[..n], |frame| {
        let Ok(list) = frame.and_then(readout) else { return };
        let a_plus = list.quantity(Obis::ENERGY_IMPORT);
        // Some(15338555.7 Wh): exact, from meter 1 EMH00 04321349
    });
}
```
