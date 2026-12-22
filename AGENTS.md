# AGENTS

Instructions for LLM agents writing Rust in this repository.

Read [docs/guide/overview/context.md](docs/guide/overview/context.md) first for domain terms (protection domain, Microkit, board features, rust-sel4).

## Writing to a person

Spell out acronyms. `.cursor/rules/expand-acronyms.mdc` is that rule. The three names below are not acronyms. A person still cannot see what they refer to. In a message to a person, name the program and the picture in the same sentence. Do not say "the stub", "the mode bar", or "`0xb8000`" alone. Leave those words unchanged in code, commit subjects, and serial strings.

- The stub is `support/boot/mb2-stub`, packed as `/boot/mb2-stub.elf`. GRUB (GRand Unified Bootloader) loads that file. After `ExitBootServices` it copies the seL4 kernel to 1 MiB and starts it. It is the boot trampoline on the Unified Extensible Firmware Interface (UEFI) image. It is not a placeholder and not a test double.
- The mode bar is the first paint that trampoline makes. White glyphs on a blue strip across the top of the firmware linear framebuffer. The glyphs are one line, `fb 0xADDR pitch PITCH WIDTHxHEIGHT rR gG bB`. That line is the display mode the firmware left behind. It is the same picture as "the mode line" and "the blue framebuffer line". It is not the shell and not a progress bar. On this Z97 desk, a Linux modeset that shares the Intel aperture base is a different picture from the mode bar, and the mode bar stays the firmware mode the image paints.
- `0xb8000` is the classic Video Graphics Array (VGA) text page. Eighty columns by twenty-five rows. Each cell is a character byte and a color byte. `console-driver` writes that page for the on-screen menu. On a UEFI boot of this Z97 desk the motherboard High-Definition Multimedia Interface (HDMI) port scans the Intel linear framebuffer, so those cells are not the picture on that port.

## Scope

- Applies to all Rust files (`**/*.rs`) in this repo.
- Two contexts with different rules:
  - **Userspace** (`userspace/`) — `#![no_std]` protection domains and shared crates on seL4 Microkit
  - **Host tooling** (`tools/lerux-cli/`) — `std` build and test orchestration on the developer machine
- Favor correctness and matching existing patterns over drive-by refactors.
- Do not modify upstream trees in `deps/workspace/`.

## General idiomatic Rust

Apply to all Rust code unless a context-specific section overrides.

