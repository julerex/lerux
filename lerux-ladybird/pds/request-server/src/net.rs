//! Dynamic Host Configuration Protocol, one Transmission Control Protocol
//! socket, and one Transport Layer Security GET.
//!
//! The worker owns the stack. [`fetch`] does not run on the root cothread.
//! [`install`] runs on the root and initialises the transmit free queue once.

extern crate alloc;

use core::{cell::UnsafeCell, mem::MaybeUninit};

use alloc::{boxed::Box, string::String, vec::Vec};

use sel4_microkit::{Channel, ChannelSet};

use smoltcp::{
    iface::{Config, Interface, SocketHandle, SocketSet, SocketStorage},
    socket::{
        dhcpv4::{self, Event},
        dns::{self, GetQueryResultError},
        tcp::{self, SocketBuffer},
    },
    time::{Duration, Instant},
    wire::{
        DnsQueryType, EthernetAddress, HardwareAddress, IpAddress, IpCidr, IpEndpoint,
        IpListenEndpoint, Ipv4Address,
    },
};
#[cfg(feature = "board-pc_z97_d3h_i217")]
use smoltcp::{
    phy::ChecksumCapabilities,
    socket::icmp,
    wire::{Icmpv4Packet, Icmpv4Repr},
};

use lerux_cothread::microkit_cothread_recv_ntfn;
use lerux_ladybird_http::{
    classify_redirect, response_body, CookieJar, RedirectClass, ResponseBody, BODY_CAP,
    RESPONSE_SLACK, TLS_NAME,
};

use lerux_posix::{Errno, SockFd, Sockets, Tcp};
use lerux_sddf::{
    net_buffers_init, net_client_config_t, net_connection_resource_t, net_queue_handle_t,
    net_queue_init,
};
use lerux_tls::{ClientSession, Status};

use crate::net_device::NetDevice;

const SPINS_PER_VIRTUAL_MS: u32 = 30_000;
const LIMIT_MS: u64 = 30_000;
const LOCAL_PORT: u16 = 49152;
const GATEWAY: Ipv4Address = Ipv4Address::new(10, 0, 2, 2);
#[cfg(not(feature = "board-pc_z97_d3h_i217"))]
const DNS_SERVER: Ipv4Address = Ipv4Address::new(10, 0, 2, 3);
const STEPS: usize = 48;
#[cfg(feature = "board-pc_z97_d3h_i217")]
const PING_INTERVAL_MS: u64 = 2_000;
#[cfg(feature = "board-pc_z97_d3h_i217")]
const ECHO_IDENT: u16 = 0x4c58;
#[cfg(feature = "board-pc_z97_d3h_i217")]
const ECHO_DATA: [u8; 2] = [0x4c, 0x58];

struct Map {
    rx: net_queue_handle_t,
    tx: net_queue_handle_t,
    rx_data: *mut u8,
    tx_data: *mut u8,
    rx_ch: usize,
    tx_ch: usize,
    mac: [u8; 6],
}

struct MapCell(UnsafeCell<MaybeUninit<Map>>);

// SAFETY: init writes this cell before the worker starts. The worker is the only reader.
unsafe impl Sync for MapCell {}

static MAP: MapCell = MapCell(UnsafeCell::new(MaybeUninit::uninit()));

struct SocksCell(UnsafeCell<*mut Sockets<Stack>>);

// SAFETY: the worker creates the sockets once and is the only caller afterwards.
unsafe impl Sync for SocksCell {}

static SOCKS: SocksCell = SocksCell(UnsafeCell::new(core::ptr::null_mut()));

pub fn install(net: &net_client_config_t) {
    let rx = queue_from(&net.rx);
    let tx = queue_from(&net.tx);
    // SAFETY: this client produces the transmit free queue once, with base 0.
    unsafe { net_buffers_init(&tx, 0) };
    // SAFETY: init is the only writer, and it runs before the worker.
    unsafe {
        (*MAP.0.get()).write(Map {
            rx,
            tx,
            rx_data: net.rx_data.vaddr,
            tx_data: net.tx_data.vaddr,
            rx_ch: usize::from(net.rx.id),
            tx_ch: usize::from(net.tx.id),
            mac: net.mac_addr.addr,
        });
    }
}

pub fn on_notify(channels: ChannelSet) {
    let map = map();
    if channels.contains(Channel::new(map.rx_ch)) {
        microkit_cothread_recv_ntfn(map.rx_ch);
    }
    if channels.contains(Channel::new(map.tx_ch)) {
        microkit_cothread_recv_ntfn(map.tx_ch);
    }
}

