#!/usr/bin/env bash
# Host fmt, clippy, and tests. CARGO_TARGET_DIR is build/host.
# This file is the repro artifact for a red host-check job.
# Re-run it from the repo root: bash support/scripts/host/host-check.sh
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
cd "$ROOT"
export CARGO_TARGET_DIR="${ROOT}/build/host"

cargo fmt --all --check
cargo clippy -p lerux-cli -p lerux-tls -p lerux-html -p lerux-input -p lerux-desk -p lerux-signon -p lerux-swift -p lerux-iwctl -p lerux-web -p lerux-ladybird-url -p lerux-ladybird-gfx -p lerux-ladybird-html -p lerux-ladybird-web -p lerux-ladybird-http -p lerux-ladybird-js -p lerux-ladybird-image -p lerux-wasm -p lerux-sddf -p lerux-mt79 -p lerux-ring -p lerux-rescue -p lerux-cothread -p lerux-calc -p lerux-gate -p lerux-posix -p lerux-xh -p lerux-serial-queue --all-targets -- -D warnings
# The console-driver binary is no_std. Host clippy builds its tests only.
cargo clippy -p console-driver --tests -- -D warnings
cargo clippy -p lerux-machine --features system-description --all-targets -- -D warnings
cargo clippy -p lerux-image --all-targets -- -D warnings
cargo test -p lerux-tls -p lerux-html -p lerux-input -p lerux-desk -p lerux-signon -p lerux-swift -p lerux-iwctl -p lerux-web -p lerux-ladybird-url -p lerux-ladybird-gfx -p lerux-ladybird-html -p lerux-ladybird-web -p lerux-ladybird-http -p lerux-ladybird-js -p lerux-ladybird-image -p lerux-wasm -p lerux-cli -p lerux-sddf -p lerux-mt79 -p lerux-ring -p lerux-rescue -p lerux-cothread -p lerux-calc -p lerux-gate -p lerux-posix -p lerux-xh -p lerux-serial-queue -p console-driver
# The browser image links the Mozilla roots. The smoke CA must still handshake.
cargo test -p lerux-tls --features webpki-roots
# `xh` uses a Mozilla-only session. `ClientSession::new` stays the smoke authority.
cargo clippy -p lerux-tls --features public-session --all-targets -- -D warnings
cargo test -p lerux-tls --features public-session
# The Z97 image trusts the Mozilla roots and does not install the smoke authority.
cargo clippy -p lerux-tls --features public-roots --all-targets -- -D warnings
cargo test -p lerux-tls --features public-roots
python3 support/scripts/host/check-fanout.py
python3 support/scripts/check/check-unsafe.py --self-test
python3 support/scripts/check/check-unsafe.py
python3 support/scripts/check/check-shared-crates.py
python3 support/scripts/check/check-public-api.py
python3 support/scripts/check/check-spawn.py --self-test
python3 support/scripts/check/check-plan-owner.py --self-test
python3 support/scripts/check/check-sibling-smoke.py --self-test
python3 support/scripts/check/check-sibling-smoke.py
cargo test -p lerux-machine --features system-description
cargo test -p lerux-image
# Phase 60 Track D: PPC priority + service-class band checks (host, no QEMU)
cargo run -q -p lerux-cli -- profile check-qos
# Desk probe summary. The fixture is the Swift framebuffer and the Z97 COM1 line.
bash support/arch-probe/scripts/summarize.sh --check
