//! What else drew on a box's GPU while `gpu` or `frames` measured (#499, finding 787): the other
//! boxes rendering on it, with their engine time over the same span, and the desktop when it is on
//! that GPU too. Read as `gpu` reads a box's own figures, from DRM fdinfo (`drm-pdev`, the GPU's PCI
//! slot; `drm-client-id`; `drm-engine-*`, ns busy), for every process this user can read, two
//! snapshots apart; a process is told by its pid namespace: the measured box's, another box's
//! (`list_names`), or the caller's own, which is the desktop's. The desktop's compositor is the
//! process of the caller's namespace holding a card node (`/dev/dri/cardN`) of that GPU: a box never
//! gets one (S1). Everything is read from /proc; nothing is asked of any session, box or desktop.

use crate::boxes::{BoxPid, box_pid, list_names};
use crate::cat;
use crate::exit::Ctx;
use crate::gpu::render_slot;
use crate::procfs;
use crate::shell;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

/// One DRM client, as one process holds it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Client {
    /// The pid namespace of the process holding it.
    pub ns: Vec<u8>,
    /// The GPU's PCI slot (drm-pdev).
    pub pdev: Vec<u8>,
    /// drm-client-id: a client shared by several fds or processes counts once.
    pub cid: Vec<u8>,
    /// The ns its engines were busy, all of them summed.
    pub busy: u64,
    /// Whether it had any drm-engine-* line (NVIDIA's driver keeps none: finding 77).
    pub engines: bool,
}

/// A card node held by a process: its namespace, its comm, the GPU's slot.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    pub ns: Vec<u8>,
    pub comm: Vec<u8>,
    pub slot: Vec<u8>,
}

/// Every DRM client and card node this user's processes hold, at a time (CLOCK_MONOTONIC ns).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snap {
    pub t: i64,
    pub clients: Vec<Client>,
    pub cards: Vec<Card>,
    /// Each process holding a GPU node (/dev/dri/*, /dev/nvidia*): its pid and pid namespace, so
    /// that nvidia-smi pmon's pids are told by namespace even when the process is gone by the end.
    pub pids: Vec<(Vec<u8>, Vec<u8>)>,
}

/// parse_fdinfo: a DRM fd's fdinfo as (pdev, client id, ns busy over all engines, any engine line);
/// None when it is no DRM client's.
pub fn parse_fdinfo(text: &[u8]) -> Option<(Vec<u8>, Vec<u8>, u64, bool)> {
    let (mut pdev, mut cid, mut busy, mut eng) = (Vec::new(), Vec::new(), 0u64, false);
    for l in text.split(|&c| c == b'\n') {
        let Some(colon) = l.iter().position(|&c| c == b':') else {
            continue;
        };
        let (k, v) = (&l[..colon], l[colon + 1..].trim_ascii());
        match k {
            b"drm-pdev" => pdev = v.to_vec(),
            b"drm-client-id" => cid = v.to_vec(),
            _ if k.starts_with(b"drm-engine-") && !k.starts_with(b"drm-engine-capacity-") => {
                let n = v.split(|&c| c == b' ').next().unwrap_or_default();
                if let Some(n) = std::str::from_utf8(n)
                    .ok()
                    .and_then(|n| n.parse::<u64>().ok())
                {
                    busy = busy.saturating_add(n);
                    eng = true;
                }
            }
            _ => {}
        }
    }
    (!cid.is_empty()).then_some((pdev, cid, busy, eng))
}