/// Connect to `10.0.2.2` on `port` and copy one response body into `out`.
///
/// `sockets` and the handshake stay in their own frames. Inlining them into
/// this function puts the curve25519 window and the rustls client hello on
/// the same 0x4000 worker stack.
/// A finished exchange. A redirect is one hop the caller may take.
pub enum Fetched {
    Body(usize),
    Redirect { status: u16, url: String },
}

#[inline(never)]
pub fn fetch(
    request: &[u8],
    port: u16,
    out: &mut [u8],
    current: &str,
    jar: &mut CookieJar,
) -> Result<Fetched, ()> {
    let sockets = sockets()?;
    let fd = sockets.socket().map_err(|_| ())?;
    let result = exchange(sockets, fd, request, port, out, current, jar);
    let _ = sockets.close(fd);
    result
}

#[inline(never)]
fn exchange(
    sockets: &mut Sockets<Stack>,
    fd: SockFd,
    request: &[u8],
    port: u16,
    out: &mut [u8],
    current: &str,
    jar: &mut CookieJar,
) -> Result<Fetched, ()> {
    let host = String::from(
        lerux_ladybird_http::Load::parse(current)
            .map_err(|_| ())?
            .host(),
    );
    let addr = sockets.with_pipe(|stack| stack.resolve(&host))?;
    sockets.connect(fd, addr, port).map_err(|_| ())?;
    http_exchange(sockets, fd, request, out, current, &host, jar)
}

fn map() -> &'static Map {
    // SAFETY: `install` wrote this cell before the worker was spawned.
    unsafe { (*MAP.0.get()).assume_init_ref() }
}

#[inline(never)]
fn sockets() -> Result<&'static mut Sockets<Stack>, ()> {
    // SAFETY: the worker is the only caller, and it does not overlap itself.
    let slot = unsafe { &mut *SOCKS.0.get() };
    if !slot.is_null() {
        return Ok(unsafe { &mut **slot });
    }
    let mut stack = Stack::new();
    if !stack.bring_up() {
        return Err(());
    }
    let sockets = Box::leak(Box::new(Sockets::new(stack)));
    *slot = sockets;
    Ok(sockets)
}

fn queue_from(conn: &net_connection_resource_t) -> net_queue_handle_t {
    let mut handle = net_queue_handle_t {
        free: core::ptr::null_mut(),
        active: core::ptr::null_mut(),
        capacity: 0,
    };
    // SAFETY: the template maps these queues into this protection domain.
    unsafe {
        net_queue_init(
            &mut handle,
            conn.free_queue.vaddr.cast(),
            conn.active_queue.vaddr.cast(),
            u32::from(conn.num_buffers),
        );
    }
    handle
}

fn copy_queue(queue: &net_queue_handle_t) -> net_queue_handle_t {
    net_queue_handle_t {
        free: queue.free,
        active: queue.active,
        capacity: queue.capacity,
    }
}

struct Stack {
    device: NetDevice,
    iface: Interface,
    sockets: SocketSet<'static>,
    dhcp: SocketHandle,
    tcp: SocketHandle,
    dns: SocketHandle,
    #[cfg(feature = "board-pc_z97_d3h_i217")]
    icmp: SocketHandle,
    resolved: Option<[u8; 4]>,
    ms: u64,
    op_start: u64,
    local_port: u16,
    local_ip: Ipv4Address,
    connecting: bool,
}

impl Stack {
    fn new() -> Self {
        let map = map();
        let mut device = device_from(map);
        let iface = Interface::new(
            Config::new(HardwareAddress::Ethernet(EthernetAddress(map.mac))),
            &mut device,
            Instant::from_millis(0),
        );
        let (sockets, dhcp, tcp, dns, icmp) = socket_set();
        #[cfg(not(feature = "board-pc_z97_d3h_i217"))]
        let _ = icmp;
        Self {
            device,
            iface,
            sockets,
            dhcp,
            tcp,
            dns,
            #[cfg(feature = "board-pc_z97_d3h_i217")]
            icmp,
            resolved: None,
            ms: 0,
            op_start: 0,
            local_port: LOCAL_PORT,
            local_ip: Ipv4Address::UNSPECIFIED,
            connecting: false,
        }
    }

