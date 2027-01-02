//! Where a box renders (#324 wave 5a): its render node, an interactive box's, and NVIDIA's device
//! nodes for it (S1: render nodes only).
//!
//! S1 by construction (#355): a box's GPU goes in only as one of the types here, each made only from a
//! path of its kind. A RenderNode is `/dev/dri/renderD<digits>` and nothing else, so the seat's card
//! nodes (`/dev/dri/card*`, which Hyprland would take the seat through: finding 5) can never be one;
//! an NvidiaDev is `/dev/nvidia<digits>`, `/dev/nvidiactl`, `/dev/nvidia-uvm` or `/dev/nvidia-modeset`
//! (the last only when the box starts with no NVIDIA card driving a screen: nvidia_screens_off, #580);
//! NVIDIA's EGL wants the
//! card's path to exist (finding 294), which a CardPlaceholder gives as an empty file of the box dir's,
//! read-only at `/dev/dri/cardN`, never the device.

use crate::cat;
use crate::exit::{Ctx, Res, say};
use crate::gpu::{at, conf_gpu, gpu_is_in, gpu_kind, render_driver_in, render_slot_in};
use crate::shell;
use std::os::unix::ffi::OsStrExt;

/// Where render nodes and their devices are (bash's DRI, SYSDRM, SYSPCI). The helpers that read them
/// have `_in` forms that take a ROOT they are under: "/" (what the binary always gives), or a
/// stand-in tree's for the unit tests (#324 wave 6-suite). A render node keeps its own path, the
/// box's; only the reads are under ROOT.
pub const DRI: &str = "/dev/dri";
pub const SYSDRM: &str = "/sys/class/drm";
pub const SYSPCI: &str = "/sys/bus/pci/devices";

/// A GPU render node, `/dev/dri/renderD<digits>`: the only DRM node a box gets (S1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenderNode(Vec<u8>);

impl RenderNode {
    /// P when it is a render node's path, as written (no `..`, no trailing slash): else None.
    pub fn new(p: &[u8]) -> Option<RenderNode> {
        shell::re_match("^/dev/dri/renderD[0-9]+$", p).then(|| RenderNode(p.to_vec()))
    }
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
    /// Its driver (render_driver).
    pub fn driver(&self) -> Vec<u8> {
        render_driver_in(&self.0, b"/")
    }
    /// Its driver, SYSDRM under ROOT.
    pub fn driver_in(&self, root: &[u8]) -> Vec<u8> {
        render_driver_in(&self.0, root)
    }
    /// Its GPU's PCI slot (render_slot).
    pub fn slot(&self) -> Vec<u8> {
        render_slot_in(&self.0, b"/")
    }
    /// The GPU is NVIDIA's (its driver is nvidia).
    pub fn is_nvidia(&self) -> bool {
        self.driver() == b"nvidia"
    }
}

/// One of NVIDIA's userspace device nodes a box's GPU needs: `/dev/nvidia<digits>`, `/dev/nvidiactl`,
/// `/dev/nvidia-uvm` (CUDA's, #149) or `/dev/nvidia-modeset` (Vulkan's Wayland surfaces, #580; bound
/// only when the box starts with no NVIDIA card driving a screen: nvidia_screens_off). Never a DRM node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NvidiaDev(Vec<u8>);

impl NvidiaDev {
    pub fn new(p: &[u8]) -> Option<NvidiaDev> {
        (p == b"/dev/nvidiactl"
            || p == b"/dev/nvidia-uvm"
            || p == b"/dev/nvidia-modeset"
            || shell::re_match("^/dev/nvidia[0-9]+$", p))
        .then(|| NvidiaDev(p.to_vec()))
    }
    pub fn ctl() -> NvidiaDev {
        NvidiaDev(b"/dev/nvidiactl".to_vec())
    }
    pub fn uvm() -> NvidiaDev {
        NvidiaDev(b"/dev/nvidia-uvm".to_vec())
    }
    pub fn modeset() -> NvidiaDev {
        NvidiaDev(b"/dev/nvidia-modeset".to_vec())
    }
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

/// An empty file of the box dir's (`$D/card-placeholder`), to be bound read-only at `/dev/dri/cardN`:
/// NVIDIA's Wayland EGL stats the GPU's primary node before its render node and gives up without it
/// (#204, finding 294); it never opens it. Never the device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardPlaceholder {
    src: Vec<u8>,
    dest: Vec<u8>,
}

impl CardPlaceholder {
    /// `: > "$D/card-placeholder"`, for card CARD (`card<digits>`, nvidia_card's): the file made (or
    /// emptied) and checked to be a regular, empty file of D's, then the bind's two paths.
    pub fn make(d: &[u8], card: &[u8]) -> std::io::Result<CardPlaceholder> {
        let bad = || std::io::Error::from(std::io::ErrorKind::InvalidInput);
        if !shell::re_match("^card[0-9]+$", card) {
            return Err(bad());
        }
        let src = cat!(d, "/card-placeholder");
        if !src.starts_with(b"/")
            || [b"/dev/".as_slice(), b"/sys/", b"/proc/"]
                .iter()
                .any(|x| src.starts_with(x))
        {
            return Err(bad());
        }
        std::fs::File::create(shell::path(&src))?;
        let m = std::fs::symlink_metadata(shell::path(&src))?;
        if !m.file_type().is_file() || m.len() != 0 {
            return Err(bad());
        }
        Ok(CardPlaceholder {
            src,
            dest: cat!(DRI, "/", card),
        })
    }
    /// The empty file, on the host.
    pub fn src(&self) -> &[u8] {
        &self.src
    }
    /// Where the box sees it: `/dev/dri/cardN`.
    pub fn dest(&self) -> &[u8] {
        &self.dest
    }
}

/// `access(P, MODE) == 0`: `[ -r P ]`, `[ -w P ]` as test(1) asks them.
fn access(p: &[u8], mode: libc::c_int) -> bool {
    std::ffi::CString::new(p.to_vec()).is_ok_and(|c| {
        // SAFETY: c is a valid C string for the call.
        unsafe { libc::access(c.as_ptr(), mode) == 0 }
    })
}

/// `[ -r P ] && [ -w P ]`, P under ROOT.
fn rw(root: &[u8], p: &[u8]) -> bool {
    let p = at(root, p);
    access(&p, libc::R_OK) && access(&p, libc::W_OK)
}

/// `for n in "$DRI"/renderD*`: the render nodes' paths, in byte order (finding 446); DRI under ROOT,
/// the paths as the system names them.
fn render_globbed(root: &[u8]) -> Vec<Vec<u8>> {
    let Ok(rd) = std::fs::read_dir(shell::path(&at(root, DRI.as_bytes()))) else {
        return Vec::new();
    };
    let mut v: Vec<Vec<u8>> = rd
        .flatten()
        .map(|e| std::os::unix::ffi::OsStringExt::into_vec(e.file_name()))
        .filter(|n| n.starts_with(b"renderD"))
        .map(|n| cat!(DRI, "/", n))
        .collect();
    v.sort();
    v
}

/// Every render node's path under ROOT, usable or not (`omabox doctor` lists them all).
pub fn render_all_in(root: &[u8]) -> Vec<Vec<u8>> {
    render_globbed(root)
}

/// Whether node N (its path, read under ROOT) is one a box can use: readable and writable.
pub fn render_rw_in(n: &[u8], root: &[u8]) -> bool {
    rw(root, n)
}

