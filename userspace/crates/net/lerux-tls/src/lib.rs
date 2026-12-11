//! rustls client session for outbound TLS (Phase 51 / ADR-007).
//!
//! Host tests use rustls+ring. The seL4 PD target uses rustls-rustcrypto and a
//! custom `getrandom`. Apps never see this crate — they speak [`TlsRequest`].

#![no_std]

extern crate alloc;

#[cfg(not(target_os = "none"))]
extern crate std;

#[cfg(any(feature = "webpki-roots", feature = "public-session"))]
mod clock;

use alloc::{sync::Arc, vec, vec::Vec};
use core::{
    cell::OnceCell,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

#[cfg(not(feature = "public-roots"))]
use rustls::pki_types::CertificateDer;
use rustls::{
    client::UnbufferedClientConnection,
    pki_types::{ServerName, UnixTime},
    unbuffered::{ConnectionState, EncodeError, UnbufferedStatus},
    ClientConfig, RootCertStore,
};

/// Baked-in smoke CA (SAN `host` / `10.0.2.2`). Not a production root store.
pub const SMOKE_CA_DER: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../../support/payload/fixtures/tls/lerux-smoke-ca.der"
));

/// Fixed unix time inside the smoke-cert validity window (2026-08-15–2036).
const SMOKE_UNIX_TIME: u64 = 1_790_000_000;

const OUT_BUF: usize = 16_640;

/// What the caller should do after [`ClientSession::drive`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    WantSend,
    WantRecv,
    Connected,
    Closed,
}

/// Opaque rustls / name-parse failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TlsError;

/// One outbound TLS 1.2/1.3 client.
pub struct ClientSession {
    conn: UnbufferedClientConnection,
    incoming: Vec<u8>,
    outgoing: Vec<u8>,
    plaintext: Vec<u8>,
    connected: bool,
}

impl ClientSession {
    /// Start a client toward `server_name` (SNI).
    ///
    /// The trust store is the smoke certificate authority. With `public-roots`
    /// it is the Mozilla roots, and that authority is not installed.
    ///
    /// # Errors
    ///
    /// Returns [`TlsError`] when `server_name` is not a server name, or the
    /// client config or connection cannot be built.
    pub fn new(server_name: &str) -> Result<Self, TlsError> {
        #[cfg(target_os = "none")]
        install_rng();
        session_from(client_config()?, server_name)
    }

    /// A session that trusts the Mozilla roots and not the smoke authority.
    ///
    /// `xh` uses this for a name other than `host`. `fetch` keeps [`Self::new`].
    ///
    /// # Errors
    ///
    /// Returns [`TlsError`] when `server_name` is not a server name, or the
    /// client config or connection cannot be built.
    #[cfg(any(feature = "webpki-roots", feature = "public-session"))]
    pub fn with_public_roots(server_name: &str) -> Result<Self, TlsError> {
        #[cfg(target_os = "none")]
        install_rng();
        session_from(public_config()?, server_name)
    }

    pub fn feed_incoming(&mut self, data: &[u8]) {
        self.incoming.extend_from_slice(data);
    }

    pub fn take_outgoing(&mut self) -> Vec<u8> {
        core::mem::take(&mut self.outgoing)
    }

    #[must_use]
    pub fn has_outgoing(&self) -> bool {
        !self.outgoing.is_empty()
    }

    pub fn read_plain(&mut self, buf: &mut [u8]) -> usize {
        let n = self.plaintext.len().min(buf.len());
        buf[..n].copy_from_slice(&self.plaintext[..n]);
        self.plaintext.drain(..n);
        n
    }

    /// Encrypt application bytes into the outgoing TLS buffer.
    ///
    /// # Errors
    ///
    /// Returns [`TlsError`] when the connection cannot encrypt application data.
    pub fn write_plain(&mut self, data: &[u8]) -> Result<(), TlsError> {
        let UnbufferedStatus { discard, state } = self.conn.process_tls_records(&mut self.incoming);
        let result = match state.map_err(|_| TlsError)? {
            ConnectionState::WriteTraffic(mut wt) => {
                encrypt_into(&mut wt, data, &mut self.outgoing)
            }
            ConnectionState::TransmitTlsData(mut ttd) => {
                if let Some(mut wt) = ttd.may_encrypt_app_data() {
                    encrypt_into(&mut wt, data, &mut self.outgoing)
                } else {
                    ttd.done();
                    Err(TlsError)
                }
            }
            _ => Err(TlsError),
        };
        if discard > 0 {
            self.incoming.drain(..discard);
        }
        result
    }

