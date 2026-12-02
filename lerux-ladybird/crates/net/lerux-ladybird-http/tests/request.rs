use lerux_ladybird_http::{
    classify_redirect, first_line, redirect_keeps_method, request_page_zeroed, response_body,
    CookieJar, Load, RedirectClass, RequestPage, ResponseBody, BODY_CAP, METHOD_GET, METHOD_POST,
    REQUEST_BODY_CAP, REQUEST_STATE_ASK, REQUEST_STATE_ERR, REQUEST_STATE_IDLE, REQUEST_STATE_OK,
    TLS_NAME, URL_CAP, WEB_WORKER_FETCH_CHANNEL,
};

#[test]
fn a_worker_fetch_reads_one_line_when_the_page_is_idle() {
    let mut page = request_page_zeroed();
    let url = b"https://host:8443/fixture.html";
    assert!(page.prepare_get(url));
    assert_eq!(page.state, REQUEST_STATE_IDLE);
    assert_eq!(page.url(), url);
    page.state = REQUEST_STATE_ASK;
    assert!(!page.prepare_get(b"https://host:8443/other.html"));
    assert_eq!(page.url(), url);
    let body = b"<!DOCTYPE html>\n<html>\n";
    assert!(page.accept_body(body.len()));
    page.state = REQUEST_STATE_OK;
    assert_eq!(first_line(body), b"<!DOCTYPE html>");
    page.release();
    assert_eq!(page.state, REQUEST_STATE_IDLE);
    assert!(page.prepare_get(url));
}

#[test]
fn worker_fetch_channel_is_the_configured_end() {
    assert_eq!(WEB_WORKER_FETCH_CHANNEL, 1);
}

#[test]
fn fixture_url_is_one_get_for_the_smoke_host() {
    let load = Load::parse("https://host:8443/fixture.html").expect("fixture url");
    assert_eq!(load.port(), 8443);
    assert_eq!(load.target(), "/fixture.html");
    assert_eq!(TLS_NAME, "host");
    let mut buf = [0u8; 128];
    let n = load.write_get(&mut buf).expect("get");
    assert_eq!(
        &buf[..n],
        b"GET /fixture.html HTTP/1.1\r\nHost: host\r\nConnection: close\r\n\r\n"
    );
}

#[test]
fn post_body_is_urlencoded_and_stays_off_the_target() {
    let load = Load::parse("https://host:8443/posted").expect("posted url");
    assert_eq!(load.target(), "/posted");
    let mut buf = [0u8; 256];
    let n = load.write_post(b"q=a+b", &mut buf).expect("post");
    assert_eq!(
        &buf[..n],
        b"POST /posted HTTP/1.1\r\nHost: host\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: 5\r\nConnection: close\r\n\r\nq=a+b"
    );
}

#[test]
fn a_request_body_past_the_page_cap_sets_the_error_state() {
    let mut page = request_page_zeroed();
    let url = b"https://host:8443/posted";
    assert!(page.set_post(url, b"q=x"));
    assert_eq!(page.method, METHOD_POST);
    assert_eq!(page.request_body(), b"q=x");
    assert_eq!(page.state, REQUEST_STATE_IDLE);
    let mut refused = request_page_zeroed();
    assert!(refused.set_url(url));
    assert!(!refused.set_post(url, &[b'a'; REQUEST_BODY_CAP + 1]));
    assert_eq!(refused.method, METHOD_GET);
    assert_eq!(refused.request_body(), b"");
    assert_eq!(refused.state, REQUEST_STATE_ERR);
    assert_eq!(refused.url(), url);
}

#[test]
fn a_set_cookie_is_sent_on_the_next_request() {
    let mut jar = CookieJar::empty();
    let raw = b"HTTP/1.1 200 OK\r\nSet-Cookie: id=lerux\r\nContent-Length: 2\r\n\r\nOK";
    jar.observe(raw);
    assert_eq!(jar.header(), Some("id=lerux"));
    let load = Load::parse("https://host:8443/crumb").expect("crumb url");
    let mut buf = [0u8; 256];
    let n = load.write_get_cookie(jar.header(), &mut buf).expect("get");
    assert!(buf[..n]
        .windows(b"Cookie: id=lerux\r\n".len())
        .any(|window| window == b"Cookie: id=lerux\r\n"));
    assert_eq!(load.target(), "/crumb");
    jar.observe(
        b"HTTP/1.1 200 OK\r\nSet-Cookie: id=other; Domain=example\r\nContent-Length: 0\r\n\r\n",
    );
    assert_eq!(jar.header(), Some("id=lerux"));
}

