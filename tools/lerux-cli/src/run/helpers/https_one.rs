//! One-shot HTTPS origin for the fetch, browser, agent, and program smokes
//! (port 8443 by default).
//!
//! The matcher compares the raw request-target. The method is ignored, except
//! `POST /posted` which requires the body `q=x`. A query on an otherwise
//! matching path is a 404: `GET /fixture.html?q=hi` does not serve
//! `/fixture.html`. One connection carries one response, then
//! `Connection: close`. Thirty-six connections, then the helper stops. The Ladybird
//! smoke uses six during boot, then the link, the followed link, the GET form,
//! the GET response, the POST form, the POST response, the cookie, the cookie
//! echo, the redirect and the fixture it names, the WebAssembly page, its
//! module, the worker, the tab page, the document that page opens, the press
//! page, the document that press loads, the tall page, the flex page, and the
//! grid page, then the JPEG page and its image, then the promise page, then
//! the rejection page, then the eval page, then the eval error page.
//!
//! `GET /` keeps the same `200 OK` body as [`crate::http_one`]. `GET /fixture.html`
//! serves `support/payload/fixtures/browser/html/fixture.html`. `GET /paint.html` serves
//! `support/payload/fixtures/browser/html/paint.html`. `GET /frames.html` serves
//! `support/payload/fixtures/browser/html/frames.html`. `GET /child.html` serves
//! `support/payload/fixtures/browser/html/child.html`. `GET /image.html` serves
//! `support/payload/fixtures/browser/html/image.html`. `GET /script.html` serves
//! `support/payload/fixtures/browser/script.html`. `GET /link.html` serves
//! `support/payload/fixtures/browser/link.html`. `GET /form.html` serves
//! `support/payload/fixtures/browser/forms/form.html`. `GET /sent?q=x` serves
//! `support/payload/fixtures/browser/forms/sent.html`. `GET /post.html` serves
//! `support/payload/fixtures/browser/forms/post.html`. `POST /posted` with body
//! `q=x` serves `support/payload/fixtures/browser/forms/posted.html`. `GET /cookie.html`
//! sets `Set-Cookie: id=lerux` and serves
//! `support/payload/fixtures/browser/forms/cookie.html`. `GET /crumb` serves
//! `support/payload/fixtures/browser/forms/crumb.html` only when the request
//! carries `Cookie: id=lerux`. `GET /grid.png` serves
//! `support/payload/fixtures/browser/sample/grid.png`. `GET /smoke.lrw` serves
//! `support/payload/fixtures/prog/smoke.lrw`. `GET /go` is a `302` whose `Location` is
//! `/fixture.html` and whose body is empty. Desk pages (`desk.html`,
//! `desk-link.html`, `desk-form.html`) are not in `support/payload/fixtures/browser/`. Smoke
//! server cert lives in `support/payload/fixtures/tls/`.

use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpListener},
    sync::Arc,
    thread,
    time::Duration,
};

use anyhow::{Context, Result};
use rustls::{
    pki_types::{CertificateDer, PrivateKeyDer},
    ServerConfig, ServerConnection,
};

const RESPONSE: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK";
const NOT_FOUND: &[u8] =
    b"HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\nConnection: close\r\n\r\nnot found";
const GO: &[u8] = b"HTTP/1.1 302 Found\r\nLocation: /fixture.html\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
const COOKIE_KEY: &[u8] = b"cookie:";

/// Joint interactive smoke may GET twice (retries). One-shot boards still work.
const TURNS: usize = 36;

pub fn https_one(port: u16) -> Result<()> {
    let config = server_config()?;
    let listener = TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], port)))
        .with_context(|| format!("bind 127.0.0.1:{port}"))?;
    listener
        .set_nonblocking(true)
        .context("https-one nonblocking accept")?;
    eprintln!("https-one-server: listening on 127.0.0.1:{port}");

    let deadline = std::time::Instant::now() + Duration::from_secs(90);
    let mut served = 0usize;
    while served < TURNS && std::time::Instant::now() < deadline {
        match listener.accept() {
            Ok((mut sock, peer)) => {
                eprintln!("https-one-server: accepted {peer}");
                if let Err(e) = serve_one(&config, &mut sock) {
                    eprintln!("https-one-server: {e:#}");
                }
                let _ = sock.shutdown(std::net::Shutdown::Write);
                served += 1;
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(50));
            }
            Err(e) => {
                eprintln!("https-one-server: accept {e}");
                break;
            }
        }
    }
    Ok(())
}