/// Whether render node N (read under ROOT) renders in software only (#395, install.sh's test, kept
/// in step): virtio-gpu (a VM's) with neither virgl nor context types, as its virtio device's
/// features say (one 0/1 per bit: 0 virgl, 4 context init). That device is the node's device's child
/// virtioN on PCI (device/ is virtio-pci's), or device/ itself (virtio-mmio).
pub fn software_only_in(n: &[u8], root: &[u8]) -> bool {
    let node = n.rsplit(|&c| c == b'/').next().unwrap_or_default();
    let dev = at(root, &cat!(SYSDRM, "/", node, "/device"));
    let mut devs = vec![dev.clone()];
    devs.extend(
        shell::glob(&shell::path(&dev), true)
            .into_iter()
            .filter(|c| c.starts_with(b"virtio"))
            .map(|c| cat!(dev, "/", c)),
    );
    devs.iter().any(|d| {
        let drv = crate::repo::readlink_f(&cat!(d, "/driver"))
            .map(|p| shell::basename(&p))
            .unwrap_or_default();
        let f = std::fs::read(shell::path(&cat!(d, "/features"))).unwrap_or_default();
        drv == b"virtio_gpu" && f.first() == Some(&b'0') && f.get(4) == Some(&b'0')
    })
}

/// conf_get gpu: the `gpu` setting (auto by default).
fn conf_want() -> Vec<u8> {
    crate::conf::conf_get("gpu", conf_gpu, b"auto")
}

/// What `up --gpu` asked for (#691), for this process: over OMABOX_RENDER_NODE.
static ASKED: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();

/// `up --gpu V`: V as render_node takes it from here on. False when it is no GPU's name.
pub fn ask_gpu(v: &[u8]) -> bool {
    let Some(g) = conf_gpu(v).filter(|g| g != b"auto") else {
        return false;
    };
    let _ = ASKED.set(g);
    true
}

/// The GPU asked for over the `gpu` setting: --gpu's, else $OMABOX_RENDER_NODE (a node's path, or a
/// name `omabox config gpu` takes), else empty.
pub fn asked() -> Vec<u8> {
    ASKED
        .get()
        .cloned()
        .unwrap_or_else(|| shell::env_or_empty("OMABOX_RENDER_NODE"))
}

/// The render nodes under ROOT as an error names them: "renderD128 amdgpu, renderD129 nvidia (no access)".
fn nodes_here(root: &[u8]) -> Vec<u8> {
    let v: Vec<Vec<u8>> = render_globbed(root)
        .iter()
        .map(|n| {
            let no: &[u8] = if rw(root, n) { b"" } else { b" (no access)" };
            cat!(shell::basename(n), " ", render_driver_in(n, root), no)
        })
        .collect();
    if v.is_empty() {
        b"none".to_vec()
    } else {
        v.join(&b", "[..])
    }
}

/// How `up` is pointed at GPU O from a box on one of driver D: "omabox up --gpu amd --new", by its slot when
/// both are of one kind, by its node for a driver no name is for. OD is O's driver, OS its slot.
pub fn up_on(o: &[u8], od: &[u8], os: &[u8], d: &[u8]) -> Vec<u8> {
    let k = gpu_kind(od);
    if k.is_empty() {
        cat!(
            "OMABOX_RENDER_NODE=/dev/dri/",
            shell::basename(o),
            " omabox up --new"
        )
    } else if k == gpu_kind(d) && !os.is_empty() {
        cat!("omabox up --gpu ", os, " --new")
    } else {
        cat!("omabox up --gpu ", k, " --new")
    }
}

/// render_node: the GPU render node a headless box renders with: $OMABOX_RENDER_NODE; else the first
/// usable one the `gpu` setting names (#156, finding 214); else, and when that GPU is not there (an
/// NVIDIA card handed to a VM), the first usable one, said with why (finding 237). Only ever a render
/// node, never a card node: that is the seat (finding 5).
pub fn render_node(ctx: &Ctx) -> Res<RenderNode> {
    render_node_with(ctx, asked())
}

/// render_node with OMABOX_RENDER_NODE as N (`OMABOX_RENDER_NODE="" render_node`: the setting's).
pub fn render_node_with(ctx: &Ctx, n: Vec<u8>) -> Res<RenderNode> {
    render_node_in(ctx, n, b"/")
}

/// render_node_with, the devices under ROOT.
pub fn render_node_in(ctx: &Ctx, n: Vec<u8>, root: &[u8]) -> Res<RenderNode> {
    let mut n = n;
    // (a name, `amd` or a slot, as `config gpu` takes: that GPU or an error, never another, #691)
    if !n.is_empty() && !n.starts_with(b"/") {
        let Some(want) = conf_gpu(&n).filter(|w| w != b"auto") else {
            return Err(ctx.die(cat!(
                "OMABOX_RENDER_NODE=",
                n,
                ": a render node's path, or a GPU as omabox config gpu names it (nvidia, amd, intel, a driver, a PCI slot); here: ",
                nodes_here(root)
            )));
        };
        n = render_globbed(root)
            .into_iter()
            .find(|x| rw(root, x) && gpu_is_in(x, &want, root))
            .unwrap_or_default();
        if n.is_empty() {
            return Err(ctx.die(cat!(
                "no usable GPU here is ",
                want,
                " (",
                gpu_why_not_in(&want, root),
                "); here: ",
                nodes_here(root)
            )));
        }
    }
    let given = n.clone();
    if n.is_empty() {
        let want = conf_want();
        let mut fell = false;
        if want != b"auto" {
            n = render_globbed(root)
                .into_iter()
                .find(|x| rw(root, x) && gpu_is_in(x, &want, root))
                .unwrap_or_default();
            fell = n.is_empty();
        }
        if n.is_empty() {
            n = first_usable_in(root);
        }
        if fell && !n.is_empty() {
            let node = n.rsplit(|&c| c == b'/').next().unwrap_or_default();
            say(cat!(
                "gpu ",
                want,
                " (omabox config gpu): none usable here (",
                gpu_why_not_in(&want, root),
                "), so the first GPU: ",
                render_driver_in(&n, root),
                " ",
                render_slot_in(&n, root),
                " (",
                node,
                ")"
            ));
        }
    }
    match RenderNode::new(&n) {
        Some(r) if rw(root, &n) => Ok(r),
        _ if !given.is_empty() => Err(ctx.die(cat!(
            "OMABOX_RENDER_NODE=",
            given,
            ": no usable GPU render node; here: ",
            nodes_here(root),
            " (omabox up --gpu NAME picks one by name)"
        ))),
        _ => Err(ctx.die(cat!(
            "no usable GPU render node (",
            DRI,
            "/renderD*); set OMABOX_RENDER_NODE"
        ))),
    }
}

/// The first render node under ROOT a box may use that renders on the GPU, else the first it may
/// use at all (a VM's virtio-gpu without virgl, which up then refuses: software_refused), else empty
/// (#396: a software-only node first no longer hides a GPU after it).
pub fn first_usable_in(root: &[u8]) -> Vec<u8> {
    let usable: Vec<Vec<u8>> = render_globbed(root)
        .into_iter()
        .filter(|x| rw(root, x))
        .collect();
    usable
        .iter()
        .find(|x| !software_only_in(x, root))
        .or_else(|| usable.first())
        .cloned()
        .unwrap_or_default()
}

/// Whether `up` refuses render node N before it starts a box (#396, finding 637): N renders in
/// software only, where a box dies while starting, and nobody asked for it: not FORCED
/// (OMABOX_RENDER_NODE), nor the GPU the `gpu` setting WANT names.
pub fn software_refused(n: &RenderNode) -> bool {
    let forced = !asked().is_empty();
    software_refused_with(n.as_bytes(), forced, b"/")
}

/// software_refused for node N under ROOT, FORCED or not, with the `gpu` setting's WANT.
pub fn software_refused_with(n: &[u8], forced: bool, root: &[u8]) -> bool {
    software_refused_in(n, forced, &conf_want(), root)
}

