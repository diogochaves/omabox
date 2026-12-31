//! `omabox aur build NAME` (#558, findings 900-902): an AUR package built inside a box, never on the
//! host, and offered to `up --pkg aur/NAME`. The host side only fetches and reads: the AUR's git
//! repository (into the user's cache, $HOMES/.pkg/aur/git/NAME), its `.SRCINFO` (read as data: the
//! PKGBUILD is never sourced or run here), and the sources `.SRCINFO` lists (https and http files,
//! git+https repositories, from hosts named by name). The build is makepkg as the box's user in a
//! plain box with no network (`--net isolated`), its build dependencies laid over the box's /usr by
//! `--pkg`; makepkg checks the recipe's checksums. What it makes is copied out of the box's HOME
//! into $HOMES/.pkg/aur/built/NAME with a record: built by omabox from the AUR at commit C, unsigned.
//! `--pkg` takes it only as `aur/NAME`, never in place of a repository package (SECURITY.md S11).

use crate::cat;
use crate::shell;

/// The AUR's git server: one repository per package base.
pub const AUR: &str = "https://aur.archlinux.org";
/// The record's first line: what wrote it, and its form.
const RECORD_HEAD: &[u8] = b"omabox-aur 1";
/// The tree prefix of an AUR build in the package cache's roots (`~` is in no package name).
pub const TREE_PREFIX: &str = "aur~";

/// $HOMES/.pkg/aur: the AUR half of the package cache.
pub fn root() -> Vec<u8> {
    cat!(crate::pkg::cache(), "/aur")
}

/// Where NAME's recipe is cloned, built, and kept once built.
pub fn git_dir(name: &[u8]) -> Vec<u8> {
    cat!(root(), "/git/", name)
}
pub fn build_dir(name: &[u8]) -> Vec<u8> {
    cat!(root(), "/build/", name)
}
pub fn built_dir(name: &[u8]) -> Vec<u8> {
    cat!(root(), "/built/", name)
}

/// An AUR package base's name: what the AUR takes (letters, digits, `@._+-`, not starting with `-`
/// or `.`), at most 100 bytes.
pub fn name_ok(n: &[u8]) -> bool {
    !n.is_empty() && n.len() <= 100 && !n.contains(&b'/') && crate::pkg::name_ok(n)
}

/// A commit as `--reviewed` takes it: the 40 hex digits `aur build` printed.
pub fn commit_ok(c: &[u8]) -> bool {
    c.len() == 40
        && c.iter()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// What `.SRCINFO` says of a recipe, for this machine's architecture.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SrcInfo {
    pub pkgbase: Vec<u8>,
    /// `[epoch:]pkgver-pkgrel`, as the package's .PKGINFO will say it.
    pub version: Vec<u8>,
    pub arch: Vec<Vec<u8>>,
    pub pkgnames: Vec<Vec<u8>>,
    /// The base's and every package's depends, then makedepends and checkdepends (each once).
    pub depends: Vec<Vec<u8>>,
    pub makedepends: Vec<Vec<u8>>,
    pub checkdepends: Vec<Vec<u8>>,
    /// The base's and every package's.
    pub provides: Vec<Vec<u8>>,
    /// `source` and `source_ARCH`, as written.
    pub sources: Vec<Vec<u8>>,
    pub validpgpkeys: Vec<Vec<u8>>,
}

impl SrcInfo {
    /// Every dependency the build needs present: depends, makedepends, checkdepends, each once.
    pub fn build_needs(&self) -> Vec<Vec<u8>> {
        let mut v: Vec<Vec<u8>> = Vec::new();
        for d in self
            .depends
            .iter()
            .chain(&self.makedepends)
            .chain(&self.checkdepends)
        {
            if !v.contains(d) {
                v.push(d.clone());
            }
        }
        v
    }
}

/// `.SRCINFO`'s text read for ARCH (`x86_64`): Err says what is wrong with it. Never the PKGBUILD:
/// `.SRCINFO` is the AUR's own data file, written by `makepkg --printsrcinfo` when it was pushed.
pub fn parse_srcinfo(text: &[u8], arch: &[u8]) -> Result<SrcInfo, Vec<u8>> {
    let mut s = SrcInfo::default();
    let (mut ver, mut rel, mut epoch) = (Vec::new(), Vec::new(), Vec::new());
    let mut in_base = false;
    let push = |v: &mut Vec<Vec<u8>>, x: &[u8]| {
        if !x.is_empty() && !v.iter().any(|y| y == x) {
            v.push(x.to_vec());
        }
    };
    for l in text.split(|&c| c == b'\n') {
        let l = l.trim_ascii();
        if l.is_empty() || l.starts_with(b"#") {
            continue;
        }
        let Some(eq) = l.iter().position(|&c| c == b'=') else {
            return Err(cat!(
                ".SRCINFO has a line omabox cannot read: ",
                no_control(l)
            ));
        };
        let key = l[..eq].trim_ascii();
        let val = l[eq + 1..].trim_ascii();
        if String::from_utf8_lossy(val).chars().any(char::is_control) {
            return Err(cat!(
                ".SRCINFO has a control character in ",
                no_control(key)
            ));
        }
        // (an arch-specific key counts for this machine's arch only)
        let base_key = match key.iter().position(|&c| c == b'_') {
            Some(i) if &key[i + 1..] == arch => &key[..i],
            Some(i)
                if matches!(
                    &key[..i],
                    b"depends" | b"makedepends" | b"checkdepends" | b"provides" | b"source"
                ) =>
            {
                continue;
            }
            _ => key,
        };
        match base_key {
            b"pkgbase" => {
                if !s.pkgbase.is_empty() {
                    return Err(b".SRCINFO names two package bases".to_vec());
                }
                s.pkgbase = val.to_vec();
                in_base = true;
            }
            b"pkgname" => {
                if !crate::pkg::name_ok(val) || val.contains(&b'/') {
                    return Err(cat!(".SRCINFO names a package omabox cannot take: ", val));
                }
                push(&mut s.pkgnames, val);
                in_base = false;
            }
            b"pkgver" if in_base => ver = val.to_vec(),
            b"pkgrel" if in_base => rel = val.to_vec(),
            b"epoch" if in_base => epoch = val.to_vec(),
            b"arch" if in_base => push(&mut s.arch, val),
            b"depends" => push(&mut s.depends, val),
            b"makedepends" => push(&mut s.makedepends, val),
            b"checkdepends" => push(&mut s.checkdepends, val),
            b"provides" => push(&mut s.provides, val),
            b"source" if in_base => s.sources.push(val.to_vec()),
            b"validpgpkeys" => push(&mut s.validpgpkeys, val),
            _ => {}
        }
    }
    if s.pkgbase.is_empty() || ver.is_empty() || rel.is_empty() || s.pkgnames.is_empty() {
        return Err(
            b".SRCINFO lacks its pkgbase, pkgver, pkgrel or a pkgname (not a recipe omabox can read)"
                .to_vec(),
        );
    }
    let ok_ver = |v: &[u8]| {
        v.iter()
            .all(|&c| c.is_ascii_alphanumeric() || b"._+~".contains(&c))
    };
    if !ok_ver(&ver) || !ok_ver(&rel) || !epoch.iter().all(u8::is_ascii_digit) {
        return Err(cat!(
            ".SRCINFO has a version omabox cannot take: ",
            epoch,
            if epoch.is_empty() { "" } else { ":" },
            ver,
            "-",
            rel
        ));
    }
    s.version = if epoch.is_empty() || epoch == b"0" {
        cat!(ver, "-", rel)
    } else {
        cat!(epoch, ":", ver, "-", rel)
    };
    if !s.arch.iter().any(|a| a == b"any" || a == arch) {
        return Err(cat!(
            s.pkgbase,
            " is built for ",
            s.arch.join(&b", "[..]),
            ", not this machine's ",
            arch
        ));
    }
    Ok(s)
}

/// A dependency's package name: `foo>=1.2` is foo.
pub fn dep_name(d: &[u8]) -> &[u8] {
    let i = d
        .iter()
        .position(|&c| b"<>=".contains(&c))
        .unwrap_or(d.len());
    &d[..i]
}

/// One source of a recipe as omabox gets it for the box.
#[derive(Clone, Debug, PartialEq)]
pub enum Src {
    /// A file in the recipe's own repository (nothing fetched).
    Local(Vec<u8>),
    /// A file fetched with curl to NAME.
    File { name: Vec<u8>, url: Vec<u8> },
    /// A git repository cloned as makepkg does (`git clone --mirror`) to NAME; PIN its fragment
    /// (`commit=...`, `tag=...`), empty when the recipe builds whatever the repository has then.
    Git {
        name: Vec<u8>,
        url: Vec<u8>,
        pin: Vec<u8>,
    },
}

impl Src {
    /// The line the review shows for it.
    pub fn said(&self) -> Vec<u8> {
        match self {
            Src::Local(n) => cat!(n, " (in the recipe)"),
            Src::File { name, url } => cat!(url, " (as ", name, ")"),
            Src::Git { name, url, pin } if pin.is_empty() => cat!(
                "git ",
                url,
                " (as ",
                name,
                "; no commit or tag: the code built is whatever it has then, which the PKGBUILD does not pin)"
            ),
            Src::Git { name, url, pin } => cat!("git ", url, " at ", pin, " (as ", name, ")"),
        }
    }
}

/// The host of URL (after `scheme://`, before the path), refused when it is not a name on the
/// internet: an address (the host's own services, the LAN), a single-label or local name, a port of
/// its own or a login in it.
pub fn host_ok(url: &[u8]) -> Result<(), Vec<u8>> {
    url_host(url).map(|_| ())
}

