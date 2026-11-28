+++
title = "sml-kit"
template = "index.html"

[extra]
manufacturers = ["EMH", "ISKRA", "DZG", "Holley", "Itron", "eBZ", "EasyMeter", "Dr. Neuhaus"]

[[extra.faq]]
q = "Which meters does sml-kit read?"
a = "Any meter that sends SML with transport protocol version 1: every German basic meter (moderne Messeinrichtung) and most electronic household meters (eHZ) before them. It is tested against 216 real frames from EMH, ISKRA, DZG, Holley, Itron, eBZ, EasyMeter and Dr. Neuhaus meters. Three known deviations (Holley CRC and time encoding, the DZG DVS74 power sign) are read through named options."

[[extra.faq]]
q = "Do I need the PIN from my meter operator?"
a = "Only for the full data set. Without the PIN, most basic meters send energy in whole kilowatt-hours and no power. Ask your meter operator (Messstellenbetreiber) for the four-digit PIN, enter it with a torch at the meter's light sensor and switch the extended data set on (often the menu item InF). sml-kit decodes whatever the meter sends."

[[extra.faq]]
q = "My meter sends text that starts with a slash. Is that SML?"
a = "No. Text lines such as /ESY5Q3DA1004 and 1-0:1.8.0*255(00012345.6*kWh) are IEC 62056-21 (often called D0), an older protocol. SML is binary and every frame starts with 1b 1b 1b 1b 01 01 01 01. The decode example recognises both and tells you which one you have."

[[extra.faq]]
q = "Does it run on a microcontroller such as an ESP32 or STM32?"
a = "Yes. Without the default std feature it needs no allocator and no dependencies. CI builds it for Cortex-M4/M7, RISC-V (ESP32-C3) and WebAssembly and fails if a panic path is linked into the release build. An async loop works in Embassy as it is."

[[extra.faq]]
q = "Why are readings not floating-point numbers?"
a = "A meter reading is evidence for an invoice. sml-kit keeps every value as an exact integer with a decimal exponent and its unit, exactly as the meter sent it, so 15338555.7 Wh stays 15338555.7 Wh. Convert to a float at the edge of your application if you need one."

[[extra.faq]]
q = "Are readings authenticated?"
a = "No. The CRCs detect transmission errors, not forgery, and sml-kit exposes SML signatures as bytes without verifying them. Treat readings from a channel others can reach as untrusted."
+++
