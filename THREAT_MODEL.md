# Threat model

## What sml-kit trusts

Nothing it decodes. Every byte comes from a meter's optical interface, a meter bus or
a capture file, and may be truncated, corrupted, replayed or crafted.

## What it defends against

| Threat | Defence |
|---|---|
| Malformed or crafted input crashes the process | No `unsafe`; panics, `unwrap` and indexing are denied by lint; the no_std release build is checked for panic symbols; fuzz targets on the transport and message layers |
| Input exhausts memory | No allocation; frames are assembled in a caller-provided buffer and an oversized frame is an error |
| Input exhausts the stack or CPU | List nesting is bounded (`tl::MAX_DEPTH`); every loop consumes input |
| A corrupted reading is billed | Frame and message CRCs are checked by default. `CrcCheck::Lenient` accepts four CRC values instead of one (a random corruption passes with 4/65536); it is never a default |
| A meter deviation is "fixed" into a wrong value | Each deviation is a named option, off by default. The DZG power correction is not even in the lenient preset, because on a fixed-firmware meter it would turn a genuine negative power into a large positive one |
| Noise looks like a frame start | The start sequence must arrive as eight consecutive bytes |
| A password ends up in logs | `Debug` of every request that carries one (Open, GetList, Get/SetProcParameter, GetProfile) prints `<redacted>`; no parser's `Debug` shows payload bytes |
| A deep parameter tree exhausts the stack | A tree is validated with the depth-bounded skip before it is read; children are parsed only when iterated |
| A written message carries a broken structure under a valid CRC | Raw parts must be exactly one SML element; lists are written with the count of their elements |
| Meter bytes carry terminal escape sequences into logs | `ServerId` shows text only for three uppercase letters, everything else as hex; the capture tool escapes values |
| A stream that never ends a frame exhausts memory | `io::FrameReader` has a fixed-capacity buffer; an oversized frame is an error and reading continues |
| A packed profile pairs a value with the wrong column | A decoded row must have one value per column (TR-03109-1 Anlage IV (77)), otherwise `ListLength`; the scaler and unit come only from the row's own column |
| A large register is truncated or re-signed | Every quantity widens `Int` and `Uint` to `i128` through one function (`SmlValue::as_integer`), tested at `u64::MAX` and `i64::MIN` |
| Corrected gas volume is read as operating volume | Units 13/14 and 15/16 are distinct named codes that compare unequal; their docs say they share a symbol |
| A feed-in reading gets the wrong sign | The status-word layout is named by the caller, never guessed; `signed_power` never overrides a sign the meter sent; each layout is checked on real captures |

## What it does not defend against

- **Forgery.** A CRC detects accidents, not attackers. SML signatures (`valueSignature`,
  `listSignature`, `globalSignature`) are exposed as bytes and **not verified**; nothing
  in the API calls a reading authenticated. Readings from an untrusted channel are not
  evidence of anything.
- **Replay.** A recorded telegram decodes the same way twice. Freshness belongs to the
  caller (e.g. comparing `actSensorTime` or the register value).
- **Confidentiality.** SML on the optical interface is plaintext by design. The
  gateway's LMN encryption (TR-03109) is outside this crate.

## What writing can do

`SetProcParameterRequest` changes a meter: tariff, INFO interface, PIN and its protection,
tamper detection (FNN Lastenheft EDL Tab. 19). sml-kit encodes the request; the meter
decides whether to accept it, and the caller decides whether to send it. SML's only
authentication is a cleartext user name and password; on the gateway LMN, TLS protects
the link, on the meter's service interface a seal does.

## Test evidence

The public real-meter collection the corpus test runs over has no licence. It is fetched
at a pinned commit by `just corpus` into `target/` and is never packaged with the crate.
