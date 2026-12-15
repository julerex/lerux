# lerux — Rust userspace on seL4 Microkit
# Kernel built from upstream repos in deps/workspace/ (not vendored).

build_dir := env_var_or_default("BUILD", "build")
board := env_var_or_default("BOARD", "qemu_virt_aarch64")
config := env_var_or_default("CONFIG", "debug")
board_build := build_dir + "/" + board
system_file := board_build + "/system.system"

root := justfile_directory()
workspace := root + "/deps/workspace"
sdk_path_file := root + "/deps/.sdk-path"
lerux := "cargo run -q -p lerux-cli --"

export RUST_TARGET_PATH := root + "/support/config/boards/targets"
export RUSTC_BOOTSTRAP := "1"

default: build

# Format, clippy, and host tests for host crates (no SDK required).
# The command is support/scripts/host/host-check.sh. It sets CARGO_TARGET_DIR=build/host.
check:
    bash support/scripts/host/host-check.sh

# One host-only crate. Does not start the protection-domain clippy gate.
check-host crate:
    CARGO_TARGET_DIR={{root}}/build/host cargo clippy -p {{crate}} --all-targets -- -D warnings
    CARGO_TARGET_DIR={{root}}/build/host cargo test -p {{crate}}

test-host crate:
    CARGO_TARGET_DIR={{root}}/build/host cargo test -p {{crate}}

# Cross-target clippy for PD + shared userspace crates (requires SDK)
check-pd:
    {{lerux}} clippy

check-all: check check-pd

# Prove userspace/crates/queue/lerux-ring with the pinned Verus release.
# Downloads the release into deps/verus on first use. A host whose C library
# is older than the release binary re-runs the proof inside Ubuntu 24.04.
verify-ring:
    bash support/scripts/verify/verify-ring.sh

# Prove the plain lerux-ring counters with Anneal 0.2.0-alpha.16.
# Installs cargo-anneal into deps/anneal on first use. The receipt is
# build/anneal/lerux-ring.receipt.json.
verify-anneal-ring:
    bash support/scripts/verify/verify-anneal-ring.sh

# Rewrite support/config/boards/lionsos-layout.toml from the LionsOS 0.4.0 headers.
lionsos-layout:
    LERUX_LIONSOS_LAYOUT=1 LERUX_LIONSOS_LAYOUT_WRITE=1 cargo test -p lerux-sddf --test layout

# Clone seL4 + microkit into deps/workspace/
fetch:
    {{lerux}} fetch

# Build Microkit SDK from source (compiles seL4 kernel per board; needs aarch64-none-elf-gcc)
build-sdk: fetch
    {{lerux}} build-sdk

# Download official prebuilt Microkit SDK (fallback when ARM toolchain is unavailable)
fetch-sdk:
    {{lerux}} fetch-sdk

# Resolve MICROKIT_SDK path (written by build-sdk, or set explicitly)
sdk-path:
    {{lerux}} sdk-path

# Render board-specific Microkit system description
system:
    {{lerux}} system --board {{board}} -o {{system_file}}

# Build all protection-domain ELFs for the selected board
build: system
    {{lerux}} build --board {{board}} --build-dir {{build_dir}} --config {{config}}

build-pd crate:
    {{lerux}} build-pd {{crate}} --board {{board}} --build-dir {{build_dir}} --config {{config}}

# Assemble loader.img via the Microkit tool
image: build
    {{lerux}} image --board {{board}} --build-dir {{build_dir}} --config {{config}}

# UEFI GRUB ISOs. Each recipe rebuilds one board image, then packs
# `build/<board>/lerux_<board>.iso`. None of them writes a disk.
# `make-lerux-iso-swift` is `swift_sfx14_41g`. The stub selects the Swift panel
# or the VGA text page, so that ISO also boots the Inspiron and any other x86
# PC. It does not map the Inspiron AHCI disk.
# `make-lerux-iso-z97` is the one Z97 image: Ladybird on the I217 and the Intel
# framebuffer (`pc_z97_d3h_i217`).
# `make-lerux-iso-inspiron` is `inspiron_n5010`.
# `LERUX_GIT_DESCRIBE` is `git describe --always --dirty` for the tree being
# packed, with one leading `v` removed. Cargo reruns the console-driver build
# script when that value changes, so an unstaged edit repaints the Swift
# banner with `-dirty`. `.git/HEAD` and the index mtime do not.