    /// Advance handshake or drain readable records.
    ///
    /// # Errors
    ///
    /// Returns [`TlsError`] when a TLS record is invalid or the handshake
    /// cannot be encoded.
    pub fn drive(&mut self) -> Result<Status, TlsError> {
        for _ in 0..16 {
            let UnbufferedStatus { mut discard, state } =
                self.conn.process_tls_records(&mut self.incoming);
            let status = match state.map_err(|_| TlsError)? {
                ConnectionState::EncodeTlsData(mut etd) => {
                    absorb_encoded(&mut self.outgoing, &mut self.incoming, &mut etd, discard)?
                }
                ConnectionState::TransmitTlsData(ttd) => {
                    ttd.done();
                    pending_send(&self.outgoing)
                }
                ConnectionState::BlockedHandshake => Some(Status::WantRecv),
                ConnectionState::WriteTraffic(_) => {
                    self.connected = true;
                    Some(Status::Connected)
                }
                ConnectionState::ReadTraffic(mut rt) => {
                    self.connected = true;
                    discard = discard.saturating_add(take_plaintext(&mut self.plaintext, &mut rt)?);
                    Some(Status::Connected)
                }
                ConnectionState::Closed | ConnectionState::PeerClosed => Some(Status::Closed),
                _ => Some(if self.connected {
                    Status::Connected
                } else {
                    Status::WantRecv
                }),
            };
            if discard > 0 {
                self.incoming.drain(..discard);
            }
            if let Some(status) = status {
                return Ok(status);
            }
        }
        Ok(drive_timeout(self.connected, &self.outgoing))
    }
}

fn absorb_encoded<Data>(
    outgoing: &mut Vec<u8>,
    incoming: &mut Vec<u8>,
    etd: &mut rustls::unbuffered::EncodeTlsData<'_, Data>,
    discard: usize,
) -> Result<Option<Status>, TlsError> {
    let mut buf = vec![0u8; OUT_BUF];
    match etd.encode(&mut buf) {
        Ok(n) => outgoing.extend_from_slice(&buf[..n]),
        Err(EncodeError::AlreadyEncoded) => {}
        Err(_) => {
            if discard > 0 {
                incoming.drain(..discard);
            }
            return Err(TlsError);
        }
    }
    Ok(pending_send(outgoing))
}

fn take_plaintext<Data>(
    plaintext: &mut Vec<u8>,
    rt: &mut rustls::unbuffered::ReadTraffic<'_, '_, Data>,
) -> Result<usize, TlsError> {
    let mut extra = 0usize;
    while let Some(item) = rt.next_record() {
        let rec = item.map_err(|_| TlsError)?;
        extra += rec.discard;
        plaintext.extend_from_slice(rec.payload);
    }
    Ok(extra)
}

fn pending_send(outgoing: &[u8]) -> Option<Status> {
    if outgoing.is_empty() {
        None
    } else {
        Some(Status::WantSend)
    }
}

fn drive_timeout(connected: bool, outgoing: &[u8]) -> Status {
    if connected {
        Status::Connected
    } else if outgoing.is_empty() {
        Status::WantRecv
    } else {
        Status::WantSend
    }
}

fn encrypt_into<Data>(
    wt: &mut rustls::unbuffered::WriteTraffic<'_, Data>,
    data: &[u8],
    outgoing: &mut Vec<u8>,
) -> Result<(), TlsError> {
    let mut buf = vec![0u8; OUT_BUF];
    let n = wt.encrypt(data, &mut buf).map_err(|_| TlsError)?;
    outgoing.extend_from_slice(&buf[..n]);
    Ok(())
}

/// One parsed client config for the life of the process.
///
/// The Mozilla roots are hundreds of kilobytes once they are parsed. Building
/// that store on every handshake does not fit in the browser heap. `busy`
/// lets host tests share the first build; the guest has one caller.
struct ConfigSlot {
    busy: AtomicBool,
    ready: AtomicBool,
    value: OnceCell<Arc<ClientConfig>>,
}

// SAFETY: `value` is written only by the thread that set `busy`, and other
// threads read it only after `ready` is published with a release store.
unsafe impl Sync for ConfigSlot {}

