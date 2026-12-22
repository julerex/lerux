# lerux-ladybird feature gap versus Ladybird

This document lists what original Ladybird does today, and what lerux-ladybird does on the same date. It is a feature comparison. It is not a plan, and it does not rank the work.

## Sources

| Tree | Revision | What was read |
| --- | --- | --- |
| `julerex/lerux` `origin/main` | `d56654df41548805e620768e2e28f158e7f0c517` | `lerux-ladybird/PLAN.md`, the crates and protection domains under `lerux-ladybird/`, and the Ladybird smoke script in `support/config/boards/smoke-expects.toml` |
| [LadybirdBrowser/ladybird](https://github.com/LadybirdBrowser/ladybird) `master` | `9bee8f8824a0d348666cd8f92c114b84f509037f` | `README.md`, `Documentation/ProcessArchitecture.md`, `Documentation/UI/QuietDesign.md`, `Documentation/Omnibox.md`, `Documentation/FAQ.md`, and the directory lists of `Services/`, `Libraries/`, `Libraries/LibWeb/`, and `UI/Qt/` |

Neither browser was booted for this comparison. A claim about lerux-ladybird comes from the source on that commit. A claim about Ladybird comes from the documents and directories named above. Where a directory exists and the matching behavior was not opened, the item says so.

`lerux-ladybird/PLAN.md` still says it was last updated on 2026-11-14 and that milestone 20 has landed. The code on this commit is ahead of that file: Portable Network Graphics (PNG) and Joint Photographic Experts Group (JPEG) decode, a baseline JPEG path, flex and grid layout, POST forms, one cookie, one redirect hop, Domain Name System (DNS) lookup, `document.write`, promises, `eval`, worker `fetch`, and the desk chrome from milestones 21 through 29 are in the tree. The comparison below follows the code.

Ladybird itself is alpha software. Its FAQ says some websites do not work. "On par" here means the features Ladybird ships, including the ones that are incomplete upstream.

## What lerux-ladybird already does

lerux-ladybird is a Rust rewrite modelled on Ladybird's process split. On `qemu_virt_aarch64_ladybird` the protection domains are `browser_ui`, `web_content`, `request_server`, `image_decoder`, and `web_worker`, plus the existing graphics and network roles. On the Z97 desk image `pc_z97_d3h_i217`, `browser_ui` paints the same chrome into the Intel framebuffer after the shell command `ladybird`.

The page path that exists today:

- Fetch one Hypertext Transfer Protocol (HTTP) GET or POST over Transport Layer Security (TLS) through `request_server`.
- Parse a small HyperText Markup Language (HTML) subset, apply a user-agent sheet and one author sheet, lay out block, inline, flex, and grid boxes, and paint a 320 by 64 bitmap.
- Follow a link, a fragment, one `iframe`, a GET form, and a POST form. Keep eight history entries per tab. Scroll with a wheel step.
- Decode an 8-bit non-interlaced PNG, and an 8-bit baseline Huffman JPEG with 1×1 sampling, in `image_decoder`.
- Run a small classic script, including `document.write` during parse, `Promise`, direct `eval`, and one WebAssembly call.
- Run one worker that can `fetch` a Uniform Resource Locator (URL) and post the first line of the body back.

The desk chrome that has landed, and that the later sections compare with Ladybird:

- A 35-pixel tab strip and a 40-pixel toolbar. Up to four tabs. Back, forward, and reload. Eight history URLs per tab.
- An address field whose typed query stays separate from the text on screen. A popup of at most six rows from recent history and bookmarks.
- History and bookmarks kept in memory for one boot, 32 entries each. A star and a 30-pixel bookmarks bar. Folders.
- A Ladybird menu: New Tab, History, Bookmarks, Downloads, Find in Page, and Settings. Settings has one control, whether the bookmarks bar is shown.
- A find bar that byte-searches visible text, with a case toggle. The page does not scroll to the match. The painted count is one digit.
- Downloads of paths ending in `.bin`, `.zip`, or `.pdf`, kept in memory, eight entries, with retry. Nothing is written to a disk.

## Process model and isolation

**Several renderer processes, site isolation, and on-demand helpers.** Ladybird's UI process starts Hub. Hub launches one WebContent process per set of documents that must share a process, one RequestServer per browsing session and top-level site, and one ImageDecoder per session and site. A spare renderer is kept ready. A crashed helper can be launched again. lerux-ladybird has one of each protection domain, created at boot. Microkit cannot spawn. There is one `web_content` for every tab. There is no site isolation, no spare renderer, and no relaunch after a crash.

**Hub.** Ladybird's Hub owns cookies, web storage, IndexedDB, blob URLs, permissions, and system fonts, and it records every tab's navigables. lerux-ladybird has no Hub. The cookie jar is one name and value inside `request_server`. History and bookmarks live in the `web_content` session for the current boot.

**Compositor.** Ladybird's Compositor turns display lists into pixels, runs on the graphics processor, and keeps animated images and scrolling moving while a renderer is busy. If it crashes, Hub starts a new one. lerux-ladybird paints a software bitmap in `web_content`. `browser_ui` copies that bitmap through the virtio graphics queues on the Quick Emulator (QEMU) image, or into the firmware framebuffer on the desk. There is no compositor process, no display list, and no graphics-processor paint path.

**Sandbox.** Ladybird sandboxes every helper except UI and Hub, with seccomp and Landlock on Linux, Seatbelt on macOS, and a restricted token on Windows. A protection domain on seL4 is already an address-space boundary. lerux-ladybird does not add a further sandbox policy of the Ladybird kind. `web_content` maps no network queue and no graphics device. `image_decoder` maps only the image regions. That is the isolation this image has.

**Lookup and local files.** Ladybird's RequestServer resolves DNS itself. Local files go through Hub. lerux-ladybird resolves an A record inside `request_server`. There is no `file:` load.

## Networking

**Schemes and URL parsing.** Ladybird's LibURL implements the URL parser, including Internationalized Domain Names and the public suffix list. lerux-ladybird's `lerux-ladybird-url` accepts `https` only. The parser recognizes the text `http` and then rejects it. A relative reference resolves against a base. The fragment stays on the URL and is left off the request target. There is no Internationalized Domain Name support and no public suffix list. A URL longer than 128 bytes is refused by the request page.

**HTTP versions and the request stack.** Ladybird's LibRequests records Application-Layer Protocol Negotiation (ALPN) versions HTTP/1.0, HTTP/1.1, HTTP/2 over TLS, HTTP/2 over Transmission Control Protocol (TCP), and HTTP/3. LibHTTP has cookies, authentication, a disk cache, HTTP Strict Transport Security (HSTS), proxies, and structured fields. lerux-ladybird writes `HTTP/1.1` with `Connection: close`. A response is accepted only when the status is 200 and `Content-Length` is present. A chunked body is an error. There is no HTTP/2, no HTTP/3, no cache, no authentication, no proxy, and no HSTS.

**TLS trust.** Ladybird uses its own TLS stack and the platform or bundled roots for the public web. On `qemu_virt_aarch64_ladybird`, `request_server` builds `ClientSession::new`, whose trust store is the smoke certificate authority for the name `host`. The Mozilla roots are not installed on that image. On `pc_z97_d3h_i217`, `request_server` uses the Mozilla roots and does not install the smoke authority. A public page on the QEMU Ladybird image is outside that trust store.

**DNS.** Ladybird's RequestServer resolves names. On the QEMU Ladybird image, `request_server` asks `10.0.2.3` for one A record and caches the answer for the name `host`. On the desk it uses the DNS server from the Dynamic Host Configuration Protocol (DHCP) lease. There is no AAAA lookup and no DNS over HTTPS. Whether a public name resolves on the QEMU smoke network was not booted for this note. The smoke script loads `https://host:8443/...`.

**Redirects.** Ladybird follows redirects as part of the Fetch algorithm, including cross-origin hops the specification allows. lerux-ladybird follows one hop for status 301, 302, 303, 307, or 308. A second hop fails the load. `classify_redirect` accepts the next URL only when the scheme is `https` and the host is `host`. A `Location` that names another host is rejected. A 302 or 303 becomes a GET. A 307 or 308 keeps the method and the body.

**Cookies.** Ladybird keeps a cookie store in Hub, with attributes, expiry, and site partitioning. lerux-ladybird keeps one cookie pair. The jar comment says the host is `host`. `Expires`, `Max-Age`, and `HttpOnly` are ignored. A `Domain` other than `host` is not stored. The next request to that host sends the pair.

**Body size and concurrency.** Ladybird streams responses and runs many requests. lerux-ladybird allows one request in flight. A response body longer than 64 KiB is an error and the body is not kept. A POST body longer than 512 bytes is not sent.

**Other protocols.** Ladybird has LibWebSocket, and LibWeb has Fetch, XMLHttpRequest, and WebSockets directories. lerux-ladybird has no WebSocket client. Page script does not get `fetch`. The worker's `fetch` is a host function that loads one URL and returns the first line of the body.

**Content encoding.** Ladybird's Fetch code reads `Content-Encoding`. This comparison did not open the decoder list. lerux-ladybird's response classifier does not mention `Content-Encoding`. A compressed body was not traced further. Marked uncertain for Ladybird's full encoding set. For lerux-ladybird, the response path shown in `response_body` requires a plain `Content-Length` body.

## HTML and the Document Object Model

**Parser.** Ladybird implements the HTML tokenizer and tree builder, including the insertion modes the specification names, character references, and encoding detection through LibTextCodec. lerux-ladybird has insertion modes for the doctype, `html`, `head`, `title`, `body`, `p`, `script`, and `style`. `title`, `script`, and `style` are raw text. Any other tag is an element with no mode of its own. Input is treated as UTF-8. A character reference stays the source bytes: the test for `&amp;` expects the text `&amp;`. An element keeps `id`, `class`, `href`, `src`, `target`, `action`, `method`, `type`, `name`, and `value`. Every other attribute is dropped.

**Elements the page can use.** Ladybird implements the HTML element set, including forms, media, canvas, and custom elements. lerux-ladybird paints and activates a small set: links with `href`, one `iframe` (a nested frame is left unloaded), `img`, a text input, and a submit input. Tab focus moves among links and those two input kinds. `target="_blank"` opens a free tab slot. A full strip leaves the current tab in place. Password inputs, file inputs, `textarea`, `select`, and `button` are not tab stops in `is_tab_stop`.

**Document Object Model (DOM) from script.** Ladybird generates bindings from Web Interface Definition Language (IDL) for the DOM and the HTML interfaces. lerux-ladybird binds `document`, `document.title`, `document.getElementById`, `textContent`, `document.write`, and `document.writeln`. After parse, `document.write` discards the text. There is no `querySelector`, no `innerHTML`, no event listener API, no `classList`, and no node creation from script beyond what `document.write` inserts during parse.

**Stylesheets from the network.** Ladybird fetches `<link rel="stylesheet">` and `@import`. lerux-ladybird styles a document from the user-agent sheet and the text of `style` elements. A failed author-sheet parse becomes an empty sheet. There is no stylesheet fetch.

**External scripts.** Ladybird fetches `<script src>`. lerux-ladybird leaves a script that has `src` unrun. The inline body of that element is not queued either.

## Cascading Style Sheets, layout, and paint

**Selectors and rules.** Ladybird implements the selector set in LibWeb, including attribute selectors, pseudo-classes, pseudo-elements, and the sibling combinators. An at-rule is part of that parser. lerux-ladybird accepts type, class, and id selectors, and the descendant and child combinators. A sibling combinator, an attribute selector, or a pseudo-class fails the sheet parse. An at-rule fails the sheet parse. A custom property is stored and left unresolved. `var()` stays unresolved and does not enter the cascade.

**Properties.** Ladybird's CSS directory holds on the order of two hundred files, covering the properties LibWeb implements. lerux-ladybird computes `color`, `background-color`, `font-size`, `display`, `margin`, `padding`, `width`, and `grid-template-columns`. Any other property is kept as an unknown declaration and ignored by style. Colors are `#rgb` or `#rrggbb`. Lengths are integer pixels. `font-size` is computed and inherited, and layout uses the 8-pixel font cell rather than that size.

**Layout.** Ladybird lays out block, inline, flex, grid, tables, floats, and positioned boxes, and it paginates for printing. lerux-ladybird lays out block and inline boxes, collapses adjoining vertical margins, and wraps mixed inline and block children in an anonymous block. `display: flex` is one row in source order, with no wrap. `display: grid` places items in source order, one cell each, across a positive column count. Floats, tables, and absolute positioning are out of the layout comment. The page bitmap is 320 by 64. Content below that window is reached by a scroll offset. There is no horizontal scroll in the page comment.

**Paint.** Ladybird builds a paintable tree, stacking contexts, and paint phases, including borders, backgrounds, text shaped by HarfBuzz, and images. lerux-ladybird has one stacking context. Paint fills backgrounds and then text. Computed style has no border width, so the border phase adds no pixels. Text uses a built-in bitmap font. A glyph lookup accepts a byte value; a character outside that set has no glyph. There is no text shaping, no system font, and no `visibility` property.

**Hit testing and input.** Ladybird delivers mouse, keyboard, touch, and input-method events into the page, and script can handle them. lerux-ladybird hit-tests the paintable tree. Tab moves focus. Enter activates a focused link or submits a form. A pointer sample can press a link. Keys and pointer samples reach the page as command bytes. There is no page script event for those inputs.

## Images and graphics

**Formats.** Ladybird's image loaders include PNG, JPEG, GIF, WebP, BMP, ICO, JPEG XL, and AVIF. Animated PNG and GIF are decoded. lerux-ladybird's `image_decoder` accepts an 8-bit, non-interlaced PNG with RGB or RGBA samples, and an 8-bit baseline Huffman JPEG with one frame and 1×1 sampling. Progressive JPEG, restart markers, other sampling, GIF, WebP, BMP, ICO, JPEG XL, and AVIF are rejected. An unsupported image leaves the box empty and the rest of the page paints. The encoded buffer and the pixel buffer are each one page. A larger image is an error.

**Decode isolation.** Ladybird starts an ImageDecoder for a session and site, and the decoder writes into shared memory. lerux-ladybird has one `image_decoder`. It decodes one image, returns to idle, and then accepts the next. A second image waits.

**Canvas, Scalable Vector Graphics (SVG), and WebGL.** Ladybird has Canvas, SVG, and WebGL directories in LibWeb. lerux-ladybird has none of those. `PLAN.md` says `svg` waits until a milestone adds it. No such milestone is in the file.

**Fonts and zoom.** Ladybird uses the platform fonts and a page zoom control in the menu. lerux-ladybird paints one bitmap font. There is no zoom. The menu status note in `PLAN.md` says there is no page zoom.

## JavaScript

**Language.** Ladybird's LibJS is a JavaScript engine written from scratch. Its FAQ says the engine is currently JIT-less. Recent `master` commits describe just-in-time (JIT) code in LibJS, so the FAQ and those commits disagree. This note does not settle which sentence is current. The runtime directory includes Array, Promise, TypedArray, and the rest of the builtins LibJS ships. Source can be Latin-1 or UTF-16.

lerux-ladybird's `lerux-ladybird-js` lexes Unicode scalar values, parses with recursive descent, compiles bytecode, and interprets it on a mark-and-sweep heap. The statement forms are `let`, `function`, `if` / `else`, `return`, a block, and an expression. Expressions are literals, arithmetic (`+`, `-`, `*`, `/`, `%`), calls, member access, and member assignment. The engine also has `Promise` with `then` as a microtask after the script returns, and direct `eval`. There is no `const`, no `var`, no `while`, no `for`, no comparison operator in the token list, no `try` / `catch`, no class, no module, no array literal, and no object literal. Functions are ordinary objects. A syntax error is returned to the caller.

**Page bindings.** Ladybird exposes the DOM, Fetch, timers, storage, and the other Web APIs through generated bindings. lerux-ladybird page script can call the DOM subset named above, `Worker`, and `wasm(path)`. `wasm` instantiates an unsigned module and calls the export `answer`, which must return a 32-bit integer. There is no `setTimeout`, no `console`, no `localStorage`, and no `fetch` on the page. A failed script leaves the document in place. `browser_ui` prints `script err` and still presents the bitmap.

**Event loop.** Ladybird runs the HTML event loop, including tasks, microtasks, and rendering opportunities. lerux-ladybird has one task queue drained by the `web_content` worker: classic scripts, then paint. Promise callbacks run after the script returns. There is no timer task and no rendering opportunity separate from that paint.

## WebAssembly and workers

**WebAssembly.** Ladybird's LibWasm has an interpreter and a JIT, and LibWeb has the WebAssembly bindings. lerux-ladybird runs a page module through `lerux-wasm` and `wasmi`, with `validate`, `prefer-btree-collections`, and `portable-dispatch`. Threads, SIMD, and memory64 stay off. The smoke calls one export and puts the integer in the title.

**Workers.** Ladybird runs a dedicated worker on its own thread inside WebContent, with its own JavaScript virtual machine. A shared worker can outlive the page. A worker can use the network. lerux-ladybird has one `web_worker` protection domain. The page posts one byte string, at most 128 bytes. The worker script fetches the URL in that string and posts the first line of the body back. A second `Worker` while the slot is held fails the script. There is no structured clone, no shared memory, and no nested worker.

## Chrome that has landed, and what it still lacks

The Quiet design document is the Ladybird chrome reference. lerux-ladybird copies a few of those metrics: tab strip 35 pixels, toolbar 40, bookmarks bar 30, find bar 40. The window is 320 pixels wide. Ladybird's chrome is a desktop window with pointer, keyboard, and platform menus.

### Tabs

Ladybird's tab strip shrinks tabs, scrolls when they no longer fit, pins a tab, shows a favicon, a close mark, a loading ring, and audio, microphone, and camera indicators. Tabs can be dragged, including out into a window. Middle-click closes a tab. Ctrl+Shift+T reopens a closed tab. A crashed tab shows a warning glyph. There is a sidebar layout and an all-tabs panel.

lerux-ladybird paints at most four tabs, each 64 pixels wide, with a title clipped to the tab. `Ctrl+T` opens an empty tab. `Ctrl+W` closes the active tab and leaves the last one. `Ctrl+Tab` and `]` switch tabs. There is no favicon, no pin, no drag, no reopen, no loading indicator, and no crashed-tab state. The first slot stays occupied.

### Toolbar

Ladybird's toolbar has back, forward, and reload or stop, an address field, a site-settings icon, a star, a zoom chip, and a downloads button while the list is non-empty. Reload becomes stop while a load is in flight.

lerux-ladybird paints back, forward, and reload marks, and the address text. `Ctrl+B` goes back, byte `0x19` goes forward, and `Ctrl+R` reloads. Each tab keeps eight URLs. History is forgotten at the next boot. A load finishes before the next paint, so there is no stop state. There is no site-settings icon, no zoom chip, and no security pill.

### Address field and suggestions

Ladybird's omnibox combines URL entry, search, history, bookmarks, adaptive ranking, and remote search suggestions. The typed query stays separate from the text on screen. Inline completion uses addresses the person typed before. A name can be a search. The idle field shows the registrable domain. A lookalike domain gets a warning pill. Escape restores the query.

lerux-ladybird keeps the typed query separate from the shown text. Escape restores the query. Enter commits the visible text. A picked row is committed as itself. A name without `://` is loaded as `https`. The popup shows at most six rows, filtered from twelve recent URLs that `web_content` publishes. `Ctrl+N` and `Ctrl+P` move the highlight. There are no remote suggestions, no search engine, no inline completion, and no adaptive ranking. The control page stores a URL of at most 128 bytes.

### History and bookmarks

Ladybird stores history and bookmarks on disk, with a History page, a Bookmarks page, folders, a bookmark dialog, and drag onto the bookmarks bar. The star fills when the page is bookmarked. Ctrl+D bookmarks the page.

lerux-ladybird records a visit as a URL and a title, and a bookmark as a URL, a title, and an optional folder. Both lists hold 32 entries and live in memory for one boot. A second bookmark of the same URL is refused. Byte `0x13` saves the current page and starts a title editor. The bookmarks bar is painted when Settings has the bar on and at least one bookmark exists. Byte `0x05` then `1` through `4` chooses a row. A folder lists its children. Nothing is dragged, and nothing is written to a disk. There is no History page and no Bookmarks page. The menu shows the lists in the chrome.

### Find in page

Ladybird's find bar sits at the top right of the page. It shows the match count as "3 of 12", with previous, next, match case, and close. No matches paints the field in the status color. The page moves to the match. Ctrl+F opens it, and Ctrl+G or F3 goes to the next match.

lerux-ladybird opens a 40-pixel bar with byte `0x06`. The search is a byte search of the visible text. Title text is not a match. The case toggle is byte `0x03`. Previous and next wrap. The page does not scroll to the match, and the match is not highlighted in the source that was read. The painted count is one digit, capped at 9. The query is at most 32 bytes.

### Downloads

Ladybird's downloads button shows progress, and a failed download puts a warning dot on it. A row shows the name, the size, and the failure. Actions include pause, cancel, show in the file manager, and retry. Downloads are also a page, and they are written to disk.

lerux-ladybird treats a path ending in `.bin`, `.zip`, or `.pdf` as a download. The response stays in memory. The list shows the name, the received size, and whether it failed. Retry fetches it again. The button is painted only while the list is non-empty. The list holds eight entries and is forgotten at the next boot. There is no disk, no file to open, no pause, and no progress while bytes arrive. The download is recorded when the fetch finishes or fails. Content-Disposition is not consulted. A download is recognized by the path suffix.

### Menu and settings

Ladybird's menu includes the profile row, New Tab, New Window, New Private Window, Reopen Closed Tab, History, Bookmarks, Downloads, Zoom, Find in Page, Settings, Inspect, Help, and Quit. Settings has Appearance, Search, Tabs and startup, Privacy and security, Permissions, Content blocking, Languages, Feedback, and Advanced.

lerux-ladybird's menu items are New Tab, History, Bookmarks, Downloads, Find in Page, and Settings. Settings has one control: whether the bookmarks bar is shown. There is no new window, no private window, no reopen, no zoom, no inspect, no help, and no quit. There is no settings page.

### Other chrome Ladybird has

These Ladybird surfaces have no counterpart in the lerux-ladybird chrome that was read:

- Private windows, profiles, and a second browser window.
- Site settings, permission prompts, and content blocking.
- Certificate view, the "Not secure" pill, and lookalike-domain warnings.
- Page zoom, fullscreen, picture-in-picture, and print. Print was not opened as a Ladybird source file for this note. The Quiet document describes zoom and fullscreen. Marked uncertain for print.
- Developer tools, Inspect, view source, and the debug menu. Ladybird documents DevTools in `Documentation/DevTools.md`.
- Crash reports, the Feedback button, and "Report a broken site".
- `about:` pages, including welcome, settings, history, bookmarks, downloads, and crash reports.
- Favicons, the loading ring, and audio indicators on tabs.
- Pointer hover, tooltips, context menus, and drag and drop.
- Spell checking, translation, and dictionary lookup. Those exist as Qt sources. Their runtime behavior was not exercised here.
- Screen reader support. Ladybird documents it in `Documentation/ScreenReaderSupport.md`.
- Extensions. `UI/Qt` has extension install, popover, and side panel sources. How complete that support is was not measured. Marked uncertain.

lerux-ladybird chrome input is serial bytes on QEMU, and shell-forwarded keys on the desk. The smoke drives the address line, Tab, Enter, tabs, and a pointer sample. A desktop pointer on the chrome itself was not shown by the sources read for this note. Marked uncertain whether a click on a tab or a toolbar mark is handled, beyond the page pointer path.

## Media, devices, and realtime

Ladybird has MediaServer, AudioServer, VideoDecoderServer, CameraServer, ScreenCaptureServer, and WebRTCClient. LibWeb has directories for media capture, media source extensions, encrypted media, Web Audio, WebRTC, picture-in-picture, gamepad, geolocation, notifications, fullscreen, pointer lock, clipboard, and speech.

lerux-ladybird has none of those services and none of those page APIs. `PLAN.md` lists audio, video, and WebDriver as out of scope until a milestone adds them.

## Storage, security policy, and identity

Ladybird's Hub and LibWeb cover cookies beyond one pair, local storage, session storage, IndexedDB, the Cache API, Content Security Policy, mixed content, permissions, credential management, and Web Authentication.

lerux-ladybird has the one-cookie jar described above. There is no `localStorage`, no IndexedDB, no Content Security Policy, and no permission prompt. A page cannot ask for the camera, the microphone, or location, because those APIs are absent.

## Text, encoding, and locale

Ladybird has LibUnicode and LibTextCodec. HTML can arrive in encodings other than UTF-8, and text is shaped for the script and the locale.

lerux-ladybird parses HTML as UTF-8. The font paints byte-sized glyphs. There is no encoding detector, no bidirectional layout, and no locale-aware case mapping. Find's case toggle folds ASCII case. That last sentence is from the find-bar behavior in `PLAN.md` and the `case` flag in `find.rs`. The fold itself was not re-read line by line. Marked uncertain only for the exact fold function.

## Developer and compatibility tooling

Ladybird has a WebDriver service, documented in `Documentation/WebDriver.md`, and a DevTools protocol documented in `Documentation/DevTools.md`. Web Platform Tests results are published for Ladybird.

lerux-ladybird has host tests for the library crates and a QEMU smoke, `just test-ladybird`. There is no WebDriver, no DevTools, and no Web Platform Tests harness in this tree.

## Platform and persistence

Ladybird runs as a desktop application on Linux, macOS, and Windows through WSL2, with downloads for Linux and macOS. History, bookmarks, cookies, and downloads persist. The window follows the platform theme, including dark mode and private-window chrome.

lerux-ladybird runs as protection domains on seL4 Microkit. The live images named in the tree are `qemu_virt_aarch64_ladybird` and the Z97 desk image. The page is 320 by 64 under the chrome band. Session history, bookmarks, and downloads last until the next boot. There is no dark mode and no theme setting. The desk paints the same chrome band into the firmware framebuffer. This comparison did not boot that desk.

## Largest gaps

The gaps that keep a Ladybird page from running as a Ladybird page are these:

1. **The engine subset.** HTML insertion modes, character references, CSS selectors and properties, fonts, and paint cover a fixture-sized page. A typical site's markup and style sheet do not parse or cascade.
2. **JavaScript and the DOM.** The language has no loops, no comparisons, no exceptions, and almost none of the builtins. Script can change a title and an element's text. It cannot query the tree, listen for events, or call `fetch` on the page.
3. **The public web on the QEMU image.** Navigation is `https`, one request at a time, a 64 KiB body, one redirect hop, and only when the next host is `host`. The QEMU image trusts the smoke certificate authority. HTTP/2, caching, and a real cookie store are absent.
4. **Isolation and processes.** One renderer, one request server, and one image decoder replace Ladybird's per-site processes, Hub, and compositor.
5. **Chrome completeness.** Tabs, the toolbar, bookmarks, find, and downloads exist as a keyboard chrome for one boot. They lack disk persistence, search, favicons, zoom, site settings, private windows, and the rest of the Ladybird menu.
6. **Media and device APIs.** Audio, video, WebRTC, canvas, SVG, WebGL, and the device permission APIs are absent.

## Uncertainty

- Ladybird's FAQ says LibJS is JIT-less. Commits on the `master` revision named above describe LibJS JIT code. This note does not decide which is current.
- Ladybird's content-encoding decoders, print support, and the completeness of its extension support were not opened past the directory and documentation names.
- Whether a public hostname resolves and loads on the QEMU Ladybird image was not booted. The source shows DNS to `10.0.2.3` and a TLS store that trusts the smoke authority.
- Whether a desk Ladybird session can open a public `https` page was not booted. The desk `request_server` uses the Mozilla roots and the DHCP DNS server. Redirect classification still requires the next host to be `host`.
- Click handling on lerux-ladybird chrome controls, as opposed to the page, was not confirmed from the sources read here.
- `PLAN.md` lags the code. Where they disagree, this document follows the code on `d56654df`.
