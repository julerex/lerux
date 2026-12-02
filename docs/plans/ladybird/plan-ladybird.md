# Ladybird gaps

Last updated: 2026-12-02

**Status:** Milestone 14 has landed. [lerux-ladybird/PLAN.md](../../../lerux-ladybird/PLAN.md) has landed through milestone 20. This file starts after that exit. Milestones run in order. Implement one milestone per pass, and only after the previous milestone's exit holds. Milestone 1 submits a POST form. Milestone 2 stores a cookie and sends it on the next request. Milestone 3 follows one redirect. Milestone 4 resolves the URL host through the Domain Name System. Milestone 5 opens a second tab. Milestone 6 delivers a mouse click. Milestone 7 scrolls the page. Milestone 8 lays out a flex row. Milestone 9 lays out a grid. Milestone 10 decodes a JPEG. Milestone 11 inserts `document.write` into the open parser. Milestone 12 runs a promise callback as a microtask. Milestone 13 evaluates a string with `eval`. Milestone 14 lets the worker fetch a document.

**Goal:** Close the gaps [lerux-ladybird/PLAN.md](../../../lerux-ladybird/PLAN.md) leaves after milestone 20, in an order that can build on that image. The browser is still the one named in that file: Rust, `#![no_std]` plus `alloc`, modelled on Ladybird and rewritten in Rust, not a port of the Ladybird, Chromium, or WebKit C++ sources.

**Architecture:** The protection domains, the shared pages, and the library crates stay the ones milestone 20 left. `request_server` remains the only protection domain that speaks to the network. `web_content` paints the shared bitmap. `browser_ui` presents it and forwards input. `image_decoder` decodes one image and returns to idle. `web_worker` runs one worker. Microkit cannot spawn, so a second tab is a second top-level navigable inside the one `web_content`, and a lookup stays a function inside `request_server`.