fn session_from(config: Arc<ClientConfig>, server_name: &str) -> Result<ClientSession, TlsError> {
    let name = ServerName::try_from(server_name)
        .map_err(|_| TlsError)?
        .to_owned();
    let conn = UnbufferedClientConnection::new(config, name).map_err(|_| TlsError)?;
    Ok(ClientSession {
        conn,
        incoming: Vec::new(),
        outgoing: Vec::new(),
        plaintext: Vec::new(),
        connected: false,
    })
}

fn client_config() -> Result<Arc<ClientConfig>, TlsError> {
    static SLOT: ConfigSlot = ConfigSlot {
        busy: AtomicBool::new(false),
        ready: AtomicBool::new(false),
        value: OnceCell::new(),
    };
    if let Some(cfg) = published(&SLOT) {
        return Ok(cfg);
    }
    build_into(&SLOT)
}

fn published(slot: &ConfigSlot) -> Option<Arc<ClientConfig>> {
    if slot.ready.load(Ordering::Acquire) {
        slot.value.get().cloned()
    } else {
        None
    }
}

fn build_into(slot: &ConfigSlot) -> Result<Arc<ClientConfig>, TlsError> {
    while slot.busy.swap(true, Ordering::AcqRel) {
        if let Some(cfg) = published(slot) {
            return Ok(cfg);
        }
        core::hint::spin_loop();
    }
    let result = store_config(slot);
    slot.busy.store(false, Ordering::Release);
    result
}

fn store_config(slot: &ConfigSlot) -> Result<Arc<ClientConfig>, TlsError> {
    if let Some(cfg) = slot.value.get() {
        return Ok(Arc::clone(cfg));
    }
    let cfg = build_client_config()?;
    let _ = slot.value.set(Arc::clone(&cfg));
    slot.ready.store(true, Ordering::Release);
    Ok(cfg)
}

#[cfg(any(feature = "webpki-roots", feature = "public-session"))]
fn public_config() -> Result<Arc<ClientConfig>, TlsError> {
    static SLOT: ConfigSlot = ConfigSlot {
        busy: AtomicBool::new(false),
        ready: AtomicBool::new(false),
        value: OnceCell::new(),
    };
    if let Some(cfg) = published(&SLOT) {
        return Ok(cfg);
    }
    build_public(&SLOT)
}

#[cfg(any(feature = "webpki-roots", feature = "public-session"))]
fn build_public(slot: &ConfigSlot) -> Result<Arc<ClientConfig>, TlsError> {
    while slot.busy.swap(true, Ordering::AcqRel) {
        if let Some(cfg) = published(slot) {
            return Ok(cfg);
        }
        core::hint::spin_loop();
    }
    let result = store_public(slot);
    slot.busy.store(false, Ordering::Release);
    result
}

#[cfg(any(feature = "webpki-roots", feature = "public-session"))]
fn store_public(slot: &ConfigSlot) -> Result<Arc<ClientConfig>, TlsError> {
    if let Some(cfg) = slot.value.get() {
        return Ok(Arc::clone(cfg));
    }
    let cfg = build_public_config()?;
    let _ = slot.value.set(Arc::clone(&cfg));
    slot.ready.store(true, Ordering::Release);
    Ok(cfg)
}

fn build_client_config() -> Result<Arc<ClientConfig>, TlsError> {
    let provider = crypto_provider();
    let mut roots = RootCertStore::empty();
    // The published smoke key must not be a trust anchor on the desk image.
    #[cfg(not(feature = "public-roots"))]
    roots
        .add(CertificateDer::from(SMOKE_CA_DER.to_vec()))
        .map_err(|_| TlsError)?;
    #[cfg(feature = "webpki-roots")]
    {
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    }
    let builder = ClientConfig::builder_with_details(Arc::new(provider), Arc::new(FixedTime));
    let builder = builder
        .with_safe_default_protocol_versions()
        .map_err(|_| TlsError)?;
    Ok(Arc::new(
        builder.with_root_certificates(roots).with_no_client_auth(),
    ))
}

#[cfg(any(feature = "webpki-roots", feature = "public-session"))]
fn build_public_config() -> Result<Arc<ClientConfig>, TlsError> {
    let provider = crypto_provider();
    let mut roots = RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let builder = ClientConfig::builder_with_details(Arc::new(provider), Arc::new(PublicTime));
    let builder = builder
        .with_safe_default_protocol_versions()
        .map_err(|_| TlsError)?;
    Ok(Arc::new(
        builder.with_root_certificates(roots).with_no_client_auth(),
    ))
}

fn crypto_provider() -> rustls::crypto::CryptoProvider {
    #[cfg(target_os = "none")]
    {
        rustls_rustcrypto::provider()
    }
    #[cfg(not(target_os = "none"))]
    {
        rustls::crypto::ring::default_provider()
    }
}