/// URL's host name (lowercase) and port (its own, else the scheme's: 443 for https, 80 for http),
/// refused as host_ok says.
pub fn url_host(url: &[u8]) -> Result<(Vec<u8>, u16), Vec<u8>> {
    let (scheme, rest) = match url.windows(3).position(|w| w == b"://") {
        Some(i) => (&url[..i], &url[i + 3..]),
        None => (&b""[..], url),
    };
    let end = rest
        .iter()
        .position(|&c| b"/?#".contains(&c))
        .unwrap_or(rest.len());
    let host = &rest[..end];
    let refuse = |why: &str| Err(cat!("a source from ", host, ": ", why, " (", url, ")"));
    if host.contains(&b'@') {
        return refuse("a login in its URL is not fetched");
    }
    let (name, port) = match host.iter().rposition(|&c| c == b':') {
        Some(i) if host[i + 1..].iter().all(u8::is_ascii_digit) && !host.starts_with(b"[") => {
            (&host[..i], Some(&host[i + 1..]))
        }
        _ => (host, None),
    };
    let lower = name.to_ascii_lowercase();
    let is_addr = name.starts_with(b"[")
        || (!name.is_empty() && name.iter().all(|&c| c.is_ascii_digit() || c == b'.'));
    if name.is_empty()
        || is_addr
        || !name.contains(&b'.')
        || name.starts_with(b".")
        || name.ends_with(b".")
        || name.windows(2).any(|w| w == b"..")
        || lower.ends_with(b".localhost")
        || lower.ends_with(b".local")
        || lower.ends_with(b".internal")
        || !name
            .iter()
            .all(|&c| c.is_ascii_alphanumeric() || b".-_".contains(&c))
    {
        return refuse(
            "omabox fetches sources only from hosts named on the internet, never an address, a local or single-label name",
        );
    }
    let port = match port {
        Some(p) => match std::str::from_utf8(p)
            .ok()
            .and_then(|p| p.parse::<u16>().ok())
        {
            Some(n) if n > 0 => n,
            _ => return refuse("not a port"),
        },
        None => match scheme {
            b"http" => 80,
            _ => 443,
        },
    };
    Ok((lower, port))
}

/// An address a source may be fetched from: a global unicast one. Refused: IPv4's this-network
/// (0/8), private (10/8, 172.16/12, 192.168/16), shared (CGNAT 100.64/10), loopback, link-local,
/// 192.0.0/24, the documentation and benchmarking ranges, the 6to4 relay, multicast and 240/4 (the
/// broadcast address in it); IPv6 outside 2000::/3 (unspecified, loopback, the old IPv4-compatible
/// form, discard, ULA fc00::/7, link-local, site-local, multicast, local-use NAT64), and inside it
/// 2001::/23 (Teredo, benchmarking, ORCHID: IETF assignments), 2001:db8::/32 and 3fff::/20
/// (documentation). The forms that carry an IPv4 address (mapped ::ffff:0:0/96, NAT64's
/// 64:ff9b::/96, 6to4's 2002::/16) are judged by it.
pub fn addr_global(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(a) => v4_global(u32::from(a)),
        std::net::IpAddr::V6(a) => v6_global(u128::from(a)),
    }
}

fn v4_global(n: u32) -> bool {
    const NOT: [(u32, u32); 15] = [
        (0x0000_0000, 8),  // 0/8, this network
        (0x0a00_0000, 8),  // 10/8
        (0x6440_0000, 10), // 100.64/10, shared (CGNAT)
        (0x7f00_0000, 8),  // 127/8, loopback
        (0xa9fe_0000, 16), // 169.254/16, link-local
        (0xac10_0000, 12), // 172.16/12
        (0xc000_0000, 24), // 192.0.0/24, IETF protocol assignments
        (0xc000_0200, 24), // 192.0.2/24, TEST-NET-1
        (0xc058_6300, 24), // 192.88.99/24, 6to4 relay
        (0xc0a8_0000, 16), // 192.168/16
        (0xc612_0000, 15), // 198.18/15, benchmarking
        (0xc633_6400, 24), // 198.51.100/24, TEST-NET-2
        (0xcb00_7100, 24), // 203.0.113/24, TEST-NET-3
        (0xe000_0000, 4),  // 224/4, multicast
        (0xf000_0000, 4),  // 240/4, reserved and broadcast
    ];
    !NOT.iter()
        .any(|&(net, len)| n >> (32 - len) == net >> (32 - len))
}

fn v6_global(n: u128) -> bool {
    let within = |net: u128, len: u32| n >> (128 - len) == net >> (128 - len);
    if within(0xffff_0000_0000, 96) || within(0x0064_ff9b << 96, 96) {
        return v4_global(n as u32);
    }
    if within(0x2002 << 112, 16) {
        return v4_global((n >> 80) as u32);
    }
    within(0x2000 << 112, 3)
        && !within(0x2001 << 112, 23)
        && !within(0x2001_0db8 << 96, 32)
        && !within(0x3fff << 112, 20)
}

/// What resolves a name to its addresses: the system's (getaddrinfo, as curl and git resolve it),
/// or a test's.
pub type Resolver<'a> = &'a dyn Fn(&str, u16) -> std::io::Result<Vec<std::net::IpAddr>>;

/// HOST resolved as curl and git would (getaddrinfo: /etc/hosts, the DNS, nsswitch).
pub fn system_resolve(host: &str, port: u16) -> std::io::Result<Vec<std::net::IpAddr>> {
    use std::net::ToSocketAddrs;
    Ok((host, port).to_socket_addrs()?.map(|a| a.ip()).collect())
}

/// Where a fetch may go: the URL's host, its port, and every address that host resolved to, each
/// checked (addr_global); the fetch is pinned to them (curl's `--resolve`, git's
/// `http.curloptResolve`), so no later answer of the DNS is ever used.
#[derive(Clone, Debug, PartialEq)]
pub struct Pin {
    pub host: Vec<u8>,
    pub port: u16,
    pub addrs: Vec<std::net::IpAddr>,
}

impl Pin {
    /// libcurl's CURLOPT_RESOLVE entry: HOST:PORT:ADDR[,ADDR...], an IPv6 one in brackets.
    pub fn entry(&self) -> Vec<u8> {
        let a: Vec<String> = self
            .addrs
            .iter()
            .map(|a| match a {
                std::net::IpAddr::V4(_) => a.to_string(),
                std::net::IpAddr::V6(_) => format!("[{a}]"),
            })
            .collect();
        cat!(self.host, ":", self.port.to_string(), ":", a.join(","))
    }
}

/// HOST's addresses by RESOLVE, refused when it has none or any of them is not a global unicast
/// one: a public-looking name whose DNS points at the host's loopback or the LAN.
pub fn addrs_checked(
    host: &[u8],
    port: u16,
    resolve: Resolver,
) -> Result<Vec<std::net::IpAddr>, Vec<u8>> {
    let h = String::from_utf8_lossy(host);
    let mut addrs =
        resolve(&h, port).map_err(|e| cat!("cannot resolve ", host, ": ", e.to_string()))?;
    let mut seen = Vec::new();
    addrs.retain(|a| {
        let new = !seen.contains(a);
        seen.push(*a);
        new
    });
    if addrs.is_empty() {
        return Err(cat!("cannot resolve ", host, ": no address"));
    }
    if let Some(bad) = addrs.iter().find(|a| !addr_global(**a)) {
        return Err(cat!(
            "a source from ",
            host,
            ": it resolves to ",
            bad.to_string(),
            ", not an address on the internet (loopback, private, link-local, shared or reserved): omabox fetches nothing from it"
        ));
    }
    Ok(addrs)
}

/// URL's host checked (url_host), resolved and its addresses checked (addrs_checked): the pin a
/// fetch of it takes.
pub fn pin_url(url: &[u8], resolve: Resolver) -> Result<Pin, Vec<u8>> {
    let (host, port) = url_host(url)?;
    let addrs = addrs_checked(&host, port, resolve).map_err(|e| cat!(e, " (", url, ")"))?;
    Ok(Pin { host, port, addrs })
}

/// A command's proxies taken away: a proxy would resolve the name itself, past the pin.
fn no_proxy(c: &mut std::process::Command) {
    for v in [
        "http_proxy",
        "HTTP_PROXY",
        "https_proxy",
        "HTTPS_PROXY",
        "all_proxy",
        "ALL_PROXY",
        "no_proxy",
        "NO_PROXY",
    ] {
        c.env_remove(v);
    }
}

/// The most redirects a file's fetch follows, each hop checked again.
const MAX_HOPS: usize = 10;

/// URL fetched with curl to OUT, whole or not at all (pkg::Part): https or http, each hop pinned to
/// the addresses checked for its host (pin_url; curl's `--resolve`, no proxy, no `.curlrc`), and the
/// address curl reached checked to be one of them. curl follows no redirect itself: omabox follows
/// it, https only, checking the new host as the first (up to MAX_HOPS). Nothing is run for a source
/// refused.
pub fn fetch_file(url: &[u8], out: &[u8], resolve: Resolver) -> Result<(), Vec<u8>> {
    let no = |e: std::io::Error| cat!("cannot write it: ", e.to_string());
    let mut url = url.to_vec();
    for hop in 0..=MAX_HOPS {
        let pin = pin_url(&url, resolve)?;
        let part = crate::pkg::Part::new(out).map_err(no)?;
        let mut c = crate::sig::command("curl");
        no_proxy(&mut c);
        c.args([
            "-qfsS",
            "--proto",
            if hop == 0 { "=https,http" } else { "=https" },
            "--max-redirs",
            "0",
            "--noproxy",
            "*",
            "--connect-timeout",
            "20",
            "--retry",
            "2",
            "-w",
            "%{http_code}\\n%{remote_ip}\\n%{redirect_url}",
            "--resolve",
        ])
        .arg(crate::shell::path(&pin.entry()));
        part.curl_into(&mut c).map_err(no)?;
        c.arg("--").arg(crate::shell::path(&url));
        let (rc, said, err) = match crate::pkg::both_said(c) {
            Ok(s) => (s.rc, s.out.unwrap_or_default(), s.err),
            Err(e) => return Err(cat!("cannot run curl: ", e.to_string())),
        };
        if rc != 0 {
            let why = crate::pkg::last_line(&err, "curl failed");
            return Err(why.strip_prefix(b"curl: ").unwrap_or(&why).to_vec());
        }
        let mut lines = said.split(|&c| c == b'\n');
        let code: u16 = lines
            .next()
            .and_then(|c| std::str::from_utf8(c).ok()?.parse().ok())
            .unwrap_or(0);
        let ip = lines.next().and_then(|c| {
            std::str::from_utf8(c)
                .ok()?
                .parse::<std::net::IpAddr>()
                .ok()
        });
        let next = lines.next().unwrap_or_default().to_vec();
        if !ip.is_some_and(|ip| pin.addrs.contains(&ip)) {
            return Err(cat!(
                "curl reached ",
                ip.map(|i| i.to_string())
                    .unwrap_or_else(|| "no address".into()),
                ", not one checked for ",
                pin.host
            ));
        }
        if (300..400).contains(&code) {
            if next.is_empty() {
                return Err(cat!(
                    "a redirect (",
                    code.to_string(),
                    ") with no place to go"
                ));
            }
            if !next.starts_with(b"https://") {
                return Err(cat!(
                    "a redirect to other than https is not followed: ",
                    next
                ));
            }
            url = next;
            continue;
        }
        return part.keep(out).map_err(no);
    }
    Err(cat!("more than ", MAX_HOPS.to_string(), " redirects"))
}