    fn bring_up(&mut self) -> bool {
        let start = self.ms;
        loop {
            self.poll_iface();
            match self.take_dhcp() {
                Ok(true) => return true,
                Ok(false) => {}
                Err(()) => return false,
            }
            if self.ms.saturating_sub(start) >= LIMIT_MS {
                return false;
            }
            self.advance();
        }
    }

    fn poll_iface(&mut self) {
        let _ = self
            .iface
            .poll(instant(self.ms), &mut self.device, &mut self.sockets);
    }

    fn advance(&mut self) {
        for _ in 0..SPINS_PER_VIRTUAL_MS {
            core::hint::spin_loop();
        }
        self.ms += 1;
    }

    fn take_dhcp(&mut self) -> Result<bool, ()> {
        let Some((address, prefix, router, dns)) = self.dhcp_offer() else {
            return Ok(false);
        };
        self.apply_offer(address, prefix, router, dns)
    }

    fn dhcp_offer(&mut self) -> Option<(Ipv4Address, u8, Ipv4Address, Option<Ipv4Address>)> {
        let dhcp = self.sockets.get_mut::<dhcpv4::Socket>(self.dhcp);
        match dhcp.poll() {
            Some(Event::Configured(cfg)) => Some((
                cfg.address.address(),
                cfg.address.prefix_len(),
                cfg.router.unwrap_or(GATEWAY),
                cfg.dns_servers.first().copied(),
            )),
            Some(Event::Deconfigured) | None => None,
        }
    }

    fn apply_offer(
        &mut self,
        address: Ipv4Address,
        prefix: u8,
        router: Ipv4Address,
        dns: Option<Ipv4Address>,
    ) -> Result<bool, ()> {
        let mut stored = false;
        self.iface.update_ip_addrs(|addrs| {
            addrs.clear();
            stored = addrs
                .push(IpCidr::new(IpAddress::Ipv4(address), prefix))
                .is_ok();
        });
        if !stored {
            return Err(());
        }
        self.iface.routes_mut().remove_default_ipv4_route();
        self.iface
            .routes_mut()
            .add_default_ipv4_route(router)
            .map_err(|_| ())?;
        self.local_ip = address;
        if let Some(server) = dns {
            self.sockets
                .get_mut::<dns::Socket>(self.dns)
                .update_servers(&[IpAddress::Ipv4(server)]);
        }
        Ok(true)
    }

    fn within_budget(&self) -> bool {
        self.ms.saturating_sub(self.op_start) < LIMIT_MS
    }

    /// Ask `10.0.2.3` for one A record. `host` is cached after the first answer.
    fn resolve(&mut self, host: &str) -> Result<[u8; 4], ()> {
        if host == TLS_NAME
            && let Some(addr) = self.resolved
        {
            return Ok(addr);
        }
        let query = self.start_dns(host)?;
        let start = self.ms;
        loop {
            self.poll_iface();
            match self.dns_result(query) {
                DnsPoll::Wait => {}
                DnsPoll::Addr(addr) => {
                    if host == TLS_NAME {
                        self.resolved = Some(addr);
                    }
                    return Ok(addr);
                }
                DnsPoll::Fail => return Err(()),
            }
            if self.ms.saturating_sub(start) >= LIMIT_MS {
                self.cancel_dns(query);
                return Err(());
            }
            self.advance();
        }
    }

    #[cfg(feature = "board-pc_z97_d3h_i217")]
    fn echo(&mut self, dest: [u8; 4]) -> bool {
        let start = self.ms;
        let dest = Ipv4Address::new(dest[0], dest[1], dest[2], dest[3]);
        drain_icmp(self.sockets.get_mut::<icmp::Socket>(self.icmp));
        let mut last_send = None;
        let mut seq_no = 0u16;
        loop {
            self.poll_iface();
            let now = self.ms;
            let replied = {
                let socket = self.sockets.get_mut::<icmp::Socket>(self.icmp);
                if echo_answered(socket, dest, seq_no) {
                    true
                } else {
                    let due = last_send
                        .is_none_or(|sent: u64| now.saturating_sub(sent) >= PING_INTERVAL_MS);
                    if due && socket.can_send() {
                        send_echo(socket, dest, seq_no);
                        last_send = Some(now);
                        seq_no = seq_no.wrapping_add(1);
                    }
                    false
                }
            };
            if replied {
                return true;
            }
            if now.saturating_sub(start) >= LIMIT_MS {
                return false;
            }
            self.advance();
        }
    }