#[cfg(any(feature = "webpki-roots", feature = "public-session"))]
#[derive(Debug)]
struct PublicTime;

#[cfg(any(feature = "webpki-roots", feature = "public-session"))]
impl rustls::time_provider::TimeProvider for PublicTime {
    fn current_time(&self) -> Option<UnixTime> {
        Some(UnixTime::since_unix_epoch(Duration::from_secs(
            clock::public_unix_now(),
        )))
    }
}

#[derive(Debug)]
struct FixedTime;

impl rustls::time_provider::TimeProvider for FixedTime {
    fn current_time(&self) -> Option<UnixTime> {
        Some(UnixTime::since_unix_epoch(Duration::from_secs(
            SMOKE_UNIX_TIME,
        )))
    }
}

#[cfg(target_os = "none")]
fn install_rng() {
    // `register_custom_getrandom!` is a compile-time hook; calling this keeps
    // the module linked so rustls-rustcrypto's OsRng can fill handshake bytes.
}

#[cfg(target_os = "none")]
mod sel4_rng {
    use core::sync::atomic::{AtomicU64, Ordering};

    static STATE: AtomicU64 = AtomicU64::new(0xC0FF_EE00_D15C_A11E);

    #[expect(
        clippy::unnecessary_wraps,
        reason = "getrandom requires fn(&mut [u8]) -> Result<(), getrandom::Error>"
    )]
    fn fill(buf: &mut [u8]) -> Result<(), getrandom::Error> {
        for chunk in buf.chunks_mut(8) {
            let mut x = STATE.load(Ordering::Relaxed);
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            STATE.store(x, Ordering::Relaxed);
            let bytes = x.to_le_bytes();
            chunk.copy_from_slice(&bytes[..chunk.len()]);
        }
        Ok(())
    }

    getrandom::register_custom_getrandom!(fill);
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;
    use rustls::{pki_types::CertificateDer, ServerConfig, ServerConnection};
    #[cfg(not(feature = "public-roots"))]
    use std::io::{Read, Write};
    use std::vec;

    fn server_config() -> Arc<ServerConfig> {
        let cert_pem = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../../support/payload/fixtures/tls/lerux-smoke-server.pem"
        ));
        let key_pem = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../../support/payload/fixtures/tls/lerux-smoke-server.key"
        ));
        let mut cert_reader = &cert_pem[..];
        let certs: vec::Vec<CertificateDer<'static>> = rustls_pemfile::certs(&mut cert_reader)
            .map(|c| c.expect("cert"))
            .collect();
        let mut key_reader = &key_pem[..];
        let key = rustls_pemfile::private_key(&mut key_reader)
            .expect("key parse")
            .expect("key");
        Arc::new(
            ServerConfig::builder_with_provider(rustls::crypto::ring::default_provider().into())
                .with_safe_default_protocol_versions()
                .expect("versions")
                .with_no_client_auth()
                .with_single_cert(certs, key)
                .expect("server config"),
        )
    }

    #[cfg(not(feature = "public-roots"))]
    fn pump(client: &mut ClientSession, server: &mut ServerConnection) -> Status {
        for _ in 0..64 {
            let status = client.drive().expect("drive");
            match status {
                Status::WantSend => {
                    let out = client.take_outgoing();
                    if !out.is_empty() {
                        server
                            .read_tls(&mut out.as_slice())
                            .expect("server read_tls");
                        server.process_new_packets().expect("server process");
                    }
                }
                Status::WantRecv => {
                    let mut buf = vec![0u8; OUT_BUF];
                    match server.write_tls(&mut buf.as_mut_slice()) {
                        Ok(0) => {}
                        Ok(n) => client.feed_incoming(&buf[..n]),
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                        Err(e) => panic!("server write_tls: {e}"),
                    }
                }
                Status::Connected | Status::Closed => return status,
            }
        }
        panic!("handshake did not finish")
    }

    #[cfg(not(feature = "public-roots"))]
    #[test]
    fn smoke_ca_handshake_and_appdata() {
        let mut client = ClientSession::new("host").expect("client");
        let mut server = ServerConnection::new(server_config()).expect("server conn");
        assert_eq!(pump(&mut client, &mut server), Status::Connected);

        client.write_plain(b"ping").expect("write_plain");
        let out = client.take_outgoing();
        assert!(!out.is_empty());
        server
            .read_tls(&mut out.as_slice())
            .expect("server app read");
        server.process_new_packets().expect("server app process");
        let mut plain = [0u8; 16];
        let n = server.reader().read(&mut plain).expect("server reader");
        assert_eq!(&plain[..n], b"ping");

        server.writer().write_all(b"pong").expect("server write");
        let mut buf = vec![0u8; OUT_BUF];
        let n = server
            .write_tls(&mut buf.as_mut_slice())
            .expect("server tls out");
        client.feed_incoming(&buf[..n]);
        assert_eq!(client.drive().expect("drive app"), Status::Connected);
        let n = client.read_plain(&mut plain);
        assert_eq!(&plain[..n], b"pong");
    }

    #[cfg(any(feature = "webpki-roots", feature = "public-session"))]
    #[test]
    fn xh_public_roots_reject_the_smoke_authority() {
        assert!(!webpki_roots::TLS_SERVER_ROOTS.is_empty());
        let mut client = ClientSession::with_public_roots("host").expect("client");
        let mut server = ServerConnection::new(server_config()).expect("server conn");
        for _ in 0..64 {
            match client.drive() {
                Err(_) | Ok(Status::Closed) => return,
                Ok(Status::Connected) => panic!("smoke authority was accepted"),
                Ok(Status::WantSend) => {
                    let out = client.take_outgoing();
                    if !out.is_empty() {
                        server
                            .read_tls(&mut out.as_slice())
                            .expect("server read_tls");
                        let _ = server.process_new_packets();
                    }
                }
                Ok(Status::WantRecv) => {
                    let mut buf = vec![0u8; OUT_BUF];
                    match server.write_tls(&mut buf.as_mut_slice()) {
                        Ok(0) => {}
                        Ok(n) => client.feed_incoming(&buf[..n]),
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                        Err(e) => panic!("server write_tls: {e}"),
                    }
                }
            }
        }
        panic!("smoke authority was not rejected");
    }

    #[cfg(feature = "public-roots")]
    #[test]
    fn public_roots_reject_the_smoke_authority() {
        assert!(!webpki_roots::TLS_SERVER_ROOTS.is_empty());
        let mut client = ClientSession::new("host").expect("client");
        let mut server = ServerConnection::new(server_config()).expect("server conn");
        for _ in 0..64 {
            match client.drive() {
                Err(_) | Ok(Status::Closed) => return,
                Ok(Status::Connected) => panic!("smoke authority was accepted"),
                Ok(Status::WantSend) => {
                    let out = client.take_outgoing();
                    if !out.is_empty() {
                        server
                            .read_tls(&mut out.as_slice())
                            .expect("server read_tls");
                        let _ = server.process_new_packets();
                    }
                }
                Ok(Status::WantRecv) => {
                    let mut buf = vec![0u8; OUT_BUF];
                    match server.write_tls(&mut buf.as_mut_slice()) {
                        Ok(0) => {}
                        Ok(n) => client.feed_incoming(&buf[..n]),
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                        Err(e) => panic!("server write_tls: {e}"),
                    }
                }
            }
        }
        panic!("smoke authority was not rejected");
    }

    #[cfg(all(feature = "webpki-roots", not(feature = "public-roots")))]
    #[test]
    fn roots_share_one_store_with_the_smoke_ca() {
        assert!(!webpki_roots::TLS_SERVER_ROOTS.is_empty());
        let first = ClientSession::new("host").expect("first session");
        let second = ClientSession::new("host").expect("second session");
        let _ = (first, second);
    }
}

