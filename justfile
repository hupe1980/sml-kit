# CI sets this for every job. A local gate that does not deny warnings cannot
# reproduce a CI failure.
export RUSTFLAGS := "-D warnings"

default: ci

# Everything CI gates on, runnable locally.
ci: test lint no-std panic-free no-floats

test:
    cargo test --all-features
    cargo run -q --example readout

lint:
    cargo fmt --all -- --check
    cargo clippy --all-targets --all-features
    RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features

# The core builds for microcontrollers with no allocator and no std.
no-std:
    cargo build --no-default-features --target thumbv7em-none-eabihf
    cargo build --no-default-features --target riscv32imac-unknown-none-elf

# A release build for a Cortex-M may contain no panic machinery at all.
panic-free:
    #!/usr/bin/env bash
    set -euo pipefail
    CARGO_PROFILE_RELEASE_LTO=false cargo build --release --target thumbv7em-none-eabihf --no-default-features
    lib=$(find target/thumbv7em-none-eabihf/release -name 'libsml_kit*.rlib' | head -1)
    if nm "$lib" 2>/dev/null | grep -E 'core[0-9]+panicking|panic_fmt'; then
        echo "a panic path is reachable from the library"; exit 1
    fi
    echo "no panic symbols"

# Readings are exact: no float type anywhere in the library.
no-floats:
    #!/usr/bin/env bash
    if grep -rnwE 'f32|f64' src/; then echo "a float type in the library"; exit 1; fi
    echo "no floats"

# The largest public real-meter collection has no licence, so it is fetched, never
# committed: pinned by commit, into target/. Then:
#   cargo test --test corpus -- --ignored
corpus:
    #!/usr/bin/env bash
    set -euo pipefail
    dir=target/corpus/libsml-testing
    rev=a3c7869fca8ad73c34248f6b4eda115acf7c79dc
    checkout() { git -C "$dir" -c advice.detachedHead=false checkout --quiet --force "$rev" 2>/dev/null; }
    # A copy restored from a build cache can be incomplete: start over when it is.
    if ! checkout; then
        rm -rf "$dir"
        git clone --quiet https://github.com/devZer0/libsml-testing "$dir"
        checkout
    fi
    echo "libsml-testing at $(git -C "$dir" rev-parse HEAD)"

# Fuzz each target for a minute (nightly + cargo-fuzz).
fuzz seconds="60":
    for t in transport message obis; do cargo +nightly fuzz run "$t" -- -max_total_time={{seconds}} -timeout=20; done

# Decode a capture (hex or binary) and diagnose it: `just decode capture.hex`
decode file *flags:
    cargo run -q --example decode -- {{flags}} {{file}}

site:
    zola --root site serve