# Pack the Swift ISO (VGA text page on any other x86 PC)
make-lerux-iso-swift: (_make-lerux-iso "swift_sfx14_41g")

# Pack the Z97 ISO (Ladybird on the I217 and the Intel framebuffer)
make-lerux-iso-z97: (_make-lerux-iso "pc_z97_d3h_i217")

# Pack the Inspiron N5010 ISO
make-lerux-iso-inspiron: (_make-lerux-iso "inspiron_n5010")

_make-lerux-iso target:
    describe=$(git -C '{{root}}' describe --always --dirty) && LERUX_GIT_DESCRIBE="${describe#v}" {{lerux}} iso --board {{target}} --build-dir {{build_dir}} --config {{config}}

# Each burn recipe runs the matching make recipe, then lists the USB sticks,
# asks which one to erase, and writes that ISO to it.

# Pack the Swift ISO and write it to a USB stick
burn-lerux-iso-swift: (_burn-lerux-iso "swift_sfx14_41g")

# Pack the Z97 ISO (Ladybird on the I217 and the Intel framebuffer) and write it to a USB stick
burn-lerux-iso-z97: (_burn-lerux-iso "pc_z97_d3h_i217")

# Pack the Inspiron N5010 ISO and write it to a USB stick
burn-lerux-iso-inspiron: (_burn-lerux-iso "inspiron_n5010")

_burn-lerux-iso target: (_make-lerux-iso target)
    bash "{{root}}/support/boot/scripts/burn-lerux-iso.sh" --image "{{root}}/{{build_dir}}/{{target}}/lerux_{{target}}.iso"

# One-shot boot of the Lerux USB already plugged into this Linux host.
# Sets UEFI BootNext only (does not change the lasting BootOrder), so the next
# power-on after Lerux returns to Omarchy / the previous default. Interactive
# stick pick when no device is named. Pass --no-reboot to set BootNext only.
# just boot-lerux-usb
# just boot-lerux-usb /dev/sdX
# just boot-lerux-usb --no-reboot
boot-lerux-usb *args:
    bash "{{root}}/support/boot/scripts/boot-lerux-usb.sh" {{args}}

# Copy the Pi loader onto a mounted FAT boot directory. Verifies loader.img.sha256 first.
# DEST=/media/$USER/boot just deploy-rpi4
deploy-rpi4:
    {{lerux}} deploy --board rpi4b_4gb --dest {{env_var("DEST")}} --build-dir {{build_dir}} --config {{config}}

# Copy the Z97 GRUB layout onto a mounted FAT volume. Verifies loader.img.sha256 first.
# DEST=/media/$USER/boot just deploy-pc
deploy-pc:
    {{lerux}} deploy --board pc_z97_d3h_i217 --dest {{env_var("DEST")}} --build-dir {{build_dir}} --config {{config}}

# Erase a USB stick and write the Arch install image plus the desk probe.
# With no argument, lists USB sticks and asks which one to erase.
# just burn-arch-probe
# just burn-arch-probe /dev/sdX
burn-arch-probe *args:
    bash "{{root}}/support/arch-probe/scripts/write-stick.sh" {{args}}

# Copy a desk probe off the CAPTURE partition into support/arch-probe/out/.
# just read-arch-probe
# just read-arch-probe /dev/sdX
read-arch-probe *args:
    bash "{{root}}/support/arch-probe/scripts/read-stick.sh" {{args}}

# Boot in QEMU for the selected board
run: image
    {{lerux}} run --board {{board}} --build-dir {{build_dir}} --config {{config}}

# Browser and maths menu. Quit with Ctrl-A x.
qemu: disk-img
    BOARD=qemu_virt_aarch64_browser_sddf just run

# Same shell on the x86-64 (q35) filesystem image.
qemu-x86-64: disk-img
    BOARD=x86_64_generic_fs_sddf just run

alias qemu-x86 := qemu-x86-64