#[cfg(all(test, feature = "public-session"))]
mod clock_tests {
    use super::{session_from, ClientSession, PublicTime, Status, OUT_BUF};
    use rustls::{pki_types::CertificateDer, ServerConfig, ServerConnection};

    /// 2026-12-11T12:00:00Z. The old public clock never moved past this instant.
    const FROZEN_UNIX: u64 = 1_796_990_400;
    /// `lerux-clock-server.pem` notAfter, 2036-08-12T00:00:00Z.
    const LEAF_NOT_AFTER: u64 = 2_102_112_000;

    #[derive(Debug)]
    struct At(u64);

    impl rustls::time_provider::TimeProvider for At {
        fn current_time(&self) -> Option<rustls::pki_types::UnixTime> {
            Some(rustls::pki_types::UnixTime::since_unix_epoch(
                core::time::Duration::from_secs(self.0),
            ))
        }
    }

    #[test]
    fn the_public_clock_moves_past_the_frozen_instant() {
        let first = super::clock::public_unix_now();
        assert!(first > FROZEN_UNIX);
        std::thread::sleep(std::time::Duration::from_secs(1));
        assert!(super::clock::public_unix_now() > first);
    }

    #[test]
    fn a_leaf_issued_after_the_frozen_instant_is_accepted() {
        let mut client = clock_client(None);
        let mut server = ServerConnection::new(clock_server()).expect("server");
        assert_eq!(finish(&mut client, &mut server), Ok(Status::Connected));
    }