pub fn start_https_one_background(port: u16) -> Result<std::process::Child> {
    let child = std::process::Command::new(std::env::current_exe()?)
        .arg("https-one")
        .arg(port.to_string())
        .spawn()
        .context("spawn https-one")?;
    crate::tcp_echo::wait_for_port(port, 100);
    Ok(child)
}

fn serve_one(config: &Arc<ServerConfig>, sock: &mut std::net::TcpStream) -> Result<()> {
    sock.set_nodelay(true).ok();
    let mut conn = ServerConnection::new(Arc::clone(config)).context("ServerConnection")?;
    let mut raw = [0u8; 4096];
    let mut request = Vec::new();
    let mut saw_http = false;
    for _ in 0..64 {
        write_tls_if_wanted(&mut conn, sock)?;
        if saw_http && !conn.wants_write() {
            return Ok(());
        }
        read_tls_if_wanted(&mut conn, sock, &mut raw)?;
        if !conn.is_handshaking() && !saw_http {
            saw_http = read_http_request(&mut conn, &mut request)?;
        }
    }
    anyhow::bail!("https-one handshake/serve loop exhausted")
}

fn write_tls_if_wanted(conn: &mut ServerConnection, sock: &mut std::net::TcpStream) -> Result<()> {
    if conn.wants_write() {
        let mut out = Vec::new();
        conn.write_tls(&mut out).context("write_tls")?;
        if !out.is_empty() {
            sock.write_all(&out).context("sock write")?;
        }
    }
    Ok(())
}

