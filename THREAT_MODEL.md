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
| A corrupted reading is billed | Frame and message CRCs are checked by default |

## What it does not defend against

- **Forgery.** A CRC detects accidents, not attackers. SML signatures (`valueSignature`,
  `listSignature`, `globalSignature`) are exposed as bytes but **not verified** yet.
  Readings from an untrusted channel are not evidence of anything.
- **Replay.** A recorded telegram decodes the same way twice. Freshness belongs to the
  caller (e.g. comparing `actSensorTime` or the register value).
- **Confidentiality.** SML on the optical interface is plaintext by design. The
  gateway's LMN encryption (TR-03109) is outside this crate.
