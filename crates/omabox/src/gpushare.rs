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
        for e in rd.flatten() {
            let Ok(t) = std::fs::read_link(e.path()) else {
                continue;
            };
            let t = shell::bytes(&t);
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
    let me = crate::jobs::box_ns(ctx)?;
    let gpu = box_gpu(ctx, &me, b);
    if gpu.is_empty() {
        return None;
    }
    let host = procfs::pidns(b"self").unwrap_or_default();
    let s = shared(a, b, &gpu, &me, &other_boxes(ctx), &host);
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
    } else {
        b" (its driver keeps no per-process engine time: who, not how much)\n".as_slice()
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
        };
        let b = Snap {
            t: 1_000_000_000,
            clients: vec![cl("me", G, "1", 10), cl("zz", G, "8", 30_000_000)],
            cards: vec![],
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
            "shared the GPU (0000:7a:00.0) over the 1.0s: box 'o' time not counted (its driver keeps no per-process engine time: who, not how much)\n\
             the desktop is on this GPU too: its compositor (Hyprland) drives a screen from it; the desktop's processes time not counted\n"
        );
        assert_eq!(to_json(&s)["boxes"][0]["percent"], Value::Null);
    }
}