    fn start_dns(&mut self, host: &str) -> Result<dns::QueryHandle, ()> {
        let handle = self.dns;
        let iface = &mut self.iface;
        let sockets = &mut self.sockets;
        sockets
            .get_mut::<dns::Socket>(handle)
            .start_query(iface.context(), host, DnsQueryType::A)
            .map_err(|_| ())
    }

    fn cancel_dns(&mut self, query: dns::QueryHandle) {
        self.sockets
            .get_mut::<dns::Socket>(self.dns)
            .cancel_query(query);
    }

    fn dns_result(&mut self, query: dns::QueryHandle) -> DnsPoll {
        match self
            .sockets
            .get_mut::<dns::Socket>(self.dns)
            .get_query_result(query)
        {
            Ok(addrs) => first_ipv4(&addrs),
            Err(GetQueryResultError::Pending) => DnsPoll::Wait,
            Err(GetQueryResultError::Failed) => DnsPoll::Fail,
        }
    }
}

enum DnsPoll {
    Wait,
    Addr([u8; 4]),
    Fail,
}

fn first_ipv4(addrs: &[IpAddress]) -> DnsPoll {
    let Some(addr) = addrs.first() else {
        return DnsPoll::Fail;
    };
    let IpAddress::Ipv4(v4) = *addr;
    DnsPoll::Addr(v4.octets())
}

fn device_from(map: &Map) -> NetDevice {
    NetDevice::new(
        copy_queue(&map.rx),
        copy_queue(&map.tx),
        map.rx_data,
        map.tx_data,
        Channel::new(map.rx_ch),
        Channel::new(map.tx_ch),
    )
}

fn socket_set() -> (
    SocketSet<'static>,
    SocketHandle,
    SocketHandle,
    SocketHandle,
    SocketHandle,
) {
    let storage: &'static mut [SocketStorage<'static>] =
        Box::leak(Box::new([SocketStorage::EMPTY; 5]));
    let mut sockets = SocketSet::new(storage);
    let mut dhcp = dhcpv4::Socket::new();
    dhcp.set_retry_config(dhcp_retry());
    let dhcp = sockets.add(dhcp);
    let rx: &'static mut [u8] = Box::leak(Box::new([0u8; 16_384]));
    let tx: &'static mut [u8] = Box::leak(Box::new([0u8; 16_384]));
    let tcp = sockets.add(tcp::Socket::new(
        SocketBuffer::new(rx),
        SocketBuffer::new(tx),
    ));
    let queries: &'static mut [Option<dns::DnsQuery>] = Box::leak(Box::new([None]));
    #[cfg(not(feature = "board-pc_z97_d3h_i217"))]
    let dns_server = IpAddress::Ipv4(DNS_SERVER);
    // The desk waits for the lease. QEMU's `10.0.2.3` is not a resolver there.
    #[cfg(feature = "board-pc_z97_d3h_i217")]
    let dns_server = IpAddress::Ipv4(Ipv4Address::UNSPECIFIED);
    let dns = sockets.add(dns::Socket::new(&[dns_server], queries));
    #[cfg(feature = "board-pc_z97_d3h_i217")]
    let icmp = sockets.add(icmp_socket());
    #[cfg(not(feature = "board-pc_z97_d3h_i217"))]
    let icmp = dhcp;
    (sockets, dhcp, tcp, dns, icmp)
}

#[cfg(feature = "board-pc_z97_d3h_i217")]
fn icmp_socket() -> icmp::Socket<'static> {
    let mut socket = icmp::Socket::new(packet_buffer(), packet_buffer());
    socket
        .bind(icmp::Endpoint::Ident(ECHO_IDENT))
        .expect("echo ident binds");
    socket
}

#[cfg(feature = "board-pc_z97_d3h_i217")]
fn packet_buffer() -> icmp::PacketBuffer<'static> {
    let meta: &'static mut [icmp::PacketMetadata] =
        Box::leak(Box::new([icmp::PacketMetadata::EMPTY; 4]));
    let payload: &'static mut [u8] = Box::leak(Box::new([0u8; 512]));
    icmp::PacketBuffer::new(meta, payload)
}

impl Tcp for Stack {
    fn start(&mut self) {
        self.op_start = self.ms;
    }

    fn poll(&mut self) -> bool {
        if !self.within_budget() {
            return false;
        }
        self.advance();
        self.poll_iface();
        self.within_budget()
    }