#[test]
fn one_redirect_follows_a_path_and_a_second_is_not_taken() {
    let raw = b"HTTP/1.1 302 Found\r\nLocation: /fixture.html\r\nContent-Length: 0\r\n\r\n";
    match classify_redirect("https://host:8443/go", raw) {
        RedirectClass::Follow { status, url } => {
            assert_eq!(status, 302);
            assert_eq!(url, "https://host:8443/fixture.html");
            assert!(!redirect_keeps_method(status));
        }
        RedirectClass::NotRedirect | RedirectClass::Reject => panic!("path hop"),
    }
    let absolute = b"HTTP/1.1 307 Temporary Redirect\r\nLocation: https://host:8443/fixture.html\r\nContent-Length: 0\r\n\r\n";
    match classify_redirect("https://host:8443/go", absolute) {
        RedirectClass::Follow { status, url } => {
            assert_eq!(status, 307);
            assert_eq!(url, "https://host:8443/fixture.html");
            assert!(redirect_keeps_method(status));
        }
        RedirectClass::NotRedirect | RedirectClass::Reject => panic!("absolute hop"),
    }
    let other = b"HTTP/1.1 302 Found\r\nLocation: https://example.com/fixture.html\r\nContent-Length: 0\r\n\r\n";
    assert!(matches!(
        classify_redirect("https://host:8443/go", other),
        RedirectClass::Reject
    ));
    let plain = b"HTTP/1.1 302 Found\r\nLocation: http://host:8443/fixture.html\r\nContent-Length: 0\r\n\r\n";
    assert!(matches!(
        classify_redirect("https://host:8443/go", plain),
        RedirectClass::Reject
    ));
}

#[test]
fn another_host_is_a_name_the_resolver_must_answer() {
    let load = Load::parse("https://example.com/fixture.html").expect("name");
    assert_eq!(load.host(), "example.com");
    assert_eq!(load.target(), "/fixture.html");
    let address = Load::parse("https://10.0.2.2:8443/fixture.html").expect("address name");
    assert_eq!(address.host(), "10.0.2.2");
}

#[test]
fn set_url_leaves_the_state_idle() {
    let mut page = request_page_zeroed();
    assert!(page.set_url(b"https://host:8443/fixture.html"));
    assert_eq!(page.state, REQUEST_STATE_IDLE);
    assert_eq!(page.url(), b"https://host:8443/fixture.html");
    assert_eq!(page.body_len(), 0);
    assert!(!page.set_url(b""));
    assert!(!page.set_url(&[b'a'; URL_CAP + 1]));
}

#[test]
fn a_body_past_the_region_clears_the_length() {
    let mut page = request_page_zeroed();
    assert!(!page.accept_body(BODY_CAP + 1));
    assert_eq!(page.body_len(), 0);
    assert!(page.accept_body(BODY_CAP));
    assert_eq!(page.body_len(), BODY_CAP);
}

#[test]
fn a_redirect_or_an_oversized_length_is_an_error() {
    let redirect = b"HTTP/1.1 302 Found\r\nLocation: /fixture.html\r\nContent-Length: 0\r\n\r\n";
    assert!(matches!(
        response_body(redirect, BODY_CAP),
        ResponseBody::Error
    ));
    let oversized = b"HTTP/1.1 200 OK\r\nContent-Length: 65537\r\n\r\n";
    assert!(matches!(
        response_body(oversized, BODY_CAP),
        ResponseBody::Error
    ));
    assert!(matches!(
        response_body(b"HTTP/1.1 200 OK\r\n", BODY_CAP),
        ResponseBody::Pending
    ));
}

#[test]
fn the_fixture_file_is_the_response_body() {
    let file = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../../support/payload/fixtures/browser/html/fixture.html"
    ))
    .expect("fixture file");
    let mut raw = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        file.len()
    )
    .into_bytes();
    raw.extend_from_slice(&file);
    match response_body(&raw, BODY_CAP) {
        ResponseBody::Ready(body) => assert_eq!(body, file.as_slice()),
        ResponseBody::Pending | ResponseBody::Error => panic!("fixture response"),
    }
}

#[test]
fn the_page_fits_in_its_region() {
    assert!(core::mem::size_of::<RequestPage>() <= 0x1000);
}
