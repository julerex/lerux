# PLAN.md — lerux roadmap

Last updated: 2026-11-10. Numbered phases 1–82 below are done. The active rewrite is [plan-lionsos.md](plan-lionsos.md). Milestones 1 through 18 of that plan are done. The metal target being driven is the Acer Swift X SFX14-41G (`swift_sfx14_41g`), milestones 24–29 of that plan. The Gigabyte Z97-D3H desk page and the [Physical RPi4 lab](#physical-rpi4-lab-hardware-gated) stay secondary. JavaScript and WebAssembly are approved. The browser is modelled on Ladybird's engine shape and process isolation and rewritten in Rust, not a port of the Ladybird, Chromium, or WebKit C++ sources. Arch parity for the Swift, the Z97, and the Pi is [plan-metal-parity.md](plan-metal-parity.md).

## Phase 1 — Bring-up

- [x] Pivot from Redox kernel to seL4 + Microkit
- [x] `just fetch` / `just build-sdk` / `just run` for aarch64 virt
- [x] Single hello protection domain
- [x] CI smoke test in Docker

## Phase 2 — Multi-PD IPC

- [x] Serial driver PD (PL011 on virt) — `userspace/pds/sddf-serial/serial-driver/`
- [x] Two-PD system with Microkit channels (hello client + serial_driver)
- [x] Board-templated `.system` files — `userspace/systems/templates/` + `lerux system`

## Phase 3 — x86_64

- [x] Microkit board: `x86_64_generic` (QEMU generic PC; not `qemu_x86_64`)
- [x] `x86_64-sel4-microkit.json` target spec in `support/config/boards/targets/`
- [x] `BOARD=x86_64_generic just run` (NS16550 COM1 driver PD over I/O port 0x3f8)

## Phase 4 — Utilities

- [x] `lerux-logging` — debug-print and serial-IPC sinks on `sel4-logging`
- [x] `lerux-ipc` — typed postcard RPC re-exports (`sel4-microkit-simple-ipc`)
- [x] `lerux-sync` — notification mutex aliases on `sel4-sync`
- [x] Virtio block/net driver PDs (`virtio-blk-driver`, `virtio-net-driver`) on `qemu_virt_aarch64_virtio`

## Phase 5 — CI & Ops

- [x] x86_64 smoke job in GitHub Actions
- [x] Virtio smoke job in GitHub Actions
- [x] Single SDK build (`MICROKIT_BOARDS=qemu_virt_aarch64,x86_64_generic`) shared across smoke jobs
- [x] GHA caching for workspace, SDK, and per-board `build/` targets
- [x] `just test-all` local CI mirror

## Phase 6 — Virtio block I/O

- [x] Map client DMA + blk ring buffers into a client PD
- [x] Read block 0 from `support/disk.img` via shared ring buffers
- [x] Extend `just test-virtio` to verify block data

## Phase 7 — x86 serial IRQ/RX

- [x] COM1 IRQ in x86 system template
- [x] IRQ-driven RX in `ns16550.rs`

## Phase 8 — Custom IPC and minimal services

- [x] `lerux-interface-types` crate with postcard RPC messages
- [x] `echo-server` + `echo-client` PDs using `lerux-ipc`
- [x] Optional: timer/RTC/init PD vertical slice (`pl031-driver`, `boot-init`, `sp804-driver`)

## Phase 9 — RISC-V bring-up

- [x] Microkit board: `qemu_virt_riscv64` (QEMU RISC-V virt)
- [x] `riscv64-sel4-microkit.json` target spec in `support/config/boards/targets/`
- [x] NS16550 MMIO serial driver PD at `0x1_000_0000` (PLIC IRQ 10)
- [x] `BOARD=qemu_virt_riscv64 just run` / `just test-riscv`
- [x] RISC-V toolchain + QEMU in Docker image
- [x] RISC-V smoke job in GitHub Actions

## Phase 10 — Virtio net I/O

- [x] Map virtio-net shared memory regions into hello PD
- [x] `sel4-shared-ring-buffer-smoltcp` client in hello
- [x] UDP TX smoke to QEMU user netdev (`10.0.2.2`)
- [x] Extend `just test-virtio` to expect `virtio-net: TX ok`

## Phase 11 — Cross-arch services and net RX

- [x] Echo IPC on `qemu_virt_riscv64_echo` (`just test-riscv-echo`)
- [x] Virtio block/net on `qemu_virt_riscv64_virtio` (`just test-riscv-virtio`; QEMU needs `bus=virtio-mmio-bus.N`)
- [x] TCP loopback RX smoke (`virtio-net: TCP RX ok`) on virtio boards
- [x] RTC smoke on `qemu_virt_aarch64_init` (`just test-init`)

## Phase 12 — SP804 timer in init smoke

- [x] Wire `sp804-driver` into `init.system.template` (MMIO `0x90d0000`, IRQ 43)
- [x] `boot-init` reads elapsed time via `TimerClient` after RTC
- [x] Patched QEMU for virt SP804 (`lerux install sp804-qemu`; rust-sel4 `arm-virt-sp804` patch)
- [x] `just test-init` expects `lerux-init: timer ok` and `lerux-init: init ok`

## Phase 13 — Ops and docs

- [x] GHA cache for patched QEMU (`deps/toolchains/qemu-sp804`) on init smoke job
- [x] README: full smoke matrix, init board section, SP804 QEMU note
- [x] `install-qemu-sp804.sh`: reuse build tree when install binary missing but configure done
- [x] Plan/README/justfile comment hygiene

## Phase 14 — Cross-arch echo and init parity

- [x] x86 echo IPC smoke (`x86_64_generic_echo`, `just test-x86-echo`)
- [x] `echo-x86.system.template` (COM1 ioport + IOAPIC IRQ)
- [x] CI matrix job `x86-echo`
- [x] Cross-arch smoke parity documented (init remains aarch64-only)

### Cross-arch smoke parity

| Smoke | aarch64 | RISC-V | x86 |
|-------|---------|--------|-----|
| Serial hello | yes | yes | yes |
| Echo IPC | yes | yes | yes |
| Virtio blk/net | yes | yes | yes |
| Init RTC+timer | yes | yes | yes |
| Debug (fault parent) | yes | yes | yes |
| Isolation (crash then FS) | yes | yes | no |
| Composed init+virtio | yes | no | no |
| HTTP over virtio-net | yes | yes | yes |
| Block IPC service | yes | yes | yes |
| Net IPC service | yes | yes | yes |

Init: aarch64 uses PL031 + SP804 (patched QEMU); RISC-V uses Goldfish RTC + `rdtime` (stock QEMU); x86 uses CMOS RTC + TSC (stock QEMU). See Phase 56 / `just test-init{,-riscv,-x86}`.

## Phase 15 — Composed aarch64 system

- [x] `composed.system.template`: boot-init + hello + init drivers + virtio drivers (7 PDs)
- [x] Board `qemu_virt_aarch64_composed` (`just test-composed`)
- [x] `boot-init` uses serial IPC for RTC/timer; `hello` uses virtio with debug-print (serial-driver is single-client)
- [x] Patched SP804 QEMU + virtio blk/net in one smoke test
- [x] CI matrix job `composed` with SP804 QEMU cache
- [x] boot-init notifies hello before virtio probe (avoids serial/debug interleaving)

## Phase 16 — Docs and CI hardening

- [x] [`docs/hardware/boards/boards.md`](../../hardware/boards/boards.md) — board/QEMU reference table
- [x] [`docs/guide/ops/ci.md`](../../guide/ops/ci.md) — pipeline, smoke matrix, caches, troubleshooting
- [x] README trimmed; links to detailed docs
- [x] SP804 QEMU built once in **sdk** job (init/composed smoke only restore)
- [x] QEMU cache includes install prefix + source tree + tarball
- [x] Cache save on smoke failure (`if: always()` for `build/`)
- [x] Workflow concurrency (cancel stale runs); `permissions: contents: read`
- [x] Smoke jobs verify SP804 QEMU binary is executable after cache restore

## Phase 17 — HTTP over virtio-net

- [x] `http-server` PD: smoltcp TCP listen on `:8080`, `GET /` → `200 OK` body `lerux: HTTP ok`
- [x] `http-virtio.system.template` — serial + virtio-net + http-server (no blk)
- [x] Board `qemu_virt_aarch64_http` (`just test-http`); host `curl` via QEMU `hostfwd` `18080→8080`
- [x] `http-composed.system.template` — boot-init + init drivers + virtio-net + http-server (6 PDs)
- [x] Board `qemu_virt_aarch64_http_composed` (`just test-http-composed`); boot-init notify gate before net
- [x] `lerux test` HTTP smoke checks (`--curl URL EXPECT` via `lerux smoke`)
- [x] CI matrix jobs `http` and `http-composed` (12 smoke jobs total)

## Phase 18 — x86 PCI virtio

- [x] `virtio-pci-driver` PD — combined virtio-blk + virtio-net over PCI ECAM on q35
- [x] `lerux-virtio-hal` + `lerux-virtio-pci` crates (ECAM, I/O ports, shared HAL)
- [x] `virtio-hello-x86.system.template` — hello + serial + virtio-pci-driver
- [x] Board `x86_64_generic_virtio` (`just test-x86-virtio`); blk MBR read + net TX + TCP RX (host echo on 18080)

## Phase 19 — x86 HTTP inbound (hostfwd)

- [x] `x86_64_generic_http` uses `virtio-pci-driver` (net-only) instead of standalone `virtio-net-driver`
- [x] `http-virtio-x86.system.template` — virtio PCI driver IRQ channel 3, shared ring layout with virtio hello
- [x] `http-server` net poll: drain device ring in a loop, UDP TX priming, listen on all guest addresses
- [x] `just test-x86-http` — serial `lerux-http: listening` then host `curl` via `hostfwd` `18080→8080`
- [x] CI matrix job `x86-http` (13 smoke jobs total)

## Phase 20 — CI and docs hygiene

- [x] CI matrix job `x86-virtio` (`just disk-img && just test-x86-virtio`; 14 smoke jobs total)
- [x] Document Phase 18 in plan; fix cross-arch virtio parity table (x86 → yes)
- [x] Sync smoke job counts across README, ci.md, and context.md

## Phase 21 — x86 HTTP notification fix

- [x] Remove `wait_for_inbound` init-time polling workaround in `http-server` (virtio-pci IRQ channel 3 + ring notify path is reliable post-init)
- [x] Simplify `drive_net` to one notification-driven poll round (+ post-serve flush)
- [x] Update x86 HTTP operational docs (guest returns from `init()` after `listening`; inbound via driver notifications)

## Phase 22 — RISC-V HTTP over virtio-net

- [x] `http-virtio-riscv.system.template` — serial + virtio-net + http-server (MMIO bus.1 at `0x10_002_000`)
- [x] Board `qemu_virt_riscv64_http` (`just test-riscv-http`); host `curl` via QEMU `hostfwd` `18080→8080`
- [x] `riscv64_http` QEMU profile in `lerux-cli` (net-only, no `disk.img`)
- [x] HTTP port cleanup covers aarch64, RISC-V, and x86 QEMU hostfwd on 18080
- [x] CI matrix job `riscv-http` (15 smoke jobs total)
- [x] Cross-arch HTTP parity table updated (RISC-V → yes)

## Phase 23 — Block service over IPC

- [x] `BlockRequest` / `BlockResponse` in `lerux-interface-types` (Poll-based async RPC)
- [x] `blk-server` PD — virtio ring-buffer client + postcard RPC server
- [x] `blk-client` PD — reads LBA 0, logs MBR signature
- [x] `blk.system.template` / `blk-riscv.system.template` / `blk-x86.system.template`
- [x] Boards `qemu_virt_aarch64_blk`, `qemu_virt_riscv64_blk`, `x86_64_generic_blk`
- [x] `virtio-pci-driver` blk-only board feature for x86
- [x] `just test-blk` / `just test-riscv-blk` / `just test-x86-blk`
- [x] CI matrix jobs `blk`, `riscv-blk`, `x86-blk` (18 smoke jobs total)

## Phase 24 — Multi-client serial driver

- [x] Lerux-owned serial `HandlerImpl` with `multi-client-2` feature (two IPC clients on composed boards)
- [x] Second serial channel in `composed.system.template` and `http-composed.system.template`
- [x] `hello` / `http-server` use `serial-ipc` on composed boards (no debug-print workaround)
- [x] Channel renumbering when `composed-sync` + `serial-ipc` are both enabled
- [x] Echo boards: `echo-server` on serial IPC (multi-client-2; serial driver priority 4 on echo layouts)

## Phase 25 — Composed block service

- [x] `blk-composed.system.template`: boot-init + init drivers + blk-server/client + virtio-blk
- [x] Board `qemu_virt_aarch64_blk_composed` (`just test-blk-composed`)
- [x] `blk-client` composed-sync: probe block after boot-init notify
- [x] CI matrix job `blk-composed` (19 smoke jobs total)

## Phase 26 — Block write over IPC

- [x] `BlockRequest::WriteSector` and `BlockResponse::Ok` in `lerux-interface-types`
- [x] `blk-server` issues virtio write operations; `blk-client` verifies sector-1 round-trip
- [x] QEMU blk profiles mount `disk.img` read-write (`read-only=off`) for write smoke coverage
- [x] Smoke expects `lerux-blk: write round-trip ok` on all blk boards (aarch64, RISC-V, x86, composed)

## Phase 27 — Net service over IPC

- [x] `NetRequest` / `NetResponse` in `lerux-interface-types` (UdpTx + Poll async RPC)
- [x] `net-server` PD — virtio-net ring-buffer client + postcard RPC server
- [x] `net-client` PD — UDP TX to QEMU user netdev (`10.0.2.2`) via IPC
- [x] `net.system.template` — serial + virtio-net + net-server/client
- [x] Board `qemu_virt_aarch64_net` (`just test-net`)
- [x] CI matrix job `net` (20 smoke jobs total)

## Phase 28 — Cross-arch net IPC

- [x] `net-riscv.system.template` / `net-x86.system.template`
- [x] Boards `qemu_virt_riscv64_net`, `x86_64_generic_net`
- [x] `virtio-pci-driver` net-only board feature for x86
- [x] `just test-riscv-net` / `just test-x86-net`
- [x] CI matrix jobs `riscv-net`, `x86-net` (22 smoke jobs total)

## Phase 29 — Composed net service

- [x] `net-composed.system.template`: boot-init + init drivers + net-server/client + virtio-net
- [x] Board `qemu_virt_aarch64_net_composed` (`just test-net-composed`)
- [x] `net-client` composed-sync: probe net after boot-init notify
- [x] CI matrix job `net-composed` (23 smoke jobs total)

## Phase 30 — Grand composed IPC

- [x] `ipc-composed.system.template`: boot-init + init drivers + blk-server/client + net-server/client + virtio-blk/net (10 PDs)
- [x] Board `qemu_virt_aarch64_ipc_composed` (`just test-ipc-composed`)
- [x] Serial driver `multi-client-3` (boot-init, blk-client, net-client)
- [x] Notify chain: boot-init → blk-client → net-client (sequential probes)
- [x] CI matrix job `ipc-composed` (24 smoke jobs total)

## Phases 31–38 — Non-POSIX workstation (QEMU MVP done)

Roadmap toward a minimal “Arch-like” workflow (profiles, init, shell, FS, network) **without** POSIX, glibc, or unmodified Linux binaries. A “package” is a PD crate pinned in a **system profile**; installing means reassembling `loader.img`, not `fork`/`exec`.

Tracer-bullet order: FS (32) → TCP/fetch (31) → shell (34) → supervisor (33) → profiles (35) → ops (36) → HW slice (37) → ported apps (38).

### Cross-stack smoke parity

| Capability | QEMU virt | Real HW (RPi4) |
|------------|-----------|----------------|
| Serial hello | yes | yes (`rpi4b_4gb`, `hardware-rpi4` profile) |
| Block IPC | yes | yes (`rpi4b_4gb_blk`, `emmc2-driver`; workstation uses same driver) |
| Net IPC (UDP TX) | yes | yes (`rpi4b_4gb_net`, `genet-driver`; workstation uses same driver) |
| Net TCP + DNS | yes | no (workstation `fetch` is UDP demo only) |
| Filesystem IPC | yes | yes (`rpi4b_4gb_workstation`; deploy+seed+hw-serial) |
| Interactive shell | yes | yes (`rpi4b_4gb_workstation`; scripted ls/pwd/ip on hw-serial) |
| Logging / config | yes | yes (workstation profile) |
| Edit TUI | yes | yes (workstation profile) |
| Profile-based build | yes | yes (`workstation-rpi4`, `hardware-rpi4`, hello/net/blk slices) |

Open on-device items (REPL sign-off, GENET TCP/DNS/DHCP) live in [Physical RPi4 lab](plan-arch.md#physical-rpi4-lab-hardware-gated).

## Phase 31 — Net service v2 (TCP + DNS)

- [x] Extend `NetRequest` / `NetResponse`: `TcpConnect`, `TcpSend`/`TcpRecv`, `DnsResolve` (poll-based async RPC)
- [x] Extend `net-server` with smoltcp TCP client + static DNS (`host` → `10.0.2.2` for QEMU smoke)
- [x] `fetch-client` PD — HTTP GET over net IPC
- [x] Board `qemu_virt_aarch64_fetch` (`just test-fetch`); smoke expects `lerux-fetch: 200`
- [x] Host `lerux http-one 8081` helper for fetch smoke; CI matrix job `fetch` (25 smoke jobs total)

## Phase 32 — Filesystem server

- [x] `FsRequest` / `FsResponse` in `lerux-interface-types` (`Open`, `Read`, `Write`, `ListDir`, `Stat`, `Create`, `Poll`)
- [x] `lerux-fs` crate + `fs-server` PD — virtio-blk client + `LERUXFS1` on-disk format (LBAs 1+)
- [x] `fs-client` PD — write/read round-trip smoke
- [x] Board `qemu_virt_aarch64_fs` (`just test-fs`); smoke expects `lerux-fs: round-trip ok`
- [x] CI matrix job `fs` (32 smoke jobs in CI; `just test-all` runs 34 boards)

## Phase 33 — Supervisor + service graph

- [x] Evolve `boot-init` → `supervisor` PD (rename + workspace): RTC/timer + generalized init
- [x] `SupervisorRequest` / `SupervisorResponse` (Reboot, ListServices, ServiceStatus, GetTime)
- [x] `workstation.system.template`: supervisor + fs-server + net-server + drivers (with IPC channels)
- [x] Board `qemu_virt_aarch64_workstation` (`just test-workstation`); smoke expects `lerux-supervisor: ready`
- [x] Supervisor exercises FS mount + net up in init; serves IPC to shell
- [x] Generalize notify / multi-client serial preserved

## Phase 34 — Shell and core utilities

- [x] `shell` (lerux-shell) PD: full serial REPL (read/echo/line buffer via serial IPC client)
- [x] Commands: ls, cat <path>, write <path> <data>, time, ps, reboot, fetch (demo via net), echo, help
- [x] Shell calls fs-server/net-server/supervisor via typed IPC for commands
- [x] Included in workstation profile (template + board pds list + serial/fs/net/sup wiring)
- [x] Smoke test covers shell ready + service calls + prompt (scripted REPL testable via serial)
- [x] “add a ported app” checklist documented in `docs/guide/overview/context.md`

## Phase 35 — System profiles and packages

- [x] `support/config/boards/profiles/*.toml` — named PD sets + template + channel manifest (e.g. `minimal`, `server`, `workstation`)
- [x] `lerux profile list|build|diff` in `lerux-cli`
- [x] Profile `workstation` (and others) bootable via `lerux profile build <name>` (reproduces loader.img from the pinned source tree state)
- [x] A package = one PD crate + interface-types version + optional profile fragment; publish = CI ELF artifact + pin → Phase 40

## Phase 36 — Logging, config, and ops

- [x] `log-server` PD — multiplex serial + ring buffer; `LogRequest::Append` / `Subscribe` / `GetRecent`
- [x] `config-server` PD (FS-backed under /config/ for net and boot keys; baseline implementation using existing fs-server)
- [x] Shell `dmesg` via log IPC; supervisor persists boot log to FS (`/boot.log`)
- [x] Updated workstation profile + serial multi-client-3 + logging sinks (server feature) + priority wiring for PPCs
- [x] Smoke + `just check` + `just check-pd` pass

## Phase 37 — Real hardware slice

- [x] One target board (`rpi4b_4gb`): serial console via PL011; `BOARD=rpi4b_4gb just image`
- [x] `hardware-rpi4.toml` profile (basic hello slice); full storage+net use native drivers (virtio dropped when native exist)
- [x] Smoke subset on hardware / manual gate: `BOARD=rpi4b_4gb just test` (and `lerux test`) now does full image build + prints manual verification guidance. `run` also supported for image+instructions. (No auto QEMU; real device or future HW CI.)
- [x] Native driver PD skeletons: `genet-driver` (RPi4 bcm2711-genet-v5) and `emmc2-driver` (bcm2711-emmc2); board entries `rpi4b_4gb_net` / `rpi4b_4gb_blk`; templates `net-genet-rpi.system.template`, `blk-emmc-rpi.system.template`. Stubs allow init + basic TX/block read completion for manual smoke parity. Full register/DMA/MDIO/ADMA impl → Phase 39.

## Phase 38 — Optional TUI apps (ported only)

- [x] Cherry-pick `edit` TUI app with clear IPC boundary (`EditRequest`/`EditResponse` via `lerux-interface-types`)
- [x] `edit` PD: FS load/save + editing state machine; shell proxies keys (Ctrl-S save, Ctrl-Q quit, basic insert/bs/enter/arrows) and renders view
- [x] Wired into `workstation` profile + system template + smoke

### MVP done (Phases 31–38 on QEMU)

- [x] Profile `workstation` boots supervisor + FS + net + shell + log + config + edit
- [x] Shell lists/reads/writes files, `fetch`es a URL, `dmesg`, and launches `edit`
- [x] Host `lerux profile build workstation` (and list/diff) reproduces `loader.img` from the current pinned tree
- [x] CI smoke covers workstation (incl. edit PD init) + `edit` command path (basic)

## Phase 39 — RPi4 workstation (complete)

Bring the QEMU workstation stack to real hardware on `rpi4b_4gb`.

- [x] `workstation-rpi4` profile + `workstation-rpi4.system.template` + `rpi4b_4gb_workstation` board
- [x] `emmc2-driver`: SDHCI PIO block read/write + virtio_blk ring IPC + `GetBlockDeviceLayout`; clock/CMD41/4-bit bus hardening
- [x] `genet-driver`: Linux GENET v5 register map, ring-16 DMA descriptors, MDIO/INTRL2/IRQ enable
- [x] Optional serial-capture HW CI harness: `LERUX_HW_SERIAL=/dev/ttyUSB0 BOARD=rpi4b_4gb_workstation just test`
- [x] Image build verified (`BOARD=rpi4b_4gb_workstation just image`); procedure + empty result grid in [docs/hardware/boards/boards.md](../../hardware/boards/boards.md#rpi4-workstation-install-path-phase-52)

On-device REPL sign-off is [Physical RPi4 lab](plan-arch.md#physical-rpi4-lab-hardware-gated).

## Phase 40 — Packages and more apps (complete)

- [x] Phase 35 follow-up: package = PD crate + interface-types version + profile fragment; `lerux package` CLI + `support/packages/` + `support/config/policy/package-pins.toml`; CI ELF artifact job
- [x] Additional ported apps: `top` (supervisor `ServiceList` IPC), `chat-client` (UDP chat + shell proxy), `http-file-browser` (FS + net TCP listen IPC)
- [x] Workstation profile wires chat + http-fs; smoke expects + hostfwd curl for directory listing

## Phase 41 — System generation ✅

In-tree SDF composition in `lerux-cli` ([ADR-001](../../decisions/001-006/001-in-tree-system-generation.md)):

- Structured `[[channel]]` manifests in profiles; workstation templates are channel-free layout bodies
- `render_system` = board `system_vars` + template layout + generated channels
- `lerux profile sdf|emit-channels|check-channels|diff` (SDF delta included)
- Docs: [`system-generation.md`](../../guide/overview/system-generation.md), [`plan-au-ts.md`](../radio/plan-au-ts.md)

## Phase 42 — Serial virtualiser ✅ (workstation)

`serial-driver` (device-only) + `serial-virt` on workstation profiles ([ADR-002](../../decisions/001-006/002-serial-virtualiser.md)). Other boards keep the combined multi-client driver. Smoke green.

## Phase 43 — Net sDDF topology ✅

Apps on `NetRequest` via `net-server`; QEMU virtio-net **unified-dma** on aarch64, RISC-V, and x86 PCI (no separate client_dma MR in the driver SDF). [ADR-003](../../decisions/001-006/003-net-virtualiser.md), [`net-topology.md`](../../guide/quality/net-topology.md).

## Phase 44 — FS backends ✅ (FAT slice)

`LERUXFS2` is default (`just test-fs`). Alternate **FAT16** backend (`lerux-fat`, `backend-fat`, `just test-fs-fat`) supports hierarchical directories, VFAT long names, and multi-cluster files. NFS remains stretch — [`plan-au-ts.md`](../radio/plan-au-ts.md).

## Phase 45 — Service async ✅

Stackless coop async for service PDs ([ADR-004](../../decisions/001-006/004-service-async.md), `lerux-service-async`). `fs-server` LERUXFS2 format runs as a `SingleTask` future; clients keep `Poll` RPC.

## Phase 46 — Debug PD ✅

Microkit hierarchy fault parent + crash child (`just test-debug`); QEMU gdbstub docs ([`debug.md`](../../guide/ops/debug.md), [ADR-005](../../decisions/001-006/005-debug-pd.md)). libgdb deferred (needs forked seL4/Microkit).

## Phase 47 — Hardware CI harness ✅

`support/config/boards/smoke-expects.toml`, `lerux test --mode hw-serial`, board locks, `just test-hw`, optional self-hosted workflow ([`ci.md`](../../guide/ops/ci.md)).

## Phase 48 — Workstation QoS ✅

Service-class PD priorities and Microkit PPC rules; [`qos.md`](../../guide/quality/qos.md), [ADR-006](../../decisions/001-006/006-workstation-qos.md).

## Phase 49 — Performance baselines ✅

`just bench` / `lerux bench`: echo RTT, blk IOPS, UDP TX PPS on QEMU; [`bench.md`](../../guide/quality/bench.md).

## Phase 50 — Filesystem v2 (core done)

LERUXFS2 + hierarchical IPC (see [`plan-arch.md`](plan-arch.md) Phase 50 for full checklist).

- [x] Extend `FsRequest` / `FsResponse`: `Mkdir`, `Unlink`, `Rename`, path-scoped `ListDir`, `Stat.is_dir`; path grammar on `MAX_FS_PATH` (48)
- [x] **LERUXFS2**: free-map allocation, multi-sector contiguous files (≤256 KiB, Phase 62), directory sectors, auto-create parents on `Create`/`Mkdir`; legacy LERUXFS1 volumes reformat on mount
- [x] Shell: `mkdir` / `rm` / `mv` / `cd` / `pwd`; chunked `write`/`cat`; cwd-relative paths
- [x] Smokes: `just test-fs` (hierarchy + multi-sector), `just test-fs-fat` (hierarchy + LFN + multi-cluster), `just test-workstation`
- [x] FAT stretch: multi-cluster files (≤16 KiB / 32 clusters; `just test-fs-fat`)
- [x] FAT subdirs / LFN (cluster directories + VFAT names)
- [x] Host-backed FS via disk inject ([Phase 63](plan-qemu.md#phase-63--host-backed-fs-qemu-virtfs--9p), [ADR-008](../../decisions/007-012/008-host-backed-fs.md)). NFS and virtio-9p stay deferred.

## Phase 51 — Network stack v2 (core done)

- [x] DHCP client (smoltcp) with static fallback; log `lerux-net: dhcp ok` / `static`
- [x] Real DNS socket; static `host`/`dns` aliases for smokes
- [x] Dual TCP (client + listen); `NetRequest::GetIface` + shell `ip`
- [x] Smokes: `just test-net`, `just test-fetch`, `just test-workstation`
- [x] TLS outbound via `tls-proxy` + rustls ([ADR-007](../../decisions/007-012/007-tls-proxy.md)); `just test-fetch-tls`
- [x] Full multi-client op queue (Phase 64)
- [x] Unified-dma on x86 PCI + RISC-V virtio (Phase 61). GENET is [Physical RPi4 lab](plan-arch.md#physical-rpi4-lab-hardware-gated)

## Phase 52 — Hardware closeout (core done)

Install-media path for RPi4 workstation (see [`boards.md`](../../hardware/boards/boards.md#rpi4-workstation-install-path-phase-52), [`plan-arch.md`](plan-arch.md)):

- [x] `lerux deploy` / `just deploy-rpi4 DEST=…` — copy `loader.img` + `lerux-uboot.txt`
- [x] First-boot: format LERUXFS2 → `mkdir /config` → seed `net.*`/`hostname` → log `first-boot seed ok`
- [x] hw-serial expects expanded (fs/net/seed); **scripted REPL** (`ls`/`pwd`/`ip`) after boot match
- [x] Docs: install path table, failure modes, empty checklist result grid

On-device sign-off is [Physical RPi4 lab](plan-arch.md#physical-rpi4-lab-hardware-gated).

## Phase 53 — Shell + core utilities (core done)

- [x] Built-ins: `stat` `df` `ping` `uptime` `clear` `history` (+ existing fs/net/sys)
- [x] Pager for `cat`/`dmesg` (`-- more --`)
- [x] `help` / `help -l` and boot log `lerux-shell: cmds=…`
- [x] `FsRequest::DiskInfo`, `SupervisorRequest::GetUptime`
- [x] Smokes: workstation expects `cmds=`; hw-serial scripts `help -l` + `df`

## Phase 54 — Config, secrets, boot policy (core done)

- [x] Schema: [`docs/guide/ops/config.md`](../../guide/ops/config.md) + `CFG_*` in interface-types
- [x] Seed **missing** keys only; `boot.seeded`; policy log `config hostname=… net.mode=…`
- [x] Shell: `config get|set|list|del`, `hostname`; secrets under `/config/secrets/`
- [x] Boot log rotate via `log.rotate` (`/boot.log` → `/boot.log.1`)
- [x] Host: `lerux config schema|defaults|seed-disk`
- [x] Hot-apply net.mode/static from config into live stack (`NetRequest::ApplyIface`; shell `config set net.*`; supervisor applies static at boot)

## Phase 55 — Package and profile UX (core done)

- [x] `lerux package search|install|remove` merges fragments into profiles
- [x] `package upgrade` / `--all` for rolling ELF pins + interface_types notes
- [x] Recipes: `dev-workstation`, `net-appliance` ([`docs/guide/ops/packages.md`](../../guide/ops/packages.md))
- [x] Channel auto-wiring by fragment channel `name`

## Phase 56 — Time and init parity (core done)

- [x] RISC-V: Goldfish RTC + `rdtime` timer PDs (`just test-init-riscv`)
- [x] x86: CMOS RTC + TSC timer PDs (`just test-init-x86`)
- [x] Supervisor `GetTime` / shell `time` path via stock `RtcClient`/`TimerClient` on all three arches
- [x] Static service-graph log lines + post-bring-up timer watchdog
- [x] Cross-arch smoke parity: init/time **yes** on aarch64, RISC-V, x86

## Phase 57 — Observability and ops (core done)

- [x] Tagged log ring + `dmesg --pd` / `-l`; `log.level` → log-server min filter
- [x] Service state + last error; shell `ps`/`top`/`status`
- [x] `lerux bench --check` thresholds; serial captures under `build/smoke-logs/`
- [x] `lerux diagnose` + CI smoke-serial artifacts; debug crash-dump line
- [x] Docs: [`ops.md`](../../guide/ops/ops.md)

## Phase 58 — App catalog (core done)

- [x] top polish, calc, fetch save, chat multi-room, http-fs v2 (MIME/PUT/HTML)
- [x] `backup` PD + package; packages: edit, chat, http-fs, backup, fetch-client
- [x] Docs: [`packages.md`](../../guide/ops/packages.md) catalog table

## Phase 59 — Multi-arch workstation (core done)

- [x] Profiles: `workstation-riscv`, `workstation-x86` (+ existing aarch64/RPi4)
- [x] Boards + templates + QEMU: `qemu_virt_riscv64_workstation`, `x86_64_generic_workstation`
- [x] CI smokes `workstation-riscv` / `workstation-x86`
- [x] Docs: [`platforms.md`](../../hardware/boards/platforms.md) tiers

## Phase 60 — Security posture (core + stretch A–D done)

Threat model + automated isolation smoke. Full checklist: **[`plan-arch.md`](plan-arch.md)**, doc: **[`security.md`](../../guide/overview/security.md)**.

- [x] Threat model / trust map ([`security.md`](../../guide/overview/security.md))
- [x] Isolation smoke: `qemu_virt_aarch64_isolation` / `just test-isolation` (crash-demo → fs-server still serves)
- [x] **Track A** — Capability audit: admin vs reduced profiles; config `secret.*` ACL; `lerux profile audit`
- [x] **Track B** — Dependency pin security-update runbook ([`security.md`](../../guide/overview/security.md#dependency-pins-and-security-update-runbook-track-b))
- [x] **Track C** — Host-side `loader.img` SHA-256 sidecars; `lerux digest` / `verify-image`; deploy verifies by default
- [x] **Track D** — QoS abuse checks: `lerux profile check-qos` + workstation concurrent-boot smoke (`qos ok`); MCS deferred

Stretch order and exit criteria: **[`plan-arch.md` § Phase 60 stretch sequence](plan-arch.md#stretch-sequence-2026-07-21)**.

| Phase | Theme | Status |
|-------|--------|--------|
| 50 | Filesystem v2 (multi-sector, dirs, unlink/rename) | core done (FAT hierarchy/LFN done; host inject in Phase 63; NFS and 9p deferred) |
| 51 | Network stack v2 (DHCP, DNS, multi-conn, TLS) | core done (multi-client queue done in Phase 64; GENET stays in the physical lab) |
| 52 | Hardware closeout (RPi4 deploy + seed + harness) | core done (on-device gate → [Physical RPi4 lab](plan-arch.md#physical-rpi4-lab-hardware-gated)) |
| 53 | Shell + core utilities | core done |
| 54 | Config, secrets, boot policy | core done (net hot-apply done) |
| 55 | Package/profile UX (pacman-like host CLI) | core done |
| 56 | Time/init cross-arch parity | core done |
| 57 | Observability and ops | core done |
| 58 | App catalog | core done |
| 59 | Multi-arch workstation profiles | core done |
| 60 | Security posture | core + stretch A–D done (MCS deferred; image signing shipped in Phase 67) |
| 61–70 | QEMU-only workstation deepening | done — [`plan-qemu.md`](plan-qemu.md) |
| 71–80 | Interactive surface (browser + agent) | done — [`plan-interactive.md`](plan-interactive.md) |
| 81 | Signed Wasm runtime | done — [ADR-012](../../decisions/007-012/012-ordinary-webassembly.md); `sddf-program`, `just test-program-sddf` |
| 82 | Z97 on-screen shell | done — `just test-x86-console`; `just make-lerux-iso` |

## Phases 61–70 — QEMU-only workstation deepening ✅

Completable **without a board**. Living checklist: **[`plan-qemu.md`](plan-qemu.md)**. Hardware stays in [Physical RPi4 lab](plan-arch.md#physical-rpi4-lab-hardware-gated). The following program, [phases 71–80](#phases-71-80--interactive-surface), is done.

## Phase 61 — QEMU DMA parity ✅

- [x] `unified-dma` on x86 `virtio-pci-driver` (drop distinct client-DMA MR)
- [x] RISC-V virtio-net matches aarch64 (Hal + bounce in `virtio_net_driver_dma`)
- [x] Host test: QEMU net boards have no `virtio_net_client_dma` MR
- [x] GENET remains lab-only

## Phase 62 — Filesystem v3 ✅

- [x] LERUXFS2 files **≥ 256 KiB** (512-sector contiguous extent + in-place grow)
- [x] `MAX_FS_PATH` = 128 (postcard `path_len` stays compatible)
- [x] FAT documented as 16 KiB small-file alternate
- [x] `just test-fs` writes/reads 20 KiB + long path

## Phase 63 — Host-backed FS ✅

- [x] [ADR-008](../../decisions/007-012/008-host-backed-fs.md): disk inject (`lerux fs-host seed`); 9p deferred
- [x] Board `qemu_virt_aarch64_fs_host`; `just test-fs-host`
- [x] Guest `/host/hello.txt` via existing FS IPC

## Phase 64 — Multi-client net queue ✅

- [x] Per-client in-flight slot + FIFO in `net-server`
- [x] Second client is queued, not rejected with the other’s `Pending`
- [x] `just test-net` (workstation overlap logs `lerux-net: multi-client ok` when it happens)

## Phase 65 — Serial virtualiser v2 ✅

- [x] Per-client TX queues in `serial-virt`
- [x] Echo (aarch64 + RISC-V) uses `serial-virt`; x86 echo stays combined
- [x] `just test-echo` expects `serial-virt: per-client tx`

## Phase 66 — QEMU arch parity ✅

- [x] `just test-debug-riscv` / `just test-debug-x86`
- [x] `just test-isolation-riscv` (x86 FS isolation deferred)
- [x] Debug yes on aarch64, RISC-V, x86

## Phase 67 — Asymmetric image signing ✅

- [x] `lerux keygen` / `sign` / `verify-image --require-sig`
- [x] Smoke key under `support/payload/fixtures/keys/`; not measured boot

## Phase 68 — TLS roots and cert tool ✅

- [x] `webpki-roots` optional on `tls-proxy`; smokes stay on smoke CA
- [x] Shell `cert list|show|trust`; `cert.*` under `/config/certs/`

## Phase 69 — Batch runner ✅

- [x] Shell `run` / `source [-k]`
- [x] Workstation writes and runs `/batch/smoke.lerux`; expect `lerux-shell: batch ok`

## Phase 70 — QEMU developer loop ✅

- [x] `lerux run|test --gdb` / `--snapshot`; monitor already on stdio
- [x] Benches stay aarch64; FAT via `just test-fs-fat`
- [x] Documented in [`ops.md`](../../guide/ops/ops.md)

| Phase | Theme | Status |
|-------|--------|--------|
| 61 | QEMU DMA parity (x86 PCI + RISC-V virtio) | done |
| 62 | Filesystem v3 (size + paths) | done |
| 63 | Host-backed FS (QEMU inject) | done |
| 64 | Multi-client net queue | done |
| 65 | Serial virtualiser v2 | done |
| 66 | QEMU arch parity (debug / isolation) | done |
| 67 | Asymmetric image signing | done |
| 68 | TLS roots + cert tool | done |
| 69 | Batch runner (on-disk shell scripts) | done |
| 70 | QEMU developer loop | done |

Near-term priority for 61–70 was **61 → 62 → 64**. That program, [phases 71–80](#phases-71-80--interactive-surface), and [phases 81–82](#phases-81-82--follow-ons) are done. The metal target being driven is the Acer Swift X in [plan-lionsos.md](plan-lionsos.md) milestones 24–29. The Z97 desk page and the [Physical RPi4 lab](#physical-rpi4-lab-hardware-gated) stay secondary.

## Phases 71–80 — Interactive surface ✅

QEMU-only **browser + agent** program. The browser is modelled on Ladybird's engine shape and process isolation and rewritten in Rust. It is not a port of the Ladybird, Chromium, or WebKit C++ sources. Steal Grok Build’s tool loop; do not port C++/std binaries. JavaScript and WebAssembly are approved ([ADR-012](../../decisions/007-012/012-ordinary-webassembly.md), [`../lerux-ladybird/PLAN.md`](../../../lerux-ladybird/PLAN.md)). Living checklist: **[`plan-interactive.md`](plan-interactive.md)**. ADR: **[ADR-009](../../decisions/007-012/009-interactive-surface.md)**. Milestone 17 of [plan-lionsos.md](plan-lionsos.md) stays; it removed the postcard guest model and did not remove these domains.

## Phase 71 — ADR + domain language ✅

- [x] [ADR-009](../../decisions/007-012/009-interactive-surface.md): QEMU software framebuffer; static Ladybird PDs; Grok-shaped agent as PDs
- [x] Glossary in [`context.md`](../../guide/overview/context.md)
- [x] Remaining ceilings listed in [`plan-interactive.md`](plan-interactive.md)

## Phase 72 — Display + input (QEMU ramfb) ✅

- [x] `display-server` owns ramfb; apps present via shared bitmap MR (no display MMIO)
- [x] `DisplayRequest` + serial `InputEvent` v1
- [x] `just test-display` (`lerux-display: pattern ok`)

## Phase 73 — Request-server PD ✅

- [x] `request-server` is the only HTTP client of `tls-proxy` / `net-server` on new boards
- [x] `HttpRequest` / `HttpResponse`; smoke `request-client` (later `web-content` / `agent`) gets **no** `NetClient`
- [x] `just test-request` against `lerux https-one` (`lerux-http: fixture ok`)

## Phase 74 — HTML + DOM (`lerux-html`) ✅

- [x] `no_std`+`alloc` subset tokenizer/tree builder
- [x] Fixtures under `support/payload/fixtures/browser/`
- [x] `just test-html` (`lerux-html: nodes=8`)

## Phase 75 — CSS subset + layout + paint ✅

- [x] CSS subset: `color`, `background-color`, `font-size`, `display: block|inline`, `margin`, `padding`, `width`. Author `<style>` + a tiny UA sheet
- [x] Block-flow layout only (no flex, grid, floats, positioning)
- [x] Paint RGB888 into the shared bitmap MR (`lerux-web` + `paint-demo`)
- [x] Host: fixture → PPM. Guest: `just test-paint` (`lerux-web: paint ok`)

## Phase 76 — `browser-ui` + one `web-content` ✅

- [x] Serial `open <url>`; one tab; no JS
- [x] Profile `browser` / `just test-browser` (`lerux-browser: paint ok`)

## Phase 77 — Agent runtime + `grok-one` stub ✅

- [x] Host `lerux grok-one` (scripted tool-calls; not live xAI)
- [x] `agent` PD tool-loop via `request-server`
- [x] `just test-agent-runtime` (`lerux-agent: runtime ok`)

## Phase 78 — Agent serial TUI ✅

- [x] Fullscreen ANSI; shell `grok` PPC
- [x] Scripted serial smoke (`lerux-agent: chrome ok`)

## Phase 79 — Agent tools ✅

- [x] Read / Write / Edit / ListDir / Search / Execute (on-disk `echo` batch) / WebFetch
- [x] `just test-agent` (`lerux-agent: tools ok`)
- [x] No `fork`/`exec`, MCP, or Landlock

## Phase 80 — Joint `workstation-interactive` ✅

- [x] One profile: display + request-server + browser + agent
- [x] Agent `browse` → `web-content` (still no NIC map)
- [x] `just test-interactive` (`lerux-agent: interactive ok`)

| Phase | Theme | Status |
|-------|--------|--------|
| 71 | ADR + domain language | done — [ADR-009](../../decisions/007-012/009-interactive-surface.md) |
| 72 | Display + input (QEMU ramfb) | done — `just test-display` |
| 73 | Request-server PD | done — `just test-request` |
| 74 | HTML + DOM (`lerux-html`) | done — `just test-html` |
| 75 | CSS subset + layout + paint | done — `just test-paint` |
| 76 | `browser-ui` + one `web-content` | done — `just test-browser` |
| 77 | Agent runtime + `grok-one` stub | done — `just test-agent-runtime` |
| 78 | Agent serial TUI | done — `just test-agent-runtime` |
| 79 | Agent tools (fs / shell / fetch) | done — `just test-agent` |
| 80 | Joint `workstation-interactive` | done — `just test-interactive` |

Interactive-surface program (71–80) is complete. JS, GPU, extra tabs, and live xAI stay off this list.

## Phases 81–82 — Follow-ons ✅

These two landed after phase 80 and are recorded here. The on-guest compiler is still ahead of this list. Native disk and Ethernet are [Milestones 19–22](plan-lionsos.md#milestone-19--advanced-host-controller-interface-disk).

## Phase 81 — Signed Wasm runtime ✅

2026-09-25. A static Microkit image cannot install a new native ELF after boot. [ADR-010](../../decisions/007-012/010-program-runtime.md) fixes the module format and the executor so a later on-guest compiler has a target.

- [x] `LRW1`: magic, version 1, a Wasm payload of at most 4096 bytes, and an ed25519 signature over the header and payload. The smoke key is `support/payload/fixtures/keys/smoke.ed25519.pub`. Unsigned bytes are not instantiated.
- [x] `lerux-prog` interprets the closed subset host `rustc` emits for `support/payload/fixtures/prog/smoke.rs` (`wasm32-unknown-unknown`). Sections and opcodes outside that subset fail before `start`. The only import is `lerux.log`; the runtime calls export `start`.
- [x] `program-runtime` is untrusted. It GETs `https://host:8443/smoke.lrw` from `lerux https-one` through `request-server`. It holds no `NetClient` or `TlsClient` and maps no DMA or MMIO. One runtime domain is reserved in the image.
- [x] Host `lerux prog pack` writes `support/payload/fixtures/prog/smoke.lrw`.
- [x] Board `qemu_virt_aarch64_program`. `just test-program` expects `lerux-prog: ran`.

The on-guest compiler (a protection domain that reads a small Rust subset and emits this Wasm) is still ahead. `pc_z97_d3h` has no NIC, so this fetch stays on QEMU. The live runtime is `wasmi` in `lerux-wasm` on `sddf-program`. `just test-program-sddf` expects `program: rejected` and then `lerux-wasm: ran`. [ADR-010](../../decisions/007-012/010-program-runtime.md) is superseded by [ADR-012](../../decisions/007-012/012-ordinary-webassembly.md). `wasmtime` and a second runtime domain stay out.

## Phase 82 — Z97 on-screen shell ✅

2026-09-26. The Gigabyte Z97-D3H image shows a shell on the monitor. This desk page stays secondary. The metal target being driven is the Acer Swift X. COM1 remains the log. Install path: [`boards.md`](../../hardware/boards/boards.md#gigabyte-z97-d3h-install-path).

- [x] `console-driver` owns the VGA text page at `0xb8000` (blue field, `hello lerux` on the first line) and the PS/2 keyboard (data `0x60`, command `0x64`, IRQ1). CRTC ports `0x3d4`/`0x3d5` place a block cursor on the shell line.
- [x] The shell’s channel 0 speaks the serial byte protocol to `console-driver`. `log-server` still forwards the log to COM1 (`0x3f8`).
- [x] Profile `pc-console`. Template `console-pc.system.template`. PDs: `shell`, `log-server`, `serial-driver`, `console-driver`.
- [x] Board `pc_z97_d3h` is the metal image. Board `x86_64_generic_console` is the same image under QEMU q35 with `qemu.qmp`.
- [x] Local commands on that image: `echo`, `help`, `pwd`, `clear`, `history`, `calc`, `qos`. A command that needs fs, net, or the supervisor prints `unavailable`.
- [x] `just test-x86-console` injects PS/2 qcodes for `echo hi` and expects `lerux-shell: prompt` then `lerux-shell: cmd=echo hi`. Metal serial smoke expects `lerux-shell: prompt`.
- [x] `just make-lerux-iso` writes the hybrid Limine ISO `build/pc_z97_d3h/lerux.iso` and does not write a disk. UEFI Limine Multiboot 2-boots `/boot/mb2-stub.elf` with modules `/boot/sel4.elf` and `/boot/loader.img`. x86 QEMU smokes and `iso --boot-test` boot that file under OVMF.

Native disk and Ethernet are [Milestones 19–22](plan-lionsos.md#milestone-19--advanced-host-controller-interface-disk), so `ls` and `fetch` stay unavailable on this image. The UEFI USB entry is the documented metal path via `mb2-stub` and 64-bit `sel4.elf` ([ADR-014](../../decisions/013-014/014-uefi-mb2-stub.md)). The monitor path is the VGA text page on the firmware boot VGA card. On this desk the cable is on the motherboard HDMI port, and the desk-browser spec sets Initial Display Output to `IGFX`. There is no Polaris or `amdgpu` driver. See [boards.md](../../hardware/boards/boards.md#vga-text-on-the-rx-560).

The same image also arms one USB HID boot keyboard on the xHCI controller at PCI `00:14.0` (root ports, boot protocol). `just test-x86-usb-kbd` types `echo hi` through qemu-xhci. When that keyboard is armed, the shell reads it and leaves PS/2 bytes unread. With no USB boot keyboard, `just test-x86-console` is unchanged.

| Phase | Theme | Status |
|-------|--------|--------|
| 81 | Signed Wasm runtime (`sddf-program`) | done — [ADR-012](../../decisions/007-012/012-ordinary-webassembly.md); `just test-program-sddf` |
| 82 | Z97 VGA shell + PS/2 + Limine ISO | done — `just test-x86-console`; `just make-lerux-iso` |

## Physical RPi4 lab (hardware-gated)

Secondary. The metal target being driven is the Acer Swift X. This lab is on-device work extracted from Phases 39, 51, and 52. Software for those phases is done. Canonical checklist: **[`plan-arch.md` § Physical RPi4 lab](plan-arch.md#physical-rpi4-lab-hardware-gated)**.

- [ ] Lab REPL sign-off (`ls` / `cat` / `fetch` / `edit`) + fill [boards.md](../../hardware/boards/boards.md#rpi4-workstation-install-path-phase-52) grid
- [ ] `just test-hw` on real metal
- [ ] GENET: TCP + DNS + DHCP (`fetch` is UDP-demo-only on HW)
- [ ] Unified-dma on `genet-driver`
- [ ] Optional second SBC after RPi4 is reliable

## Version alignment

| Component | Version |
|-----------|---------|
| seL4 | 16.0.0 |
| Microkit | 2.3.0 |
| rust-sel4 | v5.0.0 |