    fn connect(&mut self, addr: [u8; 4], port: u16) -> Result<(), Errno> {
        let remote = IpEndpoint::new(
            IpAddress::Ipv4(Ipv4Address::new(addr[0], addr[1], addr[2], addr[3])),
            port,
        );
        let local = IpListenEndpoint {
            addr: Some(IpAddress::Ipv4(self.local_ip)),
            port: self.local_port,
        };
        self.local_port = self.local_port.saturating_add(1);
        let handle = self.tcp;
        {
            let iface = &mut self.iface;
            let sockets = &mut self.sockets;
            sockets
                .get_mut::<tcp::Socket>(handle)
                .connect(iface.context(), remote, local)
                .map_err(|_| Errno(Errno::ECONNREFUSED))?;
        }
        self.connecting = true;
        Ok(())
    }

    fn ready(&self) -> bool {
        self.sockets.get::<tcp::Socket>(self.tcp).may_send()
    }

    fn failed(&self) -> bool {
        let closed = self.sockets.get::<tcp::Socket>(self.tcp).state() == tcp::State::Closed;
        self.connecting && closed
    }

    fn send(&mut self, data: &[u8]) -> Result<usize, Errno> {
        let tcp = self.sockets.get_mut::<tcp::Socket>(self.tcp);
        if !tcp.may_send() {
            return Err(Errno(Errno::EAGAIN));
        }
        tcp.send_slice(data).map_err(|_| Errno(Errno::EPIPE))
    }

    fn recv(&mut self, buf: &mut [u8]) -> Result<usize, Errno> {
        let tcp = self.sockets.get_mut::<tcp::Socket>(self.tcp);
        if tcp.can_recv() {
            return tcp.recv_slice(buf).map_err(|_| Errno(Errno::EPIPE));
        }
        if tcp.may_recv() {
            return Err(Errno(Errno::EAGAIN));
        }
        Ok(0)
    }

    fn finish(&mut self) {
        let tcp = self.sockets.get_mut::<tcp::Socket>(self.tcp);
        if tcp.is_open() {
            tcp.abort();
        }
        self.connecting = false;
        self.poll_iface();
    }
}

fn dhcp_retry() -> dhcpv4::RetryConfig {
    let mut retry = dhcpv4::RetryConfig::default();
    retry.discover_timeout = Duration::from_secs(2);
    retry.initial_request_timeout = Duration::from_secs(2);
    retry.request_retries = 5;
    retry.min_renew_timeout = Duration::from_secs(60);
    retry.max_renew_timeout = Duration::from_secs(120);
    retry
}

/// One secure session. The desk shares the public Mozilla store so `xh` and
/// Ladybird do not each parse those roots into the 1 MiB heap.
#[cfg(feature = "board-pc_z97_d3h_i217")]
fn open_session(name: &str) -> Result<ClientSession, ()> {
    ClientSession::with_public_roots(name).map_err(|_| ())
}

#[cfg(not(feature = "board-pc_z97_d3h_i217"))]
fn open_session(name: &str) -> Result<ClientSession, ()> {
    ClientSession::new(name).map_err(|_| ())
}

fn instant(ms: u64) -> Instant {
    Instant::from_millis(i64::try_from(ms).unwrap_or(i64::MAX))
}

#[inline(never)]
fn http_exchange(
    sockets: &mut Sockets<Stack>,
    fd: SockFd,
    request: &[u8],
    out: &mut [u8],
    current: &str,
    tls_name: &str,
    jar: &mut CookieJar,
) -> Result<Fetched, ()> {
    let mut session = Box::new(open_session(tls_name)?);
    let mut raw = Vec::new();
    let mut requested = false;
    for _ in 0..STEPS {
        if let Some(done) = take_exchange(&raw, out, current, jar)? {
            return Ok(done);
        }
        step(&mut session, sockets, fd, request, &mut raw, &mut requested)?;
    }
    take_exchange(&raw, out, current, jar)?.ok_or(())
}

fn take_exchange(
    raw: &[u8],
    out: &mut [u8],
    current: &str,
    jar: &mut CookieJar,
) -> Result<Option<Fetched>, ()> {
    match response_body(raw, out.len()) {
        ResponseBody::Pending => Ok(None),
        ResponseBody::Ready(body) => {
            jar.observe(raw);
            out[..body.len()].copy_from_slice(body);
            Ok(Some(Fetched::Body(body.len())))
        }
        ResponseBody::Error => match classify_redirect(current, raw) {
            RedirectClass::Follow { status, url } => {
                jar.observe(raw);
                Ok(Some(Fetched::Redirect { status, url }))
            }
            RedirectClass::NotRedirect | RedirectClass::Reject => Err(()),
        },
    }
}