/// The git repository URL cloned as makepkg clones it (`git clone --mirror`) to DEST, with the git
/// below, pinned to the addresses checked for its host (pin_url; git's `http.curloptResolve`, no
/// proxy) and following no redirect (`http.followRedirects=false`: git's own following, of the
/// first request only, would not be checked). Nothing is run for a source refused.
pub fn clone_mirror(url: &[u8], dest: &[u8], resolve: Resolver) -> Result<(), Vec<u8>> {
    let pin = pin_url(url, resolve)?;
    let mut c = git();
    no_proxy(&mut c);
    c.arg("-c")
        .arg(crate::shell::path(&cat!(
            "http.curloptResolve=",
            pin.entry()
        )))
        .args(["-c", "http.followRedirects=false", "-c", "http.proxy="])
        .args(["clone", "--mirror", "-q", "--"])
        .arg(crate::shell::path(url))
        .arg(crate::shell::path(dest));
    match crate::pkg::both_said(c) {
        Ok(s) if s.rc == 0 => Ok(()),
        Ok(s) => {
            let last = crate::pkg::last_line(&s.err, "git failed");
            let e = String::from_utf8_lossy(&s.err);
            let hint = if e.contains("redirect") || e.contains(" 30") {
                " (omabox follows no redirect of a git source: the recipe must name where it is)"
            } else {
                ""
            };
            Err(cat!(last, hint))
        }
        Err(e) => Err(cat!("cannot run git: ", e.to_string())),
    }
}

/// A file name makepkg would look for in the build folder: one part, not hidden.
fn file_name_ok(n: &[u8]) -> bool {
    !n.is_empty() && !n.contains(&b'/') && !n.starts_with(b".") && !n.iter().any(|&c| c < 0x20)
}

/// One `source` entry read as makepkg reads it (libmakepkg's get_filename, get_url, get_protocol),
/// refused when it is not one omabox fetches: https and http files, git+https repositories.
pub fn plan_source(entry: &[u8]) -> Result<Src, Vec<u8>> {
    let (named, url) = match entry.windows(2).position(|w| w == b"::") {
        Some(i) => (Some(&entry[..i]), &entry[i + 2..]),
        None => (None, entry),
    };
    let Some(sep) = url.windows(3).position(|w| w == b"://") else {
        // (a file of the recipe's own: makepkg finds it in the folder, nothing is fetched)
        if !file_name_ok(entry) {
            return Err(cat!("a source omabox cannot take: ", entry));
        }
        return Ok(Src::Local(entry.to_vec()));
    };
    let proto = &url[..sep];
    let last = |s: &[u8]| s.rsplit(|&c| c == b'/').next().unwrap_or(s).to_vec();
    match proto {
        b"https" | b"http" => {
            let name = last(named.unwrap_or(url));
            if !file_name_ok(&name) {
                return Err(cat!("a source whose file name omabox cannot take: ", entry));
            }
            host_ok(url)?;
            Ok(Src::File {
                name,
                url: url.to_vec(),
            })
        }
        b"git+https" => {
            let pin = url
                .iter()
                .position(|&c| c == b'#')
                .map(|i| {
                    let f = &url[i + 1..];
                    f[..f.iter().position(|&c| c == b'?').unwrap_or(f.len())].to_vec()
                })
                .filter(|f| f.starts_with(b"commit=") || f.starts_with(b"tag="))
                .unwrap_or_default();
            let mut u = &url[4..];
            for c in *b"#?" {
                if let Some(i) = u.iter().position(|&x| x == c) {
                    u = &u[..i];
                }
            }
            let mut name = last(named.unwrap_or(url));
            for c in *b"#?" {
                if let Some(i) = name.iter().position(|&x| x == c) {
                    name.truncate(i);
                }
            }
            if let Some(n) = name.strip_suffix(b".git") {
                name = n.to_vec();
            }
            if !file_name_ok(&name) {
                return Err(cat!(
                    "a source whose folder name omabox cannot take: ",
                    entry
                ));
            }
            host_ok(u)?;
            Ok(Src::Git {
                name,
                url: u.to_vec(),
                pin,
            })
        }
        _ => Err(cat!(
            "a source omabox does not fetch (https and http files, git+https repositories only): ",
            entry
        )),
    }
}

/// The recipe's own name NAME, a fetched source's, would be written over: one of FILES (the top of
/// its tree at the commit), PKGBUILD or .SRCINFO, in any case.
fn takes_recipe_file(name: &[u8], files: &[Vec<u8>]) -> Option<Vec<u8>> {
    files
        .iter()
        .map(Vec::as_slice)
        .chain([&b"PKGBUILD"[..], b".SRCINFO"])
        .find(|f| f.eq_ignore_ascii_case(name))
        .map(<[u8]>::to_vec)
}

/// The names at the top of the tree at COMMIT in the clone DIR, folders too, as they are.
pub fn top_names(dir: &[u8], commit: &[u8]) -> Result<Vec<Vec<u8>>, Vec<u8>> {
    let l = git_out(dir, &[b"ls-tree", b"-z", b"--name-only", commit])?;
    Ok(l.split(|&c| c == 0)
        .filter(|n| !n.is_empty())
        .map(<[u8]>::to_vec)
        .collect())
}

/// One file of a recipe's tree: executable or not, its blob, its path.
type TreeFile = (bool, Vec<u8>, Vec<u8>);

/// `git ls-tree -r -z`'s files. Refused: anything but a regular file (as tree_ok), and a path that
/// leaves the folder it is written in or goes into its `.git` (git's own checkout refuses these;
/// nothing but omabox does here).
fn tree_files(ls_tree: &[u8]) -> Result<Vec<TreeFile>, Vec<u8>> {
    let mut v = Vec::new();
    for l in ls_tree.split(|&c| c == 0).filter(|l| !l.is_empty()) {
        let tab = l.iter().position(|&c| c == b'\t').unwrap_or(l.len());
        let path = l.get(tab + 1..).unwrap_or_default();
        let w: Vec<&[u8]> = l[..tab].split(|&c| c == b' ').collect();
        let no = |why: &str| Err(cat!("the recipe has ", why, ": ", no_control(path)));
        let [mode @ (b"100644" | b"100755" | b"100664"), b"blob", id] = w[..] else {
            return no("something that is no file");
        };
        if path
            .split(|&c| c == b'/')
            .any(|p| p.is_empty() || p == b"." || p == b".." || p.eq_ignore_ascii_case(b".git"))
        {
            return no("a file at a path omabox cannot take");
        }
        v.push((mode == b"100755", id.to_vec(), path.to_vec()));
    }
    Ok(v)
}

/// The recipe's files at COMMIT of the clone DIR written into the folder TO, each its blob's bytes as
/// they are: git's own ways (a checkout, an archive) change files as the recipe's `.gitattributes`
/// asks (finding 933), so neither is used. What is shown and what is built are both written here.
pub fn write_files(dir: &[u8], commit: &[u8], to: &[u8]) -> Result<(), Vec<u8>> {
    use std::os::unix::fs::OpenOptionsExt;
    let l = git_out(dir, &[b"ls-tree", b"-r", b"-z", commit])?;
    for (exec, id, path) in tree_files(&l)? {
        let dest = shell::path(&cat!(to, "/", path)).to_path_buf();
        let no = |e: std::io::Error| {
            let e = e.to_string();
            cat!("cannot write the recipe's ", no_control(&path), ": ", e)
        };
        if let Some(d) = dest.parent() {
            std::fs::create_dir_all(d).map_err(no)?;
        }
        let f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(if exec { 0o755 } else { 0o644 })
            .open(&dest)
            .map_err(no)?;
        let mut c = git();
        c.arg("-C").arg(shell::path(dir));
        c.args(["cat-file", "blob"])
            .arg(shell::path(&id))
            .stdout(f)
            .stderr(std::process::Stdio::null());
        if !matches!(crate::sig::run_status(c), Ok(0)) {
            return Err(cat!("git cannot read the recipe's ", no_control(&path)));
        }
    }
    Ok(())
}

/// The clone DIR's folder made the recipe at COMMIT, and nothing else, for its reader (write_files);
/// its HEAD and index there too, for a `git log` or `git show` in it.
pub fn show_files(dir: &[u8], commit: &[u8]) -> Result<(), Vec<u8>> {
    git_out(dir, &[b"update-ref", b"--no-deref", b"HEAD", commit])?;
    git_out(dir, &[b"read-tree", commit])?;
    let no = |e: std::io::Error| cat!("cannot clear ", dir, ": ", e.to_string());
    for e in std::fs::read_dir(shell::path(dir)).map_err(no)? {
        let e = e.map_err(no)?;
        if e.file_name() == ".git" {
            continue;
        }
        if e.file_type().map_err(no)?.is_dir() {
            crate::pkg::rm_tree(shell::bytes(&e.path()));
        } else {
            std::fs::remove_file(e.path()).map_err(no)?;
        }
    }
    write_files(dir, commit, dir)
}