# Bare `just test` boots the Ladybird image.
# `just build` without BOARD builds `qemu_virt_aarch64`, the image that runs `xh`.
# Serial hello is `BOARD=qemu_virt_aarch64_hello`.
# `just test-browser-sddf` is the browser and maths menu.
# `just test-ladybird` is this same image.
# A board with a disk rebuilds support/disk.img before QEMU, so a stale
# local format cannot fail mkdir with "already exists".
# `BOARD=... just test` still smokes that board. `just build` defaults to `qemu_virt_aarch64`.
test:
    #!/usr/bin/env bash
    set -euo pipefail
    board="${BOARD:-qemu_virt_aarch64_ladybird}"
    export BOARD="$board"
    just image
    {{lerux}} test --board "$board" --build-dir {{build_dir}} --config {{config}}

# Phase 47: force hardware serial smoke (requires LERUX_HW_SERIAL=/dev/ttyUSB0 etc.)
# Example: LERUX_HW_SERIAL=/dev/ttyUSB0 just test-hw
# Optional: BOARD=rpi4b_4gb LERUX_HW_BAUD=115200 LERUX_HW_LOCK_DIR=/tmp/locks just test-hw
test-hw:
    #!/usr/bin/env bash
    set -euo pipefail
    if [[ -z "${LERUX_HW_SERIAL:-}" ]]; then
      echo "error: LERUX_HW_SERIAL is required (e.g. /dev/ttyUSB0)" >&2
      exit 1
    fi
    BOARD="${BOARD:-rpi4b_4gb}"
    {{lerux}} test --board "$BOARD" --build-dir {{build_dir}} --config {{config}} --mode hw-serial

# Virtio smoke test (serial + virtio-blk + virtio-net on aarch64 virt)
test-virtio:
    BOARD=qemu_virt_aarch64_virtio just test

# Custom IPC smoke test (echo-server + echo-client on aarch64 virt)
# LionsOS serial roles: driver, transmit virtualiser, receive virtualiser, one client
test-serial-sddf:
    BOARD=qemu_virt_aarch64_serial_sddf just test

test-serial-sddf-riscv:
    BOARD=qemu_virt_riscv64_serial_sddf just test

test-serial-sddf-x86:
    BOARD=x86_64_generic_serial_sddf just test

# LionsOS block and filesystem roles: driver, virtualiser, FAT server, one client
test-fs-sddf:
    BOARD=qemu_virt_aarch64_fs_sddf just test

test-fs-sddf-riscv:
    BOARD=qemu_virt_riscv64_fs_sddf just test

test-fs-sddf-x86:
    BOARD=x86_64_generic_fs_sddf just test

test-x86-ahci:
    BOARD=x86_64_generic_fs_ahci just test

test-x86-e1000e:
    BOARD=x86_64_generic_net_e1000e just test

# LionsOS network roles: driver, virtualisers, one copier, one smoltcp client
test-net-sddf:
    BOARD=qemu_virt_aarch64_net_sddf just test

test-net-sddf-riscv:
    BOARD=qemu_virt_riscv64_net_sddf just test

test-net-sddf-x86:
    BOARD=x86_64_generic_net_sddf just test

# Milestone 8: shell fetches the https-one fixture over the client's smoltcp.
# The board is `qemu_virt_aarch64`. `xh GET https://host:8443/fixture.html` prints the fixture.
test-fetch-sddf:
    BOARD=qemu_virt_aarch64 just test

test-fetch-sddf-riscv:
    BOARD=qemu_virt_riscv64_fetch_sddf just test

test-fetch-sddf-x86:
    BOARD=x86_64_generic_fetch_sddf just test

test-x86-fetch-native:
    BOARD=x86_64_generic_fetch_native just test

# Milestone 11: shell serves the seeded hostname file over hostfwd
test-web-sddf:
    BOARD=qemu_virt_aarch64_web_sddf just test

test-web-sddf-riscv:
    BOARD=qemu_virt_riscv64_web_sddf just test

test-web-sddf-x86:
    BOARD=x86_64_generic_web_sddf just test

# Milestone 12: shell fetches the fixture and paints through the graphics client
test-browser-sddf:
    BOARD=qemu_virt_aarch64_browser_sddf just test

# Milestone 12: the fixture, the iframe, then the image pixel. Sibling smoke: just test-ladybird
test-ladybird:
    BOARD=qemu_virt_aarch64_ladybird just test

test-browser-sddf-riscv:
    BOARD=qemu_virt_riscv64_browser_sddf just test

# Milestone 13: grok notifies the agent, which writes through the filesystem queue
test-agent-sddf:
    BOARD=qemu_virt_aarch64_agent_sddf just test

