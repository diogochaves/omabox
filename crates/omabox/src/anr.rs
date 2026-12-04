//! Hyprland's not-responding dialog (#487, finding 784): an app that misses `misc:anr_missed_pings`
//! pings in a row gets Hyprland's "Application Not Responding" dialog, a `hyprland-dialog` client it
//! starts. Hyprland says nothing else of it (no field in `hyprctl clients`, no event, nothing in Lua
//! in 0.57), so the dialog is the signal: its `--text`, which Hyprland fills with the hung app's
//! `TITLE - CLASS` in every language it has, names the app among the box's clients. shot says it as
//! a warning (look's problems), wait still, change and window as why they are not satisfied, tree as
//! what the dialog is.

use crate::cat;
use crate::exec::{ErrTo, Out, on_box};
use crate::exit::{Ctx, say};
use serde_json::Value;

/// The dialog's class (and its program).
pub const DIALOG_CLASS: &str = "hyprland-dialog";

/// Hyprland's English title of the dialog: the one dialog named when its app is not among the clients.
const ANR_TITLE_EN: &str = "Application Not Responding";

/// What every line about a hang holds, for look to pick shot's warning out as a problem.
pub const MARK: &[u8] = b" is not responding (Hyprland's dialog";

/// One app Hyprland holds as not responding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hang {
    /// The app in words: `CLASS "TITLE" (pid N)`.
    pub app: Vec<u8>,
    /// Its pid in the box (empty: not among the clients).
    pub pid: Vec<u8>,
    /// Its windows' addresses.
    pub addrs: Vec<Vec<u8>>,
    /// The dialog's address and pid.
    pub dialog: Vec<u8>,
    pub dialog_pid: Vec<u8>,
    /// How long the dialog has been up, in seconds (None: not read).
    pub secs: Option<i64>,
}

impl Hang {
    /// `APP is not responding (Hyprland's dialog, since 12 s)`.
    pub fn words(&self) -> Vec<u8> {
        let since = match self.secs {
            Some(s) => format!(", since {s} s"),
            None => String::new(),
        };
        cat!(self.app, MARK, since, ")")
    }
}

fn s(v: &Value, k: &str) -> String {
    v.get(k)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn num(v: &Value, k: &str) -> String {
    v.get(k).map(Value::to_string).unwrap_or_default()
}

fn is_dialog(c: &Value) -> bool {
    s(c, "class") == DIALOG_CLASS || s(c, "initialClass") == DIALOG_CLASS
}

/// TITLE cut to 50 characters, control characters as `?`.
fn plain_title(t: &str) -> Vec<u8> {
    let mut o: String = t
        .chars()
        .take(50)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect();
    if t.chars().count() > 50 {
        o.push('…');
    }
    o.into_bytes()
}

/// The value after OPT in a dialog's ARGV.
fn opt<'a>(argv: &'a [Vec<u8>], o: &[u8]) -> Option<&'a [u8]> {
    let i = argv.iter().position(|a| a == o)?;
    argv.get(i + 1).map(Vec::as_slice)
}

/// The hangs CLIENTS (`hyprctl -j clients`, or omabox's windows list: both have class, title, pid
/// and address) show, each dialog's argv and age read by PROC(its pid). A dialog that names no
/// client is the hang of an app gone from the list only with Hyprland's English title; any other is
/// another dialog of Hyprland's (a permission's, safe mode's), no hang.
pub fn hangs_in(
    clients: &[u8],
    proc: impl Fn(&[u8]) -> Option<(Vec<Vec<u8>>, Option<i64>)>,
) -> Vec<Hang> {
    let Ok(Value::Array(cs)) = serde_json::from_slice::<Value>(clients) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for d in cs.iter().filter(|c| is_dialog(c)) {
        let dpid = num(d, "pid");
        let Some((argv, secs)) = proc(dpid.as_bytes()) else {
            continue;
        };
        let text = opt(&argv, b"--text").unwrap_or_default();
        // The client its text names best: the longest `TITLE - CLASS` it holds.
        let mut best: Option<(usize, &Value)> = None;
        for c in cs.iter().filter(|c| !is_dialog(c)) {
            let (t, k) = (s(c, "title"), s(c, "class"));
            let key = match (t.is_empty(), k.is_empty()) {
                (false, false) => format!("{t} - {k}"),
                (true, false) => format!(" - {k}"),
                (false, true) => format!("{t} - "),
                (true, true) => continue,
            };
            if crate::exit::contains(text, key.as_bytes())
                && best.is_none_or(|(n, _)| key.len() > n)
            {
                best = Some((key.len(), c));
            }
        }
        let (app, pid, addrs) = match best {
            Some((_, c)) => {
                let pid = num(c, "pid");
                let addrs = cs
                    .iter()
                    .filter(|o| !is_dialog(o) && num(o, "pid") == pid)
                    .map(|o| s(o, "address").into_bytes())
                    .collect();
                // (the class is the app's to choose, as free as its title: plain too, S7)
                let app = cat!(
                    crate::term::plain_str(&s(c, "class")),
                    " \"",
                    plain_title(&s(c, "title")),
                    "\" (pid ",
                    pid,
                    ")"
                );
                (app, pid.into_bytes(), addrs)
            }
            None if opt(&argv, b"--title") == Some(ANR_TITLE_EN.as_bytes()) => {
                (b"an app".to_vec(), Vec::new(), Vec::new())
            }
            None => continue,
        };
        out.push(Hang {
            app,
            pid,
            addrs,
            dialog: s(d, "address").into_bytes(),
            dialog_pid: dpid.into_bytes(),
            secs,
        });
    }
    out
}