/// The /proc of this machine as seen from here: every DRM client and card node.
pub fn snap() -> Snap {
    let mut s = Snap {
        t: crate::cmd::frames::monotonic_ns(),
        ..Snap::default()
    };
    let mut seen: HashSet<(Vec<u8>, Vec<u8>)> = HashSet::new();
    for p in shell::glob(std::path::Path::new("/proc"), false) {
        if !p.iter().all(u8::is_ascii_digit) {
            continue;
        }
        let Some(ns) = procfs::pidns(&p) else {
            continue;
        };
        let fd_dir = cat!("/proc/", p, "/fd");
        let Ok(rd) = std::fs::read_dir(shell::path(&fd_dir)) else {
            continue;
        };
        let mut held = false;
        for e in rd.flatten() {
            let Ok(t) = std::fs::read_link(e.path()) else {
                continue;
            };
            let t = shell::bytes(&t);
            if t.starts_with(b"/dev/nvidia") || t.starts_with(b"/dev/dri/") {
                if !held {
                    s.pids.push((p.clone(), ns.clone()));
                }
                held = true;
            }
            let Some(node) = t.strip_prefix(b"/dev/dri/") else {
                continue;
            };
            if node.starts_with(b"card") {
                let comm = std::fs::read(shell::path(&cat!("/proc/", p, "/comm")))
                    .map(|c| shell::strip_nl(&c))
                    .unwrap_or_default();
                let slot = render_slot(t);
                if !s
                    .cards
                    .iter()
                    .any(|c| c.ns == ns && c.comm == comm && c.slot == slot)
                {
                    s.cards.push(Card {
                        ns: ns.clone(),
                        comm,
                        slot,
                    });
                }
            }
            let fi = cat!("/proc/", p, "/fdinfo/", e.file_name().as_encoded_bytes());
            let Some((pdev, cid, busy, engines)) = std::fs::read(shell::path(&fi))
                .ok()
                .and_then(|t| parse_fdinfo(&t))
            else {
                continue;
            };
            if seen.insert((pdev.clone(), cid.clone())) {
                s.clients.push(Client {
                    ns: ns.clone(),
                    pdev,
                    cid,
                    busy,
                    engines,
                });
            }
        }
    }
    s
}

/// A snap as a file keeps it: `record start`'s, read back at its stop (#517). (Namespaces, slots,
/// client ids are ASCII; a comm that is not UTF-8 comes back with U+FFFD, said only.)
pub fn snap_to_json(s: &Snap) -> Vec<u8> {
    let l = |v: &[u8]| String::from_utf8_lossy(v).into_owned();
    let v = json!({
        "t": s.t,
        "clients": s.clients.iter().map(|c| json!([l(&c.ns), l(&c.pdev), l(&c.cid), c.busy, c.engines])).collect::<Vec<_>>(),
        "cards": s.cards.iter().map(|c| json!([l(&c.ns), l(&c.comm), l(&c.slot)])).collect::<Vec<_>>(),
        "pids": s.pids.iter().map(|(p, ns)| json!([l(p), l(ns)])).collect::<Vec<_>>(),
    });
    v.to_string().into_bytes()
}

/// snap_to_json's file read back; None when it is not one.
pub fn snap_from_json(t: &[u8]) -> Option<Snap> {
    let v: Value = serde_json::from_slice(t).ok()?;
    let b = |v: &Value| v.as_str().map(|s| s.as_bytes().to_vec());
    let rows = |k: &str| v[k].as_array().cloned().unwrap_or_default();
    let mut s = Snap {
        t: v["t"].as_i64()?,
        ..Snap::default()
    };
    for c in rows("clients") {
        s.clients.push(Client {
            ns: b(&c[0])?,
            pdev: b(&c[1])?,
            cid: b(&c[2])?,
            busy: c[3].as_u64()?,
            engines: c[4].as_bool()?,
        });
    }
    for c in rows("cards") {
        s.cards.push(Card {
            ns: b(&c[0])?,
            comm: b(&c[1])?,
            slot: b(&c[2])?,
        });
    }
    for p in rows("pids") {
        s.pids.push((b(&p[0])?, b(&p[1])?));
    }
    Some(s)
}

/// The PCI slot box.json (in box dir D) says the box renders on; empty for none (an interactive box).
fn render_pci(d: &[u8]) -> Vec<u8> {
    std::fs::read(shell::path(&cat!(d, "/box.json")))
        .ok()
        .and_then(|t| serde_json::from_slice::<Value>(&t).ok())
        .and_then(|v| v["render"]["pci"].as_str().map(|s| s.as_bytes().to_vec()))
        .unwrap_or_default()
}

/// The other boxes, as (name, pid namespace, the GPU box.json names): every box of this runtime dir
/// that is up, but the measured one.
pub fn other_boxes(ctx: &Ctx) -> Vec<(Vec<u8>, Vec<u8>, Vec<u8>)> {
    let mut v = Vec::new();
    for n in list_names(ctx, false) {
        if n == ctx.name {
            continue;
        }
        let d = cat!(ctx.boxes, "/", n);
        let BoxPid::Pid(p) = box_pid(&d) else {
            continue;
        };
        let Some(ns) = procfs::pidns(&p) else {
            continue;
        };
        v.push((n.clone(), ns, render_pci(&d)));
    }
    v
}

