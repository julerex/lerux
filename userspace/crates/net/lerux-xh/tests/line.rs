use lerux_xh::{
    parse, response_body, write_request, BodyWait, Dest, Peer, Roots, XhError, BODY_CAP,
    REQUEST_MAX,
};

fn request(line: &[u8]) -> Vec<u8> {
    let call = parse(line).expect("line");
    let mut buf = [0u8; REQUEST_MAX];
    let n = write_request(&call, &mut buf).expect("request");
    buf[..n].to_vec()
}

#[test]
fn get_fixture_matches_the_fetch_request() {
    let call = parse(b"GET https://host:8443/fixture.html").expect("line");
    assert_eq!(call.server_name(), b"host");
    assert_eq!(call.roots(), Roots::Smoke);
    assert_eq!(
        call.dest(),
        Dest::Https {
            peer: Peer::Smoke,
            port: 8443
        }
    );
    let fetch = b"GET /fixture.html HTTP/1.1\r\nHost: host\r\nConnection: close\r\n\r\n";
    assert_eq!(request(b"get https://host/fixture.html"), fetch);
    assert_eq!(request(b"GET https://host:8443/fixture.html"), fetch);
}

#[test]
fn a_non_default_secure_port_is_in_the_host_header() {
    assert_eq!(
        request(b"GET https://host:443/fixture.html"),
        b"GET /fixture.html HTTP/1.1\r\nHost: host:443\r\nConnection: close\r\n\r\n"
    );
}

#[test]
fn a_colon_in_a_form_value_stays_a_field() {
    assert_eq!(
        request(b"POST https://host/posted q=a:b"),
        b"POST /posted HTTP/1.1\r\nHost: host\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: 7\r\nConnection: close\r\n\r\nq=a%3Ab"
    );
}

#[test]
fn a_form_value_is_urlencoded() {
    assert_eq!(
        request(b"POST https://host/posted q=a&b+c%d"),
        b"POST /posted HTTP/1.1\r\nHost: host\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: 15\r\nConnection: close\r\n\r\nq=a%26b%2Bc%25d"
    );
}

#[test]
fn post_form_sets_length_and_leaves_the_target() {
    let call = parse(b"POST https://host:8443/posted q=x").expect("line");
    assert_eq!(
        call.dest(),
        Dest::Https {
            peer: Peer::Smoke,
            port: 8443
        }
    );
    assert_eq!(
        request(b"POST https://host:8443/posted q=x"),
        b"POST /posted HTTP/1.1\r\nHost: host\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: 3\r\nConnection: close\r\n\r\nq=x"
    );
}

