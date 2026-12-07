//! A box's network (#324 wave 5a, #355): pasta's arguments for each mode (finding 89), the isolated
//! mode carrying its allow list (S5), and the protected ports: host ports no connected box reaches.
//!
//! Protected ports (#355, S10): `protect-ports=PORT[,PORT...]` in ~/.config/omabox/config, none by
//! default. A connected box gets each one excluded (`~PORT`) from both of pasta's `-T` rules and both
//! `-U` rules, so its loopback forwards none of them to the host's, and from both `-t` and both `-u`
//! rules, so a box server on one never takes the host's 127.0.0.1:PORT (#364); and, set up before
//! anything in the box runs by pasta's own shell (root in pasta's namespaces, which the box's user
//! namespace below maps back to the user with no capabilities), an nftables rule in the box's
//! network namespace that rejects a connection to any of the host's addresses on those ports, as a
//! server listening on all of them (0.0.0.0) would otherwise take one through the host's docker
//! bridge or VPN address. The box's reaper keeps that rule's addresses the host's as it gains or
//! loses one (#399). An isolated box reaches only its --allow ports, and a protected one is
//! refused there.

use crate::cat;

/// Ports: sorted, each once, 1-65535 (allow_ports: 8082,8081,8081 is 8081,8082, finding 175).
pub use crate::upspec::AllowedPorts as Ports;

/// How a box is networked: pasta's tap with the host's loopback forwarded both ways (connected),
/// a loopback of its own with only the allowed ports spliced to the host's (isolated), a network
/// namespace with only a loopback and no pasta (none: a nested connected box, or one started from a
/// no_new_privs process), or no network namespace of its own and no pasta (host, #313: the host's
/// network, for tools that scan the real LAN; asked for by name only, finding 706).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Net {
    Connected { protect: Ports },
    Isolated { allow: Ports },
    None,
    Host,
}

/// pasta's arguments for NET (connected or isolated), its pid written to PID_FILE; EPH the ephemeral range
/// (`32768-60999`) when this pasta's `auto` skips it, which then has rules of its own (finding 156),
/// None when `auto` covers it (pasta 2026_12_04 and later, which refuse the overlapping rule: #548).
pub fn pasta_args(net: &Net, pid_file: &[u8], eph: Option<&[u8]>) -> Vec<Vec<u8>> {
    let mut a: Vec<Vec<u8>> = vec![b"-q".to_vec(), b"-P".to_vec(), pid_file.to_vec()];
    let mut add = |w: &[&[u8]]| a.extend(w.iter().map(|x| x.to_vec()));
    match net {
        Net::Isolated { allow } => {
            let t = if allow.is_empty() {
                b"none".to_vec()
            } else {
                allow.csv()
            };
            add(&[
                b"--splice-only",
                b"-t",
                b"none",
                b"-u",
                b"none",
                b"-U",
                b"none",
                b"-T",
                &t,
            ]);
        }
        Net::Connected { protect } => {
            // (the protected ports out of every host-bound rule, #355: `~P,` in front)
            let ex: Vec<u8> = protect
                .ports()
                .iter()
                .flat_map(|p| format!("~{p},").into_bytes())
                .collect();
            // (one weak `auto` rule; and, where `auto` skips the ephemeral range, a second one for it)
            let mut specs = vec![cat!(ex, "auto")];
            if let Some(eph) = eph {
                specs.push(cat!(ex, eph, ",auto"));
            }
            add(&[
                b"--config-net",
                b"--no-map-gw",
                b"-D",
                b"none",
                b"-S",
                b"none",
                b"--host-lo-to-ns-lo",
            ]);
            // (and out of the box-bound ones, #364: a box server on a protected port the host's
            // service has let go of would take the host's 127.0.0.1:PORT, and its clients)
            for o in [b"-t", b"-u"] {
                for sp in &specs {
                    add(&[o, &cat!("127.0.0.1/", sp)]);
                }
            }
            for o in [b"-T", b"-U"] {
                for sp in &specs {
                    add(&[o, sp]);
                }
            }
        }
        Net::None | Net::Host => {}
    }
    a
}

/// The ephemeral range's own rule for pasta_args: None when the installed pasta's `auto` covers that
/// range (#548), else the range.
pub fn eph_rule() -> Option<Vec<u8>> {
    let mut c = crate::sig::command("pasta");
    c.arg("--version")
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let v = crate::sig::run_output(c)
        .map(|(_, o)| o)
        .unwrap_or_default();
    (!auto_covers_ephemeral(&v)).then(ephemeral)
}

/// Whether the pasta that printed VERSION (`pasta --version`) forwards the ephemeral range with
/// `auto` (#548): passt 8a72b30, released in 2026_12_04, made `auto` include it again, and since then
/// an explicit rule for that range overlaps `auto`'s and pasta refuses to start ("Forwarding
/// configuration conflict"). The release date is in the version as upstream's `2026_12_04` (Arch) or
/// a packager's `git20261204` (Debian) or `0^20261204` (Fedora). No date read: the single rule, which
/// starts with every pasta (an older one then leaves the ephemeral range out, as before finding 156).
pub fn auto_covers_ephemeral(version: &[u8]) -> bool {
    let l = version.split(|&c| c == b'\n').next().unwrap_or_default();
    let date = crate::shell::re_group(r"(20[0-9]{2})_?([01][0-9])_?([0-3][0-9])", l, 0);
    date.map(|d| {
        d.into_iter()
            .filter(u8::is_ascii_digit)
            .collect::<Vec<u8>>()
    })
    .is_none_or(|d| d.as_slice() >= b"20261204".as_slice())
}

/// The ephemeral port range (`/proc/sys/net/ipv4/ip_local_port_range`, as `32768-60999`), that
/// default when it cannot be read.
pub fn ephemeral() -> Vec<u8> {
    let s = std::fs::read("/proc/sys/net/ipv4/ip_local_port_range").unwrap_or_default();
    let w: Vec<&[u8]> = s
        .split(|c| c.is_ascii_whitespace())
        .filter(|x| !x.is_empty())
        .collect();
    match w.as_slice() {
        [a, b, ..] if a.iter().all(u8::is_ascii_digit) && b.iter().all(u8::is_ascii_digit) => {
            cat!(a, "-", b)
        }
        _ => b"32768-60999".to_vec(),
    }
}

