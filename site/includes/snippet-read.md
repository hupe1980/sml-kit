```rust
use sml_kit::{Body, Decoder, Obis, messages};

let mut buf = [0u8; 1024];
let mut decoder = Decoder::new(&mut buf);
decoder.push_slice(bytes, |frame| {
    let Ok(frame) = frame else { return };
    for message in messages(frame).flatten() {
        if let Body::GetListResponse(list) = message.body {
            let a_plus = list.get(Obis::ENERGY_IMPORT)
                .and_then(|e| e.quantity());
            // Some(12345678.9 Wh): exact
        }
    }
});
```
