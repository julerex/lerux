# lerux and VioletOS: architecture comparison

Investigation written 2026-12-22. No decision. This page compares the architecture of lerux with [VioletOS](https://github.com/Immortal-Protocols/VioletOS). It records what each tree documents. It does not invent a feature that the sources do not name.

## Sources

| Tree | Revision | Date |
|------|----------|------|
| lerux | `origin/main` `d56654df` (`Split the desk xh TLS failure into named steps`) | 2026-12-22 17:51 SAST (South Africa Standard Time) |
| VioletOS | `main` `d9f0570444750935f523c82b4be00dde09140e4e` (`Enable the PL011 FIFO so QEMU drags stop lagging behind the pointer (#358)`) | 2026-12-22 02:44 SAST |

lerux sources read for this page: [context.md](../guide/overview/context.md), [ARCHITECTURE.md](../guide/overview/ARCHITECTURE.md), [security.md](../guide/overview/security.md), [system-generation.md](../guide/overview/system-generation.md), [net-topology.md](../guide/quality/net-topology.md), [acknowledgements.md](../guide/quality/acknowledgements.md), [AGENTS.md](../../AGENTS.md), [plan-lionsos.md](core/plan-lionsos.md), [lerux-ladybird/PLAN.md](../../lerux-ladybird/PLAN.md), [boards.md](../hardware/boards/boards.md), [`deps/versions.toml`](../../deps/versions.toml), and architecture decision records ADR-001 through ADR-014.

VioletOS sources read for this page: [README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/README.md), [AGENTS.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/AGENTS.md), [kernel/sel4/README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/kernel/sel4/README.md), [kernel/sel4/aarch64/README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/kernel/sel4/aarch64/README.md), [runtime/README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/runtime/README.md), [runtime/open/README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/runtime/open/README.md), [runtime/arch/README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/runtime/arch/README.md), [boot/loader/README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/boot/loader/README.md), [system/supervisor/README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/system/supervisor/README.md), [system/procmgr/README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/system/procmgr/README.md), [system/compositor/README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/system/compositor/README.md), [system/package-manager/README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/system/package-manager/README.md), [system/sentinel/README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/system/sentinel/README.md), the service READMEs under `services/`, [apps/open/ladybird/README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/apps/open/ladybird/README.md), [apps/open/agent/README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/apps/open/agent/README.md), [docs/verified-boot.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/docs/verified-boot.md), [docs/formal-verification.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/docs/formal-verification.md), [docs/open-app-model-rfc.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/docs/open-app-model-rfc.md), [docs/encryption-at-rest.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/docs/encryption-at-rest.md), [docs/cellular.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/docs/cellular.md), [docs/biometrics.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/docs/biometrics.md), [docs/gpu-video.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/docs/gpu-video.md), [docs/wireguard-vpn.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/docs/wireguard-vpn.md), [runtime/verify/README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/runtime/verify/README.md), [spikes/sel4-isolation/README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/spikes/sel4-isolation/README.md), [targets/qemu64/README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/targets/qemu64/README.md), [targets/moto-g-pure/README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/targets/moto-g-pure/README.md), and [targets/moto-g-play-2024/README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/targets/moto-g-play-2024/README.md).

This page does not re-audit either kernel against the seL4 proof set. It does not run either image.

## What each project is

**lerux** builds Rust-only userspace on the seL4 microkernel. The kernel is upstream seL4. lerux owns protection domains, Microkit system descriptions, and host utilities. The guest does not target a Linux or POSIX (Portable Operating System Interface) system-call ABI (application binary interface). There is no `fork` or `exec`. Microkit does not load an arbitrary ELF (Executable and Linkable Format) at runtime. See [context.md](../guide/overview/context.md).

**VioletOS** is a smartphone operating system on seL4. It officially supports the Moto G Pure (XT2163DL) and the Moto G Play 2024 (XT2413-2, RETUS). It also runs in QEMU (Quick Emulator) on a Mac. Drivers and services are separate seL4 processes, mostly written in Rust. Apps come in two kinds: `no_std` system components that speak Runtime, and open apps that are ordinary Linux ARM programs run by the Open Runtime. See the VioletOS README.

Both trees put seL4 under a userspace they write. The userspace models differ.

## Side-by-side map

| Topic | lerux | VioletOS |
|-------|-------|----------|
| Product | Rust userspace workstation and metal bring-up on seL4 | Smartphone OS on seL4 |
| Kernel pin | seL4 16.0.0, unmodified in this tree ([context.md](../guide/overview/context.md), [`deps/versions.toml`](../../deps/versions.toml)) | seL4 17.0.0, patched; the tree states this is not a verified configuration ([kernel/sel4/README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/kernel/sel4/README.md)) |
| System framework | seL4 Microkit 2.3.0; static protection-domain layout in `.system` files | Custom C supervisor as the first task; production images do not use Microkit ([system/supervisor/README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/system/supervisor/README.md), [targets/qemu64/README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/targets/qemu64/README.md)) |
| Userspace language | Rust only in lerux-owned guest code | Rust preferred; supervisor is C; some target backends and Radio glue are C |
| Process model | Static protection domains, fixed at image build | Static catalog of system components, plus dynamically started open apps with `fork` and `execve` |
| App ABI | LionsOS queues and `lerux-posix`; no Linux syscall ABI | Runtime IPC for built-in apps; Linux ARM syscalls for open apps |
| Network stack | smoltcp in the client on device-framework images | lwIP in Radio on the handset; QEMU uses a host relay for open-app sockets |
| TLS (Transport Layer Security) | `lerux-tls` (rustls) inside the client | rustls in open apps; Radio's own HTTPS client is BearSSL / TLS 1.2 |
| Filesystem | 16-bit File Allocation Table in `sddf-fatfs` | VioletFS for `/data`; built-in apps also have a small Storage file store |
| Display | Software paint; firmware framebuffer on the Z97 desk; virtio-gpu on the QEMU browser image | Display compositor; trusted UI band; handset overlay and M4U on the AArch64 Moto G Pure |
| Browser | Rust rewrite modelled on Ladybird, split across protection domains | Open app that links Ladybird's own HTML parser crate and writes the rest in Rust |
| Agent | `sddf-agent` protection domain; tool page and notifications | Open app paired with a Mac companion over a relay |
| Boot | Microkit `loader.img`; x86 GRUB and `mb2-stub` | Custom loader; Android boot image on the handsets; signed manifest on QEMU |
| Metal targets | Acer Swift X SFX14-41G (driven); Gigabyte Z97-D3H and Raspberry Pi 4 (secondary) | Moto G Pure and Moto G Play 2024 |

## Kernel

### lerux

[context.md](../guide/overview/context.md) states that lerux builds on the formally verified seL4 microkernel, that the kernel is upstream seL4 (C and assembly), and that lerux does not modify it. The pin is seL4 16.0.0. Source is cloned into gitignored `deps/workspace/` and built by the Microkit SDK (software development kit), or taken from the prebuilt SDK. [ARCHITECTURE.md](../guide/overview/ARCHITECTURE.md) records the same pin. [security.md](../guide/overview/security.md) says the kernel is verified and lerux userspace is not.

This page does not check whether a given lerux SDK build matches a verified seL4 configuration. The repository documents an unmodified upstream pin.

### VioletOS

VioletOS downloads seL4 17.0.0 by SHA-256, adds a board configuration, and builds one kernel per target. The kernel README states: **VioletOS runs seL4's code, not a verified seL4.** The reasons it lists include a custom `ellis` platform, `KernelVerificationBuild` off, clang from the Android NDK (Native Development Kit), user-level access to the virtual counter, and local source changes.

The 32-bit kernel README still describes the AArch64 build as "for QEMU only" and says the 32-bit build is the default. The main README and AGENTS.md say that since 2026-11-28 AArch64 is the default architecture. The AArch64 kernel README documents both QEMU `virt` and the Moto G Pure handset. Those pages disagree. Treat the default as documented on the main README, and treat the 32-bit kernel README's "QEMU only" sentence as stale relative to that README.

Documented kernel deltas include:

- A custom capability `ellis_wifi_cap` that makes a fixed set of MediaTek secure-monitor calls (connectivity window and hardware random words). Policy for those calls lives in the supervisor.
- On AArch64, a Linux `svc #0` dispatch patch so open-app syscalls are distinguished from seL4 syscalls, a per-thread physical-timer grant, optional 8-bit ASID (address space identifier) handling on QEMU, SMP (symmetric multiprocessing) park and unpark for sleep, and power secure-monitor operations.
- SMP: four cores on AArch64 QEMU, eight on the AArch64 Moto G Pure. The 32-bit image is documented as one core unless `VIOLET_CORES` is raised. MCS (mixed-criticality scheduling) is a build option and is off by default.

`make test-isolation` is documented as checking that the UI cannot directly access tested touch and storage regions. The 32-bit isolation suite is one of the suites the main README still assigns to the 32-bit image.

### Comparison

Both kernels are seL4. lerux pins an unmodified 16.0.0 and uses Microkit. VioletOS pins 17.0.0, ports a phone platform, and patches the kernel for Linux syscall delivery, timers, secure-monitor calls, and SMP sleep. VioletOS documents that its kernel proofs do not apply. lerux documents an unmodified verified kernel and does not document a local delta list of the VioletOS kind.

## Isolation

### lerux

Isolation is a property of the composed Microkit system description and the typed contracts. Protection domains, memory maps, and channels are fixed at image build time ([security.md](../guide/overview/security.md)). A protection domain has its own address space and capabilities ([context.md](../guide/overview/context.md)).

On the device-framework images, untrusted applications speak LionsOS queues and do not map NIC (network interface controller) or block DMA (direct memory access) ([ADR-003](../decisions/001-006/003-net-virtualiser.md), [ADR-011](../decisions/007-012/011-lionsos-structures.md)). The live browser shell paints through graphics client queues and does not map virtio MMIO (memory-mapped input/output) ([AGENTS.md](../../AGENTS.md)). Production images stay flat. `just test-debug` delivers a child fault to a parent. There is no isolation board that completes a filesystem round-trip after that fault ([security.md](../guide/overview/security.md)).

Microkit cannot spawn a protection domain at runtime ([ADR-009](../decisions/007-012/009-interactive-surface.md), [ADR-010](../decisions/007-012/010-program-runtime.md)). The guest has no `fork` or `exec` ([context.md](../guide/overview/context.md)).

### VioletOS

The C supervisor is the first task. It reads the package catalog, builds every process's address space and capabilities, maps each device into exactly one process, starts the system, and restarts a group or rolls back a catalog after a fault or stall ([README](https://github.com/Immortal-Protocols/VioletOS/blob/main/README.md), [supervisor README](https://github.com/Immortal-Protocols/VioletOS/blob/main/system/supervisor/README.md)).

System components are catalog packages with stable identities. Open apps are started later. The process manager (component 27) holds the app pool, page directories, CNodes, threads, the frame ledger, and the ELF loader. The Open Runtime asks it to map a fault, copy app memory, load a program, or fork. The Open Runtime holds no capability to a pool page, a page directory, or app kernel memory. The process manager README also states the residual: a compromised Open Runtime still answers every system call, supplies program bytes, and holds app thread control blocks.

On AArch64 the network bridge (component 28) and the file bridge (component 29) hold the socket pages and Storage's window. The Open Runtime forwards those calls and maps none of those pages. The 32-bit Open Runtime still keeps sockets and `/data` itself.

The Sentinel (component 26) decides Open Runtime policy in its own address space. The Sentinel README states that this split does not constrain a compromised Open Runtime, which supplies every input.

Display alone maps scanout. The compositor README states that the Open Runtime cannot draw over the trusted band, lock screen, passcode pad, or permission prompts, and is handed none of their touches.

VioletOS documents two verification layers for the Moto G Play 2024 (`fogona`): a capability-graph checker over the C supervisor wiring, and Rust proofs of compositor, frame-ledger, and VMA (virtual memory area) invariants ([docs/formal-verification.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/docs/formal-verification.md)). Runtime routing policy is checked with Kani ([runtime/verify/README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/runtime/verify/README.md)). The formal-verification page states that the patched Fogona SMP kernel falls outside seL4 proof coverage.

An earlier spike used Microkit 2.4.0 and a map checker on a two-domain QEMU image ([spikes/sel4-isolation/README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/spikes/sel4-isolation/README.md)). The production boot path is the custom loader and supervisor. The qemu64 bring-up README states "No seL4 elfloader, no Microkit."

### Comparison

lerux isolation is a static Microkit layout. VioletOS isolation starts from a static catalog of system processes and then adds a dynamic app pool. lerux keeps every guest program inside a protection domain that was declared before boot. VioletOS runs Linux programs in seL4 address spaces created after boot, with syscall translation in the Open Runtime. Both trees keep device MMIO in the process that owns the device. VioletOS documents a stronger phone-shaped trusted path (Display, passcode, consent). lerux documents a workstation-shaped trust map and records remaining isolation-smoke gaps.

## Drivers

### lerux

Drivers are userspace protection domains. On the LionsOS images a driver owns the device, virtualisers multiplex clients, and a network copier moves received frames. The client does not map the device queue ([ADR-011](../decisions/007-012/011-lionsos-structures.md), [net-topology.md](../guide/quality/net-topology.md)).

QEMU device-framework images use virtio-blk, virtio-net, and, on the browser image, virtio-gpu. Remaining virtio boards still attach `virtio-net-driver` or `virtio-pci-driver`. Metal and lab drivers named in the tree include PL011, the Intel I217-V (`sddf-e1000e-driver`), AHCI (Advanced Host Controller Interface), NVMe (Non-Volatile Memory Express), xHCI (eXtensible Host Controller Interface), MT7921 Wi-Fi, Bluetooth, GENET, and eMMC (embedded MultiMediaCard). The Z97 desk image maps the I217-V path and leaves the Serial ATA controller unmapped ([AGENTS.md](../../AGENTS.md), [context.md](../guide/overview/context.md)).

lerux does not program the Intel display engine or the Polaris display engine on the Z97 desk. Firmware leaves a linear framebuffer ([ADR-013](../decisions/013-014/013-desk-intel-scanout.md)).

### VioletOS

The README states that only the service that owns a device can touch it. Named services include Touch, Display, Storage, Radio, Power, Audio, Camera, USB Diagnostics, the Bluetooth service, the network bridge, and the file bridge.

Target backends live under `targets/`. QEMU uses fixtures and virtio disks. The Moto G Pure uses Novatek touch over SPI (Serial Peripheral Interface), eMMC, MediaTek Wi-Fi, audio, and the PMIC (power-management integrated circuit). The Moto G Play 2024 uses Chipone touch, UFS (Universal Flash Storage), and Qualcomm Wi-Fi.

[docs/gpu-video.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/docs/gpu-video.md) states that everything VioletOS draws is drawn by the CPU (central processing unit). The PowerVR GPU is unused. On the AArch64 Moto G Pure, Display can show the Open Runtime's surface as one overlay layer, and the supervisor programs an M4U table that confines what the display engine reads. [docs/cellular.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/docs/cellular.md) states that VioletOS has no cellular radio support. [docs/biometrics.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/docs/biometrics.md) states that there is no fingerprint or face unlock.

### Comparison

Both trees put drivers in userspace seL4 processes. lerux's live QEMU path follows the LionsOS driver / virtualiser / copier split. VioletOS's phone path is one service per device, with Radio also hosting lwIP and, on the handset, Bluetooth HCI (Host Controller Interface). lerux documents x86 PC devices and a laptop Wi-Fi bring-up. VioletOS documents phone touch, display, audio, camera, and Wi-Fi. Neither tree documents a GPU compositor as a shipped driver. VioletOS documents that its GPU is unused. lerux documents that a GPU compositor, Wayland, and libvmm are out of scope ([context.md](../guide/overview/context.md)).

## Userspace

### lerux

Guest protection domains are `#![no_std]` Rust crates using `sel4-microkit` ([ARCHITECTURE.md](../guide/overview/ARCHITECTURE.md), [AGENTS.md](../../AGENTS.md)). New device and filesystem connections use `lerux-sddf`, a `#[repr(C)]` copy of LionsOS 0.4.0 headers. Blocking input and output uses `lerux-cothread`. `lerux-posix` is a file-descriptor and socket library over those queues. It is not a C library and not a Linux ABI.

The interactive surface is a serial shell on most images, a QEMU graphics menu on `qemu_virt_aarch64_browser_sddf`, and the Ladybird-shaped domains on `qemu_virt_aarch64_ladybird`. The Z97 and Swift images paint an on-screen shell. JavaScript and WebAssembly are approved. Ordinary WebAssembly runs through `wasmi` in `lerux-wasm` ([ADR-012](../decisions/007-012/012-ordinary-webassembly.md)).

Host tooling is `std` Rust in `tools/lerux-cli`. System descriptions are composed from board tables, templates, and profile channel lists ([ADR-001](../decisions/001-006/001-in-tree-system-generation.md)).

### VioletOS

Built-in system components are small `no_std` Rust programs. Runtime gives them Subscribe, Get, and Execute over a 14-word IPC (inter-process communication) message ([runtime/README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/runtime/README.md)).

Open apps are ordinary Linux ARM programs: Rust `std`, C, Go, or a `#!/bin/python3` script in `/apps`. The Open Runtime answers their Linux system calls. There is no Linux kernel in the stack ([runtime/open/README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/runtime/open/README.md), [docs/open-app-model-rfc.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/docs/open-app-model-rfc.md)). Documented facilities include W^X (write XOR execute), demand paging, signals, `fork`, `execve`, a musl dynamic loader for a named interpreter, `/dev/violet/{screen,events,sys,audio}`, and a default-deny manifest policy.

The supervisor is C. Radio's handset socket path includes C lwIP glue. The Bluetooth README says the host logic is plain Rust and also lists `crypto.c`.

A native SDL simulator exists for layout experiments. It is a host process, not the seL4 image.

### Comparison

lerux userspace is a static set of Rust protection domains with no Linux ABI. VioletOS keeps a `no_std` system set and adds a Linux-compatible open-app personality so existing ARM toolchains can run. That is the largest userspace difference. lerux's `lerux-posix` offers a small descriptor table to guest Rust. VioletOS's Open Runtime offers a Linux syscall surface to unmodified ARM binaries.

## Boot

### lerux

Microkit assembles `loader.img` from protection-domain ELFs and the kernel ([ARCHITECTURE.md](../guide/overview/ARCHITECTURE.md)). ARM and RISC-V boards produce `loader.img`. The Raspberry Pi 4 install path loads that image from U-Boot ([boards.md](../hardware/boards/boards.md)).

x86 metal and QEMU boots use a GRUB (GRand Unified Bootloader) UEFI (Unified Extensible Firmware Interface) ISO (optical disc image). GRUB loads `/boot/mb2-stub.elf`. After `ExitBootServices` the stub copies the seL4 kernel to 1 MiB and starts it. The stub paints the mode bar, the first picture that trampoline makes: white glyphs on a blue strip across the firmware linear framebuffer ([ADR-014](../decisions/013-014/014-uefi-mb2-stub.md), [AGENTS.md](../../AGENTS.md)).

Host image integrity is a SHA-256 sidecar, with optional ed25519 signatures. Measured boot and a hardware root of trust stay out of scope ([security.md](../guide/overview/security.md)).

### VioletOS

The VioletOS loader checks the handoff, prepares memory, and starts seL4, which launches the supervisor ([boot/loader/README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/boot/loader/README.md)). Handset images use the Android boot format. The Moto G Pure path is documented through Motorola LK (Little Kernel).

[docs/verified-boot.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/docs/verified-boot.md) records the chain. On QEMU the loader checks a signed manifest for the kernel and the root task, and a rollback floor. On the handset the Motorola bootloader is unlocked. The AArch64 handset loader checks a `MOTO` manifest and has no stored floor. The page states that this catches corruption, and that an unlocked bootloader still starts a replaced image. The 32-bit handset loader checks no signature.

The supervisor checks each package signature and version floor before it runs a package ([system/package-manager/README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/system/package-manager/README.md)). Open apps in `/apps` are not catalog packages and are not covered by that signature.

### Comparison

lerux boot is Microkit's loader, plus an x86 trampoline because the 64-bit seL4 ELF is linked at 1 MiB. VioletOS boot is a custom loader into a custom supervisor, packaged as a phone boot image on metal. VioletOS documents signed boot manifests and catalog rollback. lerux documents host-side digests and optional signatures, and leaves measured boot open.

## Networking

### lerux

On the device-framework images the client owns smoltcp. A driver, a transmit virtualiser, a receive virtualiser, and one copier move frames. Those images have no `net-server` ([net-topology.md](../guide/quality/net-topology.md)). The fetch shell brings up DHCP (Dynamic Host Configuration Protocol), connects, and can fetch with `lerux-tls`. The Ladybird image uses `request_server` as the network client. The Z97 image uses the I217-V path; `xh` and `ping` ask `request_server`.

QEMU smokes use user-net. The smoke HTTPS server and certificate authority stay on the host fixture named `host`. Public names on the desk session use the Mozilla roots ([AGENTS.md](../../AGENTS.md)).

The Swift radio path is a separate metal bring-up: `setup-wifi`, scan marks, and a documented gap between `ping ok` and applications on the internet ([context.md](../guide/overview/context.md)).

### VioletOS

Radio owns Wi-Fi. On the handset it drives the chip, joins a network, and runs lwIP. Settings scans and joins. WPA2-Personal is documented as tried on the phones named in the README. WPA3-Personal and 802.1X are documented as host-tested and not tried on a real access point ([services/radio/README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/services/radio/README.md)).

On AArch64, open-app TCP (Transmission Control Protocol) and UDP (User Datagram Protocol) sockets go through the network bridge to Radio, or in QEMU to a Mac relay. DNS (Domain Name System) for open apps uses stand-in addresses in `198.18.0.0/15`. TLS for open apps is rustls in the app. Radio's own HTTPS test client is a separate TLS 1.2 stack.

Phone Internet is a Wi-Fi network hosted by the handset; an iPhone companion relays TCP through SOCKS5. VioletOS has no native cellular data path ([docs/cellular.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/docs/cellular.md)). A WireGuard service is documented for the AArch64 Moto G Play 2024 and is marked as needing a physical trial before handset claims ([docs/wireguard-vpn.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/docs/wireguard-vpn.md)).

Bluetooth LE (Low Energy) is documented on the Moto G Pure while Wi-Fi is joined. QEMU has no Bluetooth controller.

### Comparison

lerux networking is a client-owned smoltcp stack behind LionsOS queues, first on QEMU virtio and then on named metal NICs. VioletOS networking is a phone Radio service with lwIP, a socket bridge, and companion relays. lerux documents Ethernet and a laptop Wi-Fi survey. VioletOS documents station Wi-Fi, Phone Internet, and an unfinished cellular story. Both trees document TLS in userspace. The stacks differ: rustls in the lerux client, rustls in VioletOS open apps, and a separate Radio HTTPS client.

## Storage and files

### lerux

The live filesystem image is `qemu_virt_aarch64_fs_sddf`. `fatfs` speaks `fs_cmd_t` and keeps a 16-bit File Allocation Table in `sddf-fatfs`. A path is 8.3 components. The shell is the filesystem client. `lerux-posix` maps those commands onto descriptors ([AGENTS.md](../../AGENTS.md), [ADR-011](../decisions/007-012/011-lionsos-structures.md)).

The Swift ISO shell uses the same File Allocation Table code on a RAM volume. The NVMe disk is not formatted. The Inspiron AHCI disk is left unmapped. Config keys on the fetch image live under `CONFIG/` on that volume.

### VioletOS

Storage serves built-in apps a small private file store, and serves open apps `/data` as VioletFS: folders, names up to 255 bytes, quotas, and a journal. `/data` and installed apps are encrypted with XTS-AES-256. A passcode unwraps the volume key. Metadata integrity is checked. File data is not covered. The handset root key is a secret on the same storage and is not hardware-bound ([services/storage/README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/services/storage/README.md), [docs/encryption-at-rest.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/docs/encryption-at-rest.md)).

On AArch64 the file bridge holds `/data` and applies the path rule again. Installed apps live in a separate encrypted extent.

### Comparison

lerux storage is a small FAT (File Allocation Table) volume for a shell and config files. VioletOS storage is a phone data volume with encryption, a passcode, quotas, and an app store. lerux does not document encryption at rest. VioletOS documents it and also documents the remaining integrity and hardware-root gaps.

## Display, input, and the interactive surface

### lerux

QEMU software pixels are in scope. A GPU compositor is not ([ADR-009](../decisions/007-012/009-interactive-surface.md)). The QEMU console image paints the classic VGA (Video Graphics Array) text page at `0xb8000`: eighty columns by twenty-five rows, each cell a character byte and a color byte. `console-driver` writes that page for the on-screen menu. On a UEFI boot of the Z97 desk the motherboard HDMI (High-Definition Multimedia Interface) port scans the Intel linear framebuffer, so those cells are not the picture on that port.

The Z97 image paints the Arch sign-on into the firmware framebuffer. Typing `ladybird` hands that buffer to `browser_ui`. The Swift panel paints a shell band and device rows. The QEMU Ladybird image paints a 320 by 64 page through virtio-gpu queues.

### VioletOS

Display is the compositor and the trusted UI. The top 32 rows are a system band. Built-in apps draw into a private 240 × 400 surface. Open apps map a 720 × 1600 buffer. Touch is owned by the Touch service and read first by Display. The power key, passcode, and lock screen are documented phone behaviours.

### Comparison

lerux's interactive surface is a workstation and bring-up console, plus a small browser frame. VioletOS's interactive surface is a phone compositor with a trusted band and a lock screen. Both currently paint in software for the pictures they document as shipped, with VioletOS also documenting one handset overlay layer.

## Browser and agent

### lerux

The browser is modelled on Ladybird's engine shape and process isolation and rewritten in Rust. It is not a port of the Ladybird, Chromium, or WebKit C++ sources ([context.md](../guide/overview/context.md), [ADR-009](../decisions/007-012/009-interactive-surface.md)). On `qemu_virt_aarch64_ladybird` the domains are `web_content`, `request_server`, `image_decoder`, and `browser_ui`. JavaScript and WebAssembly are in [lerux-ladybird/PLAN.md](../../lerux-ladybird/PLAN.md). The shell browser image is a smaller fetch-and-paint path.

The agent is `sddf-agent` on `qemu_virt_aarch64_agent_sddf`. The shell `sddf-grok` sends tool requests over a shared page. Isolation is the protection-domain set ([AGENTS.md](../../AGENTS.md)).

### VioletOS

Ladybird Browser is a pre-installed open app. It links Ladybird's own HTML tokenizer and tree builder from a pinned Ladybird commit, and writes the DOM (Document Object Model), style, layout, and chrome in Rust. Scripts are not run. Images are placeholder boxes. Forms are not submitted ([apps/open/ladybird/README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/apps/open/ladybird/README.md)). The process manager README mentions Ladybird helper processes and shared libraries, which is the Linux-program shape of that app.

Violet Agent is an open app. It pairs with Violet Agent for macOS, talks through a relay, and can install apps the Mac builds ([apps/open/agent/README.md](https://github.com/Immortal-Protocols/VioletOS/blob/main/apps/open/agent/README.md)).

### Comparison

Both trees have a Ladybird-named browser and an agent. lerux rewrites the engine in `no_std` Rust and splits fetch, decode, paint, and chrome across protection domains. VioletOS hosts a Linux open app that reuses Ladybird's parser crate. lerux's agent is a protection domain with a local tool page. VioletOS's agent is a phone app paired to a Mac.

## Updates, packages, and recovery

lerux packages are host-side: `lerux package` merges profile fragments and rebuilds `loader.img`. The guest cannot install a package. Microkit does not load an arbitrary ELF at runtime ([context.md](../guide/overview/context.md), [boards.md](../hardware/boards/boards.md)).

VioletOS has an on-device package manager for catalog components, signed packages, version floors, and trial rollback. Open apps can be installed by the agent. Full-system A/B updates are documented, with target-specific slot behaviour. A catalog fault can restart the managed group.

## What VioletOS documents that lerux does not

These items are named in the VioletOS tree. They are listed so the comparison does not silently drop them. They are not proposals for lerux.

- Phone hardware: touch, audio, camera, power key, battery, SMP sleep.
- Linux ABI open apps, including CPython.
- Trusted phone UI, passcode, and consent prompts.
- Encryption at rest and VioletFS.
- On-device catalog install and A/B system update.
- Bluetooth host, Phone Internet, and a Fogona WireGuard path.
- Violet Shield telemetry and scoring.
- Companion apps on iPhone and Mac.
- Capability-graph verification of the Fogona supervisor wiring.

lerux documents items VioletOS does not: Microkit, LionsOS queue layouts, x86 UEFI boot through `mb2-stub`, the Z97 Intel framebuffer path, the Swift MT7921 survey, and a `no_std` Ladybird-shaped process split.

## Uncertainty

- VioletOS kernel READMEs and the main README disagree on whether AArch64 is the default and whether the AArch64 kernel is QEMU-only. This page follows the main README for the default and records the disagreement.
- The 32-bit kernel README still says the AArch64 kernel lives beside it "for QEMU only." The AArch64 kernel README and the Moto G Pure README document a handset AArch64 boot.
- The supervisor README says the timekeeper's kernel side "has not run yet" and "The handset has never run it." The main README says the AArch64 timekeeper runs, including on the Moto G Pure. This page does not resolve that conflict.
- VioletOS documents WPA3 and Enterprise joins as host-tested only. Handset claims on this page stay at what the README table marks verified.
- VioletOS documents WireGuard as needing a physical Fogona trial.
- The qemu64 bring-up image is not the full system. The full AArch64 QEMU system is a separate target in the same README.
- This page did not read every VioletOS source file. A behaviour that exists only in code and is absent from the documents cited above is unmarked here.
- This page did not rebuild or boot either system.
- lerux [security.md](../guide/overview/security.md) still describes some postcard servers and profile tiers. [context.md](../guide/overview/context.md) and ADR-011 say the live device-framework images use LionsOS queues. Where those pages differ, this comparison follows the live-image statements in context.md, AGENTS.md, and ADR-011, and treats security.md as the Phase 60 trust-map record.
- lerux's claim that the kernel is formally verified is taken from context.md and security.md. This page does not independently confirm the SDK configuration against a verified seL4 platform.

## Summary

lerux and VioletOS both run userspace on seL4 and both keep drivers out of the kernel. After that the architectures diverge.

lerux is a static Microkit system: unmodified seL4 16.0.0, Rust protection domains, LionsOS queues, no Linux ABI, and a workstation or bring-up shell. VioletOS is a phone system: patched seL4 17.0.0, a C supervisor, one process per device, a dynamic Open Runtime for Linux ARM apps, a compositor with a trusted band, and handset Wi-Fi, storage, and boot images.

The shared Ladybird and agent names hide different implementations. lerux rewrites a Ladybird-shaped browser as protection domains. VioletOS ships Ladybird's parser inside a Linux open app. lerux's agent is a local protection domain. VioletOS's agent is a paired phone app.

No adoption decision is recorded here.
