//! Desk `xh` and `ping` results on the Z97 sign-on.
//!
//! The shell prints one of these lines. `request_server` stores the code on
//! the shared page. A dotted address is not looked up. Any other ping target
//! is a Domain Name System name.

use super::XhError;

/// Why a desk `xh` or `ping` line did not finish.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum DeskErr {
    /// No failure stored.
    None = 0,
    /// The typed line is outside the command subset.
    Parse = 1,
    /// The request bytes did not fit the shared page.
    Request = 2,
    /// The shared page was not idle, or the published line could not be copied.
    Page = 3,
    /// Dynamic Host Configuration Protocol did not install an address.
    Dhcp = 4,
    /// The name did not resolve.
    Dns = 5,
    /// The Transmission Control Protocol connect did not finish.
    Connect = 6,
    /// The response was not a body this subset prints.
    Http = 8,
    /// The body is longer than the printed cap.
    Body = 9,
    /// The exchange ran out of time with an incomplete response.
    Timeout = 10,
    /// The echo request got no reply.
    Reply = 11,
    /// `ping` needs one address or one name.
    Args = 12,
    /// The Transport Layer Security session did not open, before any `ClientHello`.
    Session = 13,
    /// `drive` or `write_plain` returned a rustls error.
    Rustls = 14,
    /// `drive` returned `Closed`.
    Closed = 15,
    /// `recv` returned 0 because the peer closed.
    Peer = 16,
    /// `send` or `recv` failed with an error other than timeout.
    Io = 17,
}

impl DeskErr {
    /// Decode a stored code. An unknown value is [`Self::Page`].
    #[must_use]
    pub const fn from_code(code: u32) -> Self {
        match code {
            0 => Self::None,
            1 => Self::Parse,
            2 => Self::Request,
            4 => Self::Dhcp,
            5 => Self::Dns,
            6 => Self::Connect,
            8 => Self::Http,
            9 => Self::Body,
            10 => Self::Timeout,
            11 => Self::Reply,
            12 => Self::Args,
            13 => Self::Session,
            14 => Self::Rustls,
            15 => Self::Closed,
            16 => Self::Peer,
            17 => Self::Io,
            _ => Self::Page,
        }
    }

    /// The sign-on line for a failed `xh`.
    #[must_use]
    pub const fn xh_line(self) -> &'static [u8] {
        match self {
            Self::Parse => b"xh err parse\n",
            Self::Request => b"xh err request\n",
            Self::Dhcp => b"xh err dhcp\n",
            Self::Dns => b"xh err dns\n",
            Self::Connect => b"xh err connect\n",
            Self::Session => b"xh err session\n",
            Self::Rustls => b"xh err rustls\n",
            Self::Closed => b"xh err closed\n",
            Self::Peer => b"xh err peer\n",
            Self::Io => b"xh err io\n",
            Self::Http => b"xh err http\n",
            Self::Body => b"xh err body\n",
            Self::Timeout => b"xh err timeout\n",
            Self::None | Self::Page | Self::Reply | Self::Args => b"xh err page\n",
        }
    }

    /// The sign-on line for a failed `ping`.
    #[must_use]
    pub const fn ping_line(self) -> &'static [u8] {
        match self {
            Self::Parse | Self::Args => b"ping err args\n",
            Self::Dhcp => b"ping err dhcp\n",
            Self::Dns => b"ping err dns\n",
            Self::Reply => b"ping err reply\n",
            Self::Timeout => b"ping err timeout\n",
            Self::None
            | Self::Page
            | Self::Request
            | Self::Connect
            | Self::Session
            | Self::Rustls
            | Self::Closed
            | Self::Peer
            | Self::Io
            | Self::Http
            | Self::Body => b"ping err page\n",
        }
    }
}

/// Where `ping` sends the echo.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PingDest {
    /// Four decimal octets. The desk does not query the resolver.
    Literal([u8; 4]),
    /// Look the name up, then ping that address.
    Name,
}

/// Parse one `ping` target: a dotted address or a Domain Name System name.
///
/// # Errors
///
/// Returns [`XhError`] when the target is empty, has extra words, or is
/// neither an address nor a name.
pub fn parse_ping(rest: &[u8]) -> Result<PingDest, XhError> {
    let rest = trim_space(rest);
    if rest.is_empty() || rest.contains(&b' ') {
        return Err(XhError);
    }
    if let Ok(addr) = super::ipv4(rest) {
        return Ok(PingDest::Literal(addr));
    }
    if rest
        .iter()
        .all(|byte| byte.is_ascii_digit() || *byte == b'.')
    {
        return Err(XhError);
    }
    if super::dns_name(rest) {
        Ok(PingDest::Name)
    } else {
        Err(XhError)
    }
}

fn trim_space(line: &[u8]) -> &[u8] {
    let mut start = 0;
    let mut end = line.len();
    while start < end && line[start] == b' ' {
        start += 1;
    }
    while end > start && line[end - 1] == b' ' {
        end -= 1;
    }
    &line[start..end]
}

#[cfg(test)]
mod tests {
    use super::{parse_ping, DeskErr, PingDest};

    #[test]
    fn ping_accepts_an_address_or_a_name() {
        assert_eq!(parse_ping(b"8.8.8.8"), Ok(PingDest::Literal([8, 8, 8, 8])));
        assert_eq!(parse_ping(b" google.com "), Ok(PingDest::Name));
        assert!(parse_ping(b"").is_err());
        assert!(parse_ping(b"8.8.8.8 extra").is_err());
        assert!(parse_ping(b"10.0.2").is_err());
    }

    #[test]
    fn failed_lines_name_the_step() {
        assert_eq!(DeskErr::Dns.xh_line(), b"xh err dns\n");
        assert_eq!(DeskErr::Body.xh_line(), b"xh err body\n");
        assert_eq!(DeskErr::Connect.xh_line(), b"xh err connect\n");
        assert_eq!(DeskErr::Timeout.xh_line(), b"xh err timeout\n");
        assert_eq!(DeskErr::Session.xh_line(), b"xh err session\n");
        assert_eq!(DeskErr::Rustls.xh_line(), b"xh err rustls\n");
        assert_eq!(DeskErr::Closed.xh_line(), b"xh err closed\n");
        assert_eq!(DeskErr::Peer.xh_line(), b"xh err peer\n");
        assert_eq!(DeskErr::Io.xh_line(), b"xh err io\n");
        assert_eq!(DeskErr::Dhcp.ping_line(), b"ping err dhcp\n");
        assert_eq!(DeskErr::Reply.ping_line(), b"ping err reply\n");
        assert_eq!(DeskErr::from_code(5), DeskErr::Dns);
        assert_eq!(DeskErr::from_code(13), DeskErr::Session);
        assert_eq!(DeskErr::from_code(14), DeskErr::Rustls);
        assert_eq!(DeskErr::from_code(15), DeskErr::Closed);
        assert_eq!(DeskErr::from_code(16), DeskErr::Peer);
        assert_eq!(DeskErr::from_code(17), DeskErr::Io);
        assert_eq!(DeskErr::from_code(7), DeskErr::Page);
    }
}