/// A dialog's argv and age in the box: `/proc/PID/cmdline`, its start in `/proc/PID/stat` against
/// `/proc/uptime` (the box's /proc, its pid namespace's).
fn dialog_proc(ctx: &Ctx, pid: &[u8]) -> Option<(Vec<Vec<u8>>, Option<i64>)> {
    if !crate::shell::is_num(pid) {
        return None;
    }
    let f = |n: &str| cat!("/proc/", pid, "/", n);
    let r = on_box(
        ctx,
        &[
            b"/usr/bin/cat".to_vec(),
            f("cmdline"),
            f("stat"),
            b"/proc/uptime".to_vec(),
        ],
        true,
        Out::Capture(Some(65_536)),
        ErrTo::Null,
    );
    if r.rc != 0 {
        return None;
    }
    proc_parse(&r.out)
}

/// cat's output of cmdline, stat and uptime: the argv, and the seconds since the process started
/// (clock ticks of 100 a second, Linux's USER_HZ).
fn proc_parse(o: &[u8]) -> Option<(Vec<Vec<u8>>, Option<i64>)> {
    let end = o.iter().rposition(|&c| c == 0)?;
    let argv: Vec<Vec<u8>> = o[..end].split(|&c| c == 0).map(<[u8]>::to_vec).collect();
    let rest = &o[end + 1..];
    let mut lines = rest.split(|&c| c == b'\n');
    let stat = lines.next().unwrap_or_default();
    let up = lines.next().unwrap_or_default();
    let start = crate::shell::words(crate::procfs::after_comm(stat))
        .into_iter()
        .nth(19)
        .and_then(|v| std::str::from_utf8(&v).ok()?.parse::<i64>().ok());
    let up = std::str::from_utf8(up)
        .ok()
        .and_then(|u| u.split(' ').next()?.parse::<f64>().ok());
    let secs = match (start, up) {
        (Some(st), Some(u)) => Some(((u - st as f64 / 100.0).max(0.0)) as i64),
        _ => None,
    };
    Some((argv, secs))
}

/// The box's hangs now; none when its Hyprland does not answer (what fails says it elsewhere).
pub fn hangs(ctx: &Ctx) -> Vec<Hang> {
    let r = on_box(
        ctx,
        &[
            b"timeout".to_vec(),
            b"3".to_vec(),
            b"hyprctl".to_vec(),
            b"-j".to_vec(),
            b"clients".to_vec(),
        ],
        true,
        Out::Capture(Some(67_108_864)),
        ErrTo::Null,
    );
    if r.rc != 0 || !crate::exit::contains(&r.out, DIALOG_CLASS.as_bytes()) {
        return Vec::new();
    }
    hangs_of(ctx, &r.out)
}

/// The hangs CLIENTS show, the dialogs read in the box.
pub fn hangs_of(ctx: &Ctx, clients: &[u8]) -> Vec<Hang> {
    if !crate::exit::contains(clients, DIALOG_CLASS.as_bytes()) {
        return Vec::new();
    }
    hangs_in(clients, |p| dialog_proc(ctx, p))
}

/// The hangs of the windows at ADDRS (their app's), or every hang when ADDRS is None.
pub fn of_windows(hs: Vec<Hang>, addrs: Option<&[Vec<u8>]>) -> Vec<Hang> {
    match addrs {
        None => hs,
        Some(a) => hs
            .into_iter()
            .filter(|h| h.addrs.iter().any(|x| a.contains(x)))
            .collect(),
    }
}

/// The hangs in words, joined by "; ".
pub fn words(hs: &[Hang]) -> Vec<u8> {
    let mut o = Vec::new();
    for (i, h) in hs.iter().enumerate() {
        if i > 0 {
            o.extend_from_slice(b"; ");
        }
        o.extend(h.words());
    }
    o
}