/// What shared the GPU.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shared {
    pub gpu: Vec<u8>,
    pub seconds: f64,
    /// The GPU's driver keeps per-process engine counters (NVIDIA's does not): else no percentages.
    pub counted: bool,
    /// Not counted, but sampled: the percentages are nvidia-smi pmon's (`gpu` on NVIDIA, #518), %
    /// of the GPU as its driver samples it each second (SM, encoders, decoders), not engine time.
    pub sampled: bool,
    /// The other boxes on it: name, % of wall time (all engines).
    pub boxes: Vec<(Vec<u8>, Option<f64>)>,
    /// The desktop, when it drives a screen from this GPU or its processes draw on it.
    pub desktop: Option<Desktop>,
    /// Clients on it in namespaces that are none of these (another runtime dir's boxes, a
    /// container): their % of wall time, when there is any.
    pub elsewhere: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Desktop {
    /// The desktop's compositor, when it holds this GPU's card node.
    pub compositor: Option<Vec<u8>>,
    /// The desktop's processes' % of wall time on it.
    pub percent: Option<f64>,
}

/// shared A B GPU ME BOXES HOST: from two snaps, what drew on GPU (a PCI slot) beside the box whose
/// pid namespace is ME. BOXES: the others, as other_boxes gives them; HOST: the desktop's namespace.
/// A client first seen in B started between the two: all its time counts (as `gpu`'s own figures).
pub fn shared(
    a: &Snap,
    b: &Snap,
    gpu: &[u8],
    me: &[u8],
    boxes: &[(Vec<u8>, Vec<u8>, Vec<u8>)],
    host: &[u8],
) -> Shared {
    let wall = (b.t - a.t).max(1) as f64;
    let before: HashMap<(&[u8], &[u8]), u64> = a
        .clients
        .iter()
        .filter(|c| c.pdev == gpu)
        .map(|c| ((c.pdev.as_slice(), c.cid.as_slice()), c.busy))
        .collect();
    let on: Vec<&Client> = a
        .clients
        .iter()
        .chain(&b.clients)
        .filter(|c| c.pdev == gpu)
        .collect();
    let counted = on.iter().any(|c| c.engines);
    let mut busy: HashMap<&[u8], u64> = HashMap::new();
    for c in b.clients.iter().filter(|c| c.pdev == gpu) {
        let was = before
            .get(&(c.pdev.as_slice(), c.cid.as_slice()))
            .copied()
            .unwrap_or(0);
        *busy.entry(c.ns.as_slice()).or_default() += c.busy.saturating_sub(was);
    }
    let pct = |ns: &[u8]| {
        counted.then(|| (busy.get(ns).copied().unwrap_or(0) as f64 / wall * 1000.0).round() / 10.0)
    };
    let holds = |ns: &[u8]| on.iter().any(|c| c.ns == ns);
    let mut s = Shared {
        gpu: gpu.to_vec(),
        seconds: wall / 1e9,
        counted,
        ..Shared::default()
    };
    for (n, ns, pci) in boxes {
        if holds(ns) || pci == gpu {
            s.boxes.push((n.clone(), pct(ns)));
        }
    }
    let cards: Vec<&Card> = a
        .cards
        .iter()
        .chain(&b.cards)
        .filter(|c| c.ns == host && c.slot == gpu)
        .collect();
    let compositor = cards
        .iter()
        .find(|c| c.comm.eq_ignore_ascii_case(b"hyprland"))
        .or(cards.first())
        .map(|c| c.comm.clone());
    if compositor.is_some() || holds(host) {
        s.desktop = Some(Desktop {
            compositor,
            percent: pct(host),
        });
    }
    let known: HashSet<&[u8]> = boxes
        .iter()
        .map(|b| b.1.as_slice())
        .chain([me, host])
        .collect();
    let rest: Vec<&[u8]> = on
        .iter()
        .map(|c| c.ns.as_slice())
        .filter(|ns| !known.contains(ns))
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    if !rest.is_empty() && counted {
        let t: f64 = rest.iter().filter_map(|ns| pct(ns)).sum();
        s.elsewhere = Some((t * 10.0).round() / 10.0);
    }
    s
}