test-agent-sddf-riscv:
    BOARD=qemu_virt_riscv64_agent_sddf just test

test-agent-sddf-x86:
    BOARD=x86_64_generic_agent_sddf just test

# Milestone 14: signed ordinary WebAssembly with filesystem and socket access
test-program-sddf:
    BOARD=qemu_virt_aarch64_program_sddf just test

test-program-sddf-riscv:
    BOARD=qemu_virt_riscv64_program_sddf just test

test-program-sddf-x86:
    BOARD=x86_64_generic_program_sddf just test

# Milestone 3: cothread blocks on a channel until a Microkit notification
test-cothread:
    BOARD=qemu_virt_aarch64_cothread just test

test-cothread-riscv:
    BOARD=qemu_virt_riscv64_cothread just test

# Virtio smoke test on x86_64 q35 (PCI virtio-blk + virtio-net)
test-x86-virtio:
    BOARD=x86_64_generic_virtio just test

# HTTP smoke test on x86_64 q35 (PCI virtio-net)
test-x86-http:
    BOARD=x86_64_generic_http just test

# On-screen menu: VGA text, PS/2 keys over QMP, COM1 log
test-x86-console:
    BOARD=x86_64_generic_console just test

# RISC-V virt smoke test (NS16550 MMIO UART)
test-riscv:
    BOARD=qemu_virt_riscv64 just test

# RISC-V virtio smoke test
test-riscv-virtio:
    BOARD=qemu_virt_riscv64_virtio just test

# RISC-V HTTP smoke test (virtio-net + hostfwd)
test-riscv-http:
    BOARD=qemu_virt_riscv64_http just test

# Phase 74: subset HTML tokenizer + DOM dump
test-html:
    BOARD=qemu_virt_aarch64_html just test

# Phase 46 / 66: parent fault handler + deliberate child crash
test-debug:
    BOARD=qemu_virt_aarch64_debug just test

test-debug-riscv:
    BOARD=qemu_virt_riscv64_debug just test

test-debug-x86:
    BOARD=x86_64_generic_debug just test

# Hardware slice (Phase 37): build image (no QEMU).
# `just test` / `lerux test` for hardware boards does build verification + manual note.
# Deploy e.g. build/rpi4b_4gb/loader.img via U-Boot on RPi.
hardware-rpi4:
    BOARD=rpi4b_4gb just image

# Verify build + manual smoke path for the hardware board
test-hardware-rpi4:
    BOARD=rpi4b_4gb just test

# HTTP smoke: GET / on virtio-net (host port 18080 -> guest :8080)
test-http:
    BOARD=qemu_virt_aarch64_http just test

# Run all CI smoke tests (requires SDK with aarch64 + x86_64 + riscv64 boards)
test-all:
    {{lerux}} test-all --build-dir {{build_dir}} --config {{config}}

# Host microbench runner. No boards are registered.
# Writes build/bench/bench-results.{md,json} and docs/guide/quality/bench-results.latest.md
bench:
    just disk-img
    {{lerux}} bench --build-dir {{build_dir}} --config {{config}}

# Phase 57: microbenches + threshold gate (support/config/boards/bench-thresholds.toml)
bench-check:
    just disk-img
    {{lerux}} bench --build-dir {{build_dir}} --config {{config}} --check

# Disk image for virtio-blk QEMU device (MBR boot signature at bytes 510–511)
disk-img:
    {{lerux}} disk-img

# Phase 54: print config schema / QEMU defaults / preseed support/disk.img
config-schema:
    {{lerux}} config schema

config-seed-disk:
    {{lerux}} config seed-disk

# Remove all build artifacts (shared target cache + per-board outputs).
clean:
    rm -rf {{build_dir}} target deps/.sdk-path

# Drop per-board outputs (system.system, loader.img, *.elf) but keep build/target/.
prune-boards:
    #!/usr/bin/env bash
    set -euo pipefail
    for dir in {{build_dir}}/*; do
        [[ -d "$dir" ]] || continue
        base="$(basename "$dir")"
        [[ "$base" == "target" || "$base" == "host" ]] && continue
        rm -rf "$dir"
    done

# Remove legacy per-arch clippy target trees (pre shared-target layout).
clean-legacy:
    rm -rf {{build_dir}}/clippy

clean-deps:
    rm -rf deps/workspace deps/.sdk-path