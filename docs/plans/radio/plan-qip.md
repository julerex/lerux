# QIP investigation

Last updated: 2026-11-13

**Status:** The investigation pass has run. The choice is option 3. A host test of `lerux-wasm` calls `render` on `text/rgb-to-hex.wasm`. No protection domain changed. No architecture decision record changed.

**Source:** [patrickgwsmith/qip](https://github.com/patrickgwsmith/qip). The investigation pin was commit `b65cbad5aedf749581f606215f95378810251390` (2026-10-15, "Vectorize WGSL invocations and add Perlin and Atkinson demos"). On 2026-11-13 `main` was commit `e09009b82d88e8d8b330c3bd3fc629d507405be6` (2026-11-12, "Add qipgui command and Q3 2026 sources to the ARR chart page"). The measurements below are at that later commit. The site is <https://qip.dev>. The license is Apache-2.0. The authoring language is Zig. The published artifact is a WebAssembly module.

**Goal:** Decide whether any QIP contract or component belongs in lerux, and which host would run it. The recommendation is below. The guest smoke is a follow-on.

## What QIP is

QIP is a set of small WebAssembly contracts for a finite transform. A normal component receives bytes, uniforms, and, on the interactive contracts, a time and events that the host supplies. It returns bytes. It does not receive a filesystem, a network, a clock, an environment, or a secret. The project states this boundary as a deliberate rejection of the WebAssembly System Interface, which it treats as too large and too tied to ambient host state for a deterministic transform.

The contract index is `docs/component-contract.md` in that tree. Maturity, in the project's own words:

| Contract | Work | Maturity |
| --- | --- | --- |
| Content | One input, one `render`, one output | Mostly stable |
| Time and Events | Retained state, animation, keyboard, pointer | Implemented; evolving |
| Graphical | Content whose output is a KTX2 frame, plus optional Time and Events | Implemented; evolving |
| Text interface | UTF-8 or ANSI frames | Implemented; evolving |
| Compliance | Executable cases against a Content component | Evolving |
| Tile | In-place 64 by 64 RGBA32Float filters (`IMAGE.md`) | Separate from Content |

Content is the contract an investigation can quote. The interactive contracts can change during the project's alpha, and the repository says components may need a rebuild when they do.

A host calls a Content component. The module does not call the host:

```text
host reads input_ptr and the input capacity
host writes the input bytes into exported memory
host sets optional uniform_set_<key> values
host calls render(input_size) -> i64
host reads the returned range, or stops on rejection
```

Exports that carry a pointer or a size are zero-argument functions returning `i32`. An exported global of the same name does not satisfy the contract. A normal Content module has no imports. `render` packs its result in an `i64`:

```text
bit 63 clear: bits 62..32 are the output pointer, bits 31..0 are the byte count
bit 63 set:   rejection; the low 32 bits are optional failure detail; the host reads no output
```

The pointer on success must be below `0x80000000`, the range must lie in memory, and the size must not exceed the declared output capacity. A trap discards the instance. A recoverable rejection may reuse it.

The command-line host is `qipx` (`npm` package `@qip.dev/qipx`). `qip run` executes Content only. One published vector is `rgb(101, 79, 240)` through `text/rgb-to-hex.wasm`, which prints `#654ff0`. Pipelines are ordered modules. The host, not the module, matches media types between stages.

Hard limits, from `docs/hard-limits.md`: the command-line host rejects `memory.grow` unless the caller opts in and sets a memory cap. A declared memory with no maximum fails that cap. The strict profile (no imports, one memory, a declared maximum, no `memory.grow`, no shared memory, no atomics, no start function, no indirect calls, an acyclic direct-call graph) is an optional checker component, `application/wasm/wasm-strict-profile.wasm`. It is not the default `qip run` policy. Single-instruction multiple-data opcodes are allowed in that strict profile. The checker components are themselves WebAssembly modules.

## What lerux already decided

These decisions stay in force while this investigation runs.

- Userspace is Rust. A protection domain does not link Zig, C, the WebAssembly Micro Runtime, or `wasmtime`. [ADR-012](../../decisions/007-012/012-ordinary-webassembly.md).
- A program that arrives after boot is an `LRW1` blob: magic, version 1, a WebAssembly payload of at most 4096 bytes, and an ed25519 signature. Unsigned bytes are not instantiated. [ADR-010](../../decisions/007-012/010-program-runtime.md).
- The engine is `wasmi` 2 in `lerux-wasm`. The features are `validate`, `prefer-btree-collections`, and `portable-dispatch`. `std`, `wat`, `memory64`, and `simd` stay off. Both runtime heaps are 2 MiB.
- `run` instantiates a module that imports `lerux.log`, and may import `lerux.read` and `lerux.socket`, then calls the export `start`. The postcard `program-runtime` protection domain is not in the tree. Milestone 17 stays and is the postcard guest-model removal. The live runtime is `qemu_virt_aarch64_program_sddf` (`sddf-program`), which logs `lerux-wasm: ran` after a rejection line. One engine, one protection domain, one calling convention. JavaScript and WebAssembly are approved. The browser is modelled on Ladybird and rewritten in Rust.
- `lerux prog pack` compiles a Rust source with `rustc` and signs the result. It does not wrap a WebAssembly file that already exists. `signing_message` and `encode` in `lerux-wasm` already build an `LRW1` blob from raw bytes.
- The interactive engines are `lerux-html` and `lerux-web`, modelled on Ladybird and rewritten in Rust, not a port of Ladybird, Chromium, or WebKit C++. JavaScript and WebAssembly are approved. [ADR-009](../../decisions/007-012/009-interactive-surface.md). The desk wayfinder keeps those engines until a ticket on [`.scratch/desk-browser/map.md`](../../../.scratch/desk-browser/map.md) says otherwise. This investigation is not that ticket.
- The sDDF browser image paints a 320 by 64 frame in `GPU_FORMAT_B8G8R8A8_UNORM`. The desk-browser spec ([desk-browser.md](../../hardware/boards/desk-browser.md), [ADR-013](../../decisions/013-014/013-desk-intel-scanout.md)) uses a 1024 by 768 linear framebuffer with a 1024 by 752 page under a 16-row address line. QIP's KTX2 profiles include both `R8G8B8A8_SRGB` and `B8G8R8A8_SRGB`, plus 32-bit float profiles. Those are pipeline annotations, not a general media type.

## Where the two calling conventions meet

```text
lerux program                         QIP Content component
  module imports lerux.log              module imports nothing
  runtime calls start()                 host calls render(input_size)
  module asks the host for a file       host writes the input bytes first
  payload at most 4096 bytes            catalog modules range from 135 bytes to megabytes
  signature checked before instantiate  qip.dev is an ordinary HTTPS GET
```

The engine can host both conventions. One `run` cannot. The linker defines `lerux.log`, `lerux.read`, and `lerux.socket` and does not require the module to import them, so a Content module with an empty import section can still instantiate. `run` then looks up the export `start` and returns `Error::Export` when it is missing. `instantiate_and_start` also runs a start section when the module has one. The strict profile forbids that section; a catalog module may still contain one, which step 3 of the investigation records.

Blob sizes at the pinned commit, from the Git tree, before any instantiation:

| Module | Bytes | Against the 4096-byte envelope |
| --- | --- | --- |
| `bytes/identity.wasm` | 135 | inside |
| `text/trim.wasm` | 322 | inside |
| `text/rgb-to-hex.wasm` | 972 | inside |
| `image/png/png-to-bmp-b8g8r8a8-srgb.wasm` | 8905 | outside |
| `image/png/png-to-bmp-b8g8r8a8-srgb-simd.wasm` | 12465 | outside |
| `application/wasm/wasm-strict-profile.wasm` | 10590 | outside |
| `text/html/html-link-extractor.wasm` | 11143 | outside |
| `text/html/html-page-wrap.wasm` | 21972 | outside |
| `text/markdown/commonmark.0.31.2.wasm` | 92647 | outside |
| `text/markdown/gfm-commonmark.0.31.2.wasm` | 97828 | outside |
| `image/svg+xml/svg-rasterize-to-ktx2-r8g8b8a8-srgb.wasm` | 290256 | outside |
| `image/svg+xml/svg-rasterize-skia-with-fonts-to-ktx2-r8g8b8a8-srgb.wasm` | 3439891 | outside |
| `tui/qipdb.wasm` | 130773 | outside |

These are file sizes at commit `e09009b82d88e8d8b330c3bd3fc629d507405be6`. Declared linear memory is in the recommendation. A file that fits the envelope can still declare a memory the 2 MiB heap cannot hold. A filename without `simd` is not evidence that the body lacks `simd` opcodes. The PNG module with no `simd` in its name has no SIMD opcode. The CommonMark module's file contains the letters `simd` and has no SIMD opcode.

## Options

The investigation chooses one. It records the others as declined in the recommendation.

### 1. Stop

Write the measurements and stop. Choose this when every candidate module needs `simd`, `memory.grow`, or a linear memory the heap cannot hold, or when the Content contract is the only fit and no lerux caller needs a pure transform.

### 2. Host fixture tool

Run `qipx` on the developer machine to produce an HTML or pixel fixture an existing smoke already compares. The guest gains no dependency and no module. Choose this when the useful output is a golden file. This does not exercise `wasmi`.

### 3. Content host on the existing engine

Add a second entry point beside `run`. The host checks the signature, instantiates with the current `wasmi` features, writes the input, calls `render`, and reads the packed `i64`. `sddf-program` keeps `start` and the `lerux.*` imports.

The first module is one of `bytes/identity.wasm`, `text/trim.wasm`, or `text/rgb-to-hex.wasm`, packed as `LRW1` through `signing_message` and `encode`, verified with the smoke key. The vector for the third is `rgb(101, 79, 240)` to `#654ff0`. The probe runs as a host test of `lerux-wasm`. A guest smoke waits until that test instantiates the module under the features ADR-012 already enables.

This option does not raise the 4096-byte cap, enable `simd`, or change `run`. A larger catalog module is a later decision and needs its own note in ADR-010.

### 4. Strict profile as a Rust gate

Reimplement the strict-profile rules in Rust and run them on the bytes after the signature check and before instantiate: no imports, one memory, a declared maximum, no `memory.grow`, no start function, no indirect calls, an acyclic direct-call graph. The QIP checker module stays out. A checker that is itself a 10 KiB WebAssembly module needs a host, and using it to admit modules is circular until option 3 exists.

Choose this when the goal is a smaller artifact policy for guest programs, including programs lerux compiles itself. The QIP checker is the specification. It is not the implementation. Single-instruction multiple-data opcodes are legal in the QIP strict profile and illegal under the current `wasmi` features, so a Rust gate has to say which of those two policies it is copying.

### 5. A pipeline in front of the desk fetch path

The desk-browser spec still names `request-server` for the fetch. A runtime would run a pinned Content module. `lerux-html` and `lerux-web` either consume that output or stay on the path. This touches the desk wayfinder and ADR-009. It starts only after option 3 has measured a module that does useful document work, and only after a ticket on the desk map says the engines may change. CommonMark at this commit is 92 KiB before linear memory. The 4096-byte envelope cannot hold it.

### 6. Graphical frames into the bitmap

A Time and Events module exports `begin_update_at(now_ms)`, `finish_update`, and optional `key_event` and `pointer_event`, and `render` returns a KTX2 frame. The host would copy pixels into the shared bitmap or the virtio graphics client region.

The host supplies `now_ms`. The module does not read a clock. The filesystem image has a timer protection domain. The browser image does not. The desk map now records the keyboard path (`console-driver` to `browser-ui`) and the VESA pixel format on the Intel path ([ADR-013](../../decisions/013-014/013-desk-intel-scanout.md)). QIP's 8-bit profiles and `GPU_FORMAT_B8G8R8A8_UNORM` can be the same byte order only for `B8G8R8A8`. This option waits on options 3 and 5, and on the contract leaving alpha.

## What this investigation will not propose

- Vendoring or submodule-pinning the tree. The GitHub size field is about 171 MiB, the artifacts are committed next to their sources, and the contracts are still in alpha.
- A Zig toolchain, the Go image host, the Node command-line host, or a browser custom element inside a protection domain.
- Turning `simd` on, or switching the engine to `wasmtime`, so that a catalog module runs.
- Fetching a component from `qip.dev` during boot or during a smoke.
- Replacing the Microkit system description with the QIP site router.
- Amending the desk wayfinder, ADR-009, ADR-010, or ADR-012 inside the investigation pass. A recommendation that needs one of those changes says so and stops.

Apache-2.0 bytes that a later pass does copy into the repository keep that license notice. The lerux tree is MIT. Copying the Zig sources is not required for option 3.

## Investigation pass

One pass. Do these in order. The exit is an edit to the recommendation section below.

1. Confirm the pinned commit. If `main` has moved, record the new commit, re-measure the table above, and read the contract pages again before trusting this summary.
2. Read, at that commit, `docs/content-component.md`, `docs/hard-limits.md`, `docs/uniforms.md`, `docs/time-and-events.md`, `docs/gui-components.md`, the KTX2 section of `docs/formats.md`, and the pipeline rules in `docs/recipes.md`. Quote a rule in the recommendation only when the choice depends on it. Do not paste the pages into this repository.
3. For each row in the size table, plus one small `gui/*.wasm` that declares `image/ktx2`, record: import section, memory minimum and maximum, whether `memory.grow` appears, whether a `simd` opcode appears, whether `call_indirect` appears, whether a start function exists, and the export names and types. Decode the module. Do not instantiate it in this step.
4. Instantiate, on the host, the modules from that table that are inside the 4096-byte envelope, using `wasmi` with the features `lerux-wasm` already enables. Call the getters and `render`. Compare `text/rgb-to-hex.wasm` to `#654ff0`. Record the trap, the rejection bit, or the output bytes. This step may be a scratch binary. It becomes a `lerux-wasm` test only if the recommendation selects option 3.
5. Decode the memory section of `text/markdown/commonmark.0.31.2.wasm` and of the PNG module that has no `simd` in its name. Compare the declared memory, the file size, and `wasmi`'s own structures with the 2 MiB heap. State whether option 5 is possible without a heap change.
6. Write the recommendation: the chosen option, each declined option in one sentence, the measurements that forced the choice, and whether a later pass needs an architecture decision record before any production code. If the choice is option 3, name the module, the input, the expected output, and that the guest smoke is a follow-on. Stop.

## Recommendation

Option 3. `lerux-wasm` gains `render_signed` beside `run`. The module is `text/rgb-to-hex.wasm` from commit `e09009b82d88e8d8b330c3bd3fc629d507405be6`, 972 bytes, packed as `LRW1` and checked with the smoke key. The input is `rgb(101, 79, 240)`. The output is `#654ff0`. The host test is `content_render_returns_the_published_hex`. The guest smoke is a follow-on. `sddf-program` still calls `start`.

The file sizes that moved at the new commit are the strict-profile checker (10590), `html-page-wrap` (21972), the SVG rasterizer (290256), and `qipdb` (130773). Identity, trim, `rgb-to-hex`, both PNG modules, the link extractor, and both CommonMark modules kept the sizes from the 2026-10-15 pin. The Skia rasterizer is still 3439891 bytes.

`wasmi` 2.0.0 with `validate`, `prefer-btree-collections`, and `portable-dispatch` decoded every row. A page is 65536 bytes. The ADR-012 heap is 2 MiB, 2097152 bytes.

| Module | Memory | What the engine did |
| --- | --- | --- |
| `bytes/identity.wasm` | 1024 pages, 67108864 bytes | Instantiated and copied the input. The declared memory is larger than the heap. |
| `text/trim.wasm` | 65 pages, 4259840 bytes | `  hello  ` rendered `hello`. The declared memory is larger than the heap. |
| `text/rgb-to-hex.wasm` | 3 pages, 196608 bytes | `rgb(101, 79, 240)` rendered `#654ff0`. No imports, no `memory.grow`, no indirect call, no SIMD opcode, no start function. |
| `image/png/png-to-bmp-b8g8r8a8-srgb.wasm` | 2586 pages, 169476096 bytes | Parsed. No SIMD opcode. The declared memory is larger than the heap. |
| `image/png/png-to-bmp-b8g8r8a8-srgb-simd.wasm` | 2586 pages | Parse failed: SIMD support is not enabled. 27 SIMD opcodes. |
| `text/markdown/commonmark.0.31.2.wasm` | 311 pages, 20381696 bytes | Parsed. Two `call_indirect` opcodes and no SIMD opcode. The declared memory is larger than the heap. |
| `gui/mandelbrot.wasm` | 35 pages, 2293760 bytes | The one small `gui/*.wasm` whose bytes contain `image/ktx2`. Output type `image/ktx2;vkFormat=R8G8B8A8_SRGB;colorPrimaries=BT709;transferFunction=SRGB`. It also exports `begin_update_at`, `finish_update`, `key_event`, and `pointer_event`. `render(0)` returned a KTX2 frame of 614624 bytes. The declared memory is larger than the heap. |

`rgb-to-hex` is the envelope module whose file, declared memory, and `wasmi` module fit under that heap.

Rules the choice uses. A success result has bit 63 clear, the output pointer in bits 62 through 32, and the byte count in bits 31 through 0, and the pointer is below `0x80000000`. The command-line host rejects `memory.grow` with no opt-in, and a declared memory with no maximum fails the memory cap. `rgb-to-hex` declares a maximum of 3 pages and contains no `memory.grow`. The strict profile allows SIMD instructions. These `wasmi` features do not, which is why the SIMD PNG does not parse. A pipeline matches an `image/ktx2` profile by its parameters. The browser frame is `B8G8R8A8`. The small GUI module declares `R8G8B8A8_SRGB`.

Option 1 stays closed. `rgb-to-hex` instantiates under the current features and its 3 pages fit the heap, so the stop condition does not hold.

Option 2 stays closed. A fixture tool on the developer machine would not call `wasmi`. The result this pass needs is that engine call.

Option 4 stays closed. The QIP strict profile allows SIMD, and ADR-012 leaves the `simd` feature off. A Rust copy of that checker would admit modules this engine cannot parse.

Option 5 stays closed. CommonMark is 92647 bytes with a 311-page memory and two indirect calls. The PNG module with no SIMD opcodes still declares 2586 pages. Neither fits the 4096-byte envelope or the 2 MiB heap, so a pipeline in front of the desk fetch is not possible without a heap change.

Option 6 stays closed. `gui/mandelbrot.wasm` fits the envelope and returns a KTX2 frame, and its 35-page memory is above 2 MiB. The content type is the `R8G8B8A8_SRGB` profile. The time-and-events exports are a second contract. The browser image has no timer.

This pass does not amend ADR-009, ADR-010, or ADR-012. `render_signed` is a library entry point and `run` is unchanged. A guest smoke that calls `render` from `sddf-program` needs a note in ADR-012 first. That record describes `start` and the `lerux.read`, `lerux.socket`, and `lerux.log` imports. The fixture bytes stay under the Apache-2.0 notice in `userspace/crates/web/lerux-wasm/tests/fixtures/NOTICE`.