/// V with each control character a `?`: a recipe's text shown on a terminal.
fn no_control(v: &[u8]) -> Vec<u8> {
    String::from_utf8_lossy(v)
        .chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect::<String>()
        .into_bytes()
}

/// A recipe's sources planned, each once by its name; Err: the first one refused. FILES: the names
/// at the top of the recipe's tree, which no fetched source may take (what was read is what is built).
pub fn plan_sources(s: &SrcInfo, files: &[Vec<u8>]) -> Result<Vec<Src>, Vec<u8>> {
    let mut v: Vec<Src> = Vec::new();
    let key = |x: &Src| match x {
        Src::Local(n) | Src::File { name: n, .. } | Src::Git { name: n, .. } => n.clone(),
    };
    for e in &s.sources {
        let p = plan_source(e)?;
        if !matches!(p, Src::Local(_))
            && let Some(f) = takes_recipe_file(&key(&p), files)
        {
            return Err(cat!(
                "a source would replace the recipe's own ",
                f,
                ", the one to read: ",
                e
            ));
        }
        if let Some(have) = v.iter().find(|x| key(x) == key(&p)) {
            if *have != p {
                return Err(cat!("two sources under one name: ", key(&p)));
            }
            continue;
        }
        v.push(p);
    }
    Ok(v)
}

/// `git` with nothing of the user's: no global or system config (no credential helper, no
/// insteadOf), no prompt, no hooks, https only.
pub fn git() -> std::process::Command {
    let mut c = crate::sig::command("git");
    c.env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ASKPASS", "/bin/false")
        .env("SSH_ASKPASS", "/bin/false")
        .env("LC_ALL", "C")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        // (nothing of the caller's config through the environment either)
        .env_remove("GIT_CONFIG_PARAMETERS")
        .env_remove("GIT_CONFIG_COUNT")
        .env_remove("GIT_CONFIG")
        .args([
            "-c",
            "protocol.allow=never",
            "-c",
            "protocol.https.allow=always",
            "-c",
            "credential.helper=",
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.symlinks=false",
            "-c",
            "core.fsmonitor=false",
        ])
        .stdin(std::process::Stdio::null());
    c
}

/// `git ARGS` in DIR: its stdout, or Err with its stderr's last line. A recipe chooses what git says of
/// it: read as bsdtar's words are (pkg::both_said).
pub fn git_out(dir: &[u8], args: &[&[u8]]) -> Result<Vec<u8>, Vec<u8>> {
    let mut c = git();
    c.arg("-C").arg(shell::path(dir));
    c.args(args.iter().map(|a| shell::path(a).as_os_str().to_owned()));
    match crate::pkg::both_said(c) {
        Ok(crate::pkg::Said { out: None, .. }) => {
            Err(cat!("what git says of it is over ", crate::pkg::said_max()))
        }
        Ok(crate::pkg::Said {
            rc: 0,
            out: Some(out),
            ..
        }) => Ok(out),
        Ok(s) => Err(crate::pkg::last_line(&s.err, "git failed")),
        Err(e) => Err(cat!("cannot run git: ", e.to_string())),
    }
}

/// The recipe's files at COMMIT refused when one is a link or a submodule (the host reads and copies
/// them: a link could lead out of the recipe).
pub fn tree_ok(ls_tree: &[u8]) -> Result<(), Vec<u8>> {
    for l in ls_tree.split(|&c| c == b'\n').filter(|l| !l.is_empty()) {
        let mode = l.split(|&c| c == b' ').next().unwrap_or_default();
        let path = l
            .iter()
            .position(|&c| c == b'\t')
            .map_or(&b""[..], |i| &l[i + 1..]);
        if mode == b"120000" {
            return Err(cat!(
                "the recipe has a link, ",
                path,
                " (refused: the host copies its files)"
            ));
        }
        if mode == b"160000" {
            return Err(cat!("the recipe has a submodule, ", path));
        }
    }
    Ok(())
}

/// `pacman -T DEPS` as the user (it reads the local database only): the dependencies the host lacks.
pub fn host_lacks(deps: &[Vec<u8>]) -> Result<Vec<Vec<u8>>, Vec<u8>> {
    if deps.is_empty() {
        return Ok(Vec::new());
    }
    let mut c = crate::sig::command("pacman");
    c.arg("-T")
        .arg("--")
        .args(deps.iter().map(|d| shell::path(d).as_os_str().to_owned()))
        .env("LC_ALL", "C")
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    match crate::sig::run_output(c) {
        Ok((0 | 127, out)) => Ok(out
            .split(|&c| c == b'\n')
            .filter(|l| !l.is_empty())
            .map(<[u8]>::to_vec)
            .collect()),
        Ok((rc, _)) => Err(cat!("pacman -T failed (status ", rc.to_string(), ")")),
        Err(e) => Err(cat!("cannot run pacman: ", e.to_string())),
    }
}

/// Of NAMES, the ones in none of pacman's repositories (AUR packages, or typos): `pacman -Sp`'s
/// "target not found" lines, as the user.
pub fn in_no_repo(names: &[Vec<u8>]) -> Result<Vec<Vec<u8>>, Vec<u8>> {
    if names.is_empty() {
        return Ok(Vec::new());
    }
    let mut c = crate::sig::command("pacman");
    c.args(["-Sp", "--noconfirm", "--print-format", "%n", "--"])
        .args(names.iter().map(|n| shell::path(n).as_os_str().to_owned()))
        .env("LC_ALL", "C")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null());
    match crate::sig::run_stderr(c) {
        Ok((0, _)) => Ok(Vec::new()),
        Ok((_, err)) => {
            let v: Vec<Vec<u8>> = err
                .split(|&c| c == b'\n')
                .filter_map(|l| l.strip_prefix(b"error: target not found: ".as_slice()))
                .map(|n| n.trim_ascii().to_vec())
                .collect();
            if v.is_empty() {
                Err(crate::pkg::pacman_refusal(&err))
            } else {
                Ok(v)
            }
        }
        Err(e) => Err(cat!("cannot run pacman: ", e.to_string())),
    }
}

/// What omabox built and keeps: the record beside the package file in built/NAME.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Built {
    pub name: Vec<u8>,
    pub pkgbase: Vec<u8>,
    pub version: Vec<u8>,
    pub commit: Vec<u8>,
    pub file: Vec<u8>,
    pub sha256: Vec<u8>,
    pub built: Vec<u8>,
    pub provides: Vec<Vec<u8>>,
    pub depends: Vec<Vec<u8>>,
}

impl Built {
    /// The record's text: what built it, from where, at which commit, and that it is unsigned.
    pub fn text(&self) -> Vec<u8> {
        let mut t = cat!(
            RECORD_HEAD,
            "\nname ",
            self.name,
            "\npkgbase ",
            self.pkgbase,
            "\nversion ",
            self.version,
            "\nfrom ",
            AUR,
            "/",
            self.pkgbase,
            ".git\ncommit ",
            self.commit,
            "\nfile ",
            self.file,
            "\nsha256 ",
            self.sha256,
            "\nbuilt ",
            self.built,
            "\nsigned no (built by omabox in a box with no network, from the recipe at that commit)\n"
        );
        for p in &self.provides {
            t.extend_from_slice(&cat!("provides ", p, "\n"));
        }
        for d in &self.depends {
            t.extend_from_slice(&cat!("depend ", d, "\n"));
        }
        t
    }

    /// A record's text read back; None when it is not one omabox wrote (or a part is missing).
    pub fn parse(t: &[u8]) -> Option<Built> {
        let mut lines = t.split(|&c| c == b'\n');
        if lines.next()? != RECORD_HEAD {
            return None;
        }
        let mut b = Built::default();
        for l in lines {
            let (k, v) = match l.iter().position(|&c| c == b' ') {
                Some(i) => (&l[..i], l[i + 1..].to_vec()),
                None => continue,
            };
            match k {
                b"name" => b.name = v,
                b"pkgbase" => b.pkgbase = v,
                b"version" => b.version = v,
                b"commit" => b.commit = v,
                b"file" => b.file = v,
                b"sha256" => b.sha256 = v,
                b"built" => b.built = v,
                b"provides" => b.provides.push(v),
                b"depend" => b.depends.push(v),
                _ => {}
            }
        }
        let ok = crate::pkg::name_ok(&b.name)
            && !b.name.contains(&b'/')
            && commit_ok(&b.commit)
            && file_name_ok(&b.file)
            && b.file.starts_with(&cat!(b.name, "-"))
            && b.file.windows(9).any(|w| w == b".pkg.tar.")
            && b.sha256.len() == 64
            && !b.version.is_empty();
        ok.then_some(b)
    }

    /// Whether it provides dependency D (by its name, or a `provides` of the same name).
    pub fn provides_dep(&self, d: &[u8]) -> bool {
        let n = dep_name(d);
        n == self.name.as_slice() || self.provides.iter().any(|p| dep_name(p) == n)
    }
}

/// The record of NAME's build, read: None when omabox has built none.
pub fn built(name: &[u8]) -> Option<Built> {
    let t = std::fs::read(shell::path(&cat!(built_dir(name), "/record"))).ok()?;
    Built::parse(&t).filter(|b| b.name == name)
}

/// Every build omabox keeps, by name.
pub fn all_built() -> Vec<Built> {
    let d = cat!(root(), "/built");
    let mut v: Vec<Built> = shell::glob(&shell::path(&d), false)
        .iter()
        .filter_map(|n| built(n))
        .collect();
    v.sort_by(|a, b| a.name.cmp(&b.name));
    v
}

/// What a build takes over its box's /usr.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Needs {
    /// Names for pacman's repositories, each with the AUR build that needs it (empty: the recipe).
    pub repos: Vec<(Vec<u8>, Vec<u8>)>,
    /// omabox's AUR builds, by name.
    pub from_aur: Vec<Vec<u8>>,
}