/// The hangs as `--json` gives them (the `not_responding` field of a wait's answer): per app, its
/// words, its pid (null: not among the clients), its windows, the dialog's address, since when.
pub fn json(hs: &[Hang]) -> Value {
    let st = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    Value::Array(
        hs.iter()
            .map(|h| {
                serde_json::json!({
                    "app": st(&h.app),
                    "pid": st(&h.pid).parse::<i64>().ok(),
                    "windows": h.addrs.iter().map(|a| st(a)).collect::<Vec<_>>(),
                    "dialog": st(&h.dialog),
                    "since": h.secs,
                    "message": st(&h.words()),
                })
            })
            .collect(),
    )
}

/// An action's --wait (#487): the hangs in SNAP, the desk snapshot it takes once the screen settled
/// (its `clients` are `hyprctl -j clients`: no read of its own), else the box's now; with SELS (its
/// --window), only the app of the windows they pick.
pub fn of_action(ctx: &Ctx, snap: &[u8], sels: &[Vec<u8>]) -> Vec<Hang> {
    let snapped = serde_json::from_slice::<Value>(snap).ok();
    let (hs, clients) = match snapped.as_ref().and_then(|v| v.get("clients")) {
        Some(c @ Value::Array(_)) => {
            let b = c.to_string().into_bytes();
            (hangs_of(ctx, &b), c.clone())
        }
        _ => {
            let hs = hangs(ctx);
            // (the windows --window picks are read only when a hang is up)
            if hs.is_empty() || sels.is_empty() {
                return hs;
            }
            let c = crate::win::box_windows(ctx, None).unwrap_or_default();
            (hs, serde_json::from_slice(&c).unwrap_or(Value::Null))
        }
    };
    let active = snapped
        .as_ref()
        .and_then(|v| v.pointer("/active/address"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    of_sels(hs, clients, active.as_deref(), sels)
}

/// The hangs of the windows SELS (as --window reads them) pick among CLIENTS, ACTIVE the focused
/// one's address; all of them with no SELS.
fn of_sels(hs: Vec<Hang>, clients: Value, active: Option<&str>, sels: &[Vec<u8>]) -> Vec<Hang> {
    if hs.is_empty() || sels.is_empty() {
        return hs;
    }
    let ws: Vec<Value> = match clients {
        Value::Array(cs) => cs
            .into_iter()
            .map(|mut c| {
                if let (Some(o), Some(a)) = (c.as_object_mut(), active)
                    && !o.contains_key("active")
                {
                    let me = o.get("address").and_then(Value::as_str) == Some(a);
                    o.insert("active".into(), Value::Bool(me));
                }
                c
            })
            .collect(),
        _ => Vec::new(),
    };
    let Ok(hits) = crate::win::win_hits(Value::Array(ws).to_string().as_bytes(), sels) else {
        return Vec::new();
    };
    let addrs: Vec<Vec<u8>> = match serde_json::from_slice::<Value>(&hits) {
        Ok(Value::Array(h)) => h.iter().map(|w| s(w, "address").into_bytes()).collect(),
        _ => Vec::new(),
    };
    of_windows(hs, Some(&addrs))
}

/// shot's warning, a line a hang (look's problems).
/// (HS read by the caller from clients it took through hypr_json, which says a Hyprland that does
/// not answer in its own words: a hung box costs no second wait, t_hung.)
pub fn note(hs: &[Hang]) {
    for h in hs {
        say(cat!(
            "warning: ",
            h.words(),
            ": it answers no ping from Hyprland; the dialog (Terminate or Wait) is window ",
            h.dialog
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(v: &[&str]) -> Vec<Vec<u8>> {
        v.iter().map(|a| a.as_bytes().to_vec()).collect()
    }

    const CLIENTS: &str = r#"[
      {"address":"0xa","class":"foot","initialClass":"foot","title":"shell","pid":131},
      {"address":"0xb","class":"foot","initialClass":"foot","title":"other","pid":131},
      {"address":"0xc","class":"app","initialClass":"app","title":"my shell","pid":140},
      {"address":"0xd","class":"hyprland-dialog","initialClass":"hyprland-dialog","title":"","pid":157}
    ]"#;

    #[test]
    fn a_dialog_names_its_app() {
        let h = hangs_in(CLIENTS.as_bytes(), |p| {
            assert_eq!(p, b"157");
            Some((
                argv(&[
                    "hyprland-dialog",
                    "--title",
                    "Anwendung Reagiert Nicht",
                    "--text",
                    "Eine Anwendung shell - foot reagiert nicht.\nWas möchten Sie damit tun?",
                    "--buttons",
                    "Beenden;Warten",
                ]),
                Some(12),
            ))
        });
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].pid, b"131");
        assert_eq!(h[0].addrs, vec![b"0xa".to_vec(), b"0xb".to_vec()]);
        assert_eq!(h[0].dialog, b"0xd");
        assert_eq!(
            String::from_utf8_lossy(&h[0].words()),
            "foot \"shell\" (pid 131) is not responding (Hyprland's dialog, since 12 s)"
        );
        assert_eq!(of_windows(h.clone(), Some(&[b"0xb".to_vec()])).len(), 1);
        assert!(of_windows(h, Some(&[b"0xc".to_vec()])).is_empty());
    }

    /// S7: the class is the app's to choose, as its title is: an escape in it said plain.
    #[test]
    fn a_hangs_class_is_plain() {
        let cs = r#"[
          {"address":"0xa","class":"c\u001b]52;c;aGk=\u0007","title":"t\u001b[2J","pid":131},
          {"address":"0xd","class":"hyprland-dialog","title":"","pid":157}
        ]"#;
        let h = hangs_in(cs.as_bytes(), |_| {
            Some((
                argv(&[
                    "hyprland-dialog",
                    "--title",
                    ANR_TITLE_EN,
                    "--text",
                    "An application t\x1b[2J - c\x1b]52;c;aGk=\x07 is not responding.",
                ]),
                Some(3),
            ))
        });
        assert_eq!(h.len(), 1);
        assert_eq!(
            String::from_utf8_lossy(&h[0].words()),
            "c?]52;c;aGk=? \"t?[2J\" (pid 131) is not responding (Hyprland's dialog, since 3 s)"
        );
    }

    #[test]
    fn the_longest_name_wins_and_other_dialogs_are_none() {
        let t = "An application my shell - app is not responding.";
        let h = hangs_in(CLIENTS.as_bytes(), |_| {
            Some((
                argv(&["hyprland-dialog", "--title", "x", "--text", t]),
                None,
            ))
        });
        assert_eq!(h[0].pid, b"140");
        assert_eq!(
            String::from_utf8_lossy(&h[0].words()),
            "app \"my shell\" (pid 140) is not responding (Hyprland's dialog)"
        );
        // A permission request names no client: not a hang.
        let p = hangs_in(CLIENTS.as_bytes(), |_| {
            Some((
                argv(&[
                    "hyprland-dialog",
                    "--title",
                    "Permission request",
                    "--text",
                    "x",
                ]),
                None,
            ))
        });
        assert!(p.is_empty());
        // Hyprland's English title with no client named: an app gone from the list.
        let g = hangs_in(CLIENTS.as_bytes(), |_| {
            Some((
                argv(&["d", "--title", ANR_TITLE_EN, "--text", "gone - x"]),
                None,
            ))
        });
        assert_eq!(g[0].app, b"an app");
        assert!(hangs_in(b"not json", |_| None).is_empty());
    }

    // An action's --wait (#487): with --window, only the app of the windows it picks; --json's field.
    #[test]
    fn an_actions_window_and_json() {
        let hs = hangs_in(CLIENTS.as_bytes(), |_| {
            Some((
                argv(&[
                    "d",
                    "--text",
                    "An application shell - foot is not responding.",
                ]),
                Some(4),
            ))
        });
        let cs: Value = serde_json::from_str(CLIENTS).unwrap();
        let w = |sels: &[&str], active: Option<&str>| {
            of_sels(hs.clone(), cs.clone(), active, &argv(sels)).len()
        };
        assert_eq!(w(&[], None), 1, "no --window: every hang");
        assert_eq!(w(&["title:^other$"], None), 1, "the app's other window");
        assert_eq!(w(&["class:app"], None), 0, "another app's window");
        assert_eq!(
            w(&["active"], Some("0xa")),
            1,
            "active: the snapshot's focus"
        );
        assert_eq!(w(&["active"], Some("0xc")), 0);
        assert_eq!(
            json(&hs).to_string(),
            r#"[{"app":"foot \"shell\" (pid 131)","pid":131,"windows":["0xa","0xb"],"dialog":"0xd","since":4,"message":"foot \"shell\" (pid 131) is not responding (Hyprland's dialog, since 4 s)"}]"#
        );
        assert_eq!(json(&[]).to_string(), "[]");
    }

    #[test]
    fn proc_read() {
        let o = b"hyprland-dialog\0--title\0A b\0\
157 (hyprland-dialog) S 1 1 1 0 -1 4194304 1 0 0 0 0 0 0 0 20 0 1 0 5000 0\n6000.50 1.0\n";
        let (a, s) = proc_parse(o).unwrap();
        assert_eq!(a, argv(&["hyprland-dialog", "--title", "A b"]));
        assert_eq!(s, Some(5950));
        assert!(proc_parse(b"").is_none());
    }
}