/// What a box's protected ports' rule holds (S10): the host's own addresses (`v4`, `v6`) and the
/// subnets of its local container links (`nets4`, `nets6`: bridges, as docker0, br-*, podman0,
/// virbr0, and veths, as systemd-nspawn's ve-*), where a container that publishes a protected port
/// as the same port also listens on its own address.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostAddrs {
    pub v4: Vec<String>,
    pub v6: Vec<String>,
    pub nets4: Vec<String>,
    pub nets6: Vec<String>,
}

/// The host's own addresses, from its routing tables (`/32 host LOCAL` in /proc/net/fib_trie) and
/// its links' IPv4 addresses (RTM_GETADDR), and /proc/net/if_inet6, loopback's left out (a box's
/// loopback is its own), each once, IPv4 then IPv6. The links' are asked as well (#399): the kernel
/// says an IPv4 address came or went before its local route does, so a reaper woken by that event
/// can read fib_trie a moment early; the links' list is already the new one. And its local
/// container links' subnets (bridge_nets).
pub fn host_addrs() -> HostAddrs {
    let v4 = std::fs::read("/proc/net/fib_trie").unwrap_or_default();
    let v6 = std::fs::read("/proc/net/if_inet6").unwrap_or_default();
    let mut v4 = local_v4(&v4);
    for a in link_v4() {
        if !v4.contains(&a) {
            v4.push(a);
        }
    }
    let (nets4, nets6) = host_bridge_nets();
    HostAddrs {
        v4,
        v6: local_v6(&v6),
        nets4,
        nets6,
    }
}

/// The subnets of the host's bridges and veths, as nft interval elements (bridge_nets), from
/// netlink's links and addresses and the default routes in /proc/net/route and /proc/net/ipv6_route
/// (all of this network namespace: /proc/net is the reader's, where /sys/class/net is the one sysfs
/// was mounted in). None of either when netlink does not answer.
fn host_bridge_nets() -> (Vec<String>, Vec<String>) {
    let links = nl_dump(libc::RTM_GETLINK, libc::AF_UNSPEC as u8, 16);
    let mut addrs = nl_dump(libc::RTM_GETADDR, libc::AF_INET as u8, 8);
    addrs.extend(nl_dump(libc::RTM_GETADDR, libc::AF_INET6 as u8, 8));
    let route = std::fs::read("/proc/net/route").unwrap_or_default();
    let route6 = std::fs::read("/proc/net/ipv6_route").unwrap_or_default();
    bridge_nets(
        &links
            .iter()
            .filter_map(|m| link_info(m))
            .collect::<Vec<_>>(),
        &addrs
            .iter()
            .filter_map(|m| addr_info(m))
            .collect::<Vec<_>>(),
        &default_links(&route, &route6),
    )
}

/// A link: its index, name, and whether it is a bridge or a veth (a container's: link_info).
type Link = (u32, String, bool);
/// An address: its link's index, the address, its prefix length.
type Addr = (u32, std::net::IpAddr, u8);

/// The subnets (`NET/LEN`, the network's own address) of the addresses on LINKS that are bridges
/// or veths (a container network's: docker's, podman's, libvirt's, LXC's, nspawn's), each once and
/// none inside another (nft refuses overlapping intervals), IPv4 then IPv6. Not a link that
/// carries a default route (DEFAULTS: the host's LAN on a bridge, where the box's pasta address is
/// too and other machines are), nor a host route (/32, /128: the address alone, in host4/host6),
/// nor IPv6's link-local fe80::/10 (every link has one; a box cannot name its link).
fn bridge_nets(links: &[Link], addrs: &[Addr], defaults: &[String]) -> (Vec<String>, Vec<String>) {
    let mut n4: Vec<(u32, u8)> = Vec::new();
    let mut n6: Vec<(u128, u8)> = Vec::new();
    for (idx, ip, len) in addrs {
        let Some((_, name, _)) = links.iter().find(|(i, _, br)| i == idx && *br) else {
            continue;
        };
        if defaults.contains(name) {
            continue;
        }
        match ip {
            std::net::IpAddr::V4(a) if (1..32).contains(len) => {
                let m = u32::MAX << (32 - len);
                n4.push((u32::from(*a) & m, *len));
            }
            std::net::IpAddr::V6(a) if (1..128).contains(len) => {
                if a.segments()[0] & 0xffc0 == 0xfe80 {
                    continue;
                }
                let m = u128::MAX << (128 - len);
                n6.push((u128::from(*a) & m, *len));
            }
            _ => {}
        }
    }
    fn widest<T: Copy + PartialEq + std::ops::BitAnd<Output = T>>(
        mut nets: Vec<(T, u8)>,
        mask: impl Fn(u8) -> T,
    ) -> Vec<(T, u8)> {
        nets.sort_by_key(|n| n.1);
        let mut out: Vec<(T, u8)> = Vec::new();
        for (net, len) in nets {
            if !out.iter().any(|&(o, ol)| net & mask(ol) == o) {
                out.push((net, len));
            }
        }
        out
    }
    let n4 = widest(n4, |l| u32::MAX << (32 - l));
    let n6 = widest(n6, |l| u128::MAX << (128 - l));
    (
        n4.iter()
            .map(|(n, l)| format!("{}/{l}", std::net::Ipv4Addr::from(*n)))
            .collect(),
        n6.iter()
            .map(|(n, l)| format!("{}/{l}", std::net::Ipv6Addr::from(*n)))
            .collect(),
    )
}

/// The links that carry a default route: /proc/net/route's (Destination and Mask 00000000) and
/// /proc/net/ipv6_route's (::/0), by name.
fn default_links(route: &[u8], route6: &[u8]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |n: &str| {
        if !out.iter().any(|o| o == n) {
            out.push(n.to_string());
        }
    };
    for l in String::from_utf8_lossy(route).lines().skip(1) {
        let w: Vec<&str> = l.split_whitespace().collect();
        if w.len() > 7 && w[1] == "00000000" && w[7] == "00000000" {
            add(w[0]);
        }
    }
    for l in String::from_utf8_lossy(route6).lines() {
        let w: Vec<&str> = l.split_whitespace().collect();
        if w.len() >= 10 && w[0].bytes().all(|c| c == b'0') && w[1] == "00" {
            add(w[9]);
        }
    }
    out
}