/// Of some dependencies, the ones the host lacks (host_lacks).
type Lacked = Result<Vec<Vec<u8>>, Vec<u8>>;

/// What S's build needs that the host lacks (LACKS says which of some dependencies it does): from
/// omabox's builds (BUILT) where one provides it, with what that build needs, and so on to the end
/// (finding 990); else a repository's. A split recipe's own packages, and what they provide, are not
/// needs of its own: the build makes them. One that it is made with is (a compiler built by itself).
/// What MADE provides, builds that are laid in anyway, is looked for nowhere.
pub fn needs(
    s: &SrcInfo,
    made: &[Built],
    built: &[Built],
    lacks: &mut dyn FnMut(&[Vec<u8>]) -> Lacked,
) -> Result<Needs, Vec<u8>> {
    let mut n = Needs::default();
    let mut deps = s.build_needs();
    deps.retain(|d| {
        let own = |v: &[Vec<u8>]| v.iter().any(|x| dep_name(x) == dep_name(d));
        !(own(&s.pkgnames) || own(&s.provides)) || own(&s.makedepends)
    });
    deps.push(b"base-devel".to_vec());
    // (a round per package laid in, each once: a cycle of them ends)
    let mut by = Vec::new();
    let mut next = 0;
    loop {
        for d in lacks(&deps)? {
            if made.iter().any(|b| b.provides_dep(&d)) {
                continue;
            }
            let name = dep_name(&d).to_vec();
            let taken = |b: &Built| n.from_aur.contains(&b.name);
            let has = |b: &&Built| b.provides_dep(&d);
            // (one that is in already, then the one of that name, then one that says it provides it)
            if built.iter().filter(has).any(taken) {
                continue;
            }
            let named = built.iter().find(|b| b.name == name);
            if let Some(b) = named.or_else(|| built.iter().find(has)) {
                n.from_aur.push(b.name.clone());
            } else if !n.repos.iter().any(|(r, _)| *r == name) {
                n.repos.push((name, by.clone()));
            }
        }
        let Some(b) = n
            .from_aur
            .get(next)
            .and_then(|a| built.iter().find(|b| b.name == *a))
        else {
            return Ok(n);
        };
        (deps, by) = (b.depends.clone(), b.name.clone());
        next += 1;
    }
}

/// A .PKGINFO's values for KEY, in order.
pub fn pkginfo_values(info: &[u8], key: &[u8]) -> Vec<Vec<u8>> {
    info.split(|&c| c == b'\n')
        .filter_map(|l| {
            let i = l.iter().position(|&c| c == b'=')?;
            (l[..i].trim_ascii() == key).then(|| l[i + 1..].trim_ascii().to_vec())
        })
        .filter(|v| !v.is_empty())
        .collect()
}

/// What the review shows of a recipe at a commit.
pub struct Review<'a> {
    pub s: &'a SrcInfo,
    /// The clone, its PKGBUILD read there.
    pub dir: &'a [u8],
    pub commit: &'a [u8],
    pub date: &'a [u8],
    /// The recipe's files at the commit.
    pub files: &'a [Vec<u8>],
    pub srcs: &'a [Src],
    /// What --pkg lays over the build box's /usr: repository names, then omabox's AUR builds.
    pub from_repos: &'a [Vec<u8>],
    pub from_aur: &'a [Vec<u8>],
}

/// The review's text: what will be built, from where, with what, and how.
pub fn review_text(r: &Review) -> Vec<Vec<u8>> {
    let Review {
        s,
        dir,
        commit,
        date,
        files,
        srcs,
        from_repos,
        from_aur,
    } = *r;
    let mut v = vec![
        cat!(
            "aur: ",
            s.pkgbase,
            " ",
            s.version,
            ", the AUR's commit ",
            commit,
            if date.is_empty() {
                Vec::new()
            } else {
                cat!(" (", date, ")")
            }
        ),
        cat!(
            "  its recipe: ",
            dir,
            "/PKGBUILD",
            if files.len() > 1 {
                cat!(
                    ", with ",
                    files
                        .iter()
                        .filter(|f| f.as_slice() != b"PKGBUILD")
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(&b", "[..])
                )
            } else {
                Vec::new()
            }
        ),
    ];
    if s.pkgnames.len() > 1 || s.pkgnames[0] != s.pkgbase {
        v.push(cat!("  it makes: ", s.pkgnames.join(&b", "[..])));
    }
    v.push(cat!(
        "  its sources, fetched by omabox (not by the recipe): ",
        if srcs.is_empty() {
            b"none".to_vec()
        } else {
            srcs.iter()
                .map(Src::said)
                .collect::<Vec<_>>()
                .join(&b"; "[..])
        }
    ));
    v.push(cat!(
        "  laid over the build box's /usr from the repositories (--pkg): ",
        if from_repos.is_empty() {
            b"nothing (the host has what it needs)".to_vec()
        } else {
            from_repos.join(&b", "[..])
        }
    ));
    if !from_aur.is_empty() {
        v.push(cat!(
            "  and omabox's own AUR builds: ",
            from_aur.join(&b", "[..])
        ));
    }
    v.push(
        b"  the build: makepkg as the box's user in a plain box with no network (--net isolated), never on your host, never root; makepkg checks the checksums of the sources the PKGBUILD lists (one that only .SRCINFO lists is fetched and not checked)"
            .to_vec(),
    );
    v
}