/// software_refused, the devices under ROOT.
pub fn software_refused_in(n: &[u8], forced: bool, want: &[u8], root: &[u8]) -> bool {
    !forced && (want == b"auto" || !gpu_is_in(n, want, root)) && software_only_in(n, root)
}

/// render_nodes: every usable render node, for an interactive box, whose Hyprland renders on the GPU
/// the desktop's compositor names, not necessarily render_node's (finding 95). Render nodes only.
pub fn render_nodes() -> Vec<RenderNode> {
    render_nodes_in(b"/")
}

/// render_nodes, the devices under ROOT.
pub fn render_nodes_in(root: &[u8]) -> Vec<RenderNode> {
    render_globbed(root)
        .into_iter()
        .filter(|n| rw(root, n))
        .filter_map(|n| RenderNode::new(&n))
        .collect()
}

/// render_fallback N: the `gpu` setting names a GPU and N is not it, and OMABOX_RENDER_NODE did not
/// choose.
pub fn render_fallback(n: &RenderNode) -> bool {
    render_fallback_in(n, b"/")
}

/// render_fallback, the devices under ROOT.
pub fn render_fallback_in(n: &RenderNode, root: &[u8]) -> bool {
    if !asked().is_empty() {
        return false;
    }
    let want = conf_want();
    want != b"auto" && !gpu_is_in(n.as_bytes(), &want, root)
}

/// The `gpu` setting's note test (config gpu VALUE): a usable render node is the GPU WANT names.
pub fn gpu_usable_in(want: &[u8], root: &[u8]) -> bool {
    render_nodes_in(root)
        .iter()
        .any(|n| gpu_is_in(n.as_bytes(), want, root))
}

/// Under this much VRAM free (MB) on the GPU a headless box renders on, `up` says so (#470): with a
/// local model holding 14.6 of 16 GB, boxes there starved ("shell not ready after 30s").
pub const VRAM_LOW_MB: u64 = 1024;

/// An amdgpu with less VRAM than this (MB) is an APU's carve-out (2 GB here, 1.3 of it used on a
/// quiet desktop), which spills into system memory (GTT) as a matter of course: not judged.
pub const AMD_OWN_VRAM_MB: u64 = 4096;

/// How long after `up` asked nvidia-smi its answer is still waited for when `up` reads it (it is
/// started before the box and has had the box's start to answer; 26 ms here).
const SMI_GRACE: std::time::Duration = std::time::Duration::from_millis(300);

/// amdgpu's VRAM (free, total) in MB from node N's device under ROOT (mem_info_vram_used/total):
/// None for another driver, an APU's carve-out (AMD_OWN_VRAM_MB), or a read that fails.
pub fn amd_vram_in(n: &[u8], root: &[u8]) -> Option<(u64, u64)> {
    if render_driver_in(n, root) != b"amdgpu" {
        return None;
    }
    let node = n.rsplit(|&c| c == b'/').next().unwrap_or_default();
    let dev = at(root, &cat!(SYSDRM, "/", node, "/device/"));
    let read = |f: &str| -> Option<u64> {
        let b = std::fs::read(shell::path(&cat!(dev, f))).ok()?;
        String::from_utf8_lossy(&b).trim().parse().ok()
    };
    let (total, used) = (read("mem_info_vram_total")?, read("mem_info_vram_used")?);
    let mb = |b: u64| b / (1024 * 1024);
    (mb(total) >= AMD_OWN_VRAM_MB).then(|| (mb(total.saturating_sub(used)), mb(total)))
}

/// nvidia-smi's `--query-gpu=memory.free,memory.total --format=csv,noheader,nounits` (MiB) as
/// (free, total): None for anything else (an error, `[N/A]`, more than one GPU's line).
pub fn smi_vram(out: &[u8]) -> Option<(u64, u64)> {
    let t = String::from_utf8_lossy(out);
    let mut lines = t.lines().filter(|l| !l.trim().is_empty());
    let (one, more) = (lines.next()?, lines.next());
    if more.is_some() {
        return None;
    }
    let (f, tot) = one.split_once(',')?;
    Some((f.trim().parse().ok()?, tot.trim().parse().ok()?))
}

/// Another usable render node under ROOT than N, on another GPU (its slot), that renders on the GPU:
/// the one a box could be pointed at instead.
pub fn other_gpu_in(n: &[u8], root: &[u8]) -> Option<Vec<u8>> {
    let slot = render_slot_in(n, root);
    render_nodes_in(root)
        .into_iter()
        .map(|r| r.0)
        .find(|o| o != n && render_slot_in(o, root) != slot && !software_only_in(o, root))
}

/// The note for node N (its driver DRIVER, slot SLOT) with FREE of TOTAL MB, OTHER the node of
/// another GPU: None while it has VRAM_LOW_MB or more.
pub fn vram_note(
    n: &[u8],
    driver: &[u8],
    slot: &[u8],
    (free, total): (u64, u64),
    other: Option<(&[u8], &[u8])>,
) -> Option<Vec<u8>> {
    if free >= VRAM_LOW_MB {
        return None;
    }
    let node = n.rsplit(|&c| c == b'/').next().unwrap_or_default();
    let tail = match other {
        Some((o, od)) => {
            let mut w = od.splitn(2, |&c| c == b' ');
            let (d, s) = (w.next().unwrap_or_default(), w.next().unwrap_or_default());
            cat!(up_on(o, d, s, driver), " for the other, ", od, ")")
        }
        None => b"no other GPU here)".to_vec(),
    };
    Some(cat!(
        "note: GPU ",
        driver,
        " ",
        slot,
        " (",
        node,
        ") has ",
        free.to_string(),
        " MB of ",
        total.to_string(),
        " MB of video memory free; boxes there may be slow or not start (",
        tail
    ))
}

/// What `up` reads of its render node's VRAM (#470), started before the box and said after it is
/// up: amdgpu's from sysfs at once, NVIDIA's from nvidia-smi run meanwhile. Never fails up: a probe
/// that errors, or has not answered SMI_GRACE after it is read, says nothing.
pub struct VramWatch {
    node: Vec<u8>,
    figures: Option<(u64, u64)>,
    smi: Option<std::process::Child>,
}

impl VramWatch {
    /// Started for render node N (nothing for a driver it cannot read).
    pub fn start(n: &RenderNode) -> VramWatch {
        let node = n.as_bytes().to_vec();
        let mut w = VramWatch {
            figures: amd_vram_in(&node, b"/"),
            node,
            smi: None,
        };
        if w.figures.is_none() && n.is_nvidia() && crate::cmd::shot::on_path("nvidia-smi") {
            w.smi = crate::sig::command("nvidia-smi")
                .arg("-i")
                .arg(shell::path(&n.slot()))
                .args([
                    "--query-gpu=memory.free,memory.total",
                    "--format=csv,noheader,nounits",
                ])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .spawn()
                .ok();
        }
        w
    }

    /// The note, when the GPU is short of VRAM.
    pub fn note(mut self) -> Option<Vec<u8>> {
        let figures = match self.smi.take() {
            Some(c) => smi_answer(c),
            None => self.figures,
        }?;
        let other = other_gpu_in(&self.node, b"/");
        let od = other
            .as_ref()
            .map(|o| cat!(render_driver_in(o, b"/"), " ", render_slot_in(o, b"/")));
        vram_note(
            &self.node,
            &render_driver_in(&self.node, b"/"),
            &render_slot_in(&self.node, b"/"),
            figures,
            other.as_deref().zip(od.as_deref()),
        )
    }
}