/// The netlink attributes in B (each rta_len, rta_type, payload, 4-byte aligned): (type, payload),
/// the type without its NLA_F_NESTED and NLA_F_NET_BYTEORDER bits; stops at one that does not fit.
fn nl_attrs(b: &[u8]) -> Vec<(u16, &[u8])> {
    let mut out = Vec::new();
    let mut a = 0usize;
    while a + 4 <= b.len() {
        let len = u16::from_ne_bytes([b[a], b[a + 1]]) as usize;
        let ty = u16::from_ne_bytes([b[a + 2], b[a + 3]]) & 0x3fff;
        if len < 4 || a + len > b.len() {
            break;
        }
        out.push((ty, &b[a + 4..a + len]));
        a += (len + 3) & !3;
    }
    out
}

/// An RTM_NEWLINK's body (ifinfomsg, then attributes): its index, IFLA_IFNAME, and whether its
/// IFLA_LINKINFO's IFLA_INFO_KIND is "bridge" or "veth" (whose other end is always a namespace on
/// this machine).
fn link_info(m: &[u8]) -> Option<Link> {
    let idx = u32::from_ne_bytes(m.get(4..8)?.try_into().ok()?);
    let attrs = nl_attrs(m.get(16..)?);
    let name = attrs.iter().find(|(t, _)| *t == libc::IFLA_IFNAME)?.1;
    let name = String::from_utf8_lossy(name.split(|&c| c == 0).next().unwrap_or_default());
    let bridge = attrs
        .iter()
        .filter(|(t, _)| *t == libc::IFLA_LINKINFO)
        .flat_map(|(_, v)| nl_attrs(v))
        .any(|(t, v)| {
            t == libc::IFLA_INFO_KIND
                && matches!(v.split(|&c| c == 0).next(), Some(b"bridge" | b"veth"))
        });
    Some((idx, name.into_owned(), bridge))
}

/// An RTM_NEWADDR's body (ifaddrmsg, then attributes): its link's index, IFA_LOCAL (else
/// IFA_ADDRESS), its prefix length.
fn addr_info(m: &[u8]) -> Option<Addr> {
    let (fam, len) = (*m.first()?, *m.get(1)?);
    let idx = u32::from_ne_bytes(m.get(4..8)?.try_into().ok()?);
    let attrs = nl_attrs(m.get(8..)?);
    let pick = |ty: u16| attrs.iter().find(|(t, _)| *t == ty).map(|(_, v)| *v);
    let v = pick(libc::IFA_LOCAL).or_else(|| pick(libc::IFA_ADDRESS))?;
    let ip = if fam == libc::AF_INET as u8 {
        std::net::IpAddr::from(<[u8; 4]>::try_from(v).ok()?)
    } else if fam == libc::AF_INET6 as u8 {
        std::net::IpAddr::from(<[u8; 16]>::try_from(v).ok()?)
    } else {
        return None;
    };
    Some((idx, ip, len))
}

/// The bodies (after nlmsghdr) of a netlink dump's messages: TY's request (RTM_GETLINK,
/// RTM_GETADDR) for FAMILY, its header HDR bytes of zeros but the family; none when netlink does
/// not answer (within a second).
fn nl_dump(ty: u16, family: u8, hdr: usize) -> Vec<Vec<u8>> {
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    // SAFETY: socket takes numbers; the fd it gives is new and ours alone.
    let fd = unsafe {
        libc::socket(
            libc::AF_NETLINK,
            libc::SOCK_RAW | libc::SOCK_CLOEXEC,
            libc::NETLINK_ROUTE,
        )
    };
    if fd < 0 {
        return Vec::new();
    }
    // SAFETY: just made, ours alone.
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    let tv = libc::timeval {
        tv_sec: 1,
        tv_usec: 0,
    };
    // SAFETY: setsockopt reads a timeval of ours, of its size.
    unsafe {
        libc::setsockopt(
            fd.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_RCVTIMEO,
            (&raw const tv).cast(),
            std::mem::size_of::<libc::timeval>() as libc::socklen_t,
        );
    }
    let mut req = Vec::with_capacity(16 + hdr);
    req.extend_from_slice(&((16 + hdr) as u32).to_ne_bytes());
    req.extend_from_slice(&ty.to_ne_bytes());
    req.extend_from_slice(&((libc::NLM_F_REQUEST | libc::NLM_F_DUMP) as u16).to_ne_bytes());
    req.extend_from_slice(&1u32.to_ne_bytes());
    req.extend_from_slice(&0u32.to_ne_bytes());
    req.push(family);
    req.resize(16 + hdr, 0);
    // SAFETY: send reads REQ, ours, of its length.
    if unsafe { libc::send(fd.as_raw_fd(), req.as_ptr().cast(), req.len(), 0) } < 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut buf = vec![0u8; 32768];
    loop {
        // SAFETY: recv into a buffer of ours, at most its length.
        let n = unsafe { libc::recv(fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len(), 0) };
        let Ok(n) = usize::try_from(n) else {
            return out;
        };
        if n == 0 {
            return out;
        }
        if let Dump::Done = nl_msgs(&buf[..n], &mut out) {
            return out;
        }
    }
}

/// One datagram of a netlink dump: each message's body into OUT but NLMSG_DONE's and an error's;
/// Done at those or at a message that does not fit.
fn nl_msgs(b: &[u8], out: &mut Vec<Vec<u8>>) -> Dump {
    let mut off = 0usize;
    while off + 16 <= b.len() {
        let len = u32::from_ne_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]]) as usize;
        let ty = u16::from_ne_bytes([b[off + 4], b[off + 5]]);
        if len < 16 || off + len > b.len() {
            return Dump::Done;
        }
        if ty == libc::NLMSG_DONE as u16 || ty == libc::NLMSG_ERROR as u16 {
            return Dump::Done;
        }
        out.push(b[off + 16..off + len].to_vec());
        off += (len + 3) & !3;
    }
    Dump::More
}