- Prefer borrowing (`&T`, `&str`, `&[T]`) over `.clone()` unless ownership transfer is required.
- Prefer `?` and `let … else { … }` over deep `match` chains for early exit.
- Prefer iterator pipelines for pure transforms; use `for` when `break`, `continue`, or side effects dominate.
- Import order: `core`/`alloc` → external crates → workspace / `lerux-*` → `crate::` / `super::`.
- Prefer `From` / `Into` / `TryFrom` over manual bit-twiddling conversions.
- Use `#[expect(clippy::…)]` with a one-line rationale instead of blanket `#[allow]`.
- **Channel numbers come from the profile manifest**, not freehand magic. Use named `const` `Channel` values that match `support/config/boards/profiles/*.toml` `[[channel]]` ends (and the composed SDF). Run `lerux profile check-channels` after renumbering; see Phase 41 / ADR-001 / `docs/guide/overview/system-generation.md`. An sDDF image with no profile keeps the channel ids in the system template and copies them into the config struct. The protection domain reads that struct. See [LionsOS queues](#lionsos-queues-lerux-sddf).
- Match existing naming: `HandlerImpl`, `SERIAL_DRIVER`, `*_DRIVER` channel constants.
- Keep comments purposeful (`why`, invariants, safety); remove stale commentary.
- Link TODOs to issues: `// TODO(#NNN): …`.

## Protection domains (`userspace/pds/**`)

Match the style already used in PD crates such as `sddf-shell` and `hello`.

### Crate attributes and entry

```rust
#![no_std]
#![no_main]

use sel4_microkit::{protection_domain, Channel, Handler, Infallible, MessageInfo};

const CLIENT: Channel = Channel::new(1);

#[protection_domain]
fn init() -> HandlerImpl {
    // init sinks, drivers, log readiness
    HandlerImpl
}
```

- Every PD `main.rs` uses `#![no_std]` and `#![no_main]`.
- Entry is `#[protection_domain] fn init() -> HandlerImpl` (or equivalent handler type).
- IRQ and notification handling uses `impl Handler for HandlerImpl` with `type Error = Infallible`.

### Panics and `unwrap`

`unwrap()` and `expect()` are acceptable in PD init and top-level handlers when failure is unrecoverable (firmware convention). Prefer `expect("invariant message")` over bare `unwrap()`. Use `unreachable!()` for channels that cannot arrive per the `.system` layout.

Do not drive-by refactor existing `unwrap` sites unless the task requires it.

### IPC

- New queue and filesystem code uses `lerux-sddf` (`serial_queue_t`, `fs_cmd_t`, and the other headers named in ADR-011). Do not add a postcard message.
- Milestone 17 stays in [docs/plans/core/plan-lionsos.md](docs/plans/core/plan-lionsos.md). It removed `lerux-interface-types` and `lerux-ipc` with the postcard guest model. It did not remove the Ladybird-shaped domains or the postcard servers the browser specs still name. Example pattern: `userspace/pds/sddf-app/sddf-shell/src/main.rs`.

### Logging

- Use `lerux_logging::serial` or `lerux_logging::debug` sinks.
- Apply `lerux_logging::default_filter` where noisy `sel4_sys` targets should be suppressed.

### Board features

- Gate platform-specific code with `#[cfg(feature = "board-…")]` in source and matching features in `Cargo.toml`.
- Never hardcode a single platform in logic shared across boards.
- Enable `alloc` only when `sel4-microkit/alloc` (or a PD feature that pulls it in) is required; prefer stack or static buffers in hot paths.

## Shared userspace libraries (`userspace/crates/**`)

Stricter than PDs.

- Stay `#![no_std]` unless there is a strong reason not to.
- Document public items with `//!` / `///`, including IPC contracts and safety assumptions.
- Prefer `Result` in fallible APIs; avoid new `panic!` in library code.
- Re-export upstream rust-sel4 APIs rather than reimplementing them.
- Restrict `unsafe` to MMIO/HAL boundaries with documented invariants (see `lerux-virtio-hal`).
- Pin rust-sel4 via workspace git deps at `v5.0.0`; do not vendor copies.

## LionsOS queues (`lerux-sddf`)

Read [docs/plans/core/plan-lionsos.md](docs/plans/core/plan-lionsos.md) and [ADR-011](docs/decisions/007-012/011-lionsos-structures.md). One milestone per pass. Leave a postcard protection domain in place until that milestone's exit says to delete it. The serial example is `qemu_virt_aarch64_serial_sddf`: `serial_driver`, `serial_virt_tx`, `serial_virt_rx`, and `serial_client`. A missing header in the pinned LionsOS 0.4.0 checkout stops that milestone. Do not invent the struct.

### Config bytes

- Fill a `#[repr(C)]` config by zeroing it, then assigning fields. A struct literal leaves padding uninitialized, so two fills of `serial_connection_resource_t` do not compare equal: the `u8` `id` is padded out to the next pointer. `serial_config_from_bytes` is `unsafe` because a `bool` other than 0 or 1 is undefined behavior. The generator writes 0 or 1.
- The installed Microkit kit is 2.3.0. Do not objcopy a zero `#[link_section]` static. rustc places that static in `.bss`. Each protection domain `build.rs` writes `OUT_DIR/config.bin` from the `lerux-sddf::serial_image` constructors. The domain `include_bytes!` those bytes and copies them into an aligned value. `include_bytes!` has alignment 1. The host and the guest are both 64-bit little-endian, so the pointer-sized virtual addresses survive the copy.
- The protection domain compiles under `just check-pd` without a board build. It must not read files that `lerux-cli` writes during `build()`. `tools/lerux-cli/src/image/compose/serial_sddf.rs` writes the same bytes so a host test can compare them with the rendered system description.
- Block and filesystem configs use that same path. The constructors are `lerux-sddf::blk_image` and `lerux-sddf::fs_image`. `tools/lerux-cli/src/image/compose/fs_sddf.rs` writes the bytes the host test compares. `fatfs` writes `blk_client_config_t` and then `fs_server_config_t` into one `config.bin`. The shell writes `serial_client_config_t` and then `fs_image::shell_client_config()` into one `config.bin`. On `qemu_virt_aarch64_fs_sddf` that file continues with the timer client page and then the schedule page. On `qemu_virt_aarch64`, `qemu_virt_aarch64_web_sddf`, and `qemu_virt_aarch64_browser_sddf` that file continues with `net_image::shell_client_config()`. Each serial role on that image embeds its own serial config. `sddf-fs-client` still embeds `client_config()` and stays off the image. On `qemu_virt_aarch64_agent_sddf` the serial client is `sddf-grok` and embeds the serial client config only. The agent embeds `fs_image::shell_client_config()` and then `net_image::shell_client_config()`. It has no serial page. On `qemu_virt_aarch64_program_sddf` the program protection domain embeds the serial client page, the filesystem shell page, and the network shell page.
- Template virtual addresses use the same digit grouping as the Rust constants (`0x2_000_000`). `0x2_000_000` and `0x2000000` are the same number and different spellings.
- Copy a large config once during init. `serial_virt_tx_config_t` is several kilobytes, and the stack is `0x10_000`. Keep queue handles and channel ids in the handler.

### Channels, queues, and the serial device

- The device interrupt is not a field of `serial_driver_config_t`. The template `<irq id>` uses `DRIVER_IRQ_CHANNEL`.
- Implement `Handler::notified` on every protection domain that can be notified. Implement `Handler::protected` before setting `pp="true"`. Both defaults panic.
- Microkit zeroes shared pages, so `producer_signalled` starts at 0 and the consumer signals the producer. The client still implements `notified` when that signal only returns transmit space. After an enqueue, the producer notifies the consumer. The consumer notifies the producer only when the queue asks for that signal, then cancels it.
- Queue indexes use an acquire load for the index the other side writes and a release store for the index this side owns.
- The QEMU PL011 path reuses `sel4-pl011-driver`. Leave the baud alone. `Write::write` spins while the transmit FIFO is full, so the transmit drain does not arm a transmit interrupt. The C driver in `deps/workspace/lionsos/dep/sddf/drivers/serial/arm/uart.c` ORs `PL011_LCR_PARTY_EN` where a disable was intended. That OR enables parity. The Rust driver does not copy it.
- Crate and program names use hyphens (`sddf-serial-driver.elf`). Microkit protection-domain names use underscores (`serial_driver`). A search for `serial-driver.elf` also matches `sddf-serial-driver.elf`.
- `just test-serial-sddf` expects `lerux shell ready` from `serial_enqueue`. The client does not link `lerux-logging`. Keep that substring out of `expect` and `assert` messages.

## Cothreads (`lerux-cothread`)

Read Milestone 3 in [docs/plans/core/plan-lionsos.md](docs/plans/core/plan-lionsos.md). New blocking input and output uses `lerux-cothread`. Leave `lerux-service-async` in place for postcard servers.

- The root cothread is the Microkit kernel thread. Only the root calls `microkit_cothread_recv_ntfn`, and it calls that from `Handler::notified`. A worker blocks in `microkit_cothread_wait_on_channel` or `microkit_cothread_semaphore_wait`. `microkit_cothread_semaphore_signal` and `microkit_cothread_recv_ntfn` switch to the waiter before they return.
- Pass explicit stacks. The minimum is `MIN_STACK_SIZE` (`0x1000`). The smoke stacks are `0x4000`, 16-byte aligned, and live in static storage. There is no guard page.
- A contract break panics: a second init, a bad handle, a wait on the root, `recv_ntfn` from a worker, or destroying a blocked cothread. Spawn of a full pool returns `NULL_HANDLE`.
- Do not panic inside a cothread. Unwind across the context switch is unsafe. Put assertions on the root.
- Host tests take a process lock before they use the runtime. The runtime itself does not lock. A lock held across the switch deadlocks.
- The x86 context switch is Intel syntax. This rustc rejects `.intel_syntax` under `-D warnings`. RISC-V is not implemented.
- `just test-cothread` expects `cothread waiting` and then `cothread resumed`. Keep `lerux shell ready` out of that protection domain.

## Filesystem image (`qemu_virt_aarch64_fs_sddf`)

Read Milestones 4, 6, and 9 in [docs/plans/core/plan-lionsos.md](docs/plans/core/plan-lionsos.md). The postcard `fs-server`, `virtio-blk-driver`, and LERUXFS2 stay. The workstation shell in `userspace/pds/shell` stays.

- Protection domains are `blk_driver`, `serial_driver`, `blk_virt`, `serial_virt_tx`, `serial_virt_rx`, `fatfs`, `timer_driver`, and `shell`. Program names use hyphens (`sddf-blk-driver.elf`, `sddf-timer-driver.elf`, `sddf-shell.elf`). `sddf-fs-client` remains a workspace member. The image omits it because the shell already uses the one filesystem client queue.
- Block and filesystem virtual addresses start at `0x4_000_000`. Serial queues stay at `0x3_000_000` through `0x3_007_000`. The UART stays at `0x2_000_000`. Virtio memory-mapped input/output stays at `0x6_000_000_000` and the virtio direct-memory-access region stays at `0x8_000_000_000`.
- `io_or_offset` is a byte offset into the shared data region. `device_region_resource_t.io_addr` stays 0. Microkit assigns RAM physical addresses at load time, and this driver does not program that field.
- The QEMU user-net device has no driver. It occupies the first virtio-mmio slot so virtio-blk stays at `+0xc00` in the page at `0xa003000`, interrupt 78.
- `blk_driver` and `fatfs` map the data region. `blk_virt` forwards one client's queue entries and does not copy bytes. The partition is 0. The shell maps the four serial client regions and the three filesystem regions. It leaves the UART, the virtio memory-mapped input/output, and the block data region unmapped.
- Copy `blk_virt_config_t` once into a static. It is several kilobytes. Do not put it on the stack.
- The File Allocation Table code lives in `sddf-fatfs`. Do not depend on `lerux-fat`. That crate depends on `lerux-interface-types`. A path is 8.3 components separated by `/`, with an optional leading slash. `.`, an empty path, and `/` name the root. A nested create, write, and read are accepted. After format, and on a volume that is already formatted, `fatfs` creates root directory `CONFIG` and file `HOSTNAME` with the bytes `lerux` when that file is missing. A file may span clusters. A write may start at a non-zero offset and may cross a 512-byte sector. The file stays within 32 KiB.
- The shell and `fatfs` block in a cothread. Assertions stay on the root. Do not add `lerux-logging` or `lerux-interface-types` to `sddf-shell`. `just test-fs-sddf` expects `lerux shell ready` from `serial_enqueue`. Keep that substring out of `expect` and `assert` messages. Golden strings live in `support/config/boards/smoke-expects.toml`. The QEMU smoke writes each script step to the guest serial after the boot line.
- The one-shot init lines (`serial_driver: pl011`, `blk_driver: ready`, the virtualiser ready lines, and `fatfs: serving`) print before `lerux shell ready`. Leave them.
- Block queue `head` and `tail` stay plain `u32`. The consumer acquire-loads the index the other side writes. The producer release-stores the index it owns. The flexible array starts at `size_of` of the fixed prefix. Enqueue and dequeue do not read `plugged`. The field stays because the header has it. Capacity is 16, and the queue region is one page (`0x1000`). Enqueue returns -1 when the ring is full.
- `fs_completion_enqueue` zeros the `fs_msg_t` slot before it writes `fs_cmpl_t`. The completion is smaller than the command. Writing the completion alone leaves the rest of the slot uninitialized.
- `VirtIOBlk::capacity` counts 512-byte sectors. Transfer block N is virtio sector `N * 8`. Flush and barrier return success with `success_count` 0. They do not submit a virtio flush.
- Priorities and budgets are `blk_driver` 4 and 4000, `serial_driver` 4 and 4000, `blk_virt` 3 and 3000, `serial_virt_tx` 3 and 3000, `serial_virt_rx` 3 and 3000, `fatfs` 2 and 2000, `timer_driver` 5 and 5000, and `shell` 1 and 1000. The period equals the budget. `timer_driver` is passive. The two block and serial drivers share priority 4. Their interrupts differ: serial interrupt 33 and block interrupt 78, each bound to channel id 0 on its own driver. Notifying a higher-priority protection domain runs it before the caller reaches `wait_on_channel`. The channel semaphore sticks, so that signal is still there at the wait.
- `lerux disk-img` writes a 4 MiB raw `support/disk.img` with `55 AA` at byte 510. The bytes-per-sector field is 0. The guest formats the volume when the signature is missing or the sector size is not 512. An already formatted image keeps old files, so a local `ls` can show names a fresh continuous integration disk does not have. The smoke expect is a substring. Do not treat that host image as a File Allocation Table.
- `stage_zero` flushes the current transfer block, then zeros the next one. The second table header is written at byte 512 of transfer block 4, which is sector 33. The volume is 512-byte sectors, one sector per cluster, 8192 sectors, 1 reserved sector, 2 tables of 32 sectors, and 512 root entries. Sector 1 is the first table, 33 the second, 65 the root, and 97 the first data sector (cluster 2). Sector S sits in transfer block `S/8` at byte `(S % 8) * 512`. The 4096-byte transfer buffer is a static cell.
- The server handles open, close, write, read, stat, rename, remove, mkdir, directory open, directory read, and directory close. Open accepts create plus write-only, write-only of an existing file, or read-only. A second create of the same name returns `FS_STATUS_ALREADY_EXISTS`. Creating a file marks its clusters in both tables. Four files can be open. A fifth open, or a second open of the same directory entry, returns `FS_STATUS_TOO_MANY_OPEN_FILES`. One directory is open, and its server descriptor is 1. A second directory open returns `FS_STATUS_TOO_MANY_OPEN_FILES`. `FILE_OPEN` of a directory returns `FS_STATUS_ERROR`. A directory read that finishes returns `FS_STATUS_END_OF_DIRECTORY`. Leave that status off the debug log. Logging it writes the UART while the serial driver owns the device. A name that starts with `0x00` ends the directory. Skip `0xE5`, `.`, and `..`. `rm` of a directory that still holds another name returns `FS_STATUS_NOT_EMPTY`. Otherwise it marks the slot `0xE5` and frees the cluster chain. `rename` rewrites the 11-byte name in that directory. The destination must be absent and in the same directory. Root `stat` is inode 1, size 0, and a directory. A file or directory inode is its directory index plus 2. Directory mode is `0o040000` and regular-file mode is `0o100000`, each combined with `0o777`.
- Shell channels are transmit 0, receive 1, filesystem server 2 (`FS_SHELL_SERVER_CHANNEL`), and timer 3 (`SHELL_TIMER_CHANNEL`, `pp="true"`). `fatfs` notifies its channel 1. `client_config()` stays channel 0 for the unbooted `sddf-fs-client`. The shell closes each descriptor before the next command. A second `write` of an existing file appends at the current size. A line is at most 80 bytes. Success lines are `mkdir ok`, `write ok`, `mv ok`, `rm ok`, `ls ok`, `stat size N`, and `stat dir`. `cat` prints the file bytes and a newline. `ls` prints each display name on its own line, sorted by bytes, and then `ls ok`. An empty directory prints `ls ok`. More than 32 names, or a name longer than 12 bytes, prints `ls err`. A failed command prints its name plus `err`. An unknown command prints its name, `err`, and `unknown`. An empty line prints `err empty`.
- The board feature `board-qemu_virt_aarch64_fs_sddf` appends the timer client page and then `fs_image_schedule()` to the shell config. `config get hostname` prints the bytes of `CONFIG/HOSTNAME`. `config set hostname NAME` replaces that file, and the next boot prints the new bytes. `config get net.mode` and `config set net.mode` print `config err` because this image has no network role. Any other key prints `config err`. `date` is a protected call with label `SDDF_TIMER_GET_TIME`. A reply of 0 nanoseconds prints `date err`. `ps` and `qos` print each role as `name priority budget`. `dmesg` prints the 2048-byte shell log and does not record the dump. `reboot` prints `reboot`. The host then sends QMP `system_reset` because the board sets `qemu.qmp`. The worker stack stays `0x4000`. Do not add `lerux-logging`.

## Network image (`qemu_virt_aarch64_net_sddf`)

Read Milestone 7 in [docs/plans/core/plan-lionsos.md](docs/plans/core/plan-lionsos.md). The postcard `net-server` stays on the other boards. This image has no `net-server`.

- Protection domains are `net_driver`, `serial_driver`, `net_virt_tx`, `net_virt_rx`, `serial_virt_tx`, `serial_virt_rx`, `net_copy`, and `net_client`. Program names use hyphens (`sddf-net-driver.elf`, `sddf-net-virt-tx.elf`, `sddf-net-virt-rx.elf`, `sddf-net-copy.elf`, `sddf-net-client.elf`).
- Network queues start at `0x5_000_000`. Serial queues stay at `0x3_000_000` through `0x3_007_000`. The UART stays at `0x2_000_000`. Virtio memory-mapped input/output stays at `0x6_000_000_000` and the virtio direct-memory-access region stays at `0x8_000_000_000`.
- Virtio-net is the only virtio device, so it occupies `+0xe00` in the page at `0xa003000`, interrupt 79. That interrupt is channel 0 on `net_driver`. `net_driver_config_t` has no interrupt field.
- The client hardware address is `52:54:00:12:34:56` (`CLIENT_MAC`). That is QEMU's default for the first virtio-net device. The driver asserts the device address equals it. Leave the LionsOS C driver's `52:54:01:00:00:07` unused. `0x52` is unicast.
- `device_region_resource_t.io_addr` is `usize` and stays 0. `net_buff_desc_t.io_or_offset` is `u64`. Convert with `u64::try_from(...).expect("offset fits")` before adding the two. Descriptors carry byte offsets into the shared data region.
- The client maps the four serial client regions, the client receive and transmit queues, the client receive data region, and the transmit data region. It leaves the driver queues, the copier queues, the driver receive data region, the metadata region, the virtio memory-mapped input/output, and the direct-memory-access region unmapped.
- Copy `net_virt_tx_config_t` and `net_virt_rx_config_t` once into a static. Both are larger than the `0x10_000` stack. Do not return those two types by value on the protection-domain stack. `net_driver_config_t`, `net_copy_config_t`, and `net_client_config_t` can be returned by value. The client config file is the serial client config followed by `net_image::client_config`. The serial name field stays `serial_client`.
- `net_virt_rx` calls `net_buffers_init` on the driver free queue with the data region's `io_addr`. The copier calls `net_buffers_init` on the client receive free queue with base 0 and does not notify. The client calls `net_buffers_init` once on its transmit free queue with base 0. The client must leave the receive free queue alone. Do not initialise a queue twice.
- The client writes a transmit frame, dequeues one free descriptor, copies the bytes, sets the length and object index 0, enqueues the active queue, and notifies `net_virt_tx` when the queue asks. The client does not enqueue its transmit free queue. `net_virt_tx` is the side that returns transmit buffers.
- `net_virt_tx` returns an invalid client buffer to the client free queue and notifies the client. A valid buffer's offset gains the region `io_addr` and is enqueued on the driver active queue.
- The driver copies a received packet into the driver receive data region and enqueues it active. When the virtio transmit ring cannot accept a frame, `send_one` returns and the descriptor still goes back to the driver free queue, so that frame is dropped. `send` runs only when `can_send` is true.
- The receive virtualiser keeps a frame for the one client address or the broadcast address. Every other destination, including Internet Protocol version 6 multicast, goes back to the driver free queue. This image has one client, so a broadcast frame is enqueued once.
- The copier copies from the driver receive data region into the client receive data region. An empty client free queue returns the virtualiser buffer and drops the packet. A bad client offset asserts `offset fits`. The virtualiser object index on this image is 0.
- Skip ARM cache maintenance. The copies are cached loads and stores on one core. The direct-memory-access region is only for the virtio device.
- Priorities are `net_driver` 4, `serial_driver` 4, `net_virt_tx` 3, `net_virt_rx` 3, `serial_virt_tx` 3, `serial_virt_rx` 3, `net_copy` 2, and `net_client` 1. Client channels are serial transmit 0, serial receive 1, network receive 2, and network transmit 3.
- The client does not depend on `lerux-logging` or `lerux-interface-types`. It does not enable the smoltcp `alloc` feature. Socket storage is leaked so the socket set can borrow it for the life of the protection domain. `just test-net-sddf` expects `ip 10.0.2.15` and then `ping ok`. Keep those strings, and `lerux shell ready`, out of `expect` and `assert` messages.
- The one-shot lines (`serial_driver: pl011`, `net_driver: ready`, the virtualiser ready lines, and `net_copy: ready`) print before the address. Leave them.
- Dynamic Host Configuration Protocol ignores the first `Deconfigured` event. QEMU user-net configures `10.0.2.15` with prefix 24. The gateway is `10.0.2.2` when the offer names no router. Virtual time advances one millisecond after `30_000` `spin_loop` iterations, then the interface polls once. The address and the ping each stop after `30_000` virtual milliseconds and print `ip err` or `ping err`. Virtual time keeps increasing from the address into the ping.
- Queue capacity is 16. Each buffer is 2048 bytes. Clients store object index 0.

## Fetch image (`qemu_virt_aarch64`)

Read Milestones 8 and 10 in [docs/plans/core/plan-lionsos.md](docs/plans/core/plan-lionsos.md). This image is the filesystem image plus the network roles. The bootable board is `qemu_virt_aarch64`. `just test-fetch-sddf` boots that board. There is no `qemu_virt_aarch64_fetch_sddf` board. Serial hello is `qemu_virt_aarch64_hello`. The shell is the one serial client, the filesystem client, and the network client. This image has no `net-server`, `fs-server`, or `tls-proxy`. Milestone 17 stays and did not remove those servers from the browser specs. Transport Layer Security is `lerux-tls` inside the shell. `xh GET https://host:8443/fixture.html` prints the fixture body. A public name uses the Mozilla roots. The name `host` stays on the smoke gateway and the smoke certificate authority.

- Protection domains are `blk_driver`, `net_driver`, `serial_driver`, `blk_virt`, `net_virt_tx`, `net_virt_rx`, `serial_virt_tx`, `serial_virt_rx`, `fatfs`, `net_copy`, and `shell`. The shell program is `sddf-shell.elf`.
- Virtio-net is the first virtio device, at `+0xe00` in the page at `0xa003000`, interrupt 79. Virtio-blk stays at `+0xc00`, interrupt 78. Both drivers map that page at `0x6_000_000_000`. Each driver has its own direct-memory-access region, and both regions use virtual address `0x8_000_000_000`.
- Shell channels are serial transmit 0, serial receive 1, filesystem server 2, network receive 3 (`SHELL_NET_RX_CHANNEL`), and network transmit 4 (`SHELL_NET_TX_CHANNEL`). The ping image keeps network receive 2 and network transmit 3.
- The shell config is the serial client page, the filesystem shell page, then the network shell page. `net_buffers_init` runs once on the transmit free queue with base 0, during init on the root, before the worker starts. Leave the receive free queue alone. Do not initialise a queue twice.
- The board feature `board-qemu_virt_aarch64_fetch_sddf` links smoltcp and `lerux-tls` into the shell. The filesystem-image build of `sddf-shell` does not. Do not add `lerux-logging` or `lerux-interface-types`. There is no `TlsRequest` or `HttpRequest`.
- The worker stack is `0x1_0000` on this image. The Transport Layer Security buffer is 16640 bytes. The heap is 1 MiB. The protection-domain stack attribute stays `0x10_000`. Assertions stay on the root. Do not panic inside the cothread.
- `fetch NAME` brings up Dynamic Host Configuration Protocol, connects to `10.0.2.2` port 8443, and writes the body of `GET /fixture.html`. The success line is `fetch ok`. `just test-fetch-sddf` then cats the file and expects `lerux-http-fixture`. It sends `xh GET https://host:8443/fixture.html` and expects that same text. Keep `lerux shell ready`, `fetch ok`, and `lerux-http-fixture` out of `expect` and `assert` messages.
- One socket. A second `socket` while that socket is open returns errno 24. `Sockets::close` aborts the connection and returns the table to empty, so `fetch` and `chat` can each connect in one boot. The `connected` field flips only from `WriteTraffic` and `ReadTraffic`. A queued ciphertext note is about `Status` and pending output: send that ciphertext before waiting for the next record.
- `calc` prints `calc N`. `backup SRC DST` reads `SRC` and creates `DST` through `lerux-posix`. `source NAME` runs each line of that file. A nested `source` prints `source err`. `cert` loads the baked-in smoke certificate authority and prints `cert ok`. `edit NAME TEXT` creates that file through `lerux-posix`. Create of an existing name is rejected. `chat` connects to `10.0.2.2` port 18080, sends `chat`, and prints `chat ok` when the host echo returns those bytes. The board sets `qemu.tcp_echo`. Keep `calc 9`, `backup ok`, `cert ok`, `edit ok`, and `chat ok` out of `expect` and `assert` messages.
- `config get hostname` and `config set hostname NAME` use `CONFIG/HOSTNAME`. `config get net.mode` prints `dhcp` or `static`. A missing `CONFIG/NETMODE` is `dhcp`. `config set net.mode dhcp` stores `dhcp`. `config set net.mode static ADDR` stores that dotted address and the network client installs it, prefix 24, gateway `10.0.2.2`. Any other key prints `config err`. This image has no timer, so `date` prints `date err`. `dmesg` prints the 2048-byte shell log and does not record the dump. Keep `config ok`, `dhcp`, `static`, and `date err` out of `expect` and `assert` messages.
- Priorities are the drivers at 4, the virtualisers at 3, `fatfs` and `net_copy` at 2, and `shell` at 1.
- The one-shot ready lines print before `lerux shell ready`. Leave them.

## Web image (`qemu_virt_aarch64_web_sddf`)

Read Milestone 11 in [docs/plans/core/plan-lionsos.md](docs/plans/core/plan-lionsos.md). This image reuses `fetch-sddf.system.template` and the same protection domains as the fetch image. The shell serves `/config/hostname`. `http-server` remains on the virtio HTTP boards. Milestone 17 stays and did not remove that server from the plan.

- The board feature `board-qemu_virt_aarch64_web_sddf` enables `net-client` and does not link `lerux-tls`, `lerux-logging`, or `lerux-interface-types`. Do not enable it with `board-qemu_virt_aarch64_fetch_sddf`, `board-qemu_virt_aarch64_browser_sddf`, or `board-qemu_virt_aarch64_fs_sddf`. Those features do not share one build. Channel 3 is the network receive channel here and the timer channel on the filesystem image.
- There is no timer. `qemu.tcp_echo` and `qemu.https_one` stay off. `qemu.net` is `hostfwd`, which maps host port 18080 to guest port 8080. Virtio-net stays at `+0xe00` and interrupt 79. Virtio-blk stays at `+0xc00` and interrupt 78.
- The worker reads `/config/hostname` with `Open::Read` before it listens, then closes the file. The body is those bytes. `fatfs` seeds them as `lerux` with no newline. A failed open prints `web err`.
- `begin_listen` brings up Dynamic Host Configuration Protocol, then `listen` on guest port 8080. The worker prints `web listening` after `listen` returns and before `accept`. The host curls `http://127.0.0.1:18080/` after that line. The response is `HTTP/1.1 200 OK`, `Content-Length`, and `Connection: close`, then the file bytes. `shutdown` calls `tcp.close()` so the finish follows the queued bytes. A failed serve calls `close`, which still aborts. A successful serve leaves the table closed.
- After that response the worker prints `lerux shell ready` and enters the same command loop. The smoke does not send a command. `just test-web-sddf` expects `web listening`. `curl_expect` is `lerux`. Keep `web listening`, `lerux`, and `web err` out of `expect` and `assert` messages.
- The worker stack is `0x1_0000` and the heap is 1 MiB because the feature enables `net-client`. Assertions stay on the root. Priorities match the fetch image.

## Browser image (`qemu_virt_aarch64_browser_sddf`)

Read Milestone 12 in [docs/plans/core/plan-lionsos.md](docs/plans/core/plan-lionsos.md). This image is the fetch image plus `gpu_driver` and `gpu_virt`. The shell fetches the fixture and paints through the graphics client queues. Milestone 17 stays and did not remove `display-server`, `browser-ui`, or `web-content` from the plan. Those domains stay in [docs/hardware/boards/desk-browser.md](docs/hardware/boards/desk-browser.md) and [lerux-ladybird/PLAN.md](lerux-ladybird/PLAN.md). The browser is modelled on Ladybird and rewritten in Rust, not a port of Ladybird, Chromium, or WebKit C++. JavaScript and WebAssembly are approved. Do not grow `lerux-html` or `lerux-web` for the desk-browser issues 03, 07, 11, or 14. The aarch64 smoke waits for the menu, chooses the browser, and expects `pixel 000000ff`. It then chooses `name`, which resolves `host` and expects that same pixel line followed by `dns 10.0.2.2`. It does not record a loaded address on COM1.

- Protection domains are `blk_driver`, `net_driver`, `gpu_driver`, `serial_driver`, `blk_virt`, `net_virt_tx`, `net_virt_rx`, `serial_virt_tx`, `serial_virt_rx`, `gpu_virt`, `fatfs`, `net_copy`, and `shell`. Programs use hyphens (`sddf-gpu-driver.elf`, `sddf-gpu-virt.elf`, `sddf-shell.elf`).
- The pinned graphics headers have no configuration struct and no magic. Do not invent `gpu_driver_config_t`. The shell config stays the serial client page, the filesystem shell page, and the network shell page.
- Graphics regions start at `0x7_000_000`. Driver events, request, response, and data are `0x7_000_000`, `0x7_001_000`, `0x7_002_000`, and `0x7_003_000`. Client events, request, and response are `0x7_004_000`, `0x7_005_000`, and `0x7_006_000`. Client data is `0x7_007_000` through `0x7_01B_000` (`GPU_CLIENT_DATA_SIZE` `0x1_4000`). The other seven graphics regions stay one page (`GPU_REGION_SIZE`). Queue capacity is 16.
- Virtio-gpu is the third virtio-mmio device, at `+0xa00` in the page at `0xa003000`, interrupt 77. Virtio-net stays at `+0xe00` and interrupt 79. Virtio-blk stays at `+0xc00` and interrupt 78. Append `-device virtio-gpu-device` only when `qemu.gpu` is true, after virtio-net and virtio-blk. Do not set `xres` or `yres`.
- The driver maps the virtio memory-mapped input/output at `0x6_000_000_000`, its own 2 MiB direct-memory-access region at `0x8_000_000_000`, the four driver regions, and the client data region. `gpu_virt` maps all eight graphics regions. The shell maps only the four client regions and must not map virtio memory-mapped input/output.
- The device interrupt is channel 0 on `gpu_driver`. Channel 1 reaches `gpu_virt`. The virtualiser's channel 0 reaches the driver and its channel 1 reaches the shell. Shell channel 5 is `SHELL_GPU_CHANNEL`.
- Resource id 0 disables a scanout. The painted resource id is 1. The format is `GPU_FORMAT_B8G8R8A8_UNORM` (value 0). QEMU rejects a scanout whose width or height is below 16. The frame is 320 by 64 so the fixture paragraph fits. `lerux-web` `PaintedPage` owns the buffer. The serial line is the first non-white pixel of that frame (`pixel 000000ff` for the fixture).
- `change_resolution` returns the framebuffer borrow. Copy the client pixels, drop the borrow, then flush. Blob commands return `GPU_RESP_ERR_INVALID_PARAMETER`. One resource record. A later paint transfers and flushes that record; a second create is rejected. Skip the cursor and the example timer state machine.
- The virtualiser forwards one client and keeps the client's resource ids. It copies a display-info response from the driver data region into the client data region. It rejects blob requests locally. Queue indexes use an acquire load for the other side and a release store for this side.
- The board feature `board-qemu_virt_aarch64_browser_sddf` links smoltcp with `socket-dns`, `lerux-tls` with `webpki-roots`, and `lerux-web`. Fetch, web, and agent builds do not. Do not enable it with `board-qemu_virt_aarch64_fetch_sddf`, `board-qemu_virt_aarch64_web_sddf`, or `board-qemu_virt_aarch64_fs_sddf`. Do not add `lerux-logging` or `lerux-interface-types`. The client config, smoke CA plus the Mozilla roots, is built once per boot.
- The worker prints `1 browser`, `2 maths`, and `3 name`, and waits. `browser` or `1` fetches the fixture from `10.0.2.2` with no redirect, prints `title lerux`, then `gpu::show_page` paints and prints the sampled `PixelLine`, then the menu returns. `name` or `3` queries `host` at `10.0.2.3`, connects to the first IPv4 answer on port 8443 with TLS name `host`, sends `GET /go`, and follows one `Location` that is a path. A second redirect fails. It then uses the same title and paint path. A missing title prints `title err` and still paints the fetched body. After that paint succeeds it prints `dns` and the address. A failed resolve or fetch prints `dns err` and returns to the menu. `maths` or `2` reads expressions until `quit`. A value prints `maths N`. A bad line prints `maths err`. The grammar is `lerux-calc`, the same one `calc` uses on the fetch image. Any other menu line prints `err` and the menu returns. `page_title` is a byte search for `<title>` in the response body, not a DOM walk. `lerux-web` then parses the same bytes and hides `title` with `display: none`. A fetch failure on `browser` prints `title err` and still calls `show_page`. An empty document is all white, the sampler returns `FrameError::Blank`, and the UART gets `pixel err`. Write the pixels after display info returns. Both use client data offset 0. A shell const assert ties `PaintedPage::BYTES` to `GPU_CLIENT_DATA_SIZE`. The worker stack is `0x1_0000` and the heap is 1 MiB. Assertions stay on the root. Do not panic inside the cothread.
- The frame is 320 by 64. Layout may extend past y=64. `set_pixel` returns without drawing those pixels. There is no scroll. The user-agent sheet puts the fixture paragraph at y=24.
- `<a href>` is stored and never read. Layout paints the link's text as ordinary inline glyphs. `<form>` and `<input>` are unknown tags: the tag and its attributes disappear while the inner text remains. Tab, focus, and Enter are not engine events. After the paint, the menu returns. There is no file-command loop on this image.
- The shell's Transport Layer Security name is the string `host`. The `browser` command connects to `10.0.2.2`. The `name` command uses the address from DNS at `10.0.2.3`. Nothing resolves a name other than `host`. Nothing follows a second redirect, or a `Location` with a scheme or `//`. Nothing sends `Accept-Language`.
- The root installs the client queues and calls `microkit_cothread_recv_ntfn` for channel 5. The worker notifies that channel and waits. Priorities match the fetch image, with `gpu_driver` at 4 and `gpu_virt` at 3.
- `just test-browser-sddf` expects `1 browser`, then the script sends `browser` and expects `pixel 000000ff`, sends `name` and expects `pixel 000000ff` followed by `dns 10.0.2.2`, sends `maths` and `(1+2)*3` and expects `maths 9`, and sends `quit` and expects `1 browser`. Keep `lerux shell ready`, `1 browser`, `maths 9`, `maths err`, `title lerux`, `pixel 000000ff`, `title err`, `pixel err`, `dns 10.0.2.2`, and `dns err` out of `expect` and `assert` messages.
- The one-shot ready lines print before the menu. Leave them.

## Ladybird image (`qemu_virt_aarch64_ladybird`)

Read Milestones 9, 10, 11, and 12 in [lerux-ladybird/PLAN.md](lerux-ladybird/PLAN.md). `web_content` writes one URL into the shared request page, waits, then parses the returned body. The page is one top-level navigable. After the fixture paint it loads `https://host:8443/frames.html` on its own, then the iframe `src` through the same request page, then `https://host:8443/image.html`. That document's `img` is another GET. The encoded bytes go to `image_decoder`, which writes the pixels back. `web_content` does not call `decode_png`. It paints with `Page` into the shared bitmap. `request_server` is the network client and performs each GET. `browser_ui` copies the bitmap through the graphics client queues and prints the title line and the pixel line, then waits for the next paint. It does not parse HTML. It is not the filesystem shell and it does not print the `1 browser` menu. There is no block device. After the boot paints, the smoke types `https://host:8443/link.html` and expects `title link`, then Tab and Enter and expects `title child`. `ci` stays false.

- Protection domains are `net_driver`, `gpu_driver`, `serial_driver`, `net_virt_tx`, `net_virt_rx`, `serial_virt_tx`, `serial_virt_rx`, `gpu_virt`, `net_copy`, `web_content`, `request_server`, `image_decoder`, and `browser_ui`. Programs use hyphens (`sddf-net-driver.elf`, `sddf-gpu-driver.elf`, `sddf-net-virt-tx.elf`, `sddf-net-virt-rx.elf`, `sddf-net-copy.elf`, `sddf-web-content.elf`, `sddf-request-server.elf`, `sddf-image-decoder.elf`, `sddf-browser-ui.elf`). Microkit names use underscores. The four serial roles stay with `browser_ui`. `image_decoder` maps no network queue, no serial queue, and no graphics queue.
- Network queues start at `0x5_000_000`, the same map as the browser image. Graphics regions start at `0x7_000_000`. The graphics client data region is `0x2_C000`: the bitmap is `0x2_B700`, the 320 by 64 page under a 75-pixel chrome band (a 35-pixel tab strip and a 40-pixel toolbar), rounded up to a page. Virtio-net is the first virtio device, at `+0xe00` in the page at `0xa003000`, interrupt 79. Virtio-gpu stays at `+0xa00`, interrupt 77, because the command passes `virtio-gpu-device,bus=virtio-mmio-bus.29`. That pin stays when the board has a network device and no disk. An unpinned second device would land at `+0xc00` and interrupt 78. Do not set `xres` or `yres`. Do not add virtio-blk.
- `qemu.net` is `user` and `qemu.https_one` is true. The host helper is the fetch smoke's one-shot HTTPS server on `10.0.2.2` port 8443, with the smoke certificate authority. The Transport Layer Security name is the string `host`. There is no public Domain Name System.
- The control page is `ladybird_control` at `0x9_000_000`. The bitmap is `ladybird_bitmap` at `0x9_001_000` for `FRAME_BYTES` (`0x1_4000`). The request page is `ladybird_request` at `0x9_020_000`, one page. The body region is `ladybird_body` at `0x9_021_000`, 64 KiB (`BODY_CAP`). The image control page is `ladybird_image` at `0x9_031_000`. The encoded region is `ladybird_encoded` at `0x9_032_000`, one page (`ENCODED_CAP`). The pixel region is `ladybird_pixels` at `0x9_033_000`, one page (`PIXEL_CAP`). `web_content` maps the four document regions and those three image regions. It maps no network queue, no serial queue, and no graphics queue. `image_decoder` maps only the three image regions. `browser_ui` maps the four serial client regions, the four graphics client regions, and the control page and the bitmap. It does not map the request page, the body, the image regions, or virtio memory-mapped input/output. `request_server` maps the client receive and transmit queues, the client receive data region, the transmit data region, the request page, and the body. It does not map virtio memory-mapped input/output, the serial queues, the graphics queues, or the image regions.
- Serial channel ids match the serial image. Graphics channel ids match `gpu_image` on the driver and the virtualiser. Network channel ids on the driver, the virtualisers, and the copier match `net_image`. `browser_ui` transmit is 0, receive is 1, graphics is 2 (`BROWSER_UI_GPU_CHANNEL`), the paint notification is 3 (`BROWSER_UI_PAINT_CHANNEL`), and the key command is 4 (`BROWSER_UI_KEY_CHANNEL`). `web_content` paint is 0 (`WEB_CONTENT_PAINT_CHANNEL`), the request is 1 (`WEB_CONTENT_REQUEST_CHANNEL`), the image is 2 (`WEB_CONTENT_IMAGE_CHANNEL`), and the key command is 3 (`WEB_CONTENT_KEY_CHANNEL`). `image_decoder` image is 0 (`IMAGE_DECODER_CHANNEL`). `request_server` request is 0 (`REQUEST_SERVER_CHANNEL`), network receive is 1 (`REQUEST_NET_RX_CHANNEL`), and network transmit is 2 (`REQUEST_NET_TX_CHANNEL`). Its config page is `client_config_for` of those two network channels. The device interrupt is channel 0 on `net_driver`, line 79, channel 0 on `gpu_driver`, line 77, and channel 0 on `serial_driver`, line 33.
- States on the request page are idle 0, ask 1, ok 2, and err 3. The URL cap is 128. The first smoke URL is `https://host:8443/fixture.html`. After that paint, `web_content` asks for `https://host:8443/frames.html`, then for the iframe document `https://host:8443/child.html`. Each ask writes the URL, a release fence, and state ask, notifies channel 1, and waits. It does not set the state inside `set_url`. `request_server` waits on channel 0, copies the URL, and connects to `10.0.2.2` at the URL's port. The path is the request target. A target that contains a space, a carriage return, or a line feed is an error. A status other than 200, including a redirect, is an error. A body longer than 64 KiB sets state err and a length of 0 and does not write the body. A fitting body is copied, then a release fence, state ok, and a notify. `web_content` copies those bytes before the next ask. It does not embed `support/payload/fixtures/browser/html/fixture.html`.
- One request is in flight. The worker returns to the wait after each notify, then asks again. A reference that changes only the fragment does not ask. `net_buffers_init` runs once, on the transmit free queue, with base 0, on the root of `request_server`, before the worker starts. Leave the receive free queue alone. Do not initialise a queue twice.
- Image states are idle 0, ask 1, ok 2, and err 3. `web_content` copies the encoded bytes, writes `encoded_len`, a release fence, and state ask, notifies channel 2, and waits. `image_decoder` waits on channel 0, copies those bytes, decodes one 8-bit non-interlaced PNG, writes the tightly packed BGRA pixels, a release fence, and state ok or err, then notifies and returns to the wait before it accepts another image. A second image waits until that idle state. An encoded buffer or a pixel buffer longer than one page is an error and leaves the box empty. An 8-bit baseline Huffman JPEG with one frame is decoded. Progressive JPEG, animated PNG, and interlacing stay out. An `img` is a replaced block. The paintable blits the returned pixels. A missing or unsupported image is a zero box, so the rest of the page still paints. The guest image is `support/payload/fixtures/browser/sample/grid.png`. Its top-left pixel is the sample.
- `browser_ui` waits on the paint channel, samples the pixel line, prints `title` and the title bytes, copies the bitmap after display info returns, and then prints the pixel line. It notifies the paint channel after that print. `web_content` waits on its end of that channel before the next ask, so the bitmap is still the page that was just published. `browser_ui` then waits for the next paint. The driver keeps one resource, so a later present copies the new bitmap and transfers that same resource. A failed graphics submit does not print the pixel line. It does not print `lerux shell ready`.
- Priorities and budgets are the drivers at 4 and 4000, the virtualisers at 3 and 3000, `net_copy`, `web_content`, `request_server`, and `image_decoder` at 2 and 2000, and `browser_ui` at 1 and 1000. The period equals the budget. `net_copy` is the copier, not a virtualiser. Same priority does not preempt, so `web_content` waits and the channel semaphore keeps a notify that arrives first.
- The `web_content` heap is 2 MiB and its worker stack is `0x1_0000`. `request_server` and `image_decoder` use a 1 MiB heap. `request_server`'s worker stack is `0x8000` so the handshake still fits once the request buffer stays live. `image_decoder`'s worker stack, and `browser_ui`'s, are `0x4000`. The protection-domain stack attribute stays `0x10_000`. `fetch`, `exchange`, `sockets`, and `http_exchange` stay `#[inline(never)]`, and the session is a `Box`, so the curve25519 window and the client hello are not one frame with the socket stack. The 2048-byte transmit scratch is a static. Inlining that handshake onto this worker stack overflows into the allocator. Assertions stay on the root. Do not panic inside a cothread. Do not add `lerux-logging` or `lerux-interface-types`. `browser_ui` does not depend on `lerux-ladybird-web` or `lerux-ladybird-html`. `web_content` does not depend on `smoltcp` or `lerux-tls`.
- `just test` and `just test-ladybird` expect `title lerux`, then `pixel 000000ff`, then `pixel ff0000ff`, then `pixel 05c809ff`, then `title scripted`. The third line is the iframe document. The fourth is the top-left pixel of the baked PNG. The script then expects `title link`, `title child`, `title form`, `title sent` and `pixel 000000ff`, `title wasm 7`, and `title <!DOCTYPE html>`. That last line is the first line of the fixture body fetched by `web_worker`. Keep those strings, and `lerux shell ready`, out of `expect` and `assert` messages.
- The one-shot ready lines print before the title. Leave them.
- The graphics driver completes virtio commands by polling the used ring. The serial log does not show that interrupt 77 ran. `net_driver` acknowledges interrupt 79 without a log line, and a transmit notification also runs receive. A green smoke does not show that interrupt 79 fired.

## QEMU console (`x86_64_generic_console`)

The prompt is `console-shell`. It is not the filesystem shell. `console-driver` paints light gray on black and speaks the existing serial byte protocol. The shell writes the same bytes to that driver and to `serial-driver` on COM1. The one Z97 image is `pc_z97_d3h_i217`, which runs Ladybird's `browser_ui`, not this program.

- Protection domains are `serial_driver`, `console_driver`, and `shell` (`console-shell.elf`). The template is `console-pc.system.template`. The shell is priority 1, `console_driver` is priority 2, and `serial_driver` is priority 10. `wifi` falls through to `err`. Do not accept `3` on this menu.
- Shell channel 0 is the console, `pp="true"`. Shell channel 1 is COM1, `pp="true"`. The keyboard interrupt is channel 0 on `console_driver` (IOAPIC pin 1, vector 49, edge, high). The xHCI MSI is channel 2 (`pcidev="00:14.0"`, vector 50).
- The page is the 80 by 25 VGA text page at `0xb8000`. The attribute byte is `0x07`. The shell prints the sign-on once, then `[root@lerux ~]# `. `browser` prints `browser unavailable` because this image has no network and no page painter. `maths` is the `lerux-calc` session. `quit` prints the prompt again. A line is at most 80 bytes. Backspace is `0x7f` from the keyboard and is painted as backspace, space, backspace.
- `just test-x86-console` expects the login line `lerux login: root (automatic login)`, then QMP keys `2`, Enter, `6`, `/`, `2`, Enter, and expects `maths 3`. The USB-keyboard QEMU board stays out. The template still maps the xHCI window at `0xf7e20000` and the DMA region at `0x62000000`.
- Keep the login line, `browser unavailable`, `maths 3`, and `maths err` out of `expect` and `assert` messages.

## Z97 desk (`pc_z97_d3h_i217`)

The one Z97 image is `pc_z97_d3h_i217`. It runs `sddf-shell` with the Arch sign-on, then `browser_ui`, `web_content`, `request_server`, and `image_decoder` on the I217-V path (`sddf-e1000e-driver`, the network virtualisers, and the copier). `console-driver` paints that sign-on into the Intel framebuffer at `0xd0000000` when the mode record names an address in that window. Typing `ladybird` notifies `browser_ui`, which copies the 320 by 64 page under one address row on that same framebuffer. `console-driver` then stops painting that framebuffer, including the pointer marker. The shell is not the network client. `xh` writes the line into the shared page and waits on channel 2. `request_server` performs that line on channel 3 and stays the Ladybird network client. Typing `reboot` at `[root@lerux ~]# ` prints `reboot`. The shell then makes a protected call on channel 0. `console-driver` pulses keyboard command port `0x64` with `0xfe` and writes the reset control register at `0xcf9`, which sits inside the PCI configuration range that domain already holds. Extra words print `reboot err`. A name, including `host`, is resolved. An omitted port on `https://host/` is 443. A written port stays. The desk session uses the Mozilla roots and does not install the smoke certificate authority. Typing `ladybird` still hands the framebuffer to `browser_ui`. `request_server` on this board links `lerux-tls` with `public-roots`: the Mozilla roots, and not the smoke certificate authority. `qemu_virt_aarch64_ladybird` keeps that authority. There is no `serial-driver`, no virtio-gpu, and no `web_worker`. `serial-driver` stays on the QEMU (Quick Emulator) console `x86_64_generic_console`. A desk note drafts that column from this section when a local device paragraph still names `pc_z97_d3h`.

- A Linux boot whose Advanced Configuration and Power Interface namespace has no Personal System/2 controller records that firmware setup and leaves the image's i8042 path in place for the rear combo port.
- When the machine under the shell identifies as this Z97-D3H, treat it as the person's desk and confirm only with read-only sysfs, the kernel log, display identification data, memory-module identification bytes, and an echo on a link that is already up, leaving disks, registers, the serial port, the sleeping discrete graphics card, the radio, firmware setup, and root-only tables untouched.
- This desk has an Ethernet default route on `eno1` and a wireless default route on `wlp5s0`. The Ethernet route is the one a bare ping uses. The kernel log can still name `eno1` as `eth0` before the rename, so an echo that is meant for the wireless card is bound to `wlp5s0` and the association is read with `iw` while rfkill is left unchanged.
- Cite a desk device's driver from the Linux checkout that was opened, name the booted kernel as its own build, and treat a shared Peripheral Component Interconnect identifier as the match between those two builds. Write a sibling Linux tree's quirk or enum as this boot's module behavior only after that function has been compared with the loaded module.
- Published notes of this Z97 desk omit the wireless network name and the access-point address, because a public lookup maps that address back to the name. A reply that replaces the commit says the forge still serves the replaced object until the forge purges it. The same pass also drops serial numbers, world-wide names, station addresses, and lease addresses, which checked-in machine notes leave out and which `host.txt` leaves out for serial numbers and universally unique identifiers.
- When a boot-disk map disagrees with the Gigabyte Z97-D3H install paragraph in `docs/hardware/boards/boards.md`, update that paragraph in the same change, and leave the firmware return path unwritten until the boot order has been read.

## Inspiron console (`inspiron_n5010`)

The on-screen menu is the same `console-shell` as the QEMU console. The template is `console-inspiron.system.template`. `just make-lerux-iso-swift` packs one image, `swift_sfx14_41g`, which paints this VGA text page when the GOP buffer is not the Swift panel and does not map the AHCI disk. `just make-lerux-iso-inspiron` packs this board's own image. `ci = false`. There is no QEMU model.

- Protection domains are `console_driver` and `shell` (`console-shell.elf`). The shell is priority 1. `console_driver` is priority 2. There is no `serial_driver`.
- Shell channel 0 is the console, `pp="true"`. The keyboard interrupt is channel 0 on `console_driver` (I/O APIC pin 1, vector 49, edge, high). The probe recorded no IRQ 1 override.
- The console is the VGA text page at `0xb8000`. The 2026-11-14 probe recorded no GOP framebuffer, so this image does not map one. It does not map the Z97 xHCI window or the Z97 DMA region.
- The AHCI controller is `8086:3b2f` at `00:1f.2`. Leave it unmapped. Do not format the WDC WD5000BEVT-75A0RT0.
- The page is the same 80×25 gray-on-black sign-on as the QEMU console. `browser` prints `browser unavailable`. The ISO is UEFI only. The recorded boot was legacy BIOS. A QEMU smoke does not close a metal boot.
- Keep the login line, `browser unavailable`, `maths 3`, and `maths err` out of `expect` and `assert` messages.

## Swift panel (`swift_sfx14_41g`)

- The i8042 path and the USB HID path emit an uppercase ASCII byte when Shift XOR Caps Lock is set. The shell echoes that byte. `lerux-desk` paints it. A byte with no glyph row is the hollow box. A stored capital that shows the lowercase shape is a bitmap change. `just check` is the glyph proof because it runs the `lerux-desk` tests. The QEMU desk console paints VGA cells.
- `mt7921: firmware err` means the linked patch pair or RAM pair was empty. A `mt7921:` firmware word means host blobs were already baked in. `support/mt7921.bin` overrides only the primary RAM image, and the patch has no `support/` file. `fw chip` is a chip-id mismatch before the patch load. The live words are `own`, `fw sem`, `fw patch`, `fw scatter`, `fw ram`, `fw start`, `fw chip`, and `mac`, including when a plan sentence still says a single `fw`. `auth tx` is the open-system authentication frame not leaving the transmit ring. `auth rx` is that post returning with no matching authentication reply. That line then counts `rx`, `ev`, and `skip`, and prints `fc`. `eapol` is the four-way handshake returning without a key. The two letters after `eapol` name that return. `w1` is no message 1. `m1` is a frame that was not message 1. `b2` is a message 2 that did not fit. `t2` is a message 2 that did not leave the ring. `w3` is no message 3. `m3` is a frame that was not message 3. `b4` is a message 4 that did not fit. `t4` is a message 4 that did not leave the ring. The detail rows are only the last copied frame. A complete message 1 is not grounds to change key data, frame type, and the transmit queue together. Change one of those only after a boot shows the matching letter, in its own image. The body on those rows can still be message 1 when the return is `w3` and the counts are non-zero. An accepted descriptor whose LMAC index differs from `mt76_connac_lmac_mapping` (`3 - ac`) still paints `w3`. That line counts the same three fields and prints `fc`. `tr` counts frames whose receive descriptor has header translation. `mt7921_mac_fill_rx` delivers those bytes as Ethernet. `skip` is an MCU completion `is_rx_frame` rejected. `fc --` means no frame copied. The boot that painted a single `auth` did not separate those returns.
- Treat each `mt7921:` word as every return site that paints it. Leave the download sequence unchanged until a boot shows that word. `fw scatter` is any chunk of the patch or the RAM image. `fw sem` is also the release after patch-finish has succeeded. `fw patch` or `fw ram` covers a header that did not parse as well as a setup command that got no reply.
- `own` covers the opening host-own polls and `driver_own`. `mac` covers `wfsys`, `dma_disable`, and later `mac_init`. A boot that prints `mac` or `own` still includes those earlier returns.
- `bt: port N STAGE` means no HCI interface was addressed, N ports reported a connection, and STAGE is the furthest of `reset`, `slot`, `addr`, or `desc`. Read it separately from the `mt7921:` line. A failed `auth rx` or `eapol` paints four detail rows on 48–51, then `END OF OUTPUT` on row 52, and blanks the device lines under that marker. The detail covers the disk line, the Bluetooth line, and the first two device names. The blanked lines are the ones that still ended in `irq`. Those rows stay until the next boot. The shell-band redraw leaves them. The disk and Bluetooth programs do not paint them again. The probe does not paint the device lines again. `sq` is the authentication sequence of the last copied frame, `st` its status, and `alg` its algorithm. Sequence 1 is the request this station sends. Linux accepts sequence 2 with status 0. `ad` is 1 when address 1 is the station. `hdr` is 1 when that frame's descriptor has header translation, and then `da` and `sa` replace `a1` and `a2`. `pn` is 1 when the descriptor says the IV and MIC are already gone. `ms` is 1 for an A-MSDU. `len` is the copied payload length. `sta` is this station. `m24` or `m26` is 16 bytes of that frame starting at that offset, the body after a 24-byte or 26-byte header. `m0` is the start of a translated frame.
- `sddf-shell` prints the sign-on and takes `setup-wifi` in either ASCII case. Other `sddf-shell` boards still print `lerux shell ready`. A stored list is one line per name, then `ssid>`. The printed row number selects that row. `psk>` takes a passphrase of 8 to 63 bytes. The radio associates before that notify returns. `psk ok` follows a finished handshake. The stage row then leaves `wait` for `mt7921: rx`, `tx`, and `drop`. DHCP and ARP use the station address on the air and the shell address in the shell. Then `ip` and the address, then `ping ok` or `ping err`. No lease prints `ip err`. An empty scan prints the survey mark (`rx`, `ev`, `ok`, `done`, and `fc` when a frame arrived) and does not ask. `rx` counts data-ring frames. `ev` counts frames on an MCU ring: Linux reads every receive ring by packet type, and type 2, or type 7 with flag 1, is a frame. A scan the firmware finished also prints `ch` and `bcn` from that scan-done event. The driver registers the station at `bss_idx` 0, sends the channel domain, sends the mode 1 receive filter, and clears the other-beacon drop, before the scan. The image that programmed the DMA length and sent only the mode 1 filter printed `rx 0 ok 0 done 1 ch 21 bcn 14`. The image that also cleared the other-beacon drop printed `rx 0 ok 0 done 1 ch 21 bcn 12`; that driver read only scan-done from the MCU rings. The image that kept MCU-ring frames printed `rx 1 ev 16 ok 12 done 1 ch 21 bcn 15` and listed the networks. Init reads the NIC capability, sends the world-domain CLC rule, and programs both bands' DMA receive length. The image that also posted the rate-power table and `KeepFullPwr 0` reached `wait`, and the shell then printed `wifi err`. A registration the firmware rejects leaves the request tag, so the shell prints `wifi err`. Host, station, channel, beacon, scan frame, and data ring are defined in [docs/guide/overview/context.md](docs/guide/overview/context.md#swift-radio-survey). `wifi err` is a survey the radio did not answer, a row or passphrase the shell rejected, or an association that did not finish. Extra words print `setup-wifi err args`. A page the shell cannot mark prints `setup-wifi err page`.
- Before copying a Linux command sequence to make a frame reach the host, trace where Linux receives that frame, through the shared mt76 core (`dma.c`) and `mt7921_queue_rx_skb`. Linux reads every receive ring by packet type, so a frame can arrive on an MCU ring. Count every packet the driver drops, so a mark can show where frames went. A transmit descriptor is `mt76_connac2_mac_write_txwi` in shared `mt76_connac_mac.c`. The LMAC index is `mt76_connac_lmac_mapping` (`3 - ac`) when the software queue is below `MT_TXQ_PSD`, and ALTX from that queue up. The QoS bit follows `sta.wme`. The control-port fixed rate follows `USE_MINRATE`. A definition in `docs/guide/overview/context.md` says what a ring is, not what it is believed to carry. See [docs/hardware/swift/swift-wifi-survey-retrospective.md](docs/hardware/swift/swift-wifi-survey-retrospective.md) and `.cursor/skills/trace-reference-receive/SKILL.md`.
- The Swift issue line is `Lerux` plus `git describe --always --dirty`, with one leading `v` removed, then ` (tty1)`. Each `just make-lerux-iso-*` recipe passes that string in `LERUX_GIT_DESCRIBE`, and the shell build script reruns when it changes, so an unstaged edit reprints the issue line with `-dirty`. There is no release tag. Z97 and Inspiron use the same issue line on the VGA page.
- `console-shell` takes `wifi` or `3` once the line is `wait`. That program is the QEMU desk menu. It prints each name as `N name` in byte order, at most 16, then `ssid>`. A printed row number selects that row even when a heard name is those same digits. Any other listed name, or any other line of 1 to 32 bytes, is the name. `ssid ok` follows and then `psk>`. `psk ok` is a passphrase of 8 to 63 bytes written and notified before the prompt returns. `wifi err` is the rejection, including a survey the radio did not answer. Association runs on the ready path. A not-ready notify repaints the current stage with no further notify and no key kept on the next boot. The ISO shell is `sddf-shell`, and that command is `setup-wifi`. The file commands use `sddf-fatfs` on a RAM volume at the filesystem-image queue addresses. Shell channel 2 is the filesystem server. The NVMe disk is not formatted.
- `console_driver` (priority 6) paints the 240×40 shell band from its cell buffer. Cells are 8×16, light gray `#aaaaaa` on black, and the cursor is a two-pixel underline. `swift_mt7921` (priority 4, rows 42–47), `swift_nvme` (priority 3, row 48), and `swift_bt` (priority 2, row 49) write below that band. A scroll or full clear is `Damage::All`, so `present_all` redraws the band and leaves the rows at and below 40. A failed join's detail on rows 48–52 stays with those rows. The mt7921 status and join-detail painter space-fills 48 cells. That budget is separate from `PANEL_COLS` (120) and the 240-column shell band. A new `eapol` word has to fit in those 48 ahead of the counts.
- A new probe readback is a byte formatter beside the previous probe line, painted by `swift-pci-probe`, with a host test of those exact bytes. The command row is 40 and the exclusion row is 41. Device names start at row 50. The console cell buffer holds none of those rows. A device status row remains because that device's program paints it again. A word already used in a semaphore phase stays that phase.
- The photograph dump stays off the panel. `lerux_swift::dump` still owns those row numbers and the row formatters, and a host test can still check them. Do not paint the dump. A failed `auth rx` or `eapol` paints `END OF OUTPUT` on row 52. The probe still sets memory space and bus master on the root port above the MT7921 and clears ASPM on the MT7921 (bits 1:0 and 8) and on that port (bits 1:0) the way `mt76_pci_disable_aspm` does. It does not touch the NVMe root port. The firmware download still reads the same registers; the panel does not show that readback.

## Agent image (`qemu_virt_aarch64_agent_sddf`)

Read Milestone 13 in [docs/plans/core/plan-lionsos.md](docs/plans/core/plan-lionsos.md). `sddf-shell` stays on the other images. The live agent is `sddf-agent`. Milestone 17 stays and did not remove the agent from the plan. LionsOS 0.4.0 has no agent header. The tool page is `agent_tool_t` in `lerux-sddf`.

- Protection domains are `blk_driver`, `net_driver`, `serial_driver`, `blk_virt`, `net_virt_tx`, `net_virt_rx`, `serial_virt_tx`, `serial_virt_rx`, `fatfs`, `net_copy`, `shell`, and `agent`. The shell program is `sddf-grok.elf`. The agent program is `sddf-agent.elf`. Neither crate has a board feature.
- The shell maps the four serial client regions and the tool page. The agent maps the three filesystem client regions, the network client queues and data regions, and the tool page. The tool page is `0xa_000_000`, size `0x1_000`, and both map it read-write. The shell embeds the serial client config only. The agent embeds `fs_image::shell_client_config()` and then `net_image::shell_client_config()`.
- Kinds are Read 1, Write 2, Edit 3, ListDir 4, Search 5, WebFetch 6, and Browse 7. The name cap is 64, the argument cap is 128, and the result cap is 256. States are idle 0, browse 1, browse done 2, ok 3, and err 4.
- Shell channels are serial transmit 0, serial receive 1, tool completion 2 (`SHELL_TOOL_CHANNEL`), and browse 3 (`SHELL_BROWSE_CHANNEL`). Agent channels are tool request 0 (`AGENT_TOOL_CHANNEL`), browse 1 (`AGENT_BROWSE_CHANNEL`), filesystem server 2 (`AGENT_FS_CHANNEL`), network receive 3, and network transmit 4. A notify signals the other end.
- The shell worker zeros the page, fills the kind, name, and argument, notifies channel 2, and waits on that channel. The agent worker waits on channel 0, runs the tool, sets ok or err, and notifies channel 0. An error sets `result_len` to 0. The agent has priority 2 and the shell has priority 1, so the agent runs before the shell reaches the wait. The channel semaphore keeps that signal.
- Browse sets state browse and notifies agent channel 1. The shell root answers that notification before it calls `microkit_cothread_recv_ntfn` on the tool channel. It copies the name into the result, or sets `result_len` to 0 when the name length is out of range, sets browse done, and notifies shell channel 3. The agent then sets ok only when the state is browse done and `result_len` is greater than 0. Do not call `microkit_cothread_recv_ntfn` on the browse channel in the shell. The agent calls it on the tool, browse, filesystem, and network channels.
- Write unlinks the name and ignores errno 2, then opens with `Open::CreateWrite`. `fatfs` logs `FS_STATUS_NO_FILE` for that missing name. Read fails when the file is longer than 256 bytes. Edit reads at most 512 bytes and refuses a result longer than 256. List and search keep at most 32 names of 12 bytes and a result of at most 256 bytes. `.`, an empty path, and `/` name the root, so a child path is the bare name.
- WebFetch brings up Dynamic Host Configuration Protocol, connects to `10.0.2.2` port 8443, and reads the body of a `GET` for the given path. The path starts with `/` and contains no space, carriage return, or line feed. The body must fit in 256 bytes. `net_buffers_init` runs once on the transmit free queue with base 0, on the root, before the worker starts. Leave the receive free queue alone.
- The agent heap is 1 MiB. The agent worker stack is `0x1_0000`. The shell worker stack is `0x4000`. The protection-domain stack attribute stays `0x10_000`. Assertions stay on the root. Do not panic inside a cothread. Do not hold a `Files` borrow across a second `files()` call. Do not add `lerux-logging` or `lerux-interface-types`.
- `grok write NAME TEXT` prints `agent: tool write ok`. The other successful tools print the result bytes. A failed tool prints `agent: tool err`. A line is at most 80 bytes.
- Priorities are the drivers at 4, the virtualisers at 3, `fatfs`, `net_copy`, and `agent` at 2, and the shell at 1.
- `just test-agent-sddf` expects `agent: tool write ok` and then `hello-agent`. Keep those strings, `lerux shell ready`, and `agent: tool err` out of `expect` and `assert` messages. The one-shot ready lines print before `lerux shell ready`. Leave them.

## Program image (`qemu_virt_aarch64_program_sddf`)

Read Milestone 14 in [docs/plans/core/plan-lionsos.md](docs/plans/core/plan-lionsos.md) and [ADR-012](docs/decisions/007-012/012-ordinary-webassembly.md). Milestone 17 stays and is the postcard guest-model removal. `lerux-prog` is not in the tree. The engine is `wasmi` in `lerux-wasm`. JavaScript and WebAssembly are approved. The browser Wasm path is [lerux-ladybird/PLAN.md](lerux-ladybird/PLAN.md) milestone 18.

- Protection domains are the fetch image with `program` in place of `shell`. The program is `sddf-program.elf`. The crate has no board feature.
- The protection domain maps the four serial client regions, the three filesystem regions, and the network client queues and data regions. It leaves virtio memory-mapped input/output and the direct-memory-access regions unmapped. The config is the serial client page, the filesystem shell page, then the network shell page.
- Channels are serial transmit 0, serial receive 1, filesystem server 2, network receive 3, and network transmit 4. `net_buffers_init` runs once on the transmit free queue with base 0, on the root, before the worker. Leave the receive free queue alone. Do not initialise a queue twice.
- The worker checks the signature before instantiate. A bad signature prints `program: rejected` and does not instantiate the module. The signed module imports `lerux.read` for `/config/hostname`, `lerux.socket` (the first socket is 3), and `lerux.log`. The success line is `lerux-wasm: ran`. There is no Dynamic Host Configuration Protocol and no Transport Layer Security.
- `wasmi` features are `validate`, `prefer-btree-collections`, and `portable-dispatch`. Do not enable `std`, `wat`, `memory64`, or `simd`. Do not link the WebAssembly Micro Runtime or `wasmtime`.
- The heap is 2 MiB. The worker stack is `0x1_0000`. The protection-domain stack attribute stays `0x10_000`. Assertions stay on the root. Do not panic inside the cothread. Do not add `lerux-logging` or `lerux-interface-types`. One `files()` borrow covers open, read, and close.
- Priorities match the fetch image, with `program` at 1.
- `just test-program-sddf` expects `program: rejected` and then `lerux-wasm: ran`. Keep those strings, and `program: err`, out of `expect` and `assert` messages. The one-shot ready lines print before the rejection. Leave them.
- The live runtime is this protection domain. Milestone 17 stays in [docs/plans/core/plan-lionsos.md](docs/plans/core/plan-lionsos.md).

## File-descriptor library (`lerux-posix`)

Read Milestones 5, 6, 8, 11, 13, and 14 in [docs/plans/core/plan-lionsos.md](docs/plans/core/plan-lionsos.md). The library speaks the filesystem queue and, on the fetch, web, browser, agent, and program images, the socket calls. The shell on `qemu_virt_aarch64_fs_sddf` is the guest file caller. The shell on `qemu_virt_aarch64_web_sddf` is the guest listener. The shell on `qemu_virt_aarch64_browser_sddf` reuses the fetch socket calls. The agent on `qemu_virt_aarch64_agent_sddf` is the guest file and socket caller. The shell on that image is only the serial client. The program protection domain on `qemu_virt_aarch64_program_sddf` reads a file and allocates a socket. Its pipe does not connect.

- Paths are copied as given. Do not add a leading slash.
- Descriptors 0, 1, and 2 are not stored. The first `open` returns 3. Sockets are a separate table. The first `socket` also returns 3. A second `socket` while one is open returns errno 24. `listen` on an idle socket binds one port and keeps that same socket. `accept` waits until the peer is connected. A default `Tcp::listen` returns errno 95. A listen the stack rejects as already bound returns errno 98. `shutdown` finishes an open socket and leaves the table closed. `close` aborts and returns that table to empty. `send` before `connect` or `accept` returns errno 107. A second `connect` returns errno 106.
- A second call while a command is in flight returns errno 16.
- `FS_STATUS_NO_FILE` maps to errno 2. `FILE_ERR` and `EPERM` are both 1.
- `open_dir`, `read_dir`, and `close_dir` use the directory commands. `read_dir` returns `Ok(None)` for `FS_STATUS_END_OF_DIRECTORY` before that status is mapped. The status map would turn it into errno 1.
- `cargo test -p lerux-posix` is the host check. Keep `lerux shell ready` out of that crate.

## Ladybird libraries (`lerux-ladybird`)

- Keep every declaration in source order, including a property this subset does not resolve, and fail the whole parse on an at-rule or on a combinator other than descendant and child.
- Fold ASCII case only for type selectors and ordinary property names. Keep the sheet's spelling for class selectors, id selectors, custom-property names (the leading `--` included), and values. Store a custom property, or a call whose name is `var` under ASCII case-fold, as unresolved source text.
- Store the combinator on the compound it introduces, with none on the first compound. Treat only CSS whitespace between compounds as the descendant combinator, so a comment stays inside one compound.
- Let the accepted-property list classify the declaration's name only, and store every value as the sheet's source text.
- Store each compound's type, class, and id selectors as one source-ordered list. Omit comments from stored values. Keep a quoted value's quotes so an interior semicolon stays in that value.

## Host tooling (`tools/lerux-cli/**`)

- Use `anyhow::Result` at the CLI boundary; add context with `.context("…")?`.
- Use `clap` derive for subcommands.
- No `unwrap()` or `expect()` in production paths — use `?` or `bail!`.
- `std` only; do not depend on seL4 userspace crates. `lerux-sddf` is allowed: it has no seL4 dependency and is the shared layout for the config bytes the command-line interface checks. Do not depend on a protection-domain crate.

## Quality gates

Run before finishing Rust changes:

```bash
just check
```

This runs `cargo fmt --all --check`, clippy and tests for every crate named in the justfile `check` recipe (including `lerux-sddf`), and `lerux profile check-qos`. After protection-domain or shared userspace crate changes, also run:

```bash
just check-pd
```

`check-pd` runs cross-target clippy on all PD and shared userspace crates (one pass per arch). It needs an installed SDK for `SEL4_INCLUDE_DIRS`: `just fetch-sdk` on the cloud snapshot, and `just build-sdk` only when building the SDK from source. `just check-all` runs both.

PD changes may need a full board build (`just build` or `just build-pd <crate>`) because targets are seL4 cross-compile profiles.

Workspace `[lints]` in the root `Cargo.toml` sets clippy defaults; each crate inherits them via `[lints] workspace = true`.

CI runs `just check` before the SDK pipeline and `just check-pd` after the SDK artifact is ready (in parallel with smoke).

A few results look like success and are not:

- `lerux-cli` is a binary crate. Test it with `cargo test -p lerux-cli -- <filter>`. There is no `--lib` target. `--exact` needs the full path `module::tests::<name>`. A filter matches test function names, not the integration-test file name. Run a file with `cargo test -p <crate> --test <file stem>`. A filter that matches nothing still exits 0; `running 0 tests` is the result.
- The host proof of the MT7921 handshake is `just test-host lerux-swift`. That recipe sets `CARGO_TARGET_DIR` to `build/host`. A host test of `swift-mt7921` builds the queue module only, and `board-swift_sfx14_41g` is what links seL4. A filtered run is `CARGO_TARGET_DIR=build/host cargo test -p lerux-swift -- <filter>`.
- Ladybird CSS coverage is the host test of `lerux-ladybird-web`, which `support/scripts/host/host-check.sh` already runs, so a new `tests/` file needs no edit to that script, to `SHARED_CRATES`, or to the justfile, and `just test` stays the QEMU smoke of `qemu_virt_aarch64_ladybird`.
- Do not run `just check`, `just check-pd`, `just test-*`, and the `just make-lerux-iso-*` or `just burn-lerux-iso-*` recipes together. `just check` uses `build/host`. `just check-pd`, a smoke, and the ISO recipes share `build/target`, and both `just check-pd` and the ISO recipes invoke `cargo run -p lerux-cli` in the default target directory. Each ISO recipe is `cargo run -p lerux-cli -- iso` for one board and writes that board's protection domains into that directory.
- Update the milestone status, the board row, and the smoke counts in `docs/guide/ops/ci.md` only after `just check`, `just check-pd`, and that milestone's smokes have passed. The workflow `include` list and those hand-written counts move together. Leave the historical job counts inside `docs/plans/core/plan.md` as they were.
- Lint protection domains with `just check-pd`. That command sets up libclang. `cargo clippy` on a PD target without it panics inside bindgen.
- `ci = true` in `support/config/boards/boards.toml` is the set `just test-all` runs. GitHub smoke is the `include` list in `.github/workflows/rust.yml`. The job count in `docs/guide/ops/ci.md` is written by hand. A new board name is passed as `--features board-<name>` only when that key exists in the PD `Cargo.toml`.
- Take a QEMU `-device` property from that binary's `-device <name>,help`. The host kernel's interrupt mode is a different machine. `just test-x86-usb-kbd` covers qemu-xhci and QEMU's `usb-kbd`. The desk keyboard and the Intel xHCI path are the metal boot in `docs/hardware/boards/boards.md`.
- The exit status of a shell string is its last command. A redirected recipe that ends in `echo` reports that echo. Read the log for the recipe's own status line.
- An ice during `just check-pd` is one retry of the crate that architecture pass had reached, announced as `==> compiler ice in <crate>; clearing cross incremental caches and retrying once`, which deletes the new `rustc-ice-*.txt` and fails the run on a second ice, while each pass only adds `==> clippy (<arch>, N crate combos)` at its start, a `Finished` line is one crate combo still inside the run, and the result is the process exit.
- A QEMU smoke, a new architecture, system-description generation, a virtio image that combines devices, and a context-switch port follow `.cursor/skills/port-and-smoke/SKILL.md`. The serial log, plus a zero exit from both `just check` and `just check-pd` on that tree, is the completion check.
- The x86 GRUB ISO, `mb2-stub`, and the Swift panel mode line follow `.cursor/skills/uefi-grub-iso/SKILL.md`. A QEMU hello line does not prove the panel. A newer ISO file does not prove a new `loader.img`. `just make-lerux-iso-swift` rebuilds one image before packing: the Swift panel when the GOP buffer is `0xfc90000000`, and the VGA text page on any other x86 PC. It does not map the Inspiron AHCI disk. A VGA boot does not load, store, or bus-master the NVMe window, and it does not program the IOMMU or the MT7921. The stub reserves the panel and the MT7921 window only when the CPU can address them. `just burn-lerux-iso-swift` runs that recipe, then writes that ISO. The Z97 I217 shell and the Inspiron use the `-z97` and `-inspiron` recipes. None of the ISO recipes takes an argument. `just image` follows `BOARD`, which defaults to `qemu_virt_aarch64`. Before another Swift metal boot, `build/swift_sfx14_41g/system.system` names `phys_addr="0xfc90000000"`, `size="0x7e9000"`, and `page_size="0x1000"`. `FRAMEBUFFER_PHYS` is `0x00FC_9000_0000`.

## What not to do

- Do not introduce `std` into PD crates.
- Do not modify seL4 or Microkit sources under `deps/workspace/`.
- Do not add vendored rust-sel4 trees — use workspace dependencies.
- Do not "clean up" unrelated code, normalize experiments, or rewrite git history unless asked.

## Cursor Cloud specific instructions

The VM snapshot already has the full dev environment: system packages (cmake, ninja, dtc, xmllint, `qemu-system-{arm,x86,misc}`, ovmf, xorriso, clang, libclang, glib/pixman for SP804 QEMU), the pinned Rust nightly, `just`, the prebuilt Microkit SDK, and the cross toolchains. Do not reinstall these; the startup update script only runs `cargo fetch --locked`. x86 QEMU smokes boot a Limine ISO under OVMF (not `-kernel`).

- **SDK**: `check-pd` needs an installed SDK. On this snapshot that is `just fetch-sdk` (prebuilt SDK 2.3.0 at `deps/microkit-sdk/`, path in `deps/.sdk-path`). `just build-sdk` is only for building the SDK from source. It covers the `qemu_virt_aarch64`, `qemu_virt_riscv64`, `x86_64_generic`, and `rpi4b_4gb` boards used by the smoke matrix. All of `deps/workspace/`, `deps/microkit-sdk/`, `deps/toolchains/`, `deps/.sdk-path` are gitignored but persist in the snapshot. If the SDK is ever missing, re-run `just fetch && just fetch-sdk`. The download follows the Microkit tag in `deps/versions.toml` and replaces an SDK whose `VERSION` file does not match.
- **Cross toolchains auto-install**: `just build`/`just test` auto-download the ARM (`aarch64-none-elf`) and RISC-V toolchains into `deps/toolchains/` on the first PD build if absent — no manual ARM toolchain step needed.
- **Commands** are documented in the `README.md`/`justfile`: `just check` (host lint, no SDK), `just check-pd` (cross clippy, needs SDK), `just test` (`qemu_virt_aarch64_ladybird`). `just test-browser-sddf` is the browser and maths menu on `qemu_virt_aarch64_browser_sddf`. `just test-ladybird` is the same image as `just test`. Other boards via `BOARD=... just test` or the `just test-*` recipes. Hello stays `BOARD=qemu_virt_aarch64_hello just test`. `xh` on this architecture is `just test-fetch-sddf`, which boots `qemu_virt_aarch64`. The filesystem smoke is `just test-fs-sddf`.
- **Caveat**: `init`/`composed`/`*-composed` boards need patched SP804 QEMU — run `cargo run -p lerux-cli -- install sp804-qemu` first (build deps are already installed). Not required for the default hello/echo/virtio/http flows.

## Further reading

**General idiomatic Rust**

- [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/) — official naming, error, and API design
- [Apollo Rust Best Practices](https://github.com/apollographql/rust-best-practices) — practical idioms and lint discipline
- [Rust Design Patterns — Idioms](https://rust-unofficial.github.io/patterns/idioms/)
- [cheats.rs](https://cheats.rs/) — concise ownership, string, and error tips
- [Clippy](https://doc.rust-lang.org/clippy/) — machine-enforced idioms
- [idiomatic-rust index](https://corrode.dev/idiomatic-rust/) — curated article list

**lerux / embedded context**

- [Rust on seL4](https://docs.sel4.systems/projects/rust/)
- [rust-sel4 API docs](https://sel4.github.io/rust-sel4/)
- [Embedded Rust Book — no_std](https://docs.rust-embedded.org/book/intro/no-std.html)
- [High Assurance Rust](https://highassurance.rs/) — firmware-oriented patterns

## Agent skills

### Issue tracker

Issues and specs live as GitHub issues on `julerex/lerux`. See `docs/agents/issue-tracker.md`.

### Triage labels

Default roles: `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, and `wontfix`. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context. Domain language is `docs/guide/overview/context.md`; architecture decision records are `docs/decisions/`. See `docs/agents/domain.md`.