fn step(
    session: &mut ClientSession,
    sockets: &mut Sockets<Stack>,
    fd: SockFd,
    request: &[u8],
    raw: &mut Vec<u8>,
    requested: &mut bool,
) -> Result<(), ()> {
    match session.drive().map_err(|_| ())? {
        Status::WantSend => send_pending(session, sockets, fd),
        Status::WantRecv => feed(session, sockets, fd),
        Status::Connected => on_connected(session, sockets, fd, request, raw, requested),
        Status::Closed => Err(()),
    }
}

fn on_connected(
    session: &mut ClientSession,
    sockets: &mut Sockets<Stack>,
    fd: SockFd,
    request: &[u8],
    raw: &mut Vec<u8>,
    requested: &mut bool,
) -> Result<(), ()> {
    let mut plain = [0u8; 256];
    let n = session.read_plain(&mut plain);
    if n > 0 {
        return push_plain(raw, &plain[..n]);
    }
    if !*requested {
        session.write_plain(request).map_err(|_| ())?;
        *requested = true;
    }
    if session.has_outgoing() {
        return send_pending(session, sockets, fd);
    }
    feed(session, sockets, fd)
}

fn send_pending(
    session: &mut ClientSession,
    sockets: &mut Sockets<Stack>,
    fd: SockFd,
) -> Result<(), ()> {
    let pending = session.take_outgoing();
    sockets.send(fd, &pending).map_err(|_| ())?;
    Ok(())
}

fn feed(session: &mut ClientSession, sockets: &mut Sockets<Stack>, fd: SockFd) -> Result<(), ()> {
    let mut buf = [0u8; 512];
    let n = sockets.recv(fd, &mut buf).map_err(|_| ())?;
    if n == 0 {
        return Err(());
    }
    session.feed_incoming(&buf[..n]);
    Ok(())
}

/// One `xh` line from the Z97 shell.
///
/// The session is the same Mozilla store Ladybird uses on this board, with the
/// public clock. The smoke certificate authority is not installed. A name,
/// including `host`, is resolved. A dotted address is used as written.
///
/// # Errors
///
/// Returns the step that did not finish.
#[cfg(feature = "board-pc_z97_d3h_i217")]
#[inline(never)]
pub fn exchange_xh(ask: &lerux_xh::XhAsk, out: &mut [u8]) -> Result<usize, lerux_xh::DeskErr> {
    let sockets = sockets().map_err(|()| lerux_xh::DeskErr::Dhcp)?;
    let name = core::str::from_utf8(ask.name()).map_err(|_| lerux_xh::DeskErr::Page)?;
    let addr = match ask.literal() {
        Some(addr) => addr,
        None => sockets
            .with_pipe(|stack| stack.resolve(name))
            .map_err(|()| lerux_xh::DeskErr::Dns)?,
    };
    let fd = sockets.socket().map_err(|_| lerux_xh::DeskErr::Connect)?;
    let result = if ask.tls() {
        tls_xh(sockets, fd, addr, ask.port(), name, ask.request(), out)
    } else {
        plain_xh(sockets, fd, addr, ask.port(), ask.request(), out)
    };
    let _ = sockets.close(fd);
    result
}

/// One `ping` from the Z97 shell. A name is resolved, then that address is pinged.
///
/// # Errors
///
/// Returns the step that did not finish.
#[cfg(feature = "board-pc_z97_d3h_i217")]
#[inline(never)]
pub fn ping_desk(ask: &lerux_xh::PingAsk) -> Result<[u8; 4], lerux_xh::DeskErr> {
    let sockets = sockets().map_err(|()| lerux_xh::DeskErr::Dhcp)?;
    let addr = if let Some(addr) = ask.literal() {
        addr
    } else {
        let name = core::str::from_utf8(ask.name()).map_err(|_| lerux_xh::DeskErr::Dns)?;
        sockets
            .with_pipe(|stack| stack.resolve(name))
            .map_err(|()| lerux_xh::DeskErr::Dns)?
    };
    if sockets.with_pipe(|stack| stack.echo(addr)) {
        Ok(addr)
    } else {
        Err(lerux_xh::DeskErr::Reply)
    }
}