fn read_tls_if_wanted(
    conn: &mut ServerConnection,
    sock: &mut std::net::TcpStream,
    raw: &mut [u8],
) -> Result<()> {
    if conn.wants_read() {
        match sock.read(raw) {
            Ok(0) => anyhow::bail!("peer closed"),
            Ok(n) => {
                conn.read_tls(&mut &raw[..n]).context("read_tls")?;
                conn.process_new_packets().context("process")?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(e) => return Err(e).context("sock read"),
        }
    }
    Ok(())
}

fn read_http_request(conn: &mut ServerConnection, request: &mut Vec<u8>) -> Result<bool> {
    let mut plain = [0u8; 512];
    match conn.reader().read(&mut plain) {
        Ok(0) => {}
        Ok(n) => request.extend_from_slice(&plain[..n]),
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
        Err(e) => return Err(e).context("plain read"),
    }
    if request_complete(request) {
        let body = response_for_request(request)?;
        conn.writer().write_all(&body).context("http write")?;
        return Ok(true);
    }
    Ok(false)
}

fn request_complete(buf: &[u8]) -> bool {
    let Some(split) = header_split(buf) else {
        return false;
    };
    let Some(len) = content_length(&buf[..split]) else {
        return true;
    };
    len > 4096 || buf.len() >= split + len
}

fn header_split(buf: &[u8]) -> Option<usize> {
    if let Some(pos) = buf.windows(4).position(|window| window == b"\r\n\r\n") {
        return Some(pos + 4);
    }
    buf.windows(2)
        .position(|window| window == b"\n\n")
        .map(|pos| pos + 2)
}

fn content_length(headers: &[u8]) -> Option<usize> {
    const KEY: &[u8] = b"content-length:";
    let start = headers
        .windows(KEY.len())
        .position(|window| window.eq_ignore_ascii_case(KEY))?;
    let mut rest = &headers[start + KEY.len()..];
    while rest.first().is_some_and(|byte| *byte == b' ') {
        rest = &rest[1..];
    }
    let mut value = 0usize;
    let mut saw = false;
    for &byte in rest {
        if !byte.is_ascii_digit() {
            break;
        }
        saw = true;
        value = value
            .checked_mul(10)?
            .checked_add(usize::from(byte - b'0'))?;
    }
    saw.then_some(value)
}

fn request_method(buf: &[u8]) -> &[u8] {
    let line_end = buf
        .iter()
        .position(|&byte| byte == b'\n')
        .unwrap_or(buf.len());
    let line = buf[..line_end]
        .strip_suffix(b"\r")
        .unwrap_or(&buf[..line_end]);
    line.split(|&byte| byte == b' ').next().unwrap_or(b"")
}

fn entity(buf: &[u8]) -> &[u8] {
    let Some(split) = header_split(buf) else {
        return b"";
    };
    let len = content_length(&buf[..split]).unwrap_or(0);
    let end = split.saturating_add(len).min(buf.len());
    &buf[split..end]
}

fn response_for_request(request: &[u8]) -> Result<Vec<u8>> {
    let path = path_from_http_request(request);
    if path == b"/cookie.html" {
        let file = load_support_file("support/payload/fixtures/browser/forms/cookie.html")?;
        return Ok(with_set_cookie(&file));
    }
    if path == b"/crumb" {
        if request_cookie_is(request, b"id=lerux") {
            let file = load_support_file("support/payload/fixtures/browser/forms/crumb.html")?;
            return Ok(length_prefixed(b"text/html; charset=utf-8", &file));
        }
        return Ok(NOT_FOUND.to_vec());
    }
    if request_method(request) == b"POST" && path == b"/posted" {
        if entity(request) == b"q=x" {
            let file = load_support_file("support/payload/fixtures/browser/forms/posted.html")?;
            return Ok(length_prefixed(b"text/html; charset=utf-8", &file));
        }
        return Ok(NOT_FOUND.to_vec());
    }
    let file_body = load_browser_path(path)?;
    Ok(http_response_for_path(path, &file_body))
}

fn path_from_http_request(buf: &[u8]) -> &[u8] {
    let line_end = buf.iter().position(|&b| b == b'\n').unwrap_or(buf.len());
    let line = buf[..line_end]
        .strip_suffix(b"\r")
        .unwrap_or(&buf[..line_end]);
    let mut parts = line.split(|&b| b == b' ');
    let _method = parts.next();
    parts.next().unwrap_or(b"/")
}

fn is_page(path: &[u8]) -> bool {
    matches!(
        path,
        b"/fixture.html"
            | b"/paint.html"
            | b"/frames.html"
            | b"/child.html"
            | b"/image.html"
            | b"/script.html"
            | b"/link.html"
            | b"/form.html"
            | b"/sent?q=x"
            | b"/post.html"
            | b"/wasm.html"
            | b"/answer.wasm"
            | b"/worker.html"
            | b"/tabs.html"
            | b"/other.html"
            | b"/press.html"
            | b"/tall.html"
            | b"/flex.html"
            | b"/grid.html"
            | b"/jpeg.html"
            | b"/promise.html"
            | b"/reject.html"
            | b"/eval.html"
            | b"/eval-err.html"
    )
}

fn http_response_for_path(path: &[u8], file_body: &[u8]) -> Vec<u8> {
    if path == b"/" || path.is_empty() {
        return RESPONSE.to_vec();
    }
    if is_page(path) {
        return length_prefixed(b"text/html; charset=utf-8", file_body);
    }
    if path == b"/grid.png" {
        return length_prefixed(b"image/png", file_body);
    }
    if path == b"/dot.jpg" {
        return length_prefixed(b"image/jpeg", file_body);
    }
    if path == b"/smoke.lrw" {
        return length_prefixed(b"application/octet-stream", file_body);
    }
    if path == b"/go" {
        return GO.to_vec();
    }
    NOT_FOUND.to_vec()
}

fn with_set_cookie(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::from(
        b"HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nSet-Cookie: id=lerux\r\nContent-Length: "
            .as_slice(),
    );
    out.extend_from_slice(body.len().to_string().as_bytes());
    out.extend_from_slice(b"\r\nConnection: close\r\n\r\n");
    out.extend_from_slice(body);
    out
}

fn request_cookie_is(request: &[u8], expected: &[u8]) -> bool {
    let Some(split) = header_split(request) else {
        return false;
    };
    let headers = &request[..split];
    let mut rest = headers;
    while !rest.is_empty() {
        let line_end = rest
            .iter()
            .position(|byte| *byte == b'\n')
            .unwrap_or(rest.len());
        let mut line = &rest[..line_end];
        if let Some(stripped) = line.strip_suffix(b"\r") {
            line = stripped;
        }
        if line.len() >= COOKIE_KEY.len()
            && line[..COOKIE_KEY.len()].eq_ignore_ascii_case(COOKIE_KEY)
        {
            let mut value = &line[COOKIE_KEY.len()..];
            while value.first().is_some_and(|byte| *byte == b' ') {
                value = &value[1..];
            }
            return value == expected;
        }
        rest = if line_end < rest.len() {
            &rest[line_end + 1..]
        } else {
            b""
        };
    }
    false
}

fn length_prefixed(content_type: &[u8], body: &[u8]) -> Vec<u8> {
    let mut out = Vec::from(b"HTTP/1.1 200 OK\r\nContent-Type: ".as_slice());
    out.extend_from_slice(content_type);
    out.extend_from_slice(b"\r\nContent-Length: ");
    out.extend_from_slice(body.len().to_string().as_bytes());
    out.extend_from_slice(b"\r\nConnection: close\r\n\r\n");
    out.extend_from_slice(body);
    out
}

fn load_browser_path(url_path: &[u8]) -> Result<Vec<u8>> {
    let relative = match url_path {
        b"/fixture.html" => "support/payload/fixtures/browser/html/fixture.html",
        b"/paint.html" => "support/payload/fixtures/browser/html/paint.html",
        b"/frames.html" => "support/payload/fixtures/browser/html/frames.html",
        b"/child.html" => "support/payload/fixtures/browser/html/child.html",
        b"/image.html" => "support/payload/fixtures/browser/html/image.html",
        b"/script.html" => "support/payload/fixtures/browser/script.html",
        b"/link.html" => "support/payload/fixtures/browser/link.html",
        b"/form.html" => "support/payload/fixtures/browser/forms/form.html",
        b"/sent?q=x" => "support/payload/fixtures/browser/forms/sent.html",
        b"/post.html" => "support/payload/fixtures/browser/forms/post.html",
        b"/wasm.html" => "support/payload/fixtures/browser/sample/wasm.html",
        b"/answer.wasm" => "support/payload/fixtures/browser/sample/answer.wasm",
        b"/worker.html" => "support/payload/fixtures/browser/sample/worker.html",
        b"/tabs.html" => "support/payload/fixtures/browser/tabs/tabs.html",
        b"/other.html" => "support/payload/fixtures/browser/tabs/other.html",
        b"/press.html" => "support/payload/fixtures/browser/tabs/press.html",
        b"/tall.html" => "support/payload/fixtures/browser/tabs/tall.html",
        b"/flex.html" => "support/payload/fixtures/browser/tabs/flex.html",
        b"/grid.html" => "support/payload/fixtures/browser/tabs/grid.html",
        b"/jpeg.html" => "support/payload/fixtures/browser/sample/jpeg/jpeg.html",
        b"/promise.html" => "support/payload/fixtures/browser/sample/jpeg/promise.html",
        b"/reject.html" => "support/payload/fixtures/browser/sample/jpeg/reject.html",
        b"/eval.html" => "support/payload/fixtures/browser/sample/jpeg/eval.html",
        b"/eval-err.html" => "support/payload/fixtures/browser/sample/jpeg/eval-err.html",
        b"/dot.jpg" => "support/payload/fixtures/browser/sample/jpeg/dot.jpg",
        b"/grid.png" => "support/payload/fixtures/browser/sample/grid.png",
        b"/smoke.lrw" => "support/payload/fixtures/prog/smoke.lrw",
        _ => return Ok(Vec::new()),
    };
    load_support_file(relative)
}

fn load_support_file(relative: &str) -> Result<Vec<u8>> {
    let path = crate::process::repo_root()?.join(relative);
    std::fs::read(&path).with_context(|| format!("read {}", path.display()))
}

pub(crate) fn server_config() -> Result<Arc<ServerConfig>> {
    let root = crate::process::repo_root()?;
    let cert_path = root.join("support/payload/fixtures/tls/lerux-smoke-server.pem");
    let key_path = root.join("support/payload/fixtures/tls/lerux-smoke-server.key");
    let cert_pem =
        std::fs::read(&cert_path).with_context(|| format!("read {}", cert_path.display()))?;
    let key_pem =
        std::fs::read(&key_path).with_context(|| format!("read {}", key_path.display()))?;

    let mut cert_reader = cert_pem.as_slice();
    let certs: Vec<CertificateDer<'static>> = rustls_pemfile::certs(&mut cert_reader)
        .collect::<Result<Vec<_>, _>>()
        .context("parse server cert")?;
    let mut key_reader = key_pem.as_slice();
    let key: PrivateKeyDer<'static> = rustls_pemfile::private_key(&mut key_reader)
        .context("parse server key")?
        .context("no private key in smoke-server.key")?;

    let cfg = ServerConfig::builder_with_provider(rustls::crypto::ring::default_provider().into())
        .with_safe_default_protocol_versions()
        .context("tls versions")?
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .context("tls server config")?;
    Ok(Arc::new(cfg))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_from_get() {
        assert_eq!(
            path_from_http_request(b"GET /fixture.html HTTP/1.1\r\n\r\n"),
            b"/fixture.html"
        );
        assert_eq!(path_from_http_request(b"GET / HTTP/1.1\r\n"), b"/");
    }

    #[test]
    fn root_keeps_fetch_tls_body() {
        let r = http_response_for_path(b"/", b"unused");
        assert_eq!(r, RESPONSE);
    }

    #[test]
    fn fixture_path_embeds_body() {
        let r = http_response_for_path(b"/fixture.html", b"<p>lerux-http-fixture</p>");
        assert!(r.starts_with(b"HTTP/1.1 200"));
        assert!(r
            .windows(b"lerux-http-fixture".len())
            .any(|w| w == b"lerux-http-fixture"));
    }

    #[test]
    fn smoke_lrw_embeds_body_and_length() {
        let body = b"LRW1-test";
        let r = http_response_for_path(b"/smoke.lrw", body);
        assert!(r.starts_with(b"HTTP/1.1 200"));
        assert!(r
            .windows(b"Content-Length: 9".len())
            .any(|w| w == b"Content-Length: 9"));
        assert!(r.ends_with(body));
    }

    #[test]
    fn paint_path_embeds_body() {
        let r = http_response_for_path(b"/paint.html", b"<h1>lerux</h1>");
        assert!(r.starts_with(b"HTTP/1.1 200"));
        assert!(r
            .windows(b"<h1>lerux</h1>".len())
            .any(|w| w == b"<h1>lerux</h1>"));
    }

    #[test]
    fn frames_and_child_embed_their_bodies() {
        let frames = http_response_for_path(b"/frames.html", b"<iframe src=\"/child.html\">");
        assert!(frames.starts_with(b"HTTP/1.1 200"));
        assert!(frames.ends_with(b"<iframe src=\"/child.html\">"));
        let child = http_response_for_path(b"/child.html", b"<a href=\"#mark\">x</a>");
        assert!(child.starts_with(b"HTTP/1.1 200"));
        assert!(child.ends_with(b"<a href=\"#mark\">x</a>"));
        let image = http_response_for_path(b"/image.html", b"<img src=\"/grid.png\">");
        assert!(image.starts_with(b"HTTP/1.1 200"));
        assert!(image.ends_with(b"<img src=\"/grid.png\">"));
        let png = http_response_for_path(b"/grid.png", b"\x89PNG");
        assert!(png.windows(b"image/png".len()).any(|w| w == b"image/png"));
        assert!(png.ends_with(b"\x89PNG"));
    }

    #[test]
    fn unknown_path_is_404() {
        let r = http_response_for_path(b"/nope", b"x");
        assert!(r.starts_with(b"HTTP/1.1 404"));
    }

    #[test]
    fn post_with_the_form_body_returns_the_document() {
        let raw = b"POST /posted HTTP/1.1\r\nHost: host\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: 3\r\nConnection: close\r\n\r\nq=x";
        let response = response_for_request(raw).expect("posted");
        assert!(response.starts_with(b"HTTP/1.1 200"));
        assert!(response
            .windows(b"<title>posted</title>".len())
            .any(|window| window == b"<title>posted</title>"));
        let missing =
            response_for_request(b"POST /posted HTTP/1.1\r\nContent-Length: 3\r\n\r\nq=y")
                .expect("miss");
        assert!(missing.starts_with(b"HTTP/1.1 404"));
        assert!(!request_complete(
            b"POST /posted HTTP/1.1\r\nContent-Length: 3\r\n"
        ));
        assert!(!request_complete(
            b"POST /posted HTTP/1.1\r\nContent-Length: 3\r\n\r\n"
        ));
        assert!(request_complete(raw));
    }

    #[test]
    fn the_cookie_comes_back_on_the_next_request() {
        let set = response_for_request(
            b"GET /cookie.html HTTP/1.1\r\nHost: host\r\nConnection: close\r\n\r\n",
        )
        .expect("set");
        assert!(set
            .windows(b"Set-Cookie: id=lerux\r\n".len())
            .any(|window| window == b"Set-Cookie: id=lerux\r\n"));
        let missing =
            response_for_request(b"GET /crumb HTTP/1.1\r\nHost: host\r\nConnection: close\r\n\r\n")
                .expect("missing");
        assert!(missing.starts_with(b"HTTP/1.1 404"));
        let echo = response_for_request(
            b"GET /crumb HTTP/1.1\r\nHost: host\r\nCookie: id=lerux\r\nConnection: close\r\n\r\n",
        )
        .expect("echo");
        assert!(echo
            .windows(b"<title>crumb</title>".len())
            .any(|window| window == b"<title>crumb</title>"));
    }

    #[test]
    fn go_redirects_once_to_the_fixture() {
        let r = http_response_for_path(b"/go", b"unused");
        assert!(r.starts_with(b"HTTP/1.1 302"));
        assert!(r
            .windows(b"Location: /fixture.html".len())
            .any(|w| w == b"Location: /fixture.html"));
        assert!(r
            .windows(b"Content-Length: 0".len())
            .any(|w| w == b"Content-Length: 0"));
        assert!(r.ends_with(b"\r\n\r\n"));
        assert!(!r.windows(b"unused".len()).any(|w| w == b"unused"));
    }

    #[test]
    fn mapped_fixture_paths_load_from_support() {
        for path in [
            b"/fixture.html".as_slice(),
            b"/paint.html",
            b"/frames.html",
            b"/child.html",
            b"/image.html",
            b"/script.html",
            b"/link.html",
            b"/form.html",
            b"/sent?q=x",
            b"/post.html",
            b"/wasm.html",
            b"/answer.wasm",
            b"/worker.html",
            b"/tabs.html",
            b"/other.html",
            b"/press.html",
            b"/tall.html",
            b"/flex.html",
            b"/grid.html",
            b"/jpeg.html",
            b"/promise.html",
            b"/reject.html",
            b"/eval.html",
            b"/eval-err.html",
            b"/dot.jpg",
            b"/grid.png",
            b"/smoke.lrw",
        ] {
            let bytes = load_browser_path(path)
                .unwrap_or_else(|err| panic!("load {}: {err:#}", String::from_utf8_lossy(path)));
            assert!(
                !bytes.is_empty(),
                "empty fixture for {}",
                String::from_utf8_lossy(path)
            );
        }
        assert!(load_browser_path(b"/grid.png")
            .expect("grid.png")
            .starts_with(b"\x89PNG"));
        assert!(load_browser_path(b"/nope").expect("unmapped").is_empty());
    }
}