/// pmon_by_pid: nvidia-smi pmon's samples (`-s u`) as each process's mean % of the GPU over the
/// samples after the first (the second before the window, as `gpu`'s own figures leave it out:
/// PMON_AWK), its engines summed (sm, enc, dec, jpg, ofa; mem is memory bandwidth, not counted); a
/// process idle in a sample ("-") counts 0 there. None when the rows cover more than one GPU (pmon
/// run without -i on a machine with several): they could not be told apart here.
pub fn pmon_by_pid(pmon: &[u8]) -> Option<HashMap<Vec<u8>, f64>> {
    let mut cols: Vec<&[u8]> = Vec::new();
    let (mut sample, mut n) = (0usize, 0usize);
    let mut prev: Option<(u64, u64)> = None;
    let mut gpus: HashSet<&[u8]> = HashSet::new();
    let mut tot: HashMap<Vec<u8>, f64> = HashMap::new();
    let num = |w: &[u8]| {
        std::str::from_utf8(w)
            .ok()
            .and_then(|w| w.parse::<u64>().ok())
            .unwrap_or(0)
    };
    for l in pmon.split(|&c| c == b'\n') {
        let f: Vec<&[u8]> = l
            .split(u8::is_ascii_whitespace)
            .filter(|w| !w.is_empty())
            .collect();
        if f.first() == Some(&b"#".as_slice()) {
            if cols.is_empty() {
                cols = f[1..]
                    .iter()
                    .copied()
                    .filter(|c| *c != b"command")
                    .collect();
            }
            continue;
        }
        if f.len() < 3 || cols.is_empty() {
            continue;
        }
        let key = (num(f[0]), num(f[1]));
        if prev.is_some_and(|p| key <= p) {
            sample += 1;
        }
        prev = Some(key);
        if sample == 0 {
            continue;
        }
        n = n.max(sample);
        gpus.insert(f[0]);
        if !f[1].iter().all(u8::is_ascii_digit) {
            continue;
        }
        let t = tot.entry(f[1].to_vec()).or_default();
        for (i, c) in cols.iter().enumerate().skip(3) {
            if *c == b"mem" {
                continue;
            }
            if let Some(v) = f
                .get(i)
                .and_then(|v| std::str::from_utf8(v).ok())
                .and_then(|v| v.parse::<f64>().ok())
            {
                *t += v;
            }
        }
    }
    if gpus.len() > 1 {
        return None;
    }
    Some(
        tot.into_iter()
            .map(|(p, t)| (p, if n > 0 { t / n as f64 } else { 0.0 }))
            .collect(),
    )
}

/// sampled S BY_NS ME BOXES HOST: S (uncounted: NVIDIA) given pmon's figures, as % by pid namespace
/// (BY_NS). Each listed box gets its namespace's (0.0 when pmon saw none of its processes: the
/// samples cover every process on the card); a box pmon saw busy but not listed is added; the
/// desktop's processes get theirs (listed when they were busy on the card); the rest is `elsewhere`.
pub fn sampled(
    mut s: Shared,
    by_ns: &HashMap<Vec<u8>, f64>,
    me: &[u8],
    boxes: &[(Vec<u8>, Vec<u8>, Vec<u8>)],
    host: &[u8],
) -> Shared {
    if s.counted {
        return s;
    }
    let r1 = |v: f64| (v * 10.0).round() / 10.0;
    let of = |ns: &[u8]| r1(by_ns.get(ns).copied().unwrap_or(0.0));
    s.sampled = true;
    for (n, ns, _) in boxes {
        match s.boxes.iter_mut().find(|b| &b.0 == n) {
            Some(b) => b.1 = Some(of(ns)),
            None if by_ns.get(ns.as_slice()).is_some_and(|v| *v > 0.0) => {
                s.boxes.push((n.clone(), Some(of(ns))));
            }
            None => {}
        }
    }
    match &mut s.desktop {
        Some(d) => d.percent = Some(of(host)),
        None if by_ns.get(host).is_some_and(|v| *v > 0.0) => {
            s.desktop = Some(Desktop {
                compositor: None,
                percent: Some(of(host)),
            });
        }
        None => {}
    }
    let known: HashSet<&[u8]> = boxes
        .iter()
        .map(|b| b.1.as_slice())
        .chain([me, host])
        .collect();
    let rest: f64 = by_ns
        .iter()
        .filter(|(ns, _)| !known.contains(ns.as_slice()))
        .map(|e| *e.1)
        .sum();
    s.elsewhere = (rest > 0.0).then(|| r1(rest));
    s
}

/// pmon's % by pid namespace: each pid told by the namespace it had in either snap (it may be gone
/// by the end), else now; a pid none of them tells (another user's process) is left out.
fn pmon_by_ns(pmon: &[u8], a: &Snap, b: &Snap) -> Option<HashMap<Vec<u8>, f64>> {
    let by_pid = pmon_by_pid(pmon)?;
    let known: HashMap<&[u8], &[u8]> = a
        .pids
        .iter()
        .chain(&b.pids)
        .map(|(p, ns)| (p.as_slice(), ns.as_slice()))
        .collect();
    let mut by_ns: HashMap<Vec<u8>, f64> = HashMap::new();
    for (p, v) in by_pid {
        let ns = match known.get(p.as_slice()) {
            Some(ns) => ns.to_vec(),
            None => match procfs::pidns(&p) {
                Some(ns) => ns,
                None => continue,
            },
        };
        *by_ns.entry(ns).or_default() += v;
    }
    Some(by_ns)
}

