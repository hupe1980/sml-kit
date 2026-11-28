# Real-meter corpus

Captures from real meters that this repository may redistribute, one hex transport frame
per file. `tests/corpus.rs` decodes each one with default (strict) settings and checks
the values written down below.

Captures whose licence does not allow redistribution are **not** here. `just corpus`
fetches the largest public collection, [devZer0/libsml-testing], at a pinned commit into
`target/corpus/`, and `cargo test --test corpus -- --ignored` runs the same checks over it.

| File | Meter | Source | Licence | Notes |
|---|---|---|---|---|
| `emh-ehz-apollon77.hex` | EMH eHZ (server ID `1 EMH00 04321349`) | [Apollon77/smartmeter-obis] `test/testLocalFileSml.js` line 26, commit `e06eec5cbb75225e4cd5ae7edd31de2401da9023` | MIT, © 2017-2023 Ingo Fischer | A test fixture with the structure of a real eHZ (public key 199.130.5, `SML_Time` values); its origin is not stated upstream |
| `dzg-sml2emeter-ok000.hex`, `dzg-sml2emeter-ok256.hex` | DZG (model not stated) | [jtuemmler/sml2emeter] `tools/emetersim.py` lines 24–27, commit `1dd14ea1c625eb499e0a3a4a225585885ab7850f` | MIT, © 2019 Jörn Tümmler | **Edited from a capture**: the server ID looks anonymised, frames differ only in 16.7.0 and their CRCs are recomputed |

The bytes are copied exactly as published, whitespace removed.

[devZer0/libsml-testing]: https://github.com/devZer0/libsml-testing
[Apollon77/smartmeter-obis]: https://github.com/Apollon77/smartmeter-obis
[jtuemmler/sml2emeter]: https://github.com/jtuemmler/sml2emeter

## Licence notices

### Apollon77/smartmeter-obis

```text
MIT License

Copyright (c) 2017-2023 Ingo Fischer

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

### jtuemmler/sml2emeter

```text
MIT License

Copyright (c) 2019 Jörn Tümmler

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