#[test]
fn an_empty_post_sends_a_zero_length() {
    assert_eq!(
        request(b"POST https://host:8443/posted"),
        b"POST /posted HTTP/1.1\r\nHost: host\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    );
}

#[test]
fn a_header_is_inserted_and_a_fragment_is_dropped() {
    assert_eq!(
        request(b"GET https://host:8443/crumb#top Cookie:id=lerux"),
        b"GET /crumb HTTP/1.1\r\nHost: host\r\nCookie: id=lerux\r\nConnection: close\r\n\r\n"
    );
}

#[test]
fn a_non_default_plain_port_is_in_the_host_header() {
    assert_eq!(
        request(b"GET http://10.0.2.2:18080/echo"),
        b"GET /echo HTTP/1.1\r\nHost: 10.0.2.2:18080\r\nConnection: close\r\n\r\n"
    );
}

#[test]
fn plain_http_uses_the_address_and_port() {
    let call = parse(b"GET http://10.0.2.2:18080/echo").expect("line");
    assert_eq!(
        call.dest(),
        Dest::Http {
            peer: Peer::Literal([10, 0, 2, 2]),
            port: 18080
        }
    );
    assert_eq!(
        request(b"GET http://10.0.2.2/"),
        b"GET / HTTP/1.1\r\nHost: 10.0.2.2\r\nConnection: close\r\n\r\n"
    );
}

#[test]
fn a_query_stays_on_the_target() {
    assert_eq!(
        request(b"GET https://host:8443/sent?q=x"),
        b"GET /sent?q=x HTTP/1.1\r\nHost: host\r\nConnection: close\r\n\r\n"
    );
}

#[test]
fn a_public_name_uses_port_443_and_public_roots() {
    let call = parse(b"GET https://example.com/").expect("line");
    assert_eq!(call.server_name(), b"example.com");
    assert_ne!(call.server_name(), b"host");
    assert_eq!(call.roots(), Roots::Public);
    assert_eq!(
        call.dest(),
        Dest::Https {
            peer: Peer::Resolve,
            port: 443
        }
    );
    assert_eq!(
        request(b"GET https://example.com:443/"),
        b"GET / HTTP/1.1\r\nHost: example.com\r\nConnection: close\r\n\r\n"
    );
}

#[test]
fn a_dotted_address_is_not_looked_up() {
    let secure = parse(b"GET https://1.2.3.4/a").expect("line");
    assert_eq!(secure.server_name(), b"1.2.3.4");
    assert_eq!(secure.roots(), Roots::Public);
    assert_eq!(
        secure.dest(),
        Dest::Https {
            peer: Peer::Literal([1, 2, 3, 4]),
            port: 443
        }
    );
    let plain = parse(b"GET http://example.com/a").expect("line");
    assert_eq!(
        plain.dest(),
        Dest::Http {
            peer: Peer::Resolve,
            port: 80
        }
    );
}

#[test]
fn a_body_over_512_bytes_is_kept() {
    let mut raw = b"HTTP/1.1 200 OK\r\nContent-Length: 600\r\n\r\n".to_vec();
    raw.extend(std::iter::repeat_n(b'a', 600));
    let mut out = vec![0u8; BODY_CAP];
    let n = response_body(&raw, &mut out).expect("body");
    assert!(n > 512);
    assert_eq!(n, 600);
    assert_eq!(&out[..n], &raw[raw.len() - 600..]);
}

#[test]
fn a_chunked_body_over_512_bytes_is_kept() {
    let mut raw = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n258\r\n".to_vec();
    raw.extend(std::iter::repeat_n(b'b', 600));
    raw.extend_from_slice(b"\r\n0\r\n\r\n");
    let mut out = vec![0u8; BODY_CAP];
    let n = response_body(&raw, &mut out).expect("body");
    assert!(n > 512);
    assert_eq!(n, 600);
    assert!(out[..n].iter().all(|byte| *byte == b'b'));
}

#[test]
fn a_body_past_the_cap_is_an_error() {
    let raw = b"HTTP/1.1 200 OK\r\nContent-Length: 65537\r\n\r\n";
    let mut out = vec![0u8; BODY_CAP];
    assert_eq!(response_body(raw, &mut out), Err(BodyWait::TooLarge));
    assert_eq!(BODY_CAP, 64 * 1024);
}

#[test]
fn rejected_lines() {
    let rejected = [
        b"".as_slice(),
        b"PUT https://host/a",
        b"GET https://.example/a",
        b"GET https://example..com/a",
        b"GET https://-bad.com/a",
        b"GET http://10.0.2/a",
        b"GET https://host/a q=x",
        b"POST https://host/a q=x r=y",
        b"GET https://host/a Host:other",
        b"GET https://host/a Cookie:",
        b"POST https://host/a q:=x",
        b"GET https://host/a q==x",
        b"GET ftp://host/a",
        b"GET http://10.0.2.2:0/",
    ];
    for line in rejected {
        assert!(parse(line).is_err());
    }
}

#[test]
fn a_short_buffer_does_not_write_a_partial_request() {
    let call = parse(b"GET https://host/fixture.html").expect("line");
    let mut buf = [0u8; 8];
    assert_eq!(write_request(&call, &mut buf), Err(XhError));
}