/// The GPU a box draws on: box.json's render.pci, else (an interactive box) the GPU its processes'
/// DRM clients are on, the busiest.
pub fn box_gpu(ctx: &Ctx, me: &[u8], b: &Snap) -> Vec<u8> {
    let p = render_pci(&ctx.d);
    if !p.is_empty() {
        return p;
    }
    let mut by: HashMap<&[u8], u64> = HashMap::new();
    for c in b
        .clients
        .iter()
        .filter(|c| c.ns == me && !c.pdev.is_empty())
    {
        *by.entry(c.pdev.as_slice()).or_default() += c.busy;
    }
    by.into_iter()
        .max_by_key(|e| e.1)
        .map(|e| e.0.to_vec())
        .unwrap_or_default()
}

/// What shared the box's GPU between A and B, or None when its GPU cannot be told.
pub fn measure(ctx: &Ctx, a: &Snap, b: &Snap) -> Option<Shared> {
    measure_with(ctx, a, b, None)
}

/// measure, and on a GPU whose driver counts nothing (NVIDIA), the figures of PMON (nvidia-smi
/// pmon's output over the same span, which `gpu` runs: #518) when there is one.
pub fn measure_with(ctx: &Ctx, a: &Snap, b: &Snap, pmon: Option<&[u8]>) -> Option<Shared> {
    let me = crate::jobs::box_ns(ctx)?;
    let gpu = box_gpu(ctx, &me, b);
    if gpu.is_empty() {
        return None;
    }
    let host = procfs::pidns(b"self").unwrap_or_default();
    let boxes = other_boxes(ctx);
    let mut s = shared(a, b, &gpu, &me, &boxes, &host);
    if let Some(by_ns) = pmon
        .filter(|_| !s.counted)
        .and_then(|p| pmon_by_ns(p, a, b))
    {
        s = sampled(s, &by_ns, &me, &boxes, &host);
    }
    Some(if crate::jail::in_jail() { jailed(s) } else { s })
}

/// What a jailed caller is told (S9): its jail's boxes (other_boxes lists only those for it), and
/// nothing of the user's desktop nor of the processes of no box of its.
pub fn jailed(mut s: Shared) -> Shared {
    s.desktop = None;
    s.elsewhere = None;
    s
}

fn pct_text(p: Option<f64>) -> String {
    p.map_or_else(|| "time not counted".into(), |p| format!("{p:.1}%"))
}

/// The lines: the other boxes on the GPU (or none), the desktop when it is there.
pub fn lines(s: &Shared) -> Vec<u8> {
    let mut o = Vec::new();
    let span = format!("{:.1}s", s.seconds);
    if s.boxes.is_empty() {
        o.extend_from_slice(&cat!(
            "shared the GPU (",
            s.gpu,
            ") over the ",
            span,
            ": no other box"
        ));
    } else {
        o.extend_from_slice(&cat!("shared the GPU (", s.gpu, ") over the ", span, ": "));
        for (k, (n, p)) in s.boxes.iter().enumerate() {
            if k > 0 {
                o.extend_from_slice(b", ");
            }
            o.extend_from_slice(&cat!("box '", n, "' ", pct_text(*p)));
        }
    }
    if let Some(e) = s.elsewhere {
        o.extend_from_slice(
            format!(", {e:.1}% from processes of no box here nor the desktop (another runtime dir's boxes, a container)").as_bytes(),
        );
    }
    o.extend_from_slice(if s.counted {
        b" (% of wall time, all engines)\n".as_slice()
    } else if s.sampled {
        b" (% of the GPU as NVIDIA's driver samples it each second, nvidia-smi pmon: SM, encoders, decoders; not engine time)\n".as_slice()
    } else {
        b" (its driver keeps no per-process engine time: who, not how much; omabox gpu gives NVIDIA's sampled figures)\n".as_slice()
    });
    if let Some(d) = &s.desktop {
        match &d.compositor {
            Some(c) => o.extend_from_slice(&cat!(
                "the desktop is on this GPU too: its compositor (",
                c,
                ") drives a screen from it; the desktop's processes ",
                pct_text(d.percent),
                "\n"
            )),
            None => o.extend_from_slice(&cat!(
                "the desktop's processes draw on this GPU too (its compositor is on another): ",
                pct_text(d.percent),
                "\n"
            )),
        }
    }
    o
}

