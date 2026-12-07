//! --only (#376): which checkpoints a run takes.

use super::*;

/// What check run passes on to its comparison and its reports: --only's patterns (#376; none: all
/// checkpoints) and --report-scale (#402; 0 or 1: report.png alone).
#[derive(Default, Clone)]
pub(super) struct Opts {
    pub(super) only: Vec<Vec<u8>>,
    pub(super) scale: u32,
}

/// An --only pattern: a checkpoint's ID or a glob of IDs (`*`, `?`, `[...]`).
fn only_ok(p: &[u8]) -> bool {
    !p.is_empty()
        && p.len() <= 64
        && p.iter()
            .all(|&c| c.is_ascii_alphanumeric() || b"._-*?[]!".contains(&c))
}

/// --only's value, comma-separated patterns, each checked (None: one is not a pattern).
pub(super) fn only_split(v: &[u8]) -> Option<Vec<Vec<u8>>> {
    let ps: Vec<Vec<u8>> = v
        .split(|&c| c == b',')
        .filter(|p| !p.is_empty())
        .map(<[u8]>::to_vec)
        .collect();
    (!ps.is_empty() && ps.iter().all(|p| only_ok(p))).then_some(ps)
}

/// Whether ID matches the glob PAT (fnmatch, as a shell's case).
pub(super) fn glob_match(pat: &[u8], id: &[u8]) -> bool {
    let (Ok(p), Ok(s)) = (
        std::ffi::CString::new(pat.to_vec()),
        std::ffi::CString::new(id.to_vec()),
    ) else {
        return false;
    };
    // SAFETY: two NUL-ended strings alive for the call.
    unsafe { libc::fnmatch(p.as_ptr(), s.as_ptr(), 0) == 0 }
}

/// Whether a run with --only ONLY takes checkpoint ID (no --only: every one).
pub(super) fn wanted(only: &[Vec<u8>], id: &[u8]) -> bool {
    only.is_empty() || only.iter().any(|p| glob_match(p, id))
}

/// The --only of the run a scenario is in, from OMABOX_CHECK_ONLY (none: every checkpoint).
pub(super) fn env_only() -> Vec<Vec<u8>> {
    let v = shell::env_or_empty("OMABOX_CHECK_ONLY");
    v.split(|&c| c == b',')
        .filter(|p| !p.is_empty())
        .map(<[u8]>::to_vec)
        .collect()
}