`qemu_virt_aarch64_ladybird` stays outside the continuous-integration job list. That is the current fact. `ci` stays false, and the board stays in the waiting list in [docs/guide/ops/ci.md](../../guide/ops/ci.md#waiting-on-a-smoke). No milestone in this file adds the board to the workflow `include` list or changes the smoke counts on that page.

Related: [lerux-ladybird/PLAN.md](../../../lerux-ladybird/PLAN.md), [plan-lionsos.md](../core/plan-lionsos.md) milestones 12 and 18, [ADR-009](../../decisions/007-012/009-interactive-surface.md).

## Rules

These hold for every milestone. The rules in [lerux-ladybird/PLAN.md](../../../lerux-ladybird/PLAN.md) still hold, including `#![no_std]`, no new crates.io crate, and no dependency on `lerux-html` or `lerux-web`.

- A host test exits the library change. A guest change also passes `just check`, `just check-pd`, and `just test-ladybird`. Bare `just test` boots this same image. `just test-browser-sddf` keeps passing.
- The one-shot server is `tools/lerux-cli/src/run/helpers/https_one.rs`. Its connection cap covers the documents the boot already loads plus the new step. Raise the cap in the same milestone when the new step would exceed it.
- Shared pages stay `#[repr(C)]`. Fill one by zeroing it, then assigning fields. A new channel end is written into the Ladybird system description. The protection domain reads that identifier. A number the description does not contain is a bug.
- The frame stays 320 by 64. The address line stays the 16 rows `browser_ui` paints above it. The sample is still the first pixel that is not opaque white.

## Milestone 1 — POST

**Ladybird:** HTML form submission. [lerux-ladybird/PLAN.md](../../../lerux-ladybird/PLAN.md) milestone 17 submits a GET form and leaves POST out.

**Exit:** A host test builds the body of a POST form. `just test-ladybird` submits that form and the following pixel line is the response document.

**Status note:** A POST form stores its fields as `application/x-www-form-urlencoded` and leaves the query empty. A body longer than the request page cap sets the error state and is not sent. The guest types `https://host:8443/post.html`, tabs to the control, and expects `title posted` and `pixel 000000ff`. GET `/sent?q=x` is unchanged. `ci` stays false.

- The form's `method` is POST. The action resolves with `lerux-ladybird-url`. An empty action is the current document's URL. The fields are the request body, `application/x-www-form-urlencoded`, and the URL query stays empty. A space in a value is stored as `+`.
- `request_server` writes that body on the request. The response body is still the shared region of 64 KiB. A request body that does not fit the page's body cap sets the error state and does not send.
- A GET form from milestone 17 of that file still puts its fields in the query. The one-shot server accepts this POST and returns the response document.
- One text control and the existing submit control are enough.

Out of scope: file inputs, multipart bodies, and a password field that accepts keys.

## Milestone 2 — Cookies

**Ladybird:** `Libraries/LibWeb` cookie jar, stored by the process that performs the load. On this image that process is `request_server`.

**Exit:** A host test stores one `Set-Cookie` and shows the next request to that host carrying `Cookie`. `just test-ladybird` loads a document that sets the cookie and a second document whose title is present only when the cookie came back.

**Status note:** The jar in `request_server` keeps one `id=lerux` pair for `host`. The guest loads `https://host:8443/cookie.html`, then `https://host:8443/crumb`, and expects `title crumb`. Without the cookie that path is a 404. `ci` stays false.

- The jar lives in `request_server`. One name and value for the host `host`. The default path is `/`. A later request to that host sends the pair.
- `web_content` does not parse `Set-Cookie` and does not map a network queue. The cookie is applied when the response is received, before the body is published.
- The one-shot server sets the cookie on one path and echoes it on the next path.

Out of scope: `Expires`, `Max-Age`, `Domain` for a host other than `host`, and `HttpOnly` as a script-visible flag. The page has no `document.cookie`.

## Milestone 3 — Redirects

**Ladybird:** navigation follows a redirect response. [lerux-ladybird/PLAN.md](../../../lerux-ladybird/PLAN.md) milestone 10 treats a status other than 200, including a redirect, as an error.

**Exit:** A host test follows one `Location` that is a path. `just test-ladybird` loads `https://host:8443/go` and paints the fixture the existing `302` points at.

**Status note:** `GET /go` is still the one `302` to `/fixture.html`. The guest follows that path, and the smoke expects `title lerux` and `pixel 000000ff`. A second hop, another scheme, or another host is an error. The cookie jar is kept. `ci` stays false.

- Status 301, 302, 303, 307, and 308 with a `Location` are one hop. The hop is a path or an absolute `https` URL whose host is `host`. A `Set-Cookie` on that response is stored before the hop. A 302 or 303 of a POST becomes a GET. A 307 or 308 keeps the method and the body.
- A second redirect, a `Location` with a scheme other than `https`, or a host other than `host` sets the error state. The jar from milestone 2 is kept.
- `GET /go` is already that `302` in the one-shot server. This milestone does not add a second redirect there.

Out of scope: redirect loops, a `Location` whose host is looked up, `meta` refresh, and a second request in flight.

## Milestone 4 — Public Domain Name System

**Ladybird:** `Services/LookupServer`. Name lookup stays inside `request_server` until a second client needs its own protection domain.

**Exit:** A host test resolves `host` to `10.0.2.2` and rejects a name the helper does not answer. `just test-ladybird` loads `https://host:8443/fixture.html` with the address taken from that answer.

**Status note:** The board sets `qemu.dns_one`. `request_server` queries `host` at `10.0.2.3` and connects to `10.0.2.2`. The boot fixture is that load. A name the helper does not answer does not paint. `ci` stays false.

- The board sets `qemu.dns_one`. The helper is the one the browser image already uses: `host` is one A record for `10.0.2.2`, and any other name is an error. The guest sends the query to `10.0.2.3`.
- `request_server` connects to the answered address. The Transport Layer Security name is the host from the URL. A URL whose host the helper does not answer sets the error state and does not paint the fixture.
- A redirect from milestone 3 whose `Location` names `host` uses this lookup. A `Location` whose host the helper does not answer is still an error.

Out of scope: a name other than `host`, the open internet as the smoke oracle, Domain Name System over Transport Layer Security, and a separate lookup protection domain.

## Milestone 5 — Extra tabs

**Ladybird:** `Documentation/BrowsingContextsAndNavigables.md`. A `target` that names a new browsing context opens another top-level navigable. [lerux-ladybird/PLAN.md](../../../lerux-ladybird/PLAN.md) milestone 11 leaves that out, and milestone 16 leaves the tab strip out.

**Exit:** A host test keeps two top-level documents and shows the second after a `target` that opens a new tab. `just test-ladybird` activates that link, then selects the other tab, and the title line changes to the selected document.

- Two top-level navigables in the one `web_content`. There is no second `web_content`. The active navigable is the one painted into the shared bitmap. Selecting the other tab publishes that document's bitmap again.
- `browser_ui` paints one tab strip in the rows it already owns above the page. It does not parse HTML. A serial byte that the address line and the page do not already consume selects the other tab.
- A link whose `target` asks for a new tab opens the second navigable through the same request page, after the current load has finished. A third tab, or a second open while both slots are held, leaves the page as it is.

Out of scope: a protection domain per tab, more than two tabs, and closing a tab.

## Milestone 6 — Mouse

**Ladybird:** the Browser process forwards pointer input. WebContent hit-tests. [lerux-ladybird/PLAN.md](../../../lerux-ladybird/PLAN.md) milestone 16 sends keys on the serial port and leaves pointer input out.

**Exit:** A host test hit-tests a point inside a link. `just test-ladybird` sends a press and a release on that link and prints the title the link loads.

- The pointer arrives on the serial client `browser_ui` already owns. The bytes are a position in the 320 by 64 page and a button. `browser_ui` forwards them to `web_content`. No virtio device is added, so virtio-net stays at `+0xe00` and virtio-gpu stays at `+0xa00`.
- Hit testing returns the element under that point. A press and release on a link activates it under the navigation rules already in the tree. A release outside the pressed element does not activate it.
- Keys from milestone 16 of that file still edit the address line and move focus.

Out of scope: hover, drag, a second button, and a USB or virtio tablet.

## Milestone 7 — Scroll

**Ladybird:** the paint section of `Documentation/LibWebFromLoadingToPainting.md`. [lerux-ladybird/PLAN.md](../../../lerux-ladybird/PLAN.md) milestone 8 leaves scroll out. A fragment already sets a scroll offset and does not fetch again.

**Exit:** A host test lays out a document taller than 64 pixels and shows a glyph moving into the sampled pixel after a scroll. `just test-ladybird` sends a wheel step and the sampled line changes.

- The bitmap stays 320 by 64. Layout may extend past y=64. Paint copies the window at the scroll offset. Pixels outside that window are not drawn.
- The wheel is a step on the pointer from milestone 6. It changes the offset of the active tab and does not navigate. The fragment offset from the earlier navigable milestone still applies, and a new navigation starts at offset 0 unless the URL has a fragment.
- The sampled line is taken from the window that was painted.

Out of scope: smooth scrolling, a scrollbar as a hit target, and a nested scroller.

## Milestone 8 — Flex

**Ladybird:** the layout section of `Documentation/LibWebFromLoadingToPainting.md`. The layout tree today has block and inline formatting. `display` computes `inline`, `block`, and `none`.

**Exit:** A host test lays out a row of two items and records their positions. `just test-ladybird` paints a document whose sampled pixel is the first item in that row.

- `display: flex` computes to flex. The container is a flex formatting context in the row direction, with no wrap. Items are laid out in source order on one line. A flex item that is a block container lays out its own children as it does today.
- The user-agent sheet does not set flex. An author rule does. `inline`, `block`, and `none` stay the values they are.

Out of scope: wrapping, the column direction, `gap`, `order`, and grid.

## Milestone 9 — Grid

**Ladybird:** the same layout section. Grid is a formatting context of its own, added after flex so the layout tree already has a context that is not block or inline.

**Exit:** A host test lays out two columns and records both item positions. `just test-ladybird` paints a document whose sampled pixel is the item in the first column.

- `display: grid` computes to grid. The container has a fixed count of columns named in the author rule. Items occupy cells in source order, one cell each. Rows grow to the items.
- A grid item lays out its children in the formatting context those children already use. Flex from milestone 8 is unchanged.

Out of scope: named lines, named areas, dense packing, and subgrid.

## Milestone 10 — JPEG

**Ladybird:** `Libraries/LibImageDecoders`. [lerux-ladybird/PLAN.md](../../../lerux-ladybird/PLAN.md) milestone 12 decodes one PNG and leaves JPEG out.

**Exit:** A host test decodes a baked baseline JPEG into known pixels. `just test-ladybird` paints a document whose `img` is that JPEG, and the sampled pixel is the pixel the test names.

- The decoder accepts an 8-bit baseline JPEG with Huffman coding and one frame. It is written in `lerux-ladybird-image`. The PNG decoder stays.
- `web_content` still sends the encoded bytes and waits. `image_decoder` decodes one image, writes pixels, notifies, and returns to idle. An unsupported JPEG leaves the box empty, and the rest of the page paints.
- The guest file is a new fixture under `support/payload/fixtures/browser/sample/`, small enough for the encoded page.

Out of scope: progressive JPEG, arithmetic coding, EXIF orientation, animated PNG, and interlacing.

## Milestone 11 — `document.write`

**Ladybird:** the HTML parser's insertion of a string during a classic script. [lerux-ladybird/PLAN.md](../../../lerux-ladybird/PLAN.md) milestones 4 and 14 leave `document.write` out. A parser-inserted script today runs after the tree is built.

**Exit:** A host test parses a document whose script writes a paragraph, and that paragraph is in the tree before paint. `just test-ladybird` still prints `title scripted` for the existing scripted document.

- A parser-inserted classic script runs when its end tag is reached. `document.write` appends to the input stream, and parsing continues with those tokens. The script in `support/payload/fixtures/browser/script.html` still finds the element that precedes it.
- A call after the document has finished parsing does not insert tokens and does not replace the document. `document.writeln` is the same insertion with a trailing newline.

Out of scope: `document.open`, a write from a microtask, and a write that runs after the load event.

## Milestone 12 — Promises

**Ladybird:** `Libraries/LibJS` promises, and the microtask checkpoint. [lerux-ladybird/PLAN.md](../../../lerux-ladybird/PLAN.md) milestone 13 leaves promises out, and milestone 14 leaves microtasks out.

**Exit:** A host test runs a script whose `then` callback stores a value, and that value is visible before paint. The test does not link `lerux-ladybird-web`. `just test-ladybird` loads a document whose title is set from that callback.

- Values include a promise. `Promise` resolves and rejects. `then` queues a microtask. The checkpoint runs after the current script and before paint.
- A rejection with no handler leaves the document in place and records the script error the control page already carries. `browser_ui` still prints `script err` and presents the bitmap.

Out of scope: `async`, `await`, `Promise.all`, and `fetch` on the page.

## Milestone 13 — `eval`

**Ladybird:** `Libraries/LibJS` direct `eval`. [lerux-ladybird/PLAN.md](../../../lerux-ladybird/PLAN.md) milestone 13 leaves `eval` out.

**Exit:** A host test evaluates a string that returns an integer. `just test-ladybird` loads a document whose title includes that integer.

- Direct `eval` parses and runs the string in the current realm. A syntax error is the same script error as a thrown exception. The engine does not panic on the string.
- The string is a program in the subset the engine already runs, plus `eval` itself. A nested `eval` uses the same path.

Out of scope: indirect `eval`, `new Function`, and modules.

## Milestone 14 — A worker that fetches

**Ladybird:** `Services/WebWorker` together with `Services/RequestServer`. [lerux-ladybird/PLAN.md](../../../lerux-ladybird/PLAN.md) milestone 19 posts one byte string and leaves a worker that fetches out. The worker maps no request page.

**Exit:** A host test has the worker ask for one URL and read the body. `just test-ladybird` runs a document that does this and prints a line from that body.

- `web_worker` maps the request page and the body region. It maps no network queue, no serial queue, and no graphics queue. A new channel in the system description reaches `request_server`. The worker reads that channel identifier from its configuration.
- The worker script calls `fetch`. The return is a promise from milestone 12. The worker uses the request page when it is idle. One request is in flight. A fetch while a load is in flight fails the script and leaves the document in place.
- The same jar, redirect rule, and lookup from milestones 2, 3, and 4 apply. The body must fit the 64 KiB region.

Out of scope: a second request in flight, a lookup protection domain, structured clone, and shared memory.

## Out of scope

Audio, video, WebDriver, a GPU compositor, incremental style, the desk Ethernet driver, and adding `qemu_virt_aarch64_ladybird` to the continuous-integration job list. The board stays outside that list.