/// --json's `shared`.
pub fn to_json(s: &Shared) -> Value {
    let l = |v: &[u8]| String::from_utf8_lossy(v).into_owned();
    json!({
        "gpu": l(&s.gpu),
        "seconds": (s.seconds * 1000.0).round() / 1000.0,
        "counted": s.counted,
        "sampled": s.sampled,
        "source": if s.counted { json!("drm fdinfo") } else if s.sampled { json!("nvidia-smi pmon") } else { Value::Null },
        "boxes": s.boxes.iter().map(|(n, p)| json!({"box": l(n), "percent": p})).collect::<Vec<_>>(),
        "desktop": s.desktop.as_ref().map(|d| json!({
            "compositor": d.compositor.as_deref().map(l),
            "percent": d.percent,
        })),
        "elsewhere_percent": s.elsewhere,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cl(ns: &str, pdev: &str, cid: &str, busy: u64) -> Client {
        Client {
            ns: ns.into(),
            pdev: pdev.into(),
            cid: cid.into(),
            busy,
            engines: true,
        }
    }

    const G: &str = "0000:7a:00.0";
    const N: &str = "0000:01:00.0";

    #[test]
    fn fdinfo_read_as_gpu_reads_it() {
        let t = b"pos:\t0\nflags:\t02100002\ndrm-driver:\tamdgpu\ndrm-client-id:\t7\ndrm-pdev:\t0000:7a:00.0\ndrm-engine-gfx:\t1000 ns\ndrm-engine-compute:\t20 ns\ndrm-engine-capacity-gfx:\t4\ndrm-total-vram:\t12 KiB\n";
        assert_eq!(parse_fdinfo(t), Some((G.into(), b"7".to_vec(), 1020, true)));
        // NVIDIA's: a client, no engine time
        assert_eq!(
            parse_fdinfo(b"drm-driver:\tnvidia-drm\ndrm-client-id:\t3\ndrm-pdev:\t0000:01:00.0\n"),
            Some((N.into(), b"3".to_vec(), 0, false))
        );
        assert_eq!(parse_fdinfo(b"pos:\t0\nflags:\t0\n"), None);
    }

    #[test]
    fn two_boxes_and_the_desktop_on_one_gpu() {
        let a = Snap {
            t: 0,
            clients: vec![
                cl("me", G, "1", 100),
                cl("b1", G, "2", 1_000),
                cl("b2", G, "3", 0),
                cl("host", G, "4", 5_000),
                cl("b3", N, "5", 0),
            ],
            cards: vec![],
            pids: vec![],
        };
        let b = Snap {
            t: 2_000_000_000,
            clients: vec![
                cl("me", G, "1", 500_000_000),
                cl("b1", G, "2", 200_001_000),
                cl("b2", G, "3", 0),
                cl("host", G, "4", 100_005_000),
                // started between the snaps: all its time counts
                cl("b2", G, "9", 20_000_000),
                cl("b3", N, "5", 900_000_000),
            ],
            cards: vec![
                Card {
                    ns: "host".into(),
                    comm: "Hyprland".into(),
                    slot: G.into(),
                },
                Card {
                    ns: "b1".into(),
                    comm: "x".into(),
                    slot: G.into(),
                },
            ],
            pids: vec![],
        };
        let boxes = vec![
            (b"b1".to_vec(), b"b1".to_vec(), G.as_bytes().to_vec()),
            (b"b2".to_vec(), b"b2".to_vec(), Vec::new()),
            (b"b3".to_vec(), b"b3".to_vec(), N.as_bytes().to_vec()),
        ];
        let s = shared(&a, &b, G.as_bytes(), b"me", &boxes, b"host");
        assert!(s.counted);
        assert_eq!(
            s.boxes,
            vec![(b"b1".to_vec(), Some(10.0)), (b"b2".to_vec(), Some(1.0))]
        );
        assert_eq!(
            s.desktop,
            Some(Desktop {
                compositor: Some(b"Hyprland".to_vec()),
                percent: Some(5.0)
            })
        );
        assert_eq!(s.elsewhere, None);
        // a jailed caller: its boxes, never the desktop (S9)
        let j = jailed(s.clone());
        assert_eq!((j.boxes.len(), &j.desktop, j.elsewhere), (2, &None, None));
        assert!(!String::from_utf8(lines(&j)).unwrap().contains("desktop"));
        assert_eq!(
            String::from_utf8(lines(&s)).unwrap(),
            "shared the GPU (0000:7a:00.0) over the 2.0s: box 'b1' 10.0%, box 'b2' 1.0% (% of wall time, all engines)\n\
             the desktop is on this GPU too: its compositor (Hyprland) drives a screen from it; the desktop's processes 5.0%\n"
        );
        let j = to_json(&s);
        assert_eq!(j["boxes"][0], json!({"box": "b1", "percent": 10.0}));
        assert_eq!(j["desktop"]["compositor"], "Hyprland");
        // the other GPU: b3 alone, no desktop
        let s = shared(&a, &b, N.as_bytes(), b"me", &boxes, b"host");
        assert_eq!(s.boxes, vec![(b"b3".to_vec(), Some(45.0))]);
        assert_eq!(s.desktop, None);
    }

    #[test]
    fn alone_on_the_gpu_and_uncounted() {
        let a = Snap {
            t: 0,
            clients: vec![cl("me", G, "1", 0), cl("zz", G, "8", 0)],
            cards: vec![],
            pids: vec![],
        };
        let b = Snap {
            t: 1_000_000_000,
            clients: vec![cl("me", G, "1", 10), cl("zz", G, "8", 30_000_000)],
            cards: vec![],
            pids: vec![],
        };
        let s = shared(&a, &b, G.as_bytes(), b"me", &[], b"host");
        assert!(s.boxes.is_empty() && s.desktop.is_none());
        assert_eq!(s.elsewhere, Some(3.0));
        assert!(String::from_utf8(lines(&s)).unwrap().starts_with(
            "shared the GPU (0000:7a:00.0) over the 1.0s: no other box, 3.0% from processes of no box here nor the desktop"
        ));
        // NVIDIA's: who, not how much; a box by box.json's GPU even with no client seen
        let mut a2 = a.clone();
        a2.clients.iter_mut().for_each(|c| c.engines = false);
        let mut b2 = b.clone();
        b2.clients.iter_mut().for_each(|c| c.engines = false);
        b2.cards.push(Card {
            ns: "host".into(),
            comm: "Hyprland".into(),
            slot: G.into(),
        });
        let boxes = vec![(b"o".to_vec(), b"o".to_vec(), G.as_bytes().to_vec())];
        let s = shared(&a2, &b2, G.as_bytes(), b"me", &boxes, b"host");
        assert!(!s.counted);
        assert_eq!(s.boxes, vec![(b"o".to_vec(), None)]);
        assert_eq!(s.elsewhere, None);
        assert_eq!(
            String::from_utf8(lines(&s)).unwrap(),
            "shared the GPU (0000:7a:00.0) over the 1.0s: box 'o' time not counted (its driver keeps no per-process engine time: who, not how much; omabox gpu gives NVIDIA's sampled figures)\n\
             the desktop is on this GPU too: its compositor (Hyprland) drives a screen from it; the desktop's processes time not counted\n"
        );
        assert_eq!(to_json(&s)["boxes"][0]["percent"], Value::Null);
        assert_eq!(to_json(&s)["source"], Value::Null);
    }

    /// nvidia-smi pmon as it prints, three samples: the first (the second before) left out.
    const PMON: &str = "# gpu         pid   type     sm    mem    enc    dec    jpg    ofa    command \n\
# Idx           #    C/G      %      %      %      %      %      %    name \n\
    0       100     G     90     50      -      -      -      -    Hyprland \n\
    0       200     G     90      -      -      -      -      -    fixture \n\
    0       100     G     10      5      -      -      -      -    Hyprland \n\
    0       200     G     30     40      4      -      -      -    fixture \n\
    0       300     C      -      -      -      -      -      -    llama \n\
    0       100     G     20      5      -      -      -      -    Hyprland \n\
    0       200     G     50     40      -      -      -      -    fixture \n\
    0       300     C      2      -      -      -      -      -    llama \n";

    #[test]
    fn pmon_figures_by_process() {
        let m = pmon_by_pid(PMON.as_bytes()).unwrap();
        assert_eq!(m.get(b"100".as_slice()), Some(&15.0));
        // sm and enc summed, mem left out
        assert_eq!(m.get(b"200".as_slice()), Some(&42.0));
        assert_eq!(m.get(b"300".as_slice()), Some(&1.0));
        // an idle card: its "-" rows, no process
        let idle = "# gpu pid type sm mem enc dec jpg ofa command\n# Idx # C/G % % % % % % name\n    0 - - - - - - - - -\n    0 - - - - - - - - -\n";
        assert_eq!(pmon_by_pid(idle.as_bytes()), Some(HashMap::new()));
        // two GPUs in one run (no -i): not told apart
        let two =
            format!("{PMON}    1       400     G      5      -      -      -      -    other\n");
        assert_eq!(pmon_by_pid(two.as_bytes()), None);
    }

    #[test]
    fn nvidia_sampled_figures() {
        // NVIDIA's: clients, no engine time; the other box and the desktop seen by fdinfo
        let mut c = cl("o", N, "1", 0);
        c.engines = false;
        let mut h = cl("host", N, "2", 0);
        h.engines = false;
        let a = Snap {
            t: 0,
            clients: vec![c.clone(), h.clone()],
            ..Snap::default()
        };
        let b = Snap {
            t: 2_000_000_000,
            clients: vec![c, h],
            ..Snap::default()
        };
        let boxes = vec![
            (b"o".to_vec(), b"o".to_vec(), N.as_bytes().to_vec()),
            (b"idle".to_vec(), b"idle".to_vec(), N.as_bytes().to_vec()),
            (b"far".to_vec(), b"far".to_vec(), G.as_bytes().to_vec()),
        ];
        let s = shared(&a, &b, N.as_bytes(), b"me", &boxes, b"host");
        assert!(!s.counted && !s.sampled);
        let by_ns: HashMap<Vec<u8>, f64> = [
            (b"me".to_vec(), 15.0),
            (b"o".to_vec(), 42.04),
            (b"host".to_vec(), 3.0),
            (b"zz".to_vec(), 1.0),
            (b"far".to_vec(), 7.0),
        ]
        .into();
        let s = sampled(s, &by_ns, b"me", &boxes, b"host");
        assert!(s.sampled);
        // a box on the card pmon saw nothing of: 0.0; one pmon saw busy though box.json names
        // another GPU: listed
        assert_eq!(
            s.boxes,
            vec![
                (b"o".to_vec(), Some(42.0)),
                (b"idle".to_vec(), Some(0.0)),
                (b"far".to_vec(), Some(7.0))
            ]
        );
        assert_eq!(
            s.desktop,
            Some(Desktop {
                compositor: None,
                percent: Some(3.0)
            })
        );
        assert_eq!(s.elsewhere, Some(1.0));
        let t = String::from_utf8(lines(&s)).unwrap();
        assert!(
            t.starts_with("shared the GPU (0000:01:00.0) over the 2.0s: box 'o' 42.0%, box 'idle' 0.0%, box 'far' 7.0%, 1.0% from processes of no box here nor the desktop"),
            "{t}"
        );
        assert!(
            t.contains("(% of the GPU as NVIDIA's driver samples it each second, nvidia-smi pmon: SM, encoders, decoders; not engine time)\nthe desktop's processes draw on this GPU too (its compositor is on another): 3.0%\n"),
            "{t}"
        );
        let j = to_json(&s);
        assert_eq!(
            (
                j["source"].as_str(),
                j["sampled"].as_bool(),
                j["counted"].as_bool()
            ),
            (Some("nvidia-smi pmon"), Some(true), Some(false))
        );
        assert_eq!(j["boxes"][0], json!({"box": "o", "percent": 42.0}));
        // a jailed caller: still no desktop and no elsewhere (S9)
        let j = jailed(s);
        assert_eq!((&j.desktop, j.elsewhere), (&None, None));
        // counted figures are never replaced
        let ca = Snap {
            t: 0,
            clients: vec![cl("o", G, "1", 0)],
            ..Snap::default()
        };
        let cb = Snap {
            t: 1_000_000_000,
            clients: vec![cl("o", G, "1", 10_000_000)],
            ..Snap::default()
        };
        let s = shared(&ca, &cb, G.as_bytes(), b"me", &boxes, b"host");
        let s = sampled(s, &by_ns, b"me", &boxes, b"host");
        assert!(!s.sampled);
        assert_eq!(to_json(&s)["source"], "drm fdinfo");
    }

    #[test]
    fn snap_kept_for_a_recording() {
        let s = Snap {
            t: 42,
            clients: vec![cl("pid:[1]", G, "7", 99)],
            cards: vec![Card {
                ns: "pid:[2]".into(),
                comm: "Hyprland".into(),
                slot: G.into(),
            }],
            pids: vec![(b"12".to_vec(), b"pid:[1]".to_vec())],
        };
        assert_eq!(snap_from_json(&snap_to_json(&s)), Some(s));
        assert_eq!(snap_from_json(b"not json"), None);
    }
}