#[cfg(feature = "board-pc_z97_d3h_i217")]
fn send_echo(socket: &mut icmp::Socket<'_>, dest: Ipv4Address, seq_no: u16) {
    let repr = Icmpv4Repr::EchoRequest {
        ident: ECHO_IDENT,
        seq_no,
        data: &ECHO_DATA,
    };
    let mut bytes = [0u8; 16];
    let len = repr.buffer_len();
    assert!(len <= bytes.len(), "echo queued");
    {
        let mut packet = Icmpv4Packet::new_unchecked(&mut bytes[..len]);
        repr.emit(&mut packet, &ChecksumCapabilities::default());
    }
    socket
        .send_slice(&bytes[..len], IpAddress::Ipv4(dest))
        .expect("echo queued");
}

/// Drop packets left from an earlier ping. The socket keeps four of them.
#[cfg(feature = "board-pc_z97_d3h_i217")]
fn drain_icmp(socket: &mut icmp::Socket<'_>) {
    while socket.can_recv() {
        let _ = socket.recv();
    }
}

/// True when `dest` answered one of the echoes already sent.
///
/// `sent` is the next sequence number, so a reply is current when its sequence
/// is below that count. A packet from another host, an echo request, or a
/// sequence this ping has not sent is discarded.
#[cfg(feature = "board-pc_z97_d3h_i217")]
fn echo_answered(socket: &mut icmp::Socket<'_>, dest: Ipv4Address, sent: u16) -> bool {
    let mut matched = false;
    while socket.can_recv() {
        let mut bytes = [0u8; 512];
        let Ok((n, src)) = socket.recv_slice(&mut bytes) else {
            break;
        };
        if echo_reply_matches(&bytes[..n], src, dest, sent) {
            matched = true;
        }
    }
    matched
}

#[cfg(feature = "board-pc_z97_d3h_i217")]
fn echo_reply_matches(bytes: &[u8], src: IpAddress, dest: Ipv4Address, sent: u16) -> bool {
    if sent == 0 || src != IpAddress::Ipv4(dest) {
        return false;
    }
    let Ok(packet) = Icmpv4Packet::new_checked(bytes) else {
        return false;
    };
    let Ok(repr) = Icmpv4Repr::parse(&packet, &ChecksumCapabilities::default()) else {
        return false;
    };
    matches!(
        repr,
        Icmpv4Repr::EchoReply {
            ident: ECHO_IDENT,
            seq_no,
            ..
        } if seq_no < sent
    )
}

#[cfg(feature = "board-pc_z97_d3h_i217")]
fn desk_sock(err: Errno, otherwise: lerux_xh::DeskErr) -> lerux_xh::DeskErr {
    if err.0 == Errno::ETIMEDOUT {
        lerux_xh::DeskErr::Timeout
    } else {
        otherwise
    }
}

#[cfg(feature = "board-pc_z97_d3h_i217")]
#[inline(never)]
fn tls_xh(
    sockets: &mut Sockets<Stack>,
    fd: SockFd,
    addr: [u8; 4],
    port: u16,
    name: &str,
    request: &[u8],
    out: &mut [u8],
) -> Result<usize, lerux_xh::DeskErr> {
    sockets
        .connect(fd, addr, port)
        .map_err(|err| desk_sock(err, lerux_xh::DeskErr::Connect))?;
    let mut session = Box::new(open_session(name).map_err(|()| lerux_xh::DeskErr::Session)?);
    let mut raw = Vec::new();
    let mut requested = false;
    for _ in 0..4096 {
        if let Some(n) = take_xh(&raw, out)? {
            return Ok(n);
        }
        if let Err(err) = desk_step(&mut session, sockets, fd, request, &mut raw, &mut requested) {
            if let Some(n) = take_xh(&raw, out)? {
                return Ok(n);
            }
            return Err(err);
        }
    }
    take_xh(&raw, out)?.ok_or(lerux_xh::DeskErr::Timeout)
}

#[cfg(feature = "board-pc_z97_d3h_i217")]
fn desk_step(
    session: &mut ClientSession,
    sockets: &mut Sockets<Stack>,
    fd: SockFd,
    request: &[u8],
    raw: &mut Vec<u8>,
    requested: &mut bool,
) -> Result<(), lerux_xh::DeskErr> {
    match session.drive().map_err(|_| lerux_xh::DeskErr::Rustls)? {
        Status::WantSend => desk_send(session, sockets, fd),
        Status::WantRecv => desk_feed(session, sockets, fd),
        Status::Connected => desk_connected(session, sockets, fd, request, raw, requested),
        Status::Closed => Err(lerux_xh::DeskErr::Closed),
    }
}