/// Every link's IPv4 address (an RTM_GETADDR dump's IFA_LOCAL, else IFA_ADDRESS), loopback's left
/// out; none when netlink does not answer (within a second).
fn link_v4() -> Vec<String> {
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    // SAFETY: socket takes numbers; the fd it gives is new and ours alone.
    let fd = unsafe {
        libc::socket(
            libc::AF_NETLINK,
            libc::SOCK_RAW | libc::SOCK_CLOEXEC,
            libc::NETLINK_ROUTE,
        )
    };
    if fd < 0 {
        return Vec::new();
    }
    // SAFETY: just made, ours alone.
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    let tv = libc::timeval {
        tv_sec: 1,
        tv_usec: 0,
    };
    // SAFETY: setsockopt reads a timeval of ours, of its size.
    unsafe {
        libc::setsockopt(
            fd.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_RCVTIMEO,
            (&raw const tv).cast(),
            std::mem::size_of::<libc::timeval>() as libc::socklen_t,
        );
    }
    // nlmsghdr (len, type, flags, seq, pid) and an ifaddrmsg asking for AF_INET's.
    let mut req = Vec::with_capacity(24);
    req.extend_from_slice(&24u32.to_ne_bytes());
    req.extend_from_slice(&libc::RTM_GETADDR.to_ne_bytes());
    req.extend_from_slice(&((libc::NLM_F_REQUEST | libc::NLM_F_DUMP) as u16).to_ne_bytes());
    req.extend_from_slice(&1u32.to_ne_bytes());
    req.extend_from_slice(&0u32.to_ne_bytes());
    req.extend_from_slice(&[libc::AF_INET as u8, 0, 0, 0, 0, 0, 0, 0]);
    // SAFETY: send reads REQ, ours, of its length.
    if unsafe { libc::send(fd.as_raw_fd(), req.as_ptr().cast(), req.len(), 0) } < 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut buf = vec![0u8; 32768];
    loop {
        // SAFETY: recv into a buffer of ours, at most its length.
        let n = unsafe { libc::recv(fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len(), 0) };
        let Ok(n) = usize::try_from(n) else {
            return out;
        };
        if n == 0 {
            return out;
        }
        match addr_dump(&buf[..n], &mut out) {
            Dump::More => continue,
            Dump::Done => return out,
        }
    }
}

enum Dump {
    More,
    Done,
}

/// One datagram of an RTM_GETADDR dump: each RTM_NEWADDR's IPv4 address into OUT (loopback's
/// left out, each once); Done at NLMSG_DONE, an error, or a message that does not parse.
fn addr_dump(b: &[u8], out: &mut Vec<String>) -> Dump {
    let u16_at = |i: usize| b.get(i..i + 2).map(|s| u16::from_ne_bytes([s[0], s[1]]));
    let u32_at = |i: usize| {
        b.get(i..i + 4)
            .map(|s| u32::from_ne_bytes([s[0], s[1], s[2], s[3]]))
    };
    let mut off = 0usize;
    while off + 16 <= b.len() {
        let (Some(len), Some(ty)) = (u32_at(off), u16_at(off + 4)) else {
            return Dump::Done;
        };
        let len = len as usize;
        if len < 16 || off + len > b.len() {
            return Dump::Done;
        }
        if ty == libc::NLMSG_DONE as u16 || ty == libc::NLMSG_ERROR as u16 {
            return Dump::Done;
        }
        if ty == libc::RTM_NEWADDR && len >= 24 && b[off + 16] == libc::AF_INET as u8 {
            let (mut local, mut address) = (None, None);
            let mut a = off + 24;
            while a + 4 <= off + len {
                let (Some(alen), Some(aty)) = (u16_at(a), u16_at(a + 2)) else {
                    break;
                };
                let alen = alen as usize;
                if alen < 4 || a + alen > off + len {
                    break;
                }
                if alen == 8 {
                    let ip = std::net::Ipv4Addr::new(b[a + 4], b[a + 5], b[a + 6], b[a + 7]);
                    if aty == libc::IFA_LOCAL {
                        local = Some(ip);
                    } else if aty == libc::IFA_ADDRESS {
                        address = Some(ip);
                    }
                }
                a += (alen + 3) & !3;
            }
            if let Some(ip) = local.or(address)
                && !ip.is_loopback()
                && !out.contains(&ip.to_string())
            {
                out.push(ip.to_string());
            }
        }
        off += (len + 3) & !3;
    }
    Dump::More
}

fn local_v4(trie: &[u8]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut last: Option<std::net::Ipv4Addr> = None;
    for l in trie.split(|&c| c == b'\n') {
        let t = String::from_utf8_lossy(l);
        let t = t.trim();
        if let Some(a) = t.strip_prefix("|-- ") {
            last = a.parse().ok();
        } else if t == "/32 host LOCAL"
            && let Some(a) = last.take()
            && !a.is_loopback()
            && !out.contains(&a.to_string())
        {
            out.push(a.to_string());
        }
    }
    out
}

fn local_v6(table: &[u8]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for l in table.split(|&c| c == b'\n') {
        let Some(hex) = l.split(|&c| c == b' ').next() else {
            continue;
        };
        if hex.len() != 32 {
            continue;
        }
        let Some(bytes) = (0..16)
            .map(|i| {
                std::str::from_utf8(&hex[2 * i..2 * i + 2])
                    .ok()
                    .and_then(|h| u8::from_str_radix(h, 16).ok())
            })
            .collect::<Option<Vec<u8>>>()
        else {
            continue;
        };
        let Ok(arr) = <[u8; 16]>::try_from(bytes) else {
            continue;
        };
        let a = std::net::Ipv6Addr::from(arr);
        if !a.is_loopback() && !out.contains(&a.to_string()) {
            out.push(a.to_string());
        }
    }
    out
}