    #[test]
    fn not_before_and_expiry_still_fail() {
        assert_ne!(handshake_at(FROZEN_UNIX), Ok(Status::Connected));
        assert_ne!(handshake_at(LEAF_NOT_AFTER + 1), Ok(Status::Connected));
    }

    fn handshake_at(unix: u64) -> Result<Status, ()> {
        let mut client = clock_client(Some(unix));
        let mut server = ServerConnection::new(clock_server()).expect("server");
        finish(&mut client, &mut server)
    }

    fn clock_client(unix: Option<u64>) -> ClientSession {
        let time: std::sync::Arc<dyn rustls::time_provider::TimeProvider> = match unix {
            Some(secs) => std::sync::Arc::new(At(secs)),
            None => std::sync::Arc::new(PublicTime),
        };
        let config = clock_config(time);
        session_from(config, "clock.lerux").expect("session")
    }

    fn clock_config(
        time: std::sync::Arc<dyn rustls::time_provider::TimeProvider>,
    ) -> std::sync::Arc<rustls::ClientConfig> {
        let provider = rustls::crypto::ring::default_provider();
        let mut roots = rustls::RootCertStore::empty();
        roots.add(clock_ca()).expect("trust");
        let builder =
            rustls::ClientConfig::builder_with_details(std::sync::Arc::new(provider), time);
        let builder = builder
            .with_safe_default_protocol_versions()
            .expect("versions");
        std::sync::Arc::new(builder.with_root_certificates(roots).with_no_client_auth())
    }

    fn clock_ca() -> CertificateDer<'static> {
        let pem = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/fixtures/lerux-clock-ca.pem"
        ));
        let mut reader = &pem[..];
        rustls_pemfile::certs(&mut reader)
            .next()
            .expect("ca")
            .expect("ca der")
    }

    fn clock_server() -> std::sync::Arc<ServerConfig> {
        let cert_pem = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/fixtures/lerux-clock-server.pem"
        ));
        let key_pem = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/fixtures/lerux-clock-server.key"
        ));
        let mut cert_reader = &cert_pem[..];
        let certs: std::vec::Vec<CertificateDer<'static>> = rustls_pemfile::certs(&mut cert_reader)
            .map(|cert| cert.expect("cert"))
            .collect();
        let mut key_reader = &key_pem[..];
        let key = rustls_pemfile::private_key(&mut key_reader)
            .expect("key parse")
            .expect("key");
        std::sync::Arc::new(
            ServerConfig::builder_with_provider(rustls::crypto::ring::default_provider().into())
                .with_safe_default_protocol_versions()
                .expect("versions")
                .with_no_client_auth()
                .with_single_cert(certs, key)
                .expect("server config"),
        )
    }

    fn finish(client: &mut ClientSession, server: &mut ServerConnection) -> Result<Status, ()> {
        for _ in 0..32 {
            match client.drive() {
                Err(_) => return Err(()),
                Ok(Status::WantSend) => send_to_server(client, server)?,
                Ok(Status::WantRecv) => read_from_server(client, server)?,
                Ok(status @ (Status::Connected | Status::Closed)) => return Ok(status),
            }
        }
        Err(())
    }

    fn send_to_server(client: &mut ClientSession, server: &mut ServerConnection) -> Result<(), ()> {
        let out = client.take_outgoing();
        if out.is_empty() {
            return Ok(());
        }
        server.read_tls(&mut out.as_slice()).map_err(|_| ())?;
        server.process_new_packets().map_err(|_| ())?;
        Ok(())
    }

    fn read_from_server(
        client: &mut ClientSession,
        server: &mut ServerConnection,
    ) -> Result<(), ()> {
        let mut buf = std::vec![0u8; OUT_BUF];
        match server.write_tls(&mut buf.as_mut_slice()) {
            Ok(0) => Ok(()),
            Ok(n) => {
                client.feed_incoming(&buf[..n]);
                Ok(())
            }
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => Ok(()),
            Err(_) => Err(()),
        }
    }
}