impl Drop for VramWatch {
    fn drop(&mut self) {
        if let Some(mut c) = self.smi.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// nvidia-smi's figures once it has ended 0, waiting at most SMI_GRACE; killed after that.
fn smi_answer(mut c: std::process::Child) -> Option<(u64, u64)> {
    let until = std::time::Instant::now() + SMI_GRACE;
    loop {
        match c.try_wait() {
            Ok(Some(st)) => {
                let mut out = Vec::new();
                if let Some(mut o) = c.stdout.take() {
                    let _ = std::io::Read::read_to_end(&mut o, &mut out);
                }
                return st.success().then(|| smi_vram(&out)).flatten();
            }
            Ok(None) if std::time::Instant::now() < until => {
                crate::sig::sleep(std::time::Duration::from_millis(10));
            }
            _ => {
                let _ = c.kill();
                let _ = c.wait();
                return None;
            }
        }
    }
}

/// config --json's gpu_auto and gpu_now: the slots of the first usable GPU and of the one a headless
/// box renders on now (render_node's choice without OMABOX_RENDER_NODE), empty for none.
pub fn gpu_auto_now_in(ctx: &Ctx, root: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let now = crate::exit::muted(|| render_node_in(ctx, Vec::new(), root))
        .map(|n| render_slot_in(n.as_bytes(), root))
        .unwrap_or_default();
    let auto = render_nodes_in(root)
        .first()
        .map(|n| render_slot_in(n.as_bytes(), root))
        .unwrap_or_default();
    (auto, now)
}

/// pci_driver DEV: the driver a PCI device (its dir in SYSPCI) is bound to, or nothing.
fn pci_driver(dev: &[u8]) -> Vec<u8> {
    let d = cat!(dev, "/driver");
    if !shell::path(&d).exists() {
        return Vec::new();
    }
    crate::repo::readlink_f(&d)
        .map(|p| shell::basename(&p))
        .unwrap_or_default()
}

/// `$(cat FILE)`.
fn read_subst(p: &[u8]) -> Vec<u8> {
    std::fs::read(shell::path(p))
        .map(|v| shell::subst(&v))
        .unwrap_or_default()
}

/// pci_kind DEV: by its driver, else (vfio-pci, or none) by its vendor, so an NVIDIA card handed to a
/// VM is still one (finding 237).
fn pci_kind(dev: &[u8]) -> Vec<u8> {
    let k = gpu_kind(&pci_driver(dev));
    if !k.is_empty() {
        return k.to_vec();
    }
    match read_subst(&cat!(dev, "/vendor")).as_slice() {
        b"0x10de" => b"nvidia".to_vec(),
        b"0x1002" => b"amd".to_vec(),
        b"0x8086" => b"intel".to_vec(),
        _ => Vec::new(),
    }
}

/// slot_node SLOT: the render node of the GPU at PCI SLOT, or nothing.
fn slot_node(slot: &[u8], root: &[u8]) -> Vec<u8> {
    render_globbed(root)
        .into_iter()
        .find(|n| shell::path(&at(root, n)).exists() && render_slot_in(n, root) == slot)
        .unwrap_or_default()
}

/// pci_why DEV: why a box cannot render on the GPU at DEV, or nothing when it can.
fn pci_why(dev: &[u8], root: &[u8]) -> Vec<u8> {
    let drv = pci_driver(dev);
    let node = slot_node(&shell::basename(dev), root);
    if drv.is_empty() {
        b"no driver".to_vec()
    } else if node.is_empty() {
        cat!("bound to ", drv)
    } else if !rw(root, &node) {
        cat!("no access to ", node)
    } else {
        Vec::new()
    }
}

/// The PCI devices' names (`"$SYSPCI"/*`), in byte order; SYSPCI under ROOT.
fn pci_devs(root: &[u8]) -> Vec<Vec<u8>> {
    let mut devs: Vec<Vec<u8>> = std::fs::read_dir(shell::path(&at(root, SYSPCI.as_bytes())))
        .map(|rd| {
            rd.flatten()
                .map(|e| std::os::unix::ffi::OsStringExt::into_vec(e.file_name()))
                .filter(|n| n.first() != Some(&b'.'))
                .collect()
        })
        .unwrap_or_default();
    devs.sort();
    devs
}

/// lspci's name of the GPU at SLOT: the model's bracketed name (`GB203 [GeForce RTX 5070 Ti]`), or
/// the whole model; nothing without lspci.
fn lspci_name(slot: &[u8]) -> Vec<u8> {
    if !crate::exec::executable_on_path(b"lspci") {
        return Vec::new();
    }
    let mut c = crate::sig::command("lspci");
    c.args(["-mm", "-s"])
        .arg(std::ffi::OsStr::from_bytes(slot))
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[expect(
        clippy::disallowed_methods,
        reason = "before the ratchet; may run off main, where sig's foreground lock would queue it (#530)"
    )]
    let o = c.output().map(|o| o.stdout).unwrap_or_default();
    // (awk -F'"' 'NR == 1 { print $6 }')
    let first = o.split(|&c| c == b'\n').next().unwrap_or_default();
    let name = first
        .split(|&c| c == b'"')
        .nth(5)
        .map(<[u8]>::to_vec)
        .unwrap_or_default();
    shell::re_group(r"\[(.+)\]", &name, 1).unwrap_or(name)
}

/// gpu_json: the GPUs on the PCI bus (display class 0x03) for the bar widget's picker (#118): each
/// one's slot, driver, kind, name, render node and whether a box can render on it, with why not.
/// From the bus, not /dev/dri, so a GPU handed to a VM (vfio-pci) is listed too.
pub fn gpu_json() -> serde_json::Value {
    gpu_json_in(b"/")
}

/// gpu_json, the devices under ROOT.
pub fn gpu_json_in(root: &[u8]) -> serde_json::Value {
    use serde_json::{Map, Value};
    let s = crate::json::bytes;
    let or_null = |v: &[u8]| if v.is_empty() { Value::Null } else { s(v) };
    let mut all = Vec::new();
    for slot in pci_devs(root) {
        let dev = at(root, &cat!(SYSPCI, "/", slot));
        if !read_subst(&cat!(dev, "/class")).starts_with(b"0x03") {
            continue;
        }
        let why = pci_why(&dev, root);
        let mut m = Map::new();
        m.insert("pci".into(), s(&slot));
        m.insert("driver".into(), s(&pci_driver(&dev)));
        m.insert("kind".into(), or_null(&pci_kind(&dev)));
        m.insert("name".into(), s(&lspci_name(&slot)));
        m.insert("node".into(), or_null(&slot_node(&slot, root)));
        m.insert("available".into(), Value::Bool(why.is_empty()));
        if !why.is_empty() {
            m.insert("why".into(), s(&why));
        }
        all.push(Value::Object(m));
    }
    Value::Array(all)
}

/// gpu_list: every render node, for `omabox config gpu` (#156): its driver, its slot, the values
/// that name it, and `*` on the one a headless box would render on now (render_node's choice, said
/// without its note).
pub fn gpu_list(ctx: &Ctx) -> Vec<u8> {
    gpu_list_in(ctx, b"/")
}

/// gpu_list, the devices under ROOT.
pub fn gpu_list_in(ctx: &Ctx, root: &[u8]) -> Vec<u8> {
    let usen =
        crate::exit::muted(|| render_node_in(ctx, shell::env_or_empty("OMABOX_RENDER_NODE"), root))
            .map(|n| n.as_bytes().to_vec())
            .unwrap_or_default();
    let mut o = Vec::new();
    let env = shell::env_or_empty("OMABOX_RENDER_NODE");
    if !env.is_empty() {
        o.extend_from_slice(&cat!(
            "OMABOX_RENDER_NODE=",
            env,
            " overrides the setting here\n"
        ));
    }
    o.extend_from_slice(
        b"GPUs (* = where a headless box renders now; set one with: omabox config gpu VALUE):\n",
    );
    let pad = |v: &[u8], w: usize| {
        let mut v = v.to_vec();
        while v.len() < w {
            v.push(b' ');
        }
        v
    };
    for n in render_globbed(root) {
        if !shell::path(&at(root, &n)).exists() {
            continue;
        }
        let d = render_driver_in(&n, root);
        let slot = render_slot_in(&n, root);
        let k = gpu_kind(&d);
        let mark: &[u8] = if n == usen { b"*" } else { b" " };
        let node = n.rsplit(|&c| c == b'/').next().unwrap_or_default();
        let names = if k.is_empty() {
            cat!("gpu ", slot)
        } else {
            cat!("gpu ", k, " or gpu ", slot)
        };
        let usable: &[u8] = if rw(root, &n) {
            b""
        } else {
            b" (not usable: no access)"
        };
        o.extend_from_slice(&cat!(
            mark,
            " ",
            pad(node, 11),
            " ",
            pad(&d, 8),
            " ",
            pad(&slot, 13),
            " ",
            names,
            usable,
            "\n"
        ));
    }
    o
}

/// gpu_why_not WANT: why no usable GPU is the one WANT names (a kind or a slot), each such GPU with
/// its reason ("0000:01:00.0: bound to vfio-pci"), or that there is none.
pub fn gpu_why_not(want: &[u8]) -> Vec<u8> {
    gpu_why_not_in(want, b"/")
}

/// gpu_why_not, the devices under ROOT.
pub fn gpu_why_not_in(want: &[u8], root: &[u8]) -> Vec<u8> {
    let mut why: Vec<u8> = Vec::new();
    for name in pci_devs(root) {
        let dev = at(root, &cat!(SYSPCI, "/", name));
        if !read_subst(&cat!(dev, "/class")).starts_with(b"0x03") {
            continue;
        }
        let ok = match want {
            b"nvidia" | b"amd" | b"intel" => pci_kind(&dev) == want,
            _ => name == want,
        };
        if !ok {
            continue;
        }
        let w = pci_why(&dev, root);
        if !why.is_empty() {
            why.extend_from_slice(b"; ");
        }
        let w = if w.is_empty() {
            b"usable now".to_vec()
        } else {
            w
        };
        why.extend_from_slice(&cat!(name, ": ", w));
    }
    if !why.is_empty() {
        return why;
    }
    match want {
        b"nvidia" | b"amd" | b"intel" => cat!("no ", want, " GPU on this machine"),
        _ => cat!("no GPU at ", want),
    }
}

/// nvidia_device RENDER [CREATE]: the /dev/nvidiaN of RENDER's GPU (nvidia_node); CREATE false
/// leaves a missing node missing. Never a DRM card.
pub fn nvidia_device(ctx: &Ctx, render: &RenderNode, create: bool) -> Res<NvidiaDev> {
    let slot = render.slot();
    let p = nvidia_node(ctx, &slot, create, b"/proc/driver/nvidia", b"/dev")?;
    NvidiaDev::new(&p).ok_or_else(|| {
        ctx.die(cat!(
            "NVIDIA GPU ",
            slot,
            ": ",
            p,
            " is not one of NVIDIA's device nodes"
        ))
    })
}

/// nvidia_node SLOT CREATE PROC DEV: the DEV/nvidiaN of the GPU at PCI SLOT (PROC and DEV stand in for
/// /proc/driver/nvidia and /dev in the unit tests). A GPU switched to the nvidia driver at runtime can
/// lack its nodes until something creates them (finding 122): NVIDIA's setuid helper, nvidia-modprobe,
/// is asked once for each missing one, unless CREATE is false. /dev/nvidiactl is minor 255: `-c MINOR`
/// makes only /dev/nvidiaMINOR (finding 254).
pub fn nvidia_node(ctx: &Ctx, slot: &[u8], create: bool, proc: &[u8], dev: &[u8]) -> Res<Vec<u8>> {
    let run = |m: &[u8]| {
        let mut c = crate::sig::command("nvidia-modprobe");
        c.arg("-c")
            .arg(shell::path(m))
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        let _ = crate::sig::run_status(c);
    };
    let helper: Option<&Helper> =
        crate::exec::executable_on_path(b"nvidia-modprobe").then_some(&run);
    nvidia_node_with(ctx, slot, create, proc, dev, helper)
}

/// `nvidia-modprobe -c MINOR`, as nvidia_node_with is given it.
pub type Helper<'a> = dyn Fn(&[u8]) + 'a;

/// nvidia_node with HELPER as `nvidia-modprobe -c MINOR` (None: not on PATH), so a #[test] can be
/// the helper, never the real one, which is setuid root and makes /dev nodes.
pub fn nvidia_node_with(
    ctx: &Ctx,
    slot: &[u8],
    create: bool,
    proc: &[u8],
    dev: &[u8],
    helper: Option<&Helper>,
) -> Res<Vec<u8>> {
    let info = cat!(proc, "/gpus/", slot, "/information");
    let text = match std::fs::read(shell::path(&info)) {
        Ok(t) if access(&info, libc::R_OK) => t,
        _ => return Err(ctx.die(cat!("NVIDIA GPU ", slot, " has no ", info))),
    };
    let minor = device_minor(&text);
    if minor.is_empty() || !minor.iter().all(u8::is_ascii_digit) {
        return Err(ctx.die(cat!("NVIDIA GPU ", slot, ": no device minor in ", info)));
    }
    let mut miss = nvidia_missing(dev, &minor);
    if let Some(run) = helper.filter(|_| create && !miss.is_empty()) {
        for m in &miss {
            run(m);
        }
        miss = nvidia_missing(dev, &minor);
    }
    if !miss.is_empty() {
        let (mut what, mut run) = (Vec::new(), Vec::new());
        for m in &miss {
            if m == b"255" {
                what.extend_from_slice(&cat!(" ", dev, "/nvidiactl"));
            } else {
                what.extend_from_slice(&cat!(" ", dev, "/nvidia", m));
            }
            run.extend_from_slice(&cat!(" `nvidia-modprobe -c ", m, "`"));
        }
        return Err(ctx.die(cat!(
            "NVIDIA GPU ",
            slot,
            " has no usable",
            what,
            " (run",
            run,
            ", NVIDIA's helper from nvidia-utils, no root needed), then try again"
        )));
    }
    Ok(cat!(dev, "/nvidia", minor))
}

/// `awk -F: '/^Device Minor:/ {gsub(/[[:space:]]/, "", $2); print $2}'`: each such line's second
/// field, white space out, one a line.
fn device_minor(text: &[u8]) -> Vec<u8> {
    let mut out: Vec<Vec<u8>> = Vec::new();
    for l in text.split(|&c| c == b'\n') {
        if !l.starts_with(b"Device Minor:") {
            continue;
        }
        let f = l.split(|&c| c == b':').nth(1).unwrap_or_default();
        out.push(
            f.iter()
                .copied()
                .filter(|c| !c.is_ascii_whitespace())
                .collect(),
        );
    }
    out.join(&b'\n')
}

/// nvidia_missing DEV MINOR: the minors of the nodes nvidia_node needs that DEV lacks, the GPU's and
/// 255 (nvidiactl).
fn nvidia_missing(dev: &[u8], minor: &[u8]) -> Vec<Vec<u8>> {
    use std::os::unix::fs::FileTypeExt;
    let chr = |p: Vec<u8>| {
        std::fs::metadata(shell::path(&p)).is_ok_and(|m| m.file_type().is_char_device())
    };
    let mut v = Vec::new();
    if !chr(cat!(dev, "/nvidia", minor)) {
        v.push(minor.to_vec());
    }
    if !chr(cat!(dev, "/nvidiactl")) {
        v.push(b"255".to_vec());
    }
    v
}

/// nvidia_card RENDER: the name (cardN) of the primary node of RENDER's GPU, the path NVIDIA's EGL
/// gives as its device file (EGL_DRM_DEVICE_FILE_EXT); None when sysfs names none.
pub fn nvidia_card(render: &RenderNode) -> Option<Vec<u8>> {
    nvidia_card_in(render.as_bytes(), SYSDRM.as_bytes())
}

/// nvidia_card RENDER SYS (SYS stands in for /sys/class/drm in the unit tests). The glob's names in
/// byte order (finding 446).
pub fn nvidia_card_in(render: &[u8], sys: &[u8]) -> Option<Vec<u8>> {
    let node = render.rsplit(|&c| c == b'/').next().unwrap_or_default();
    let dir = cat!(sys, "/", node, "/device/drm");
    shell::glob(&shell::path(&dir), false)
        .into_iter()
        .find(|n| shell::re_match("^card[0-9]+$", n))
}

/// What `up` says of a box on NVIDIA render node N whose Vulkan apps cannot show a window (#713: a
/// screen on an NVIDIA card keeps nvidia-modeset out of the box), when another GPU here can.
pub fn vulkan_note(n: &RenderNode) -> Option<Vec<u8>> {
    vulkan_note_in(n.as_bytes(), b"/")
}

/// vulkan_note, the devices under ROOT.
pub fn vulkan_note_in(n: &[u8], root: &[u8]) -> Option<Vec<u8>> {
    if render_driver_in(n, root) != b"nvidia" || nvidia_screens_off_in(root) {
        return None;
    }
    let o = other_gpu_in(n, root).filter(|o| render_driver_in(o, root) != b"nvidia")?;
    Some(cat!(
        "note: Vulkan apps in this box show no window, or draw on the CPU: an NVIDIA card here has a screen connected; a box for them: ",
        up_on(
            &o,
            &render_driver_in(&o, root),
            &render_slot_in(&o, root),
            b"nvidia"
        )
    ))
}

/// nvidia_screens_off: an NVIDIA card is here and none has a screen connected (#580, finding 909).
/// `/dev/nvidia-modeset` is NVIDIA's mode-setting interface for every one of its GPUs, so a box gets
/// it only then: every NVIDIA card lists its connectors and each reads `disconnected`. A card with
/// none listed (`nvidia-drm.modeset=0`, where NVKMS drives the screen out of DRM's sight) counts as
/// one with a screen. Read once, when the box starts: a screen plugged in later does not take the
/// node back.
pub fn nvidia_screens_off() -> bool {
    nvidia_screens_off_in(b"/")
}

/// nvidia_screens_off, the devices under ROOT. Anything but `disconnected` (`connected`, `unknown`, a
/// status that cannot be read) counts as a screen.
pub fn nvidia_screens_off_in(root: &[u8]) -> bool {
    let sys = at(root, SYSDRM.as_bytes());
    let cards: Vec<Vec<u8>> = shell::glob(&shell::path(&sys), false)
        .into_iter()
        .filter(|n| shell::re_match("^card[0-9]+$", n))
        .filter(|n| render_driver_in(n, root) == b"nvidia")
        .collect();
    !cards.is_empty()
        && cards.iter().all(|c| {
            let dir = cat!(&sys, "/", c);
            let connectors: Vec<Vec<u8>> = shell::glob(&shell::path(&dir), false)
                .into_iter()
                .filter(|n| n.starts_with(&cat!(c, "-")))
                .collect();
            !connectors.is_empty()
                && connectors.iter().all(|n| {
                    std::fs::read(shell::path(&cat!(&dir, "/", n, "/status")))
                        .is_ok_and(|s| s.trim_ascii() == b"disconnected")
                })
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn render_nodes_only() {
        for ok in [&b"/dev/dri/renderD128"[..], b"/dev/dri/renderD0"] {
            assert!(RenderNode::new(ok).is_some(), "{ok:?}");
        }
        for bad in [
            &b"/dev/dri/card0"[..],
            b"/dev/dri/card1",
            b"/dev/input/event3",
            b"/run/seatd.sock",
            b"/dev/dri/renderD",
            b"/dev/dri/renderD12a",
            b"/dev/dri/renderD128/../card0",
            b"/dev/dri/renderD128/",
            b"/dev/dri/renderD128\n",
            b"/dev/dri//renderD128",
            b"dev/dri/renderD128",
            b"/dev/dri/renderD\xd9\xa1",
        ] {
            assert!(RenderNode::new(bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn nvidia_screens_off_only_without_a_screen() {
        // #580: /dev/nvidia-modeset only while no NVIDIA card drives a screen.
        let t = std::env::temp_dir().join(format!("omabox-nvscr-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        let tb = t.as_os_str().as_bytes().to_vec();
        let drm = t.join("sys/class/drm");
        let card = |c: &str, driver: &str| {
            std::fs::create_dir_all(t.join("sys/bus/pci/drivers").join(driver)).unwrap();
            std::fs::create_dir_all(drm.join(c).join("device")).unwrap();
            std::os::unix::fs::symlink(
                t.join("sys/bus/pci/drivers").join(driver),
                drm.join(c).join("device/driver"),
            )
            .unwrap();
        };
        let status = |c: &str, conn: &str, st: &str| {
            let d = drm.join(c).join(format!("{c}-{conn}"));
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("status"), format!("{st}\n")).unwrap();
        };
        // no NVIDIA card: not off (nothing to bind for)
        assert!(!nvidia_screens_off_in(&tb));
        card("card0", "nvidia");
        // no connector listed (nvidia-drm.modeset=0: NVKMS may drive a screen DRM cannot see)
        assert!(!nvidia_screens_off_in(&tb));
        status("card0", "DP-1", "disconnected");
        status("card0", "HDMI-A-1", "disconnected");
        assert!(nvidia_screens_off_in(&tb));
        // another GPU's screen does not count
        card("card1", "amdgpu");
        status("card1", "eDP-1", "connected");
        assert!(nvidia_screens_off_in(&tb));
        // a screen on any NVIDIA card, or a status it cannot tell, does
        status("card0", "HDMI-A-1", "connected");
        assert!(!nvidia_screens_off_in(&tb));
        status("card0", "HDMI-A-1", "unknown");
        assert!(!nvidia_screens_off_in(&tb));
        status("card0", "HDMI-A-1", "disconnected");
        card("card2", "nvidia");
        status("card2", "DP-1", "connected");
        assert!(!nvidia_screens_off_in(&tb));
        // no render node, no other GPU: nothing to point at (#713)
        assert_eq!(vulkan_note_in(b"/dev/dri/renderD128", &tb), None);
        std::fs::remove_dir_all(&t).unwrap();
    }

    #[test]
    fn another_gpu_by_name() {
        let on = |od: &[u8], os: &[u8], d: &[u8]| {
            String::from_utf8(up_on(b"/dev/dri/renderD130", od, os, d)).unwrap()
        };
        assert_eq!(
            on(b"amdgpu", b"0000:03:00.0", b"nvidia"),
            "omabox up --gpu amd --new"
        );
        // two of one kind: by its slot; no name for its driver: by its node
        assert_eq!(
            on(b"nvidia", b"0000:03:00.0", b"nvidia"),
            "omabox up --gpu 0000:03:00.0 --new"
        );
        assert_eq!(
            on(b"virtio_gpu", b"", b"nvidia"),
            "OMABOX_RENDER_NODE=/dev/dri/renderD130 omabox up --new"
        );
        assert!(!ask_gpu(b"auto") && !ask_gpu(b"/dev/dri/card0") && !ask_gpu(b"geforce"));
    }

    #[test]
    fn nvidia_nodes_only() {
        for ok in [
            &b"/dev/nvidia0"[..],
            b"/dev/nvidia12",
            b"/dev/nvidiactl",
            b"/dev/nvidia-uvm",
            b"/dev/nvidia-modeset",
        ] {
            assert!(NvidiaDev::new(ok).is_some(), "{ok:?}");
        }
        for bad in [
            &b"/dev/nvidia"[..],
            b"/dev/nvidia-uvm-tools",
            b"/dev/dri/card0",
            b"/dev/nvidia0/../input",
            b"/dev/nvidiactl\n",
        ] {
            assert!(NvidiaDev::new(bad).is_none(), "{bad:?}");
        }
    }

    proptest! {
        // No path either type accepts is the seat's: a card node, an input device, seatd's socket,
        // the system bus, a runtime dir, or one that climbs out with `..`.
        #[test]
        fn no_seat_path_is_a_box_gpu_node(tail in "[a-zA-Z0-9/._-]{0,24}", pre in prop::sample::select(vec![
            "/dev/dri/renderD", "/dev/dri/card", "/dev/input/", "/run/seatd", "/run/dbus/", "/run/user/",
            "/dev/nvidia", "/dev/", "",
        ])) {
            let p = format!("{pre}{tail}");
            let r = RenderNode::new(p.as_bytes()).map(|r| r.0);
            let n = NvidiaDev::new(p.as_bytes()).map(|n| n.0);
            for ok in [r, n].into_iter().flatten() {
                let s = String::from_utf8_lossy(&ok).into_owned();
                prop_assert!(!s.contains("card") && !s.contains("input") && !s.contains("seatd"));
                prop_assert!(!s.contains("..") && !s.starts_with("/run") && !s.contains("dbus"));
                prop_assert!(s.starts_with("/dev/dri/renderD") || s.starts_with("/dev/nvidia"));
            }
        }
    }

    #[test]
    fn card_placeholder_is_an_empty_file() {
        let d = std::env::temp_dir().join(format!("omabox-cp-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let db = shell::bytes(&d).to_vec();
        std::fs::write(d.join("card-placeholder"), b"x").unwrap();
        let c = CardPlaceholder::make(&db, b"card1").unwrap();
        assert_eq!(c.dest(), b"/dev/dri/card1");
        assert_eq!(std::fs::metadata(shell::path(c.src())).unwrap().len(), 0);
        assert!(CardPlaceholder::make(&db, b"renderD128").is_err());
        assert!(CardPlaceholder::make(&db, b"card1/../x").is_err());
        assert!(CardPlaceholder::make(b"/dev/dri", b"card1").is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// #470: a stand-in tree with an amdgpu (VRAM figures of its own) and an NVIDIA card.
    #[test]
    fn vram_low_is_said_with_the_other_gpu() {
        use std::os::unix::fs::symlink;
        let d = std::env::temp_dir().join(format!("omabox-vram-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let r = shell::bytes(&d).to_vec();
        std::fs::create_dir_all(d.join("dev/dri")).unwrap();
        let gpu = |node: &str, slot: &str, drv: &str| {
            std::fs::write(d.join(format!("dev/dri/{node}")), "").unwrap();
            let dev = d.join(format!("sys/devices/pci0000:00/{slot}"));
            std::fs::create_dir_all(&dev).unwrap();
            std::fs::create_dir_all(d.join(format!("sys/bus/pci/drivers/{drv}"))).unwrap();
            let _ = symlink(
                d.join(format!("sys/bus/pci/drivers/{drv}")),
                dev.join("driver"),
            );
            std::fs::create_dir_all(d.join(format!("sys/class/drm/{node}"))).unwrap();
            let _ = symlink(&dev, d.join(format!("sys/class/drm/{node}/device")));
            dev
        };
        let amd = gpu("renderD128", "0000:03:00.0", "amdgpu");
        gpu("renderD129", "0000:01:00.0", "nvidia");
        let (a, n) = (&b"/dev/dri/renderD128"[..], &b"/dev/dri/renderD129"[..]);
        let mib = |m: u64| (m * 1024 * 1024).to_string();
        // amdgpu with 8 GB of its own: 7.5 GB used is 512 MB free
        std::fs::write(amd.join("mem_info_vram_total"), mib(8192) + "\n").unwrap();
        std::fs::write(amd.join("mem_info_vram_used"), mib(7680)).unwrap();
        assert_eq!(amd_vram_in(a, &r), Some((512, 8192)));
        // not amdgpu, or no figures: None
        assert_eq!(amd_vram_in(n, &r), None);
        // an APU's 2 GB carve-out: not judged
        std::fs::write(amd.join("mem_info_vram_total"), mib(2048)).unwrap();
        std::fs::write(amd.join("mem_info_vram_used"), mib(1316)).unwrap();
        assert_eq!(amd_vram_in(a, &r), None);
        std::fs::write(amd.join("mem_info_vram_used"), "x").unwrap();
        assert_eq!(amd_vram_in(a, &r), None);
        // the other GPU of each
        assert_eq!(other_gpu_in(n, &r), Some(a.to_vec()));
        assert_eq!(other_gpu_in(a, &r), Some(n.to_vec()));
        // nvidia-smi's answers
        assert_eq!(smi_vram(b"926, 16303\n"), Some((926, 16303)));
        assert_eq!(smi_vram(b"[N/A], [N/A]\n"), None);
        assert_eq!(smi_vram(b"1, 2\n3, 4\n"), None);
        assert_eq!(smi_vram(b""), None);
        assert_eq!(smi_vram(b"No devices were found\n"), None);
        // the note: said under 1 GB free, naming the other GPU's node
        let o = Some((a, &b"amdgpu 0000:03:00.0"[..]));
        assert_eq!(
            String::from_utf8(vram_note(n, b"nvidia", b"0000:01:00.0", (926, 16303), o).unwrap())
                .unwrap(),
            "note: GPU nvidia 0000:01:00.0 (renderD129) has 926 MB of 16303 MB of video memory free; boxes there may be slow or not start (omabox up --gpu amd --new for the other, amdgpu 0000:03:00.0)"
        );
        assert!(
            vram_note(n, b"nvidia", b"s", (10, 16303), None)
                .unwrap()
                .ends_with(b"(no other GPU here)")
        );
        // a probe that answers, errors, or takes long (killed after the grace, within it)
        let sh = |c: &str| {
            std::process::Command::new("sh")
                .args(["-c", c])
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap()
        };
        assert_eq!(smi_answer(sh("echo '512, 16303'")), Some((512, 16303)));
        assert_eq!(smi_answer(sh("echo '512, 16303'; exit 9")), None);
        let t = std::time::Instant::now();
        assert_eq!(smi_answer(sh("sleep 5; echo '512, 16303'")), None);
        assert!(t.elapsed() < std::time::Duration::from_secs(2));
        // with room: nothing
        assert_eq!(vram_note(n, b"nvidia", b"s", (1024, 16303), o), None);
        assert_eq!(vram_note(n, b"nvidia", b"s", (12000, 16303), o), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn device_minor_as_awk() {
        assert_eq!(
            device_minor(b"Model: x\nDevice Minor: \t 1 \nIRQ: 2\n"),
            b"1"
        );
        assert_eq!(device_minor(b"Device Minor:"), b"");
        assert_eq!(device_minor(b"Device Minor: 0\nDevice Minor: 3"), b"0\n3");
        assert_eq!(device_minor(b" Device Minor: 0"), b"");
    }

    #[test]
    fn nvidia_node_and_card_in_a_fake_tree() {
        let t = std::env::temp_dir().join(format!("omabox-nv-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        let tb = shell::bytes(&t).to_vec();
        std::fs::create_dir_all(t.join("proc/gpus/0000:01:00.0")).unwrap();
        std::fs::create_dir_all(t.join("dev")).unwrap();
        std::fs::write(
            t.join("proc/gpus/0000:01:00.0/information"),
            "Model: X\nDevice Minor: 0\n",
        )
        .unwrap();
        let mut ctx = Ctx::new(b"up", b"/x".to_vec());
        ctx.parsed();
        let (p, d) = (cat!(tb, "/proc"), cat!(tb, "/dev"));
        // (no char devices in a temp dir: both missing, said; nothing created)
        let r = crate::exit::muted(|| nvidia_node(&ctx, b"0000:01:00.0", false, &p, &d));
        assert!(r.is_err());
        assert_eq!(
            nvidia_missing(&d, b"0"),
            vec![b"0".to_vec(), b"255".to_vec()]
        );
        let r = crate::exit::muted(|| nvidia_node(&ctx, b"0000:02:00.0", false, &p, &d));
        assert!(r.is_err());
        std::fs::create_dir_all(t.join("sys/renderD128/device/drm/card1")).unwrap();
        std::fs::create_dir_all(t.join("sys/renderD128/device/drm/renderD128")).unwrap();
        let s = cat!(tb, "/sys");
        assert_eq!(
            nvidia_card_in(b"/dev/dri/renderD128", &s),
            Some(b"card1".to_vec())
        );
        assert_eq!(nvidia_card_in(b"/dev/dri/renderD129", &s), None);
        std::fs::remove_dir_all(&t).unwrap();
    }

    /// t_unit_nvidia: nvidia_node with a stand-in nvidia-modprobe (never the real one: it is setuid
    /// root and makes /dev nodes) that logs its words and makes the node it is asked for, or fails;
    /// the nodes it makes links to /dev/null, a character device.
    #[test]
    fn nvidia_node_asks_the_helper_as_bash() {
        use std::cell::RefCell;
        let t = std::env::temp_dir().join(format!("omabox-nvh-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        let tb = shell::bytes(&t).to_vec();
        let slot = b"0000:01:00.0";
        std::fs::create_dir_all(t.join("proc/gpus/0000:01:00.0")).unwrap();
        std::fs::create_dir_all(t.join("dev")).unwrap();
        let info = t.join("proc/gpus/0000:01:00.0/information");
        std::fs::write(
            &info,
            "Model: \t\t NVIDIA GeForce RTX 5070 Ti\nIRQ:   \t\t 180\nDevice Minor: \t 3\n",
        )
        .unwrap();
        let ctl = t.join("dev/nvidiactl");
        let gpu = t.join("dev/nvidia3");
        std::os::unix::fs::symlink("/dev/null", &ctl).unwrap();
        let (p, d) = (cat!(tb, "/proc"), cat!(tb, "/dev"));
        let mut ctx = Ctx::new(b"up", b"/x".to_vec());
        ctx.parsed();
        let calls: RefCell<Vec<String>> = RefCell::default();
        let make = RefCell::new(false);
        let helper = |m: &[u8]| {
            calls
                .borrow_mut()
                .push(format!("-c {}", String::from_utf8_lossy(m)));
            if *make.borrow() {
                let n = if m == b"255" {
                    "nvidiactl".to_string()
                } else {
                    format!("nvidia{}", String::from_utf8_lossy(m))
                };
                let _ = std::os::unix::fs::symlink("/dev/null", t.join("dev").join(n));
            }
        };
        let nv = |create: bool| {
            crate::exit::heard(|| nvidia_node_with(&ctx, slot, create, &p, &d, Some(&helper)))
        };
        let take = || std::mem::take(&mut *calls.borrow_mut()).join(" ");
        // a missing node the helper does not create: what to run, after asking it once
        let (r, said) = nv(true);
        assert!(r.is_err());
        assert!(
            said.contains(&format!(
                "no usable {tb}/dev/nvidia3 (run `nvidia-modprobe -c 3`,",
                tb = t.display()
            )),
            "{said}"
        );
        assert_eq!(take(), "-c 3");
        // CREATE false (an interactive box's other GPUs): not asked
        let (r, said) = nv(false);
        assert!(r.is_err() && said.contains("no usable"), "{said}");
        assert_eq!(take(), "");
        // a missing node the helper creates; then one there: used, not asked
        *make.borrow_mut() = true;
        assert_eq!(nv(true).0.unwrap(), cat!(tb, "/dev/nvidia3"));
        assert_eq!(take(), "-c 3");
        assert_eq!(nv(true).0.unwrap(), cat!(tb, "/dev/nvidia3"));
        assert_eq!(take(), "");
        // a missing control node asks too, for minor 255, and says what makes it
        std::fs::remove_file(&ctl).unwrap();
        *make.borrow_mut() = false;
        let (r, said) = nv(true);
        assert!(r.is_err());
        assert!(
            said.contains(&format!(
                "no usable {}/dev/nvidiactl (run `nvidia-modprobe -c 255`,",
                t.display()
            )),
            "{said}"
        );
        assert_eq!(take(), "-c 255");
        *make.borrow_mut() = true;
        assert_eq!(nv(true).0.unwrap(), cat!(tb, "/dev/nvidia3"));
        assert_eq!(take(), "-c 255");
        // both missing: both named, both asked for, one call each
        std::fs::remove_file(&ctl).unwrap();
        std::fs::remove_file(&gpu).unwrap();
        *make.borrow_mut() = false;
        let (r, said) = nv(true);
        assert!(r.is_err());
        let want = format!(
            "no usable {d}/dev/nvidia3 {d}/dev/nvidiactl (run `nvidia-modprobe -c 3` `nvidia-modprobe -c 255`,",
            d = t.display()
        );
        assert!(said.contains(&want), "{said}");
        assert_eq!(take(), "-c 3 -c 255");
        // no helper on PATH: not asked, the same words
        let (r, said) = crate::exit::heard(|| nvidia_node_with(&ctx, slot, true, &p, &d, None));
        assert!(r.is_err() && said.contains("no usable"), "{said}");
        assert_eq!(take(), "");
        // no device minor in the driver's file; a GPU the driver does not list
        std::fs::write(&info, "Model: x\n").unwrap();
        let (r, said) = nv(true);
        assert!(r.is_err() && said.contains("no device minor"), "{said}");
        let (r, said) = crate::exit::heard(|| {
            nvidia_node_with(&ctx, b"0000:02:00.0", true, &p, &d, Some(&helper))
        });
        assert!(r.is_err());
        assert!(
            said.contains(&format!(
                "has no {}/proc/gpus/0000:02:00.0/information",
                t.display()
            )),
            "{said}"
        );
        // nvidia_card (finding 294): the card, not its control or render entries; none; a node sysfs lacks
        std::fs::create_dir_all(t.join("drm/renderD129/device/drm/card0")).unwrap();
        std::fs::create_dir_all(t.join("drm/renderD129/device/drm/renderD129")).unwrap();
        std::fs::create_dir_all(t.join("drm/renderD130/device/drm/renderD130")).unwrap();
        std::os::unix::fs::symlink("card0", t.join("drm/renderD129/device/drm/controlD64"))
            .unwrap();
        let s = cat!(tb, "/drm");
        assert_eq!(
            nvidia_card_in(b"/dev/dri/renderD129", &s),
            Some(b"card0".to_vec())
        );
        assert_eq!(nvidia_card_in(b"/dev/dri/renderD130", &s), None);
        assert_eq!(nvidia_card_in(b"/dev/dri/renderD131", &s), None);
        std::fs::remove_dir_all(&t).unwrap();
    }
}