#[cfg(feature = "board-pc_z97_d3h_i217")]
fn desk_connected(
    session: &mut ClientSession,
    sockets: &mut Sockets<Stack>,
    fd: SockFd,
    request: &[u8],
    raw: &mut Vec<u8>,
    requested: &mut bool,
) -> Result<(), lerux_xh::DeskErr> {
    let mut plain = [0u8; 256];
    let n = session.read_plain(&mut plain);
    if n > 0 {
        return push_xh(raw, &plain[..n]);
    }
    if !*requested {
        session
            .write_plain(request)
            .map_err(|_| lerux_xh::DeskErr::Rustls)?;
        *requested = true;
    }
    if session.has_outgoing() {
        return desk_send(session, sockets, fd);
    }
    desk_feed(session, sockets, fd)
}

#[cfg(feature = "board-pc_z97_d3h_i217")]
fn desk_send(
    session: &mut ClientSession,
    sockets: &mut Sockets<Stack>,
    fd: SockFd,
) -> Result<(), lerux_xh::DeskErr> {
    let pending = session.take_outgoing();
    sockets
        .send(fd, &pending)
        .map_err(|err| desk_sock(err, lerux_xh::DeskErr::Io))?;
    Ok(())
}

#[cfg(feature = "board-pc_z97_d3h_i217")]
fn desk_feed(
    session: &mut ClientSession,
    sockets: &mut Sockets<Stack>,
    fd: SockFd,
) -> Result<(), lerux_xh::DeskErr> {
    let mut buf = [0u8; 512];
    let n = sockets
        .recv(fd, &mut buf)
        .map_err(|err| desk_sock(err, lerux_xh::DeskErr::Io))?;
    if n == 0 {
        return Err(lerux_xh::DeskErr::Peer);
    }
    session.feed_incoming(&buf[..n]);
    Ok(())
}

#[cfg(feature = "board-pc_z97_d3h_i217")]
fn plain_xh(
    sockets: &mut Sockets<Stack>,
    fd: SockFd,
    addr: [u8; 4],
    port: u16,
    request: &[u8],
    out: &mut [u8],
) -> Result<usize, lerux_xh::DeskErr> {
    sockets
        .connect(fd, addr, port)
        .map_err(|err| desk_sock(err, lerux_xh::DeskErr::Connect))?;
    sockets
        .send(fd, request)
        .map_err(|err| desk_sock(err, lerux_xh::DeskErr::Connect))?;
    let mut raw = Vec::new();
    let mut buf = [0u8; 512];
    loop {
        if let Some(n) = take_xh(&raw, out)? {
            return Ok(n);
        }
        let n = sockets
            .recv(fd, &mut buf)
            .map_err(|err| desk_sock(err, lerux_xh::DeskErr::Http))?;
        if n == 0 {
            return take_xh(&raw, out)?.ok_or(lerux_xh::DeskErr::Http);
        }
        push_xh(&mut raw, &buf[..n])?;
    }
}

#[cfg(feature = "board-pc_z97_d3h_i217")]
fn take_xh(raw: &[u8], out: &mut [u8]) -> Result<Option<usize>, lerux_xh::DeskErr> {
    match lerux_xh::response_body(raw, out) {
        Ok(n) => Ok(Some(n)),
        Err(lerux_xh::BodyWait::Partial) => Ok(None),
        Err(lerux_xh::BodyWait::TooLarge) => Err(lerux_xh::DeskErr::Body),
        Err(lerux_xh::BodyWait::Bad) => Err(lerux_xh::DeskErr::Http),
    }
}

#[cfg(feature = "board-pc_z97_d3h_i217")]
fn push_xh(raw: &mut Vec<u8>, bytes: &[u8]) -> Result<(), lerux_xh::DeskErr> {
    let cap = lerux_xh::BODY_CAP.saturating_add(4096);
    let next = raw
        .len()
        .checked_add(bytes.len())
        .ok_or(lerux_xh::DeskErr::Body)?;
    if next > cap {
        return Err(lerux_xh::DeskErr::Body);
    }
    raw.extend_from_slice(bytes);
    Ok(())
}

fn push_plain(raw: &mut Vec<u8>, plain: &[u8]) -> Result<(), ()> {
    let cap = BODY_CAP.saturating_add(RESPONSE_SLACK);
    let next = raw.len().checked_add(plain.len()).ok_or(())?;
    if next > cap {
        return Err(());
    }
    raw.extend_from_slice(plain);
    Ok(())
}