/// The review gate: a build only with the go for the very commit shown (REVIEWED, the commit the
/// caller read; COMMIT, the one shown and to be built; LATEST, the AUR's newest). Ok: the notes to
/// say before building; Err: the lines that say why nothing is built and how to give the go.
pub fn gate(
    reviewed: Option<&[u8]>,
    commit: &[u8],
    latest: &[u8],
    s: &SrcInfo,
) -> Result<Vec<Vec<u8>>, Vec<Vec<u8>>> {
    let first = s.pkgnames.first().map_or(&s.pkgbase, |n| n);
    match reviewed {
        Some(r) if r == commit && commit_ok(r) => Ok(if commit == latest {
            Vec::new()
        } else {
            vec![cat!(
                "note: aur build: the AUR has a newer commit, ",
                latest,
                ": building ",
                commit,
                ", the one you read"
            )]
        }),
        _ => Err(vec![
            cat!(
                "reading its PKGBUILD (and every file beside it) is yours or your agent's: the box contains what it does, but it runs what it says, and what it makes goes into the boxes you start with --pkg aur/",
                first
            ),
            cat!(
                "not built. Once read: omabox aur build ",
                s.pkgbase,
                " --reviewed ",
                commit
            ),
        ]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PFETCH: &[u8] = b"pkgbase = pfetch
\tpkgdesc = A pretty system information tool written in POSIX sh.
\tpkgver = 1.11.0
\tpkgrel = 1
\turl = https://github.com/Un1q32/pfetch
\tarch = any
\tlicense = MIT
\tprovides = pfetch
\tconflicts = pfetch-git
\tsource = pfetch-1.11.0.tar.gz::https://github.com/Un1q32/pfetch/archive/1.11.0.tar.gz
\tsha256sums = 5098c9d359a4b33bea27c8740b7ceeef0f3ba83daf4d2a6de9ffdb3f6ab8a3d9

pkgname = pfetch
";

    #[test]
    fn srcinfo_read() {
        let s = parse_srcinfo(PFETCH, b"x86_64").unwrap();
        assert_eq!(s.pkgbase, b"pfetch");
        assert_eq!(s.version, b"1.11.0-1");
        assert_eq!(s.pkgnames, vec![b"pfetch".to_vec()]);
        assert!(s.build_needs().is_empty());
        assert_eq!(s.sources.len(), 1);
        // a split package, arch-specific keys, an epoch, per-package depends
        let split = b"pkgbase = foo\n\tpkgver = 2.0\n\tpkgrel = 3\n\tepoch = 1\n\tarch = x86_64\n\tarch = aarch64\n\
\tmakedepends = meson\n\tmakedepends = cmake>=3.20\n\tdepends = glib2\n\tdepends_aarch64 = arm-only\n\
\tdepends_x86_64 = x86-only\n\tcheckdepends = python-pytest\n\tsource = a.patch\n\tsource_aarch64 = https://e.example/arm.tar.gz\n\
\tsource_x86_64 = https://e.example/x86.tar.gz\n\tvalidpgpkeys = ABCDEF\n\n\
pkgname = libfoo\n\tdepends = libbar\n\npkgname = foo-tools\n\tdepends = glib2\n";
        let s = parse_srcinfo(split, b"x86_64").unwrap();
        assert_eq!(s.version, b"1:2.0-3");
        assert_eq!(s.pkgnames, vec![b"libfoo".to_vec(), b"foo-tools".to_vec()]);
        assert_eq!(
            s.depends,
            vec![b"glib2".to_vec(), b"x86-only".to_vec(), b"libbar".to_vec()]
        );
        assert_eq!(
            s.build_needs(),
            vec![
                b"glib2".to_vec(),
                b"x86-only".to_vec(),
                b"libbar".to_vec(),
                b"meson".to_vec(),
                b"cmake>=3.20".to_vec(),
                b"python-pytest".to_vec()
            ]
        );
        assert_eq!(
            s.sources,
            vec![
                b"a.patch".to_vec(),
                b"https://e.example/x86.tar.gz".to_vec()
            ]
        );
        assert_eq!(s.validpgpkeys, vec![b"ABCDEF".to_vec()]);
        assert!(
            parse_srcinfo(split, b"riscv64")
                .unwrap_err()
                .ends_with(b"not this machine's riscv64")
        );
        for bad in [
            &b""[..],
            b"pkgbase = x\n\tpkgver = 1\n",
            b"pkgbase = x\n\tpkgver = 1\n\tpkgrel = 1\n\tarch = any\n",
            b"pkgbase = x\n\tpkgver = 1;rm\n\tpkgrel = 1\n\tarch = any\npkgname = x\n",
            b"pkgbase = x\n\tpkgver = 1\n\tpkgrel = 1\n\tarch = any\npkgname = ../x\n",
            b"pkgbase = x\nno equals here\n",
            b"pkgbase = x\npkgbase = y\n",
        ] {
            assert!(
                parse_srcinfo(bad, b"x86_64").is_err(),
                "{}",
                String::from_utf8_lossy(bad)
            );
        }
        assert_eq!(dep_name(b"cmake>=3.20"), b"cmake");
        assert_eq!(dep_name(b"libfoo.so=1-64"), b"libfoo.so");
    }

    #[test]
    fn sources_planned() {
        let s = parse_srcinfo(PFETCH, b"x86_64").unwrap();
        assert_eq!(
            plan_sources(&s, &[]).unwrap(),
            vec![Src::File {
                name: b"pfetch-1.11.0.tar.gz".to_vec(),
                url: b"https://github.com/Un1q32/pfetch/archive/1.11.0.tar.gz".to_vec()
            }]
        );
        assert_eq!(
            plan_source(b"qt6-m3shapes-git::git+https://github.com/soramanew/m3shapes.git")
                .unwrap(),
            Src::Git {
                name: b"qt6-m3shapes-git".to_vec(),
                url: b"https://github.com/soramanew/m3shapes.git".to_vec(),
                pin: Vec::new()
            }
        );
        assert_eq!(
            plan_source(b"git+https://github.com/x/repo.git#tag=v1?signed").unwrap(),
            Src::Git {
                name: b"repo".to_vec(),
                url: b"https://github.com/x/repo.git".to_vec(),
                pin: b"tag=v1".to_vec()
            }
        );
        assert_eq!(
            plan_source(b"https://github.com/googlefonts/rubik/raw/e33/fonts/variable/Rubik%5Bwght%5D.ttf").unwrap(),
            Src::File {
                name: b"Rubik%5Bwght%5D.ttf".to_vec(),
                url: b"https://github.com/googlefonts/rubik/raw/e33/fonts/variable/Rubik%5Bwght%5D.ttf".to_vec()
            }
        );
        assert!(
            plan_source(b"qt6-m3shapes-git::git+https://github.com/soramanew/m3shapes.git")
                .unwrap()
                .said()
                .ends_with(b"which the PKGBUILD does not pin)")
        );
        assert_eq!(
            plan_source(b"fix.patch").unwrap(),
            Src::Local(b"fix.patch".to_vec())
        );
        for bad in [
            &b"ftp://e.example/x.tar.gz"[..],
            b"file:///etc/passwd",
            b"git+ssh://git@github.com/x/y.git",
            b"git+file:///home/u/secret",
            b"git://e.example/x.git",
            b"svn+https://e.example/x",
            b"https://127.0.0.1:8080/api",
            b"https://[::1]/x",
            b"http://localhost/x",
            b"http://router/x",
            b"https://box.local/x",
            b"https://user:pw@e.example/x",
            b"https://e.example/",
            b"https://localhost./x",
            b"https://github.com./x",
            b"https://e..example/x",
            b"https://e.example:0/x",
            b"https://e.example:99999/x",
            b"../x.patch",
            b".hidden",
        ] {
            assert!(
                plan_source(bad).is_err(),
                "{}",
                String::from_utf8_lossy(bad)
            );
        }
        assert!(host_ok(b"https://codeload.github.com:443/x").is_ok());
        // two sources under one name, differing
        let mut s2 = s.clone();
        s2.sources
            .push(b"pfetch-1.11.0.tar.gz::https://e.example/other.tar.gz".to_vec());
        assert!(plan_sources(&s2, &[]).is_err());
        s2.sources.pop();
        s2.sources.push(s.sources[0].clone());
        assert_eq!(plan_sources(&s2, &[]).unwrap().len(), 1);
    }

    /// Finding 933: no fetched source takes the name of a file of the recipe that was read.
    #[test]
    fn source_never_over_the_recipe() {
        let files: Vec<Vec<u8>> = [&b"PKGBUILD"[..], b".SRCINFO", b"x.install", b"sub"]
            .iter()
            .map(|f| f.to_vec())
            .collect();
        let plan = |src: &[u8], files: &[Vec<u8>]| {
            let s = SrcInfo {
                sources: vec![src.to_vec()],
                ..SrcInfo::default()
            };
            plan_sources(&s, files)
        };
        for bad in [
            &b"PKGBUILD::https://e.example/x"[..],
            b"https://e.example/PKGBUILD",
            b"./PKGBUILD::https://e.example/x",
            b"a/b/PKGBUILD::https://e.example/x",
            b"pkgbuild::https://e.example/x",
            b".SRCINFO::https://e.example/x",
            b"x.install::https://e.example/x",
            b"X.install::https://e.example/x",
            b"https://e.example/d/x.install",
            b"sub::https://e.example/x",
            b"PKGBUILD::git+https://e.example/x.git",
            b"git+https://e.example/x.install.git#tag=1",
        ] {
            assert!(
                plan(bad, &files).is_err(),
                "{}",
                String::from_utf8_lossy(bad)
            );
        }
        let e = plan(b"x.install::https://e.example/x", &files).unwrap_err();
        assert_eq!(
            String::from_utf8_lossy(&e),
            "a source would replace the recipe's own x.install, the one to read: x.install::https://e.example/x"
        );
        // (the names makepkg reads, whether the tree has them or not)
        assert!(plan(b"PKGBUILD::https://e.example/x", &[]).is_err());
        // the recipe's own file as a source, and a fetched one of another name
        assert!(plan(b"x.install", &files).is_ok());
        assert!(plan(b"x.install.in::https://e.example/x", &files).is_ok());
    }

    /// Finding 933: the recipe shown and the one built are the commit's blobs, whatever its
    /// .gitattributes has git's checkout or archive do to them (its text in another encoding, a
    /// keyword, line ends, a file left out); the top names are as they are, unquoted.
    #[test]
    fn recipe_files_are_its_blobs() {
        let base = std::env::temp_dir().join(format!("omabox-t933-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("r/sub")).unwrap();
        let at = |n: &str| base.join(n).as_os_str().as_encoded_bytes().to_vec();
        let dir = at("r");
        let recipe = "# $Format:%B$ $Id$\npkgname=x\npkgdesc=\"a \u{201c};X=1;: \u{201c}\"\n";
        let files = [
            ("PKGBUILD", recipe),
            ("x.install", "x\n"),
            ("sub/f", "$Id$\nx\n"),
            ("\u{e9}.patch", "x\n"),
            (".gitignore", "*\n"),
        ];
        let commit = |m: &[u8]| {
            let who: [&[u8]; 4] = [
                b"-c",
                b"user.name=t",
                b"-c",
                b"user.email=t@example.invalid",
            ];
            let what: [&[u8]; 6] = [b"commit", b"-q", b"-m", m, b"-m", b"pkgname=other"];
            git_out(&dir, &[&who[..], &what[..]].concat()).unwrap();
        };
        for (f, t) in files {
            std::fs::write(base.join("r").join(f), t).unwrap();
        }
        let x = std::os::unix::fs::PermissionsExt::from_mode(0o755);
        std::fs::set_permissions(base.join("r/x.install"), x).unwrap();
        git_out(&dir, &[b"init", b"-q"]).unwrap();
        git_out(&dir, &[b"add", b"-A", b"-f"]).unwrap();
        commit(b"a");
        // (the attributes alone in a commit of their own, as the files are then left by a checkout)
        let attrs = "[attr]all export-subst ident text eol=crlf working-tree-encoding=ASCII//TRANSLIT\n\
                     * all\nx.install export-ignore\nsub export-ignore\n";
        std::fs::write(base.join("r/.gitattributes"), attrs).unwrap();
        git_out(&dir, &[b"add", b"-f", b".gitattributes"]).unwrap();
        commit(b"b");
        assert_eq!(
            top_names(&dir, b"HEAD").unwrap(),
            [
                &b".gitattributes"[..],
                b".gitignore",
                b"PKGBUILD",
                b"sub",
                b"x.install",
                "\u{e9}.patch".as_bytes()
            ]
        );
        let head = git_out(&dir, &[b"rev-parse", b"HEAD"]).unwrap();
        let head = head.trim_ascii();
        // (left in the clone by its reader, or an older omabox: gone)
        std::fs::write(base.join("r/PKGBUILD"), "another").unwrap();
        std::fs::create_dir(base.join("r/junk")).unwrap();
        std::fs::create_dir(base.join("b")).unwrap();
        show_files(&dir, head).unwrap();
        write_files(&dir, head, &at("b")).unwrap();
        for d in ["r", "b"] {
            for (f, t) in files.into_iter().chain([(".gitattributes", attrs)]) {
                let got = std::fs::read(base.join(d).join(f)).unwrap();
                assert_eq!(String::from_utf8_lossy(&got), t, "{d}/{f}");
            }
            let m = std::fs::metadata(base.join(d).join("x.install")).unwrap();
            assert!(std::os::unix::fs::PermissionsExt::mode(&m.permissions()) & 0o100 != 0);
        }
        assert!(!base.join("r/junk").exists() && base.join("r/.git").is_dir());
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// What git says of a recipe (finding 935): more on stderr than a pipe holds hangs nothing, and
    /// a file of any size is not taken whole.
    #[test]
    fn git_drained_and_capped() {
        if !crate::exec::executable_on_path(b"git") {
            return;
        }
        let d = std::env::temp_dir().join(format!("omabox-gitsaid-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let dir = shell::bytes(&d).to_vec();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let flood = b"alias.flood=!seq 100000 >&2; echo last >&2; exit 1";
            let e = git_out(&dir, &[b"-c", flood, b"flood"]);
            let z = b"alias.big=!head -c 70000000 /dev/zero";
            tx.send((e, git_out(&dir, &[b"-c", z, b"big"]).map(|o| o.len())))
        });
        let r = rx.recv_timeout(std::time::Duration::from_secs(30));
        let (e, big) = r.expect("git hangs on its stderr");
        assert_eq!(e.unwrap_err(), b"last");
        assert_eq!(big.unwrap_err(), b"what git says of it is over 64 MiB");
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// The paths omabox writes a recipe's files at: never out of the folder, nor in its .git.
    #[test]
    fn recipe_paths_held() {
        let t = |mode: &str, path: &str| {
            tree_files(format!("{mode} 1234\t{path}\0").as_bytes()).map(|v| v.len())
        };
        for good in ["PKGBUILD", "sub/f", ".gitignore", "a\nb", "..x"] {
            assert_eq!(t("100644 blob", good), Ok(1), "{good}");
        }
        for bad in [
            "../x",
            "a/../../x",
            "/x",
            ".git/config",
            "sub/.GIT/x",
            "a//b",
            "./x",
            "",
        ] {
            assert!(t("100644 blob", bad).is_err(), "{bad}");
        }
        assert!(t("120000 blob", "x").is_err() && t("160000 commit", "x").is_err());
    }

    /// What a recipe says reaches the terminal without its control characters.
    #[test]
    fn srcinfo_errors_plain() {
        let e = |t: &str| String::from_utf8(parse_srcinfo(t.as_bytes(), b"x86_64").unwrap_err());
        assert!(
            e("pkgbase \u{1b}[2J\u{9b}x")
                .unwrap()
                .ends_with("read: pkgbase ?[2J?x")
        );
        assert!(e("a\u{1b}b = \u{9b}x").unwrap().ends_with("in a?b"));
    }

    #[test]
    fn addresses_classified() {
        use std::net::IpAddr;
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        for good in [
            "1.1.1.1",
            "140.82.112.3",
            "100.63.255.255",
            "100.128.0.1",
            "172.15.255.255",
            "172.32.0.1",
            "192.0.1.1",
            "192.169.0.1",
            "198.17.255.255",
            "198.20.0.1",
            "223.255.255.255",
            "2606:4700::1111",
            "2a00:1450:4001::1",
            "2001:4860:4860::8888",
            "2001:200::1",
            "::ffff:1.1.1.1",
            "64:ff9b::808:808",
            "2002:0808:0808::1",
        ] {
            assert!(addr_global(ip(good)), "{good}");
        }
        for bad in [
            // IPv4: this network, private, shared, loopback, link-local, IETF, documentation,
            // 6to4 relay, benchmarking, multicast, reserved, broadcast
            "0.0.0.0",
            "0.1.2.3",
            "10.0.0.1",
            "10.255.255.255",
            "100.64.0.1",
            "100.127.255.254",
            "127.0.0.1",
            "127.8.9.10",
            "169.254.169.254",
            "172.16.0.1",
            "172.31.255.255",
            "192.0.0.8",
            "192.0.2.1",
            "192.88.99.1",
            "192.168.15.1",
            "198.18.0.1",
            "198.19.255.255",
            "198.51.100.7",
            "203.0.113.9",
            "224.0.0.251",
            "239.255.255.250",
            "240.0.0.1",
            "255.255.255.255",
            // IPv6: unspecified, loopback, IPv4-compatible, discard, ULA, link-local, site-local,
            // multicast, local-use NAT64, Teredo, benchmarking, documentation (both)
            "::",
            "::1",
            "::127.0.0.1",
            "100::1",
            "fc00::1",
            "fd12:3456::1",
            "fe80::1",
            "febf::1",
            "fec0::1",
            "ff02::1",
            "ff0e::1",
            "64:ff9b:1::1",
            "2001::1",
            "2001:2::1",
            "2001:db8::1",
            "3fff::1",
            "3fff:fff::1",
            // the IPv4-carrying forms of local addresses
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "::ffff:192.168.1.1",
            "::ffff:100.64.0.1",
            "::ffff:169.254.169.254",
            "64:ff9b::7f00:1",
            "64:ff9b::a00:1",
            "2002:7f00:0001::1",
            "2002:c0a8:0101::1",
        ] {
            assert!(!addr_global(ip(bad)), "{bad}");
        }
    }

    #[test]
    fn sources_pinned() {
        use std::net::IpAddr;
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        let answer = |v: Vec<&'static str>| {
            move |_: &str, _: u16| -> std::io::Result<Vec<IpAddr>> {
                Ok(v.iter().map(|s| s.parse().unwrap()).collect())
            }
        };
        let public = answer(vec!["140.82.112.3", "2606:50c0:8000::153", "140.82.112.3"]);
        let p = pin_url(b"https://GitHub.com/x/y/archive/1.tar.gz", &public).unwrap();
        assert_eq!(
            p,
            Pin {
                host: b"github.com".to_vec(),
                port: 443,
                addrs: vec![ip("140.82.112.3"), ip("2606:50c0:8000::153")]
            }
        );
        assert_eq!(
            p.entry(),
            b"github.com:443:140.82.112.3,[2606:50c0:8000::153]"
        );
        let p = pin_url(b"http://e.example.org:8443/x", &public).unwrap();
        assert_eq!(
            (p.port, &p.entry()[..17]),
            (8443, &b"e.example.org:844"[..])
        );
        assert_eq!(
            pin_url(b"http://e.example.org/x", &public).unwrap().port,
            80
        );
        // a public-looking name the DNS points at the host or the LAN: refused, named
        for local in [
            vec!["127.0.0.1"],
            vec!["::1"],
            vec!["192.168.15.1"],
            vec!["140.82.112.3", "10.0.0.5"],
            vec!["::ffff:127.0.0.1"],
            vec![],
        ] {
            let what = format!("{local:?}");
            let e = pin_url(b"https://mirror.example.org/x.tar.gz", &answer(local)).unwrap_err();
            let e = String::from_utf8_lossy(&e).into_owned();
            assert!(
                e.contains("not an address on the internet") || e.contains("no address"),
                "{what}: {e}"
            );
            assert!(e.contains("mirror.example.org"), "{e}");
        }
        let failing = |_: &str, _: u16| -> std::io::Result<Vec<IpAddr>> {
            Err(std::io::Error::other("no such host"))
        };
        assert!(pin_url(b"https://e.example.org/x", &failing).is_err());
        // the system's resolver: localhost is the host's own loopback (/etc/hosts), and the
        // check refuses it whatever the URL's checks said (they refuse that name first)
        let e = addrs_checked(b"localhost", 443, &system_resolve).unwrap_err();
        let e = String::from_utf8_lossy(&e).into_owned();
        assert!(e.contains("127.0.0.1") || e.contains("::1"), "{e}");
    }

    #[test]
    fn refused_fetches_nothing() {
        let d = std::env::temp_dir().join(format!("omabox-aurfetch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let out = cat!(d.to_string_lossy().as_bytes(), "/x.tar.gz");
        let asked = std::cell::Cell::new(0);
        let loopback = |_: &str, _: u16| -> std::io::Result<Vec<std::net::IpAddr>> {
            asked.set(asked.get() + 1);
            Ok(vec!["127.0.0.1".parse().unwrap()])
        };
        // (refused before curl or git runs: no file, no part, nothing in the folder)
        let e = fetch_file(b"https://pkgs.example.org/x.tar.gz", &out, &loopback).unwrap_err();
        assert!(String::from_utf8_lossy(&e).contains("resolves to 127.0.0.1"));
        let e = clone_mirror(b"https://git.example.org/x.git", &out, &loopback).unwrap_err();
        assert!(String::from_utf8_lossy(&e).contains("resolves to 127.0.0.1"));
        assert_eq!(asked.get(), 2);
        // an address or a local name: refused before anything is resolved
        assert!(fetch_file(b"http://127.0.0.1:8080/x", &out, &loopback).is_err());
        assert!(clone_mirror(b"https://localhost./x.git", &out, &loopback).is_err());
        assert_eq!(asked.get(), 2);
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn recipe_tree() {
        assert!(
            tree_ok(b"100644 blob ab\tPKGBUILD\n100644 blob cd\t.SRCINFO\n100755 blob ef\tx.sh\n")
                .is_ok()
        );
        assert!(
            tree_ok(b"120000 blob ab\tPKGBUILD\n")
                .unwrap_err()
                .starts_with(b"the recipe has a link")
        );
        assert!(tree_ok(b"160000 commit ab\tsub\n").is_err());
    }

    #[test]
    fn names_and_commits() {
        assert!(name_ok(b"pfetch") && name_ok(b"qt6-m3shapes-git") && name_ok(b"libc++"));
        assert!(!name_ok(b"a/b") && !name_ok(b"-x") && !name_ok(b"") && !name_ok(b"x y"));
        assert!(commit_ok(b"635e8660af39484a65f39ebf49eb8b859887baf9"));
        assert!(!commit_ok(b"635e866") && !commit_ok(b"635E8660AF39484A65F39EBF49EB8B859887BAF9"));
        assert!(!commit_ok(b"zz5e8660af39484a65f39ebf49eb8b859887baf9"));
    }

    /// The record: what built it, the commit, unsigned; read back as written; anything else refused.
    #[test]
    fn record_marks_the_build() {
        let b = Built {
            name: b"pfetch".to_vec(),
            pkgbase: b"pfetch".to_vec(),
            version: b"1.11.0-1".to_vec(),
            commit: b"635e8660af39484a65f39ebf49eb8b859887baf9".to_vec(),
            file: b"pfetch-1.11.0-1-any.pkg.tar.zst".to_vec(),
            sha256: [b'a'; 64].to_vec(),
            built: b"2026-12-08 13:00".to_vec(),
            provides: vec![b"pfetch-bin=1".to_vec()],
            depends: vec![b"sh".to_vec()],
        };
        let t = b.text();
        let s = String::from_utf8_lossy(&t);
        assert!(s.starts_with("omabox-aur 1\n"));
        assert!(s.contains("\nfrom https://aur.archlinux.org/pfetch.git\n"));
        assert!(s.contains("\ncommit 635e8660af39484a65f39ebf49eb8b859887baf9\n"));
        assert!(s.contains("\nsigned no "));
        assert_eq!(Built::parse(&t), Some(b.clone()));
        assert!(b.provides_dep(b"pfetch>=1") && b.provides_dep(b"pfetch-bin"));
        assert!(!b.provides_dep(b"neofetch"));
        // not omabox's, or a part missing or wrong: no record
        assert_eq!(Built::parse(&t[4..]), None);
        let no_commit = String::from_utf8_lossy(&t).replace("commit 635e", "commit zz5e");
        assert_eq!(Built::parse(no_commit.as_bytes()), None);
        let other_file = String::from_utf8_lossy(&t).replace("file pfetch-", "file other-");
        assert_eq!(Built::parse(other_file.as_bytes()), None);
        let climbing = String::from_utf8_lossy(&t).replace("file pfetch-1", "file ../pfetch-1");
        assert_eq!(Built::parse(climbing.as_bytes()), None);
    }

    /// A recipe NAME that depends on DEPS and is made with MAKE, a package of each of PARTS.
    fn recipe(parts: &[&str], deps: &[&str], make: &[&str]) -> SrcInfo {
        let v = |l: &[&str]| l.iter().map(|d| d.as_bytes().to_vec()).collect::<Vec<_>>();
        SrcInfo {
            pkgbase: parts[0].into(),
            pkgnames: v(parts),
            depends: v(deps),
            makedepends: v(make),
            ..SrcInfo::default()
        }
    }

    fn made(name: &str, deps: &[&str], provides: &[&str]) -> Built {
        let v = |l: &[&str]| l.iter().map(|d| d.as_bytes().to_vec()).collect::<Vec<_>>();
        Built {
            name: name.into(),
            depends: v(deps),
            provides: v(provides),
            ..Built::default()
        }
    }

    /// needs() on a host that has HOST: (repository names with who needs each, AUR builds).
    fn needs_on(host: &[&str], s: &SrcInfo, built: &[Built]) -> (Vec<String>, Vec<String>) {
        needs_with(host, s, &[], built)
    }

    fn needs_with(
        host: &[&str],
        s: &SrcInfo,
        made: &[Built],
        built: &[Built],
    ) -> (Vec<String>, Vec<String>) {
        let mut asked = 0;
        let n = needs(s, made, built, &mut |deps| {
            asked += 1;
            assert!(asked < 50, "needs() does not end");
            Ok(deps
                .iter()
                .filter(|d| !host.iter().any(|h| h.as_bytes() == dep_name(d)))
                .cloned()
                .collect())
        })
        .unwrap();
        let t = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        let repos = n.repos.iter().map(|(r, by)| match by.is_empty() {
            true => t(r),
            false => format!("{} for {}", t(r), t(by)),
        });
        (repos.collect(), n.from_aur.iter().map(|a| t(a)).collect())
    }

    /// #677: what an AUR build needs is needed too, to the end; each once, and a cycle ends.
    #[test]
    fn needs_followed_to_the_end() {
        let host = ["base-devel", "glibc"];
        let shell = recipe(&["shell"], &["cli", "glibc"], &["ninja"]);
        let built = [
            made("cli", &["glibc", "lib>=2", "fuzzel"], &[]),
            made("colour", &["cli", "lib", "pillow", "shell-extra"], &[]),
            made("lib", &["colour", "fuzzel", "ninja"], &[]),
        ];
        let (repos, aur) = needs_on(&host, &shell, &built);
        assert_eq!(aur, ["cli", "lib", "colour"]);
        assert_eq!(
            repos,
            [
                "ninja",
                "fuzzel for cli",
                "pillow for colour",
                "shell-extra for colour"
            ]
        );
        // what the host has is not followed
        let (repos, aur) = needs_on(&["base-devel", "glibc", "cli", "ninja"], &shell, &built);
        assert_eq!((repos, aur), (vec![], vec![]));
    }

    /// #677: a split recipe's packages need each other: made by the build, not needed by it. One it is
    /// made with (a compiler built by itself) is.
    #[test]
    fn needs_not_its_own() {
        let ftxui = recipe(&["ftxui", "ftxui-examples"], &["glibc", "ftxui=7"], &[]);
        let host = ["base-devel", "glibc"];
        assert_eq!(needs_on(&host, &ftxui, &[]), (vec![], vec![]));
        // (nor the one of an earlier build)
        let old = [made("ftxui", &[], &[])];
        assert_eq!(needs_on(&host, &ftxui, &old), (vec![], vec![]));
        let own = recipe(&["lang"], &["lang"], &["lang"]);
        assert_eq!(needs_on(&host, &own, &[]).0, ["lang"]);
    }

    /// #677: nor is what one of its packages provides (a split -git recipe), with a build of the plain
    /// one kept or not; made with it, it is.
    #[test]
    fn needs_not_what_it_provides() {
        let info = |base: &str| {
            let t = format!(
                "pkgbase = r-git\n\tpkgver = 2\n\tpkgrel = 1\n\tarch = any\n{base}\n\
pkgname = r-git\n\tprovides = r=2\n\tprovides_x86_64 = r-x86\n\tprovides_aarch64 = r-arm\n\n\
pkgname = r-tools-git\n\tdepends = r>=2\n\tdepends = r-x86\n\tdepends = r-arm\n"
            );
            parse_srcinfo(t.as_bytes(), b"x86_64").unwrap()
        };
        let old = [made("r", &[], &[])];
        for built in [&[][..], &old] {
            let (repos, aur) = needs_on(&["base-devel"], &info(""), built);
            assert_eq!((repos, aur), (vec!["r-arm".into()], vec![]));
        }
        let (_, aur) = needs_on(&["base-devel"], &info("\tmakedepends = r\n"), &old);
        assert_eq!(aur, ["r"]);
    }

    /// #677: with builds just made laid in, what they provide is not taken from an older build, though
    /// another one laid in needs it.
    #[test]
    fn needs_not_what_was_made() {
        let new = [made("r-git", &["cli"], &["r"])];
        let built = [
            made("cli", &["r", "lib"], &[]),
            made("lib", &[], &[]),
            made("r", &[], &[]),
            new[0].clone(),
        ];
        let s = recipe(&["r-git"], &["cli"], &[]);
        let (repos, aur) = needs_with(&["base-devel"], &s, &new, &built);
        assert_eq!((repos, aur), (vec![], vec!["cli".into(), "lib".into()]));
        // (for the build itself nothing is made yet: cli needs the older one)
        assert_eq!(needs_on(&["base-devel"], &s, &built).1, ["cli", "r", "lib"]);
    }

    /// A build of that very name before one that says it provides it; one laid in already before both.
    #[test]
    fn needs_one_provider() {
        let built = [
            made("a-lib-git", &[], &["lib=9"]),
            made("cli", &["lib"], &[]),
            made("lib", &[], &[]),
        ];
        let s = recipe(&["shell"], &["cli", "lib"], &[]);
        let (repos, aur) = needs_on(&["base-devel"], &s, &built);
        assert_eq!((repos, aur), (vec![], vec!["cli".into(), "lib".into()]));
        let s = recipe(&["shell"], &["a-lib-git", "cli"], &[]);
        let (_, aur) = needs_on(&["base-devel"], &s, &built);
        assert_eq!(aur, ["a-lib-git", "cli"]);
    }

    /// No go, or a go for another commit: nothing is built, and the line says how to give it.
    #[test]
    fn gate_wants_the_go() {
        let s = parse_srcinfo(PFETCH, b"x86_64").unwrap();
        let c = b"635e8660af39484a65f39ebf49eb8b859887baf9";
        let other = b"1111111111111111111111111111111111111111";
        let no = gate(None, c, c, &s).unwrap_err();
        let text = String::from_utf8_lossy(&no.join(&b"\n"[..])).to_string();
        assert!(text.contains("is yours or your agent's"), "{text}");
        assert!(
            text.ends_with("not built. Once read: omabox aur build pfetch --reviewed 635e8660af39484a65f39ebf49eb8b859887baf9"),
            "{text}"
        );
        assert!(
            gate(Some(other), c, c, &s).is_err(),
            "a go for another commit"
        );
        assert!(
            gate(Some(b"635e866"), b"635e866", c, &s).is_err(),
            "a short commit"
        );
        assert_eq!(gate(Some(c), c, c, &s).unwrap(), Vec::<Vec<u8>>::new());
        // (the go for an older commit: that one is built, the newer one said)
        let n = gate(Some(c), c, other, &s).unwrap();
        assert!(n[0].ends_with(b", the one you read"));
    }

    #[test]
    fn pkginfo_lists() {
        let info = b"pkgname = pfetch\npkgver = 1.11.0-1\ndepend = sh\ndepend = coreutils>=9\nprovides = pfetch\n";
        assert_eq!(
            pkginfo_values(info, b"depend"),
            vec![b"sh".to_vec(), b"coreutils>=9".to_vec()]
        );
        assert_eq!(pkginfo_values(info, b"provides"), vec![b"pfetch".to_vec()]);
        assert!(pkginfo_values(info, b"conflict").is_empty());
    }

    #[test]
    fn review_says_what_and_whose() {
        let s = parse_srcinfo(PFETCH, b"x86_64").unwrap();
        let srcs = plan_sources(&s, &[]).unwrap();
        let t = review_text(&Review {
            s: &s,
            dir: b"/c/aur/git/pfetch",
            commit: b"635e8660af39484a65f39ebf49eb8b859887baf9",
            date: b"2026-06-10",
            files: &[b"PKGBUILD".to_vec(), b".SRCINFO".to_vec()],
            srcs: &srcs,
            from_repos: &[],
            from_aur: &[],
        });
        let all = String::from_utf8_lossy(&t.join(&b"\n"[..])).to_string();
        assert!(all.contains("aur: pfetch 1.11.0-1, the AUR's commit 635e8660af39484a65f39ebf49eb8b859887baf9 (2026-06-10)"), "{all}");
        assert!(
            all.contains("its recipe: /c/aur/git/pfetch/PKGBUILD, with .SRCINFO"),
            "{all}"
        );
        assert!(
            all.contains(
                "https://github.com/Un1q32/pfetch/archive/1.11.0.tar.gz (as pfetch-1.11.0.tar.gz)"
            ),
            "{all}"
        );
        assert!(all.contains("no network (--net isolated)"), "{all}");
    }
}