/// The nft program, for pasta's shell, that rejects connections from the box to any of the host's
/// addresses on a protected port, and to any address on its local bridges' and veths' subnets (a
/// container's, where a service published as the same port listens too); not to the box's own
/// (oifname lo: its loopback and the address pasta gave it), whose services are its own. The sets
/// host4 and host6 hold the addresses, the interval sets nets4 and nets6 the subnets (ADDRS at up),
/// which the box's reaper keeps the host's as they change (#399, protect_sets). None with no port.
pub fn protect_rules(protect: &Ports, addrs: &HostAddrs) -> Option<String> {
    if protect.is_empty() {
        return None;
    }
    let ports = protect
        .ports()
        .iter()
        .map(|p| p.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let mut r = String::from(
        "add table inet omabox; add chain inet omabox out { type filter hook output priority 0; policy accept; }; add set inet omabox host4 { type ipv4_addr; }; add set inet omabox host6 { type ipv6_addr; }; ",
    );
    r.push_str(NETS_SETS);
    r.push_str(&set_elements(addrs));
    for (fam, set) in [
        ("ip", "host4"),
        ("ip6", "host6"),
        ("ip", "nets4"),
        ("ip6", "nets6"),
    ] {
        r.push_str(&format!(
            "; add rule inet omabox out oifname != \"lo\" {fam} daddr @{set} meta l4proto {{ tcp, udp }} th dport {{ {ports} }} reject"
        ));
    }
    Some(r)
}

/// The container links' subnets' sets (an `add` of one that is there, the same, is nothing).
const NETS_SETS: &str = "add set inet omabox nets4 { type ipv4_addr; flags interval; }; add set inet omabox nets6 { type ipv6_addr; flags interval; }";

/// The nft program that makes protect_rules' sets what ADDRS holds now, in one transaction: no
/// moment with neither the old nor the new ones.
pub fn protect_sets(addrs: &HostAddrs) -> String {
    let mut r = String::from(NETS_SETS);
    r.push_str("; flush set inet omabox host4; flush set inet omabox host6; flush set inet omabox nets4; flush set inet omabox nets6");
    r.push_str(&set_elements(addrs));
    r
}

/// `; add element ...` for each set with an element (nft takes no empty element list).
fn set_elements(a: &HostAddrs) -> String {
    let mut r = String::new();
    for (set, addrs) in [
        ("host4", &a.v4),
        ("host6", &a.v6),
        ("nets4", &a.nets4),
        ("nets6", &a.nets6),
    ] {
        if !addrs.is_empty() {
            r.push_str(&format!(
                "; add element inet omabox {set} {{ {} }}",
                addrs.join(", ")
            ));
        }
    }
    r
}

/// A netlink socket that hears of every address this network namespace gains or loses (IPv4 and
/// IPv6), for the reaper of a box with protected ports (#399): it reads the host's addresses again
/// as soon as one changes, not at its next poll.
pub struct AddrEvents(std::os::fd::OwnedFd);

impl AddrEvents {
    /// None when the socket cannot be had (the reaper then reads the addresses at every look).
    pub fn open() -> Option<AddrEvents> {
        use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
        // SAFETY: socket takes numbers; the fd it gives is new and ours alone.
        let fd = unsafe {
            libc::socket(
                libc::AF_NETLINK,
                libc::SOCK_RAW | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK,
                libc::NETLINK_ROUTE,
            )
        };
        if fd < 0 {
            return None;
        }
        // SAFETY: just made, ours alone.
        let fd = unsafe { OwnedFd::from_raw_fd(fd) };
        // SAFETY: an all-zero sockaddr_nl is a valid one (no pid: the kernel picks it).
        let mut sa: libc::sockaddr_nl = unsafe { std::mem::zeroed() };
        sa.nl_family = libc::AF_NETLINK as libc::sa_family_t;
        sa.nl_groups = (libc::RTMGRP_IPV4_IFADDR | libc::RTMGRP_IPV6_IFADDR) as u32;
        let len = std::mem::size_of::<libc::sockaddr_nl>() as libc::socklen_t;
        // SAFETY: bind reads LEN bytes of SA, ours and filled above.
        if unsafe { libc::bind(fd.as_raw_fd(), (&raw const sa).cast(), len) } != 0 {
            return None;
        }
        Some(AddrEvents(fd))
    }

    /// Waits up to MAX for something to read (an event, at once), and says whether there is.
    pub fn wait(&self, max: std::time::Duration) -> bool {
        use std::os::fd::AsRawFd;
        let mut p = libc::pollfd {
            fd: self.0.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let ms = libc::c_int::try_from(max.as_millis()).unwrap_or(libc::c_int::MAX);
        // SAFETY: poll on one pollfd of ours; a signal's EINTR is a wait that ended early.
        unsafe { libc::poll(&raw mut p, 1, ms) > 0 }
    }

    /// Whether anything came since the last call (all of it read): an address event, or the
    /// socket's buffer overrun (ENOBUFS: events were lost, so one may have changed).
    pub fn any(&self) -> bool {
        use std::os::fd::AsRawFd;
        let mut buf = [0u8; 8192];
        let mut any = false;
        loop {
            // SAFETY: recv into a buffer of ours, at most its length, on our fd, without blocking.
            let n = unsafe {
                libc::recv(
                    self.0.as_raw_fd(),
                    buf.as_mut_ptr().cast(),
                    buf.len(),
                    libc::MSG_DONTWAIT,
                )
            };
            if n > 0
                || (n < 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ENOBUFS))
            {
                any = true;
                continue;
            }
            return any;
        }
    }
}

/// protect-ports from ~/.config/omabox/config: none when unset. Blanks around each port are fine
/// (`8080, 5432`); anything else that is not a list of ports 1-65535 is refused, exit 2, where every
/// other setting's bad value is said and ignored: ignored, it would let boxes reach the ports the
/// user meant to keep from them (S10 fails closed).
/// A config that is there but cannot be read (finding 482) is refused the same way: what it says of
/// protect-ports cannot be known, and read as none it would let boxes reach those ports.
pub fn conf_protect(ctx: &crate::exit::Ctx) -> crate::exit::Res<Ports> {
    if let Some((config, why)) = crate::conf::unreadable() {
        crate::exit::say(protect_unread(&config, &why));
        return Err(crate::exit::Exit(ctx.die_rc.unwrap_or(2)));
    }
    let (config, v) = crate::conf::conf_raw("protect-ports");
    if v.is_empty() {
        return Ok(Ports::default());
    }
    match protect_parse(&v) {
        Some(p) => Ok(p),
        None => {
            crate::exit::say(protect_bad(&config, &v));
            Err(crate::exit::Exit(ctx.die_rc.unwrap_or(2)))
        }
    }
}

/// What up says of a config it cannot read, for protect-ports (`config` too).
pub fn protect_unread(config: &[u8], why: &str) -> Vec<u8> {
    cat!(
        config,
        " cannot be read (",
        why,
        "): no box starts until it can, as protect-ports there cannot be kept (a box would reach the ports it means to keep)"
    )
}

/// What up says of a protect-ports value V in CONFIG that is not a list of ports (`config` too).
pub fn protect_bad(config: &[u8], v: &[u8]) -> Vec<u8> {
    cat!(
        config,
        ": protect-ports=",
        v,
        " is not a list of ports (PORT[,PORT...], each 1-65535): no box starts until it is one, or the line is gone (a box would reach the ports it means to keep)"
    )
}

/// `8080, 5432` as Ports: each comma-separated item with blanks (space, tab) around it trimmed; an
/// empty item, a trailing comma or anything but digits is no list.
pub fn protect_parse(v: &[u8]) -> Option<Ports> {
    let blank = |c: &u8| *c == b' ' || *c == b'\t';
    let mut items: Vec<&[u8]> = Vec::new();
    for it in v.split(|&c| c == b',') {
        let s = it.iter().position(|c| !blank(c)).unwrap_or(it.len());
        let e = it.iter().rposition(|c| !blank(c)).map_or(s, |i| i + 1);
        let t = &it[s..e.max(s)];
        if t.is_empty() {
            return None;
        }
        items.push(t);
    }
    Ports::parse(&items.join(&b',')).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn ports() {
        assert_eq!(
            Ports::parse(b"8082,8081,8081").map(|p| p.csv()),
            Ok(b"8081,8082".to_vec())
        );
        assert_eq!(Ports::parse(b"080").map(|p| p.csv()), Ok(b"80".to_vec()));
        for bad in ["0", "65536", "1,,2", ",1", "a", "123456", "-1", " 1"] {
            assert!(Ports::parse(bad.as_bytes()).is_err(), "{bad}");
        }
        assert!(Ports::parse(b"").is_ok_and(|p| p.is_empty()));
    }

    #[test]
    fn addresses() {
        let trie = b"Main:\n  +-- 0.0.0.0/0 3 0 5\n     |-- 0.0.0.0\n        /0 universe UNICAST\n     |-- 127.0.0.1\n        /32 host LOCAL\n     |-- 172.17.0.1\n        /32 host LOCAL\n     |-- 172.17.255.255\n        /32 link BROADCAST\nLocal:\n     |-- 172.17.0.1\n        /32 host LOCAL\n";
        assert_eq!(local_v4(trie), vec!["172.17.0.1".to_string()]);
        let t6 = b"00000000000000000000000000000001 01 80 10 80       lo\nfe80000000000000d4e62dfffe8bebda 04 40 20 80 br-1\n20010db8000000000000000000000005 02 40 00 80 enp\n";
        assert_eq!(
            local_v6(t6),
            vec![
                "fe80::d4e6:2dff:fe8b:ebda".to_string(),
                "2001:db8::5".to_string()
            ]
        );
    }

    #[test]
    fn link_addresses() {
        // RTM_NEWADDR (ifaddrmsg AF_INET) with IFA_ADDRESS and IFA_LOCAL (a peer link: LOCAL wins)
        let msg = |local: [u8; 4], peer: Option<[u8; 4]>| {
            let mut attrs = Vec::new();
            if let Some(p) = peer {
                attrs.extend_from_slice(&8u16.to_ne_bytes());
                attrs.extend_from_slice(&libc::IFA_ADDRESS.to_ne_bytes());
                attrs.extend_from_slice(&p);
            }
            attrs.extend_from_slice(&8u16.to_ne_bytes());
            attrs.extend_from_slice(&libc::IFA_LOCAL.to_ne_bytes());
            attrs.extend_from_slice(&local);
            let mut m = Vec::new();
            m.extend_from_slice(&((24 + attrs.len()) as u32).to_ne_bytes());
            m.extend_from_slice(&libc::RTM_NEWADDR.to_ne_bytes());
            m.extend_from_slice(&[0; 10]);
            m.extend_from_slice(&[libc::AF_INET as u8, 24, 0, 0, 1, 0, 0, 0]);
            m.extend_from_slice(&attrs);
            m
        };
        let mut b = msg([127, 0, 0, 1], None);
        b.extend(msg([10, 239, 1, 1], Some([10, 239, 1, 2])));
        b.extend(msg([172, 17, 0, 1], None));
        let mut out = Vec::new();
        assert!(matches!(addr_dump(&b, &mut out), Dump::More));
        assert_eq!(
            out,
            vec!["10.239.1.1".to_string(), "172.17.0.1".to_string()]
        );
        // NLMSG_DONE ends it; a length past the datagram is no message
        let mut done = vec![0u8; 20];
        done[..4].copy_from_slice(&20u32.to_ne_bytes());
        done[4..6].copy_from_slice(&(libc::NLMSG_DONE as u16).to_ne_bytes());
        assert!(matches!(addr_dump(&done, &mut out), Dump::Done));
        let mut bad = msg([10, 0, 0, 9], None);
        bad[..4].copy_from_slice(&999u32.to_ne_bytes());
        assert!(matches!(addr_dump(&bad, &mut out), Dump::Done));
        assert_eq!(out.len(), 2);
        // and this machine's own: what fib_trie has, the links' list has too (no root needed)
        let fib = local_v4(&std::fs::read("/proc/net/fib_trie").unwrap_or_default());
        let links = link_v4();
        for a in &links {
            assert!(fib.contains(a), "{a} of {links:?} not in {fib:?}");
        }
    }

    #[test]
    fn protect_values() {
        let csv = |v: &[u8]| protect_parse(v).map(|p| p.csv());
        assert_eq!(csv(b"8080, 5432"), Some(b"5432,8080".to_vec()));
        assert_eq!(csv(b" 8080 ,\t5432 "), Some(b"5432,8080".to_vec()));
        for bad in ["8080,", "8080,,1", "80 80", "x", "0", "70000", ","] {
            assert!(protect_parse(bad.as_bytes()).is_none(), "{bad}");
        }
    }

    #[test]
    fn rules() {
        let none = HostAddrs::default();
        assert!(protect_rules(&Ports::default(), &none).is_none());
        let p = Ports::parse(b"8080,5432").unwrap_or_default();
        let a = HostAddrs {
            v4: vec!["172.17.0.1".into()],
            nets4: vec!["172.17.0.0/16".into()],
            ..Default::default()
        };
        let r = protect_rules(&p, &a).unwrap_or_default();
        assert!(r.contains("; add element inet omabox host4 { 172.17.0.1 }"));
        assert!(r.contains("add set inet omabox nets4 { type ipv4_addr; flags interval; }"));
        assert!(r.contains("add set inet omabox nets6 { type ipv6_addr; flags interval; }"));
        assert!(r.contains("; add element inet omabox nets4 { 172.17.0.0/16 }"));
        // (no host6 or nets6 elements, which nft refuses empty; their rules are there for ones
        // gained later, #399)
        assert!(!r.contains("add element inet omabox host6"));
        assert!(!r.contains("add element inet omabox nets6"));
        for fam in [
            "ip daddr @host4",
            "ip6 daddr @host6",
            "ip daddr @nets4",
            "ip6 daddr @nets6",
        ] {
            assert!(r.contains(&format!(
                "oifname != \"lo\" {fam} meta l4proto {{ tcp, udp }} th dport {{ 5432, 8080 }} reject"
            )));
        }
        // the sets are made before the rules that name them
        assert!(
            r.find("add set inet omabox nets6").unwrap_or(usize::MAX)
                < r.find("@nets4").unwrap_or(0)
        );
        // #399: what the reaper sets as the host's addresses change, in one transaction (the
        // subnets' sets made first when a table lacks them: an add of one there is nothing).
        let a = HostAddrs {
            v4: vec!["10.0.0.1".into(), "10.0.0.2".into()],
            v6: vec!["fd00::1".into()],
            nets4: vec!["10.0.0.0/24".into()],
            nets6: vec!["fd00::/64".into()],
        };
        assert_eq!(
            protect_sets(&a),
            "add set inet omabox nets4 { type ipv4_addr; flags interval; }; add set inet omabox nets6 { type ipv6_addr; flags interval; }; flush set inet omabox host4; flush set inet omabox host6; flush set inet omabox nets4; flush set inet omabox nets6; add element inet omabox host4 { 10.0.0.1, 10.0.0.2 }; add element inet omabox host6 { fd00::1 }; add element inet omabox nets4 { 10.0.0.0/24 }; add element inet omabox nets6 { fd00::/64 }"
        );
        assert_eq!(
            protect_sets(&none),
            "add set inet omabox nets4 { type ipv4_addr; flags interval; }; add set inet omabox nets6 { type ipv6_addr; flags interval; }; flush set inet omabox host4; flush set inet omabox host6; flush set inet omabox nets4; flush set inet omabox nets6"
        );
    }

    #[test]
    fn bridges() {
        use std::net::IpAddr;
        let ip = |s: &str| s.parse::<IpAddr>().unwrap_or(IpAddr::from([0, 0, 0, 0]));
        let links: Vec<Link> = vec![
            (1, "lo".into(), false),
            (2, "enp5s0".into(), false),
            (3, "docker0".into(), true),
            (4, "br-abc".into(), true),
            (5, "br0".into(), true),
            (6, "wg0".into(), false),
            (7, "br-in".into(), true),
        ];
        let addrs: Vec<Addr> = vec![
            (2, ip("192.168.1.10"), 24),
            (3, ip("172.17.0.1"), 16),
            (3, ip("fd00:dead::1"), 64),
            (3, ip("fe80::42:acff:fe11:1"), 64),
            (4, ip("172.18.5.1"), 20),
            // br0 carries the default route: the LAN, not a container network
            (5, ip("192.168.50.2"), 24),
            (6, ip("10.8.0.2"), 24),
            // a host route on a bridge: the address alone (host4's)
            (4, ip("172.30.0.9"), 32),
            // a subnet inside another bridge's (overlapping intervals: nft refuses them)
            (7, ip("172.17.3.1"), 24),
            (7, ip("172.17.0.1"), 16),
        ];
        let (n4, n6) = bridge_nets(&links, &addrs, &["br0".into()]);
        assert_eq!(
            n4,
            vec!["172.17.0.0/16".to_string(), "172.18.0.0/20".to_string()]
        );
        assert_eq!(n6, vec!["fd00:dead::/64".to_string()]);
        // the default routes' links, v4 and v6
        let route = b"Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\nbr0\t00000000\t0132A8C0\t0003\t0\t0\t100\t00000000\t0\t0\t0\ndocker0\t000011AC\t00000000\t0001\t0\t0\t0\t0000FFFF\t0\t0\t0\n";
        let route6 = b"00000000000000000000000000000000 00 00000000000000000000000000000000 00 fe800000000000000000000000000001 00000400 00000001 00000000 00000003   wlan0\nfd00dead000000000000000000000000 40 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000001 00000000 00000001  docker0\n";
        assert_eq!(
            default_links(route, route6),
            vec!["br0".to_string(), "wlan0".to_string()]
        );
        // netlink: a bridge's RTM_NEWLINK (IFLA_IFNAME, nested IFLA_LINKINFO/IFLA_INFO_KIND)
        let attr = |ty: u16, v: &[u8]| {
            let mut a = Vec::new();
            a.extend_from_slice(&((4 + v.len()) as u16).to_ne_bytes());
            a.extend_from_slice(&ty.to_ne_bytes());
            a.extend_from_slice(v);
            a.resize((a.len() + 3) & !3, 0);
            a
        };
        let link = |idx: u32, name: &[u8], kind: &[u8]| {
            let mut m = vec![0u8; 16];
            m[4..8].copy_from_slice(&idx.to_ne_bytes());
            m.extend(attr(libc::IFLA_IFNAME, name));
            m.extend(attr(
                libc::IFLA_LINKINFO | 0x8000,
                &attr(libc::IFLA_INFO_KIND, kind),
            ));
            m
        };
        assert_eq!(
            link_info(&link(3, b"docker0\0", b"bridge")),
            Some((3, "docker0".into(), true))
        );
        assert_eq!(
            link_info(&link(9, b"ve-c1\0", b"veth")),
            Some((9, "ve-c1".into(), true))
        );
        assert_eq!(
            link_info(&link(6, b"wg0\0", b"wireguard")),
            Some((6, "wg0".into(), false))
        );
        let mut m = vec![libc::AF_INET as u8, 16, 0, 0];
        m.extend_from_slice(&3u32.to_ne_bytes());
        m.extend(attr(libc::IFA_ADDRESS, &[172, 17, 0, 1]));
        assert_eq!(addr_info(&m), Some((3, ip("172.17.0.1"), 16)));
        let mut m6 = vec![libc::AF_INET6 as u8, 64, 0, 0];
        m6.extend_from_slice(&3u32.to_ne_bytes());
        m6.extend(attr(
            libc::IFA_ADDRESS,
            &ip("fd00:dead::1")
                .to_string()
                .parse::<std::net::Ipv6Addr>()
                .map(|a| a.octets())
                .unwrap_or_default(),
        ));
        assert_eq!(addr_info(&m6), Some((3, ip("fd00:dead::1"), 64)));
        // a dump's datagram: each message's body, Done at NLMSG_DONE
        let mut dg = Vec::new();
        for (ty, body) in [
            (libc::RTM_NEWADDR, m.clone()),
            (libc::NLMSG_DONE as u16, vec![0; 4]),
        ] {
            dg.extend_from_slice(&((16 + body.len()) as u32).to_ne_bytes());
            dg.extend_from_slice(&ty.to_ne_bytes());
            dg.extend_from_slice(&[0; 10]);
            dg.extend_from_slice(&body);
        }
        let mut out = Vec::new();
        assert!(matches!(nl_msgs(&dg, &mut out), Dump::Done));
        assert_eq!(out, vec![m]);
        // and this machine's own: every link netlink lists has its name (no root needed)
        let links = nl_dump(libc::RTM_GETLINK, libc::AF_UNSPEC as u8, 16);
        assert!(!links.is_empty());
        assert!(
            links
                .iter()
                .filter_map(|m| link_info(m))
                .any(|(_, n, _)| n == "lo")
        );
    }

    #[test]
    fn auto_covers_ephemeral_by_release() {
        // (#548: the release that made `auto` include the ephemeral range, and packagers' spellings)
        assert!(!auto_covers_ephemeral(
            b"pasta 2026_10_02.cba3570\nCopyright Red Hat\n"
        ));
        assert!(!auto_covers_ephemeral(b"pasta 0.0~git20261117.abcdef0-1\n"));
        assert!(auto_covers_ephemeral(b"pasta 2026_12_04.a39d958\n"));
        assert!(auto_covers_ephemeral(b"pasta 0.0~git20261204.a39d958-1\n"));
        assert!(auto_covers_ephemeral(b"pasta 0^20270110.g1234567-1.fc45\n"));
        assert!(auto_covers_ephemeral(b"pasta unknown\n"));
        assert!(auto_covers_ephemeral(b""));
    }

    proptest! {
        // S5: an isolated box's pasta opens exactly its --allow ports (spliced, TCP only) and nothing
        // else; a connected box's every rule, host-bound and box-bound (#364), leaves out each
        // protected port, and its box-bound ones listen on the host's 127.0.0.1 only.
        #[test]
        fn pasta_opens_what_it_should(ports in prop::collection::btree_set(1u16..=65535, 0..6)) {
            let csv = ports.iter().map(u16::to_string).collect::<Vec<_>>().join(",");
            let set = Ports::parse(csv.as_bytes()).unwrap_or_default();
            let a = pasta_args(&Net::Isolated { allow: set.clone() }, b"/p", Some(b"32768-60999"));
            let opt = |o: &[u8]| a.iter().position(|w| w == o).map(|i| a[i + 1].clone());
            prop_assert_eq!(opt(b"-t"), Some(b"none".to_vec()));
            prop_assert_eq!(opt(b"-u"), Some(b"none".to_vec()));
            prop_assert_eq!(opt(b"-U"), Some(b"none".to_vec()));
            let want = if set.is_empty() { b"none".to_vec() } else { set.csv() };
            prop_assert_eq!(opt(b"-T"), Some(want));
            prop_assert!(a.iter().any(|w| w == b"--splice-only"));
            prop_assert_eq!(a.iter().filter(|w| w.starts_with(b"-") && w.len() == 2 && w[1].is_ascii_alphabetic() && w.as_slice() != b"-q" && w.as_slice() != b"-P").count(), 4);
            for (eph, rules) in [(Some(b"32768-60999".as_slice()), 4), (None, 2)] {
            let c = pasta_args(&Net::Connected { protect: set.clone() }, b"/p", eph);
            let (mut host_rules, mut box_rules) = (0, 0);
            for (i, w) in c.iter().enumerate() {
                let to_box = w == b"-t" || w == b"-u";
                if to_box || w == b"-T" || w == b"-U" {
                    if to_box { box_rules += 1 } else { host_rules += 1 }
                    let spec = String::from_utf8_lossy(&c[i + 1]).into_owned();
                    prop_assert!(!to_box || spec.starts_with("127.0.0.1/"), "{}", spec);
                    for p in set.ports() {
                        let ex = format!("~{p},");
                        prop_assert!(spec.contains(&ex), "{} lacks ~{}", spec, p);
                    }
                }
            }
            prop_assert_eq!(host_rules, rules);
            prop_assert_eq!(box_rules, rules);
            // (with no ephemeral rule, no two rules of one option overlap: #548)
            prop_assert!(eph.is_some() || !c.iter().any(|w| w.windows(11).any(|x| x == b"32768-60999")));
            }
        }
    }
}
