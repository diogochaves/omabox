//! Who started a box, who used it last and who took it down (#295, finding 599). Claude Code's
//! subagents share their session's id and its process, so the environment cannot name the agent a
//! command runs for: the agent session (select::agent_session) and the directory a command runs in
//! tell two callers apart, as far as they differ. The agent itself (#502, finding 790) comes from
//! OMABOX_AGENT, or from the mark the guard's PreToolUse hook (`omabox _agent-hook`) appends to
//! each Claude Code command that names omabox (`# omabox-agent=ID`, read from the shell that runs
//! it); with it, two callers of one session differ by agent, not by directory. `up` records them in
//! box.json (`session`, `agent_id`, by `dir`; its `agent` is the agent's pid), each command that uses the box in its `used` file
//! (`SESSION<TAB>DIR`, `-` for none, `<TAB>agent=ID` after), and a `down` in `.taken-NAME` beside
//! the boxes, which the next command of the name reads.

use crate::boxes::{at, touch};
use crate::cat;
use crate::exit::Ctx;
use crate::jail::in_jail;
use crate::shell;
use std::io::Write;
use std::time::{Duration, Instant};

/// A use this recent of a box makes taking it down for another caller worth a warning.
const RECENT_S: u64 = 600;

/// A caller: its agent session's 8 characters (None outside one), the directory it ran in, and the
/// agent it ran for when that is known (#502: None without the hook or OMABOX_AGENT).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Caller {
    pub session: Option<Vec<u8>>,
    pub dir: Vec<u8>,
    pub agent: Option<Vec<u8>>,
}

/// This command's caller.
pub fn me() -> Caller {
    Caller {
        session: crate::select::agent_session(),
        dir: shell::pwd(),
        agent: agent(),
    }
}

/// Whether A and B are one caller: one agent session and, when both name their agent, one agent
/// (wherever each ran); else, as before #502, one directory too (a guess: two subagents in one
/// directory look like one, one agent after a `cd` like two).
pub fn same(a: &Caller, b: &Caller) -> bool {
    if a.session != b.session {
        return false;
    }
    match (&a.agent, &b.agent) {
        (Some(x), Some(y)) => x == y,
        _ => a.dir == b.dir,
    }
}

/// The mark the hook appends to a command (on a line of its own, so the shell reads a comment).
pub const MARK: &str = "# omabox-agent=";

fn id_char(c: &u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-')
}

/// An agent id as omabox takes it: letters, digits, `_` and `-`, 1 to 64 of them (Claude Code's are
/// hex), else None.
fn agent_id(v: &[u8]) -> Option<Vec<u8>> {
    (!v.is_empty() && v.len() <= 64 && v.iter().all(id_char)).then(|| v.to_vec())
}

/// The id right after the last MARK in TEXT (a shell's command line: what follows it is the quote
/// that ends Claude Code's `eval '...'`).
fn marked(text: &[u8]) -> Option<Vec<u8>> {
    let m = MARK.as_bytes();
    let i = text.windows(m.len()).rposition(|w| w == m)? + m.len();
    let rest = &text[i..];
    let n = rest.iter().position(|c| !id_char(c)).unwrap_or(rest.len());
    agent_id(&rest[..n])
}

/// The agent this command runs for (#502): OMABOX_AGENT when set (empty: none), else, in an agent
/// session, the hook's mark in the command line of the nearest process above this one that has it
/// (up to the agent's own process, which is not read). None in a jail (its caller goes by the
/// jail) and without either.
pub fn agent() -> Option<Vec<u8>> {
    if in_jail() {
        return None;
    }
    if let Some(v) = shell::env("OMABOX_AGENT") {
        return agent_id(&v);
    }
    crate::select::agent_session()?;
    let stop = crate::select::agent_proc().map(|(p, _)| p);
    let mut pid = crate::procfs::proc_ppid(b"self")?;
    for _ in 0..32 {
        if stop.as_ref() == Some(&pid) || shell::test_int(&pid).is_none_or(|p| p <= 1) {
            return None;
        }
        if let Some(id) = crate::procfs::read(&pid, "cmdline").and_then(|c| marked(&c)) {
            return Some(id);
        }
        pid = crate::procfs::proc_ppid(&pid)?;
    }
    None
}

/// What the PreToolUse hook prints for Claude Code's hook INPUT (#502): for a Bash command that
/// names omabox, the same input with MARK and the calling agent's id (`main` for the main agent,
/// whose calls carry no agent_id) on a line after the command; nothing for any other (the hook
/// leaves it as it is). No permissionDecision: Claude Code then asks its permission rules about the
/// command as rewritten, and they read past a comment (checked: `Bash(x:*)` and `Bash(x y)` still
/// allow `x y` with the mark; an env prefix, `OMABOX_AGENT=ID x y`, made both ask).
pub fn hook_output(input: &[u8]) -> Option<Vec<u8>> {
    // (the common case, without parsing)
    input.windows(6).position(|w| w == b"omabox")?;
    let j: serde_json::Value = serde_json::from_slice(input).ok()?;
    if j.get("tool_name")?.as_str()? != "Bash" {
        return None;
    }
    let mut ti = j.get("tool_input")?.as_object()?.clone();
    let cmd = ti.get("command")?.as_str()?;
    if !names_omabox(cmd) || cmd.contains(MARK) {
        return None;
    }
    let id = match j.get("agent_id") {
        None | Some(serde_json::Value::Null) => b"main".to_vec(),
        Some(a) => agent_id(a.as_str()?.as_bytes())?,
    };
    let cmd = format!("{cmd}\n{MARK}{}", String::from_utf8_lossy(&id));
    ti.insert("command".into(), cmd.into());
    let mut o = serde_json::json!({
        "hookSpecificOutput": {"hookEventName": "PreToolUse", "updatedInput": ti}
    });
    // (a guard an update left behind: its user is told, #709)
    if let Some(m) = j
        .get("session_id")
        .and_then(|s| s.as_str())
        .and_then(crate::guard::old_hook_message)
    {
        o["systemMessage"] = m.into();
    }
    serde_json::to_vec(&o).ok()
}

/// Whether CMD runs omabox: the word `omabox`, or a path to it (`bin/omabox`), where a command
/// starts (#639): not in an argument, a quoted string, a comment, a heredoc's body or a path through
/// a folder of that name (#526), for a mark there made auto mode refuse the call. Reads just enough
/// shell for that; an odd shape it misses only leaves the agent a guess, by directory.
fn names_omabox(cmd: &str) -> bool {
    let mut s = Scan {
        b: cmd.as_bytes(),
        i: 0,
        depth: 0,
        found: false,
    };
    s.commands(None);
    s.found
}

/// What the next word of a command is.
#[derive(Clone, Copy, PartialEq)]
enum Next {
    /// The command itself, or what may come before it (`A=1`, `then`, a wrapper).
    Command,
    /// After a wrapper (`timeout 5`): the same, or an option or number of the wrapper's.
    Wrapped,
    /// The value of a wrapper's option.
    Value,
    /// After `flock`: its options, then its lock file; and the value of one of them.
    Lock,
    LockValue,
    /// After the lock file: the command, or `-c` and a command line.
    Locked,
    /// An argument of `bash` or `sh`; the one after its `-c` is a command line.
    Shell,
    /// The value of its `-o`.
    ShellValue,
    Line,
    Argument,
}

struct Scan<'a> {
    b: &'a [u8],
    i: usize,
    depth: u8,
    found: bool,
}

impl Scan<'_> {
    /// Reads commands up to END (`)` or a backtick), or to the end; ends at the first omabox.
    fn commands(&mut self, end: Option<u8>) {
        let (mut next, mut parens, mut heredocs) = (Next::Command, 0, Vec::new());
        self.depth += 1;
        if self.depth > 16 {
            self.i = self.b.len();
        }
        while let Some(&c) = self.b.get(self.i).filter(|_| !self.found) {
            let rest = &self.b[self.i..];
            // (a backtick ends whatever is open: ``git commit -m "fix `foo(`"``)
            if Some(c) == end && (parens == 0 || c == b'`') {
                break;
            } else if rest.starts_with(b"&>") || matches!(c, b'<' | b'>') {
                // (a redirection and its target; a heredoc's body starts at the next line)
                let n = rest.iter().take_while(|c| b"<>&|".contains(c)).count();
                self.i += n;
                let tabs = &rest[..n] == b"<<" && rest.get(n) == Some(&b'-');
                self.i += usize::from(tabs);
                while matches!(self.b.get(self.i), Some(b' ' | b'\t')) {
                    self.i += 1;
                }
                let target = self.word(end);
                if &rest[..n] == b"<<" {
                    heredocs.push((target, tabs));
                }
            } else if b"\n;|&()".contains(&c) {
                self.i += 1;
                next = Next::Command;
                match c {
                    b'(' => parens += 1,
                    b')' => parens = (parens - 1).max(0),
                    b'\n' => heredocs.drain(..).for_each(|(e, tabs)| self.body(&e, tabs)),
                    _ => {}
                }
            } else if c.is_ascii_whitespace() {
                self.i += 1;
            } else if c == b'#' {
                self.i += rest.iter().position(|&c| c == b'\n').unwrap_or(rest.len());
            } else {
                let at = self.i;
                let w = self.word(end);
                if !w.is_empty() {
                    next = self.after(next, &w);
                }
                // (always forward: a hook that loops holds the agent's call)
                self.i = self.i.max(at + 1);
            }
        }
        self.depth -= 1;
    }

    /// Past a heredoc's body, to the line after the one that is E.
    fn body(&mut self, e: &[u8], tabs: bool) {
        while self.i < self.b.len() {
            let l = self.b[self.i..]
                .split(|&c| c == b'\n')
                .next()
                .unwrap_or(b"");
            self.i = (self.i + l.len() + 1).min(self.b.len());
            let t = l.iter().take_while(|&&c| tabs && c == b'\t').count();
            if &l[t..] == e {
                break;
            }
        }
    }

    /// The word at i without its quotes, each `$(...)` in it read as commands and left as a `$`.
    fn word(&mut self, end: Option<u8>) -> Vec<u8> {
        let (mut w, mut quote) = (Vec::new(), None);
        while let Some(&c) = self.b.get(self.i).filter(|_| !self.found) {
            let sub = match c {
                b'`' if end != Some(b'`') => Some((1, b'`')),
                b'$' if self.b.get(self.i + 1) == Some(&b'(') => Some((2, b')')),
                _ => None,
            };
            if quote.is_none() && (c.is_ascii_whitespace() || b";|&()<>".contains(&c))
                || c == b'`' && sub.is_none() && quote != Some(b'\'')
            {
                break;
            }
            self.i += 1;
            match (c, quote) {
                (_, Some(q)) if c == q => quote = None,
                (_, Some(b'\'')) => w.push(c),
                (b'\'' | b'"', None) => quote = Some(c),
                (b'\\', _) => {
                    w.extend(self.b.get(self.i).filter(|&&c| c != b'\n'));
                    self.i += 1;
                }
                _ => match sub {
                    Some((n, close)) => {
                        self.i += n - 1;
                        self.commands(Some(close));
                        self.i += 1;
                        w.push(b'$');
                    }
                    None => w.push(c),
                },
            }
        }
        w
    }

    /// What comes after the word W, which was NEXT.
    fn after(&mut self, next: Next, w: &[u8]) -> Next {
        let name = w.rsplit(|&c| c == b'/').next().unwrap_or(w);
        let assigned = w.iter().position(|&c| c == b'=').is_some_and(|n| {
            w[..n]
                .iter()
                .all(|c| c.is_ascii_alphanumeric() || *c == b'_')
        });
        match next {
            Next::Lock if w[0] == b'-' => match w {
                b"--timeout" | b"--wait" | b"--conflict-exit-code" => Next::LockValue,
                [_, b'-', ..] => next,
                [.., b'w' | b'E'] => Next::LockValue,
                _ => next,
            },
            Next::Lock => Next::Locked,
            Next::LockValue => Next::Lock,
            Next::Locked if w == b"-c" || w == b"--command" => Next::Line,
            Next::Locked => self.after(Next::Command, w),
            Next::Command | Next::Wrapped if assigned => next,
            Next::Wrapped if w[0] == b'-' => match w {
                // (those of env, exec, timeout and xargs whose value is no number)
                [_, b'u' | b's' | b'a' | b'I' | b'C' | b'd' | b'E'] => Next::Value,
                _ => next,
            },
            Next::Wrapped if w[0].is_ascii_digit() => next,
            Next::Value => Next::Wrapped,
            Next::Command | Next::Wrapped => match name {
                b"omabox" => {
                    self.found = true;
                    next
                }
                b"if" | b"then" | b"elif" | b"else" | b"while" | b"until" | b"do" | b"!" | b"{" => {
                    Next::Command
                }
                b"env" | b"exec" | b"time" | b"nice" | b"ionice" | b"timeout" | b"xargs"
                | b"nohup" | b"setsid" | b"stdbuf" => Next::Wrapped,
                b"bash" | b"sh" | b"dash" | b"zsh" => Next::Shell,
                b"flock" => Next::Lock,
                b"eval" => Next::Line,
                _ => Next::Argument,
            },
            Next::Shell if w[0] == b'-' && w.get(1) != Some(&b'-') && w.contains(&b'c') => {
                Next::Line
            }
            Next::Line => {
                let mut s = Scan {
                    b: w,
                    i: 0,
                    ..*self
                };
                s.commands(None);
                self.found = s.found;
                Next::Argument
            }
            Next::Shell if matches!(w[0], b'-' | b'+') => match w {
                [_, b'-', ..] => next,
                [.., b'o' | b'O'] => Next::ShellValue,
                _ => next,
            },
            Next::ShellValue => Next::Shell,
            // (a script's name: what follows is its own)
            Next::Shell | Next::Argument => Next::Argument,
        }
    }
}

/// `omabox _agent-hook`: hook_output for the input on stdin; always exits 0 (a hook that fails only
/// leaves the command as it was).
pub fn hook_main() -> std::process::ExitCode {
    let mut v = Vec::new();
    let _ = std::io::Read::read_to_end(&mut std::io::Read::take(std::io::stdin(), 1 << 24), &mut v);
    if let Some(o) = hook_output(&v) {
        let _ = std::io::stdout().write_all(&o);
    }
    std::process::ExitCode::SUCCESS
}

/// This command's caller as a `used` line has it, without its newline (the probe's `caller`).
pub fn caller_line() -> Vec<u8> {
    shell::strip_nl(&line(&me()))
}

fn line(c: &Caller) -> Vec<u8> {
    let mut l = cat!(c.session.as_deref().unwrap_or(b"-"), "\t", c.dir);
    if let Some(a) = &c.agent {
        l.extend(cat!("\tagent=", a));
    }
    l.push(b'\n');
    l
}

fn parse(l: &[u8]) -> Option<Caller> {
    let l = shell::strip_nl(l);
    let i = l.iter().position(|&c| c == b'\t')?;
    let s = &l[..i];
    let mut dir = &l[i + 1..];
    let mut agent = None;
    let tag = b"\tagent=";
    if let Some(j) = dir.windows(tag.len()).rposition(|w| w == tag)
        && let Some(a) = agent_id(&dir[j + tag.len()..])
    {
        agent = Some(a);
        dir = &dir[..j];
    }
    Some(Caller {
        session: (s != b"-" && !s.is_empty()).then(|| s.to_vec()),
        dir: dir.to_vec(),
        agent,
    })
}

/// A use of the box by this command (idle expiry counts from it, as touch's): who, in its `used`
/// file. A jailed caller's (its directory is the jail's) touches it only. Not through a link.
pub fn mark_used(ctx: &Ctx) {
    let p = ctx.at("used");
    if in_jail() {
        return touch(&p);
    }
    // (renamed over it, never truncated in place: a `down` reading it meanwhile saw it empty, #526)
    if crate::boxes::state_write(&p, &line(&me())).is_err() {
        touch(&p);
    }
}

/// A wait's use of its box (#619): marked when the wait starts and often enough while it runs that the
/// box's own idle limit does not end it: every 30 s, or a quarter of a limit under 2 min. (A limit of
/// 1 s is below what the reaper counts in, whole seconds.)
pub struct Waiting {
    every: Duration,
    last: Instant,
}

impl Waiting {
    pub fn start(ctx: &Ctx) -> Self {
        let idle = crate::boxmeta::BoxMeta::load(&ctx.d).idle;
        touch(&ctx.at("used"));
        Self {
            every: mark_every(shell::test_int(&idle).unwrap_or(0)),
            last: Instant::now(),
        }
    }

    /// Called at each turn of the wait's loop.
    pub fn tick(&mut self, ctx: &Ctx) {
        if self.last.elapsed() >= self.every {
            touch(&ctx.at("used"));
            self.last = Instant::now();
        }
    }

    /// How long the loop may sleep, at most MS.
    pub fn nap(&self, ms: u64) -> Duration {
        self.every.min(Duration::from_millis(ms))
    }
}

/// How often a wait marks a box whose idle limit is IDLE seconds (0: none).
fn mark_every(idle: i64) -> Duration {
    match u64::try_from(idle) {
        Ok(s) if s > 0 => Duration::from_millis(s.saturating_mul(250).min(30_000)),
        _ => Duration::from_secs(30),
    }
}

/// Who used box dir D last, as its `used` file says (none: a box from before, or a use not said).
pub fn last_user(d: &[u8]) -> Option<Caller> {
    let mut v = Vec::new();
    let f = std::fs::File::open(at(d, "used")).ok()?;
    std::io::Read::read_to_end(&mut std::io::Read::take(f, 4096), &mut v).ok()?;
    parse(&v)
}

/// Who started box dir D, as box.json says; None for a box from before `session` was recorded (and
/// a jailed caller's, which records its jail instead).
pub fn started(d: &[u8]) -> Option<Caller> {
    let m = crate::boxmeta::BoxMeta::load(d);
    let agent = starter_agent(&m);
    Some(Caller {
        session: m.session?,
        dir: m.dir,
        agent,
    })
}

/// The agent that started the box of M, when it named it (#502).
pub fn starter_agent(m: &crate::boxmeta::BoxMeta) -> Option<Vec<u8>> {
    m.agent_id.as_deref().and_then(agent_id)
}

/// Who used box dir D last, when that was another agent than ME of session SID by what it said:
/// `subagent ID`, `the main agent` or `agent session X` (#686: the box may be in its hands now). None
/// for a use that names no agent, a script's, or outside any session, the user's own.
pub fn other_last_user(d: &[u8], sid: &[u8], me: &[u8]) -> Option<Vec<u8>> {
    let l = last_user(d)?;
    match (l.session, l.agent) {
        (Some(s), _) if s != sid => Some(cat!("agent session ", s)),
        (_, Some(a)) if a != me => Some(crate::select::agent_text(&a)),
        _ => None,
    }
}

/// Whether the box started by ST was last used by L in one session with ME, L not saying its agent,
/// and ST is ME by name: ME's own, used through a script or a variable, which carries no mark (#694).
fn own_unmarked(st: &Caller, l: &Caller, me: &Caller) -> bool {
    me.agent.is_some()
        && st.agent == me.agent
        && same(st, me)
        && l.agent.is_none()
        && l.session == me.session
}

/// DIR with $HOME written ~.
pub fn tilde(dir: &[u8]) -> Vec<u8> {
    crate::paths::home_short(dir, &shell::env_or_empty("HOME"))
}

/// C as ME reads it: `in ~/a (this agent session)`, `(agent session 0000beef)`, `(no agent session)`;
/// with C's agent known (#502), `(this agent)` when it is ME's, else `(this agent session, subagent
/// ID)` or `(..., the main agent)`.
pub fn describe(c: &Caller, me: &Caller) -> Vec<u8> {
    let here = c.session.is_some() && c.session == me.session;
    let mine = here && c.agent.is_some() && c.agent == me.agent;
    let mut who: Vec<u8> = match &c.session {
        _ if mine => b"(this agent".to_vec(),
        Some(_) if here => b"(this agent session".to_vec(),
        Some(s) => cat!("(agent session ", s),
        None => b"(no agent session".to_vec(),
    };
    match &c.agent {
        Some(a) if !mine && a == b"main" => who.extend_from_slice(b", the main agent"),
        Some(a) if !mine => who.extend(cat!(", subagent ", a)),
        _ => {}
    }
    who.push(b')');
    if c.dir.is_empty() {
        who
    } else {
        cat!("in ", tilde(&c.dir), " ", who)
    }
}

/// Seconds since the box's last use (its `used` file's own time).
fn used_ago(d: &[u8]) -> Option<u64> {
    let t = std::fs::symlink_metadata(at(d, "used"))
        .ok()?
        .modified()
        .ok()?;
    Some(
        std::time::SystemTime::now()
            .duration_since(t)
            .map_or(0, |d| d.as_secs()),
    )
}

fn ago_text(s: u64) -> String {
    if s < 60 {
        format!("{s}s")
    } else {
        format!("{}m", s / 60)
    }
}

/// What a `down` by ME says before it takes the box selected down, when it may be another agent's:
/// used in the last 10 minutes, and started or last used by another caller (another agent session,
/// none, or this one in another directory: a subagent's, or this agent's after a `cd`). When only one
/// side names its agent, it says that instead. Never
/// refused (1.x keeps `down` as it was): the agent is told, and the box's next command says who took
/// it (taken_note). None for a box from before, a jailed caller's, or one this caller alone used.
pub fn down_warning(ctx: &Ctx, me: &Caller) -> Option<Vec<u8>> {
    if !by_another(&ctx.d, me) {
        return None;
    }
    let st = started(&ctx.d)?;
    let ago = used_ago(&ctx.d).filter(|&s| s <= RECENT_S)?;
    let last = last_user(&ctx.d);
    // (one session, and only one side names its agent: no telling, #638)
    let unsaid = |c: &Caller| c.session == me.session && c.agent.is_some() != me.agent.is_some();
    let guess = [Some(&st), last.as_ref()]
        .into_iter()
        .flatten()
        .all(|c| same(c, me) || unsaid(c));
    let mut m = cat!(
        "box '",
        ctx.name,
        if guess {
            "' was started "
        } else {
            "' may be another agent's: started "
        },
        describe(&st, me),
        ", used ",
        ago_text(ago),
        " ago"
    );
    if let Some(l) = last.filter(|l| !same(l, &st)) {
        m.extend(cat!(" ", describe(&l, me)));
    }
    if guess {
        m.extend_from_slice(if me.agent.is_none() {
            b"; this command does not say which agent it is, so the box may be its own"
        } else {
            b"; which agent did is not said, so the box may be this one's"
        });
    }
    m.extend_from_slice(b"; taking it down (its next command will say who did)");
    Some(m)
}

/// Whether ME is another caller than box dir D's: its starter (box.json) or its last user (`used`) is
/// another agent session, none, or this one as another caller (same: another agent, or another
/// directory when either does not name its agent). Never for a box from before (no `session`) or a
/// jailed caller's. down_warning's test, and whether a down leaves its note.
pub fn by_another(d: &[u8], me: &Caller) -> bool {
    if in_jail() {
        return false;
    }
    let Some(st) = started(d) else {
        return false;
    };
    !same(&st, me) || last_user(d).is_some_and(|l| !same(&l, me) && !own_unmarked(&st, &l, me))
}

fn taken_file(ctx: &Ctx) -> std::path::PathBuf {
    ctx.in_boxes(cat!(".taken-", ctx.name))
}

/// A `down` by ME took the box selected down: when, by whom, for its next command (`.taken-NAME`,
/// pruned after a day; a new `up` of the name removes it). Only for a down by another caller
/// (by_another, read before the box dir went): a caller's own down leaves none, so its next `run`
/// there starts a throwaway as before.
pub fn write_taken(ctx: &Ctx, me: &Caller) {
    let _ = crate::boxes::state_write(
        &taken_file(ctx),
        &cat!(shell::date("%Y-%m-%d %H:%M:%S"), "\t", line(me)),
    );
}

/// A new box under the name: no note of the last one's down.
pub fn clear_taken(ctx: &Ctx) {
    let _ = std::fs::remove_file(taken_file(ctx));
}

/// What a command of a name whose box a `down` took says, as ME reads it: `box 'X' was taken down
/// at 15:54:03 by an omabox down in ~/c (this agent session)` (the date too when not today).
pub fn taken_note(ctx: &Ctx, me: &Caller) -> Option<Vec<u8>> {
    let v = std::fs::read(taken_file(ctx)).ok()?;
    let i = v.iter().position(|&c| c == b'\t')?;
    let (when, by) = (&v[..i], parse(&v[i + 1..])?);
    let today = shell::date("%Y-%m-%d");
    let when = match when.strip_prefix(today.as_slice()) {
        Some(t) => t.strip_prefix(b" ").unwrap_or(t),
        None => when,
    };
    Some(cat!(
        "box '",
        ctx.name,
        "' was taken down at ",
        when,
        " by an omabox down ",
        describe(&by, me)
    ))
}

/// How long a look's mark (`.last-look`) is read after it was written.
const LOOK_S: u64 = 1800;

/// A look by ME started its throwaway box NAME (#471): `.last-look` beside the boxes, `NAME<TAB>
/// SESSION<TAB>DIR`, one for all callers (the last look's), for the next command of this caller
/// that finds no box (look_gone). Not for a jailed caller.
pub fn write_look(ctx: &Ctx, name: &[u8], me: &Caller) {
    if in_jail() {
        return;
    }
    let _ = crate::boxes::state_write(&ctx.in_boxes(".last-look"), &cat!(name, "\t", line(me)));
}

/// The throwaway box of ME's last look, when it was within LOOK_S and that box is gone: what a
/// command that found no box says beside it (half the benchmark's `no box is up` came after a look
/// whose box had gone with it).
pub fn look_gone(ctx: &Ctx, me: &Caller) -> Option<Vec<u8>> {
    let p = ctx.in_boxes(".last-look");
    let age = std::fs::symlink_metadata(&p).ok()?.modified().ok()?;
    let age = std::time::SystemTime::now()
        .duration_since(age)
        .map_or(0, |d| d.as_secs());
    if age > LOOK_S {
        return None;
    }
    let v = std::fs::read(&p).ok()?;
    let i = v.iter().position(|&c| c == b'\t')?;
    let (name, by) = (v[..i].to_vec(), parse(&v[i + 1..])?);
    (same(&by, me) && !name.is_empty() && !ctx.in_boxes(&name).exists()).then_some(name)
}

/// ls's line under a box: who started it, and who used it last when that is another caller. A
/// starter in an agent session that did not name its agent (no hook: another agent, or a session
/// from before) is told apart by directory, and the line says so (#502).
pub fn ls_line(d: &[u8], me: &Caller) -> Option<Vec<u8>> {
    let st = started(d)?;
    let mut l = cat!("  started ", describe(&st, me));
    if st.session.is_some() && st.agent.is_none() {
        l.pop();
        l.extend_from_slice(b"; which agent is a guess, by directory)");
    }
    if let Some(u) = last_user(d).filter(|u| !same(u, &st)) {
        l.extend(cat!("; last used ", describe(&u, me)));
    }
    l.push(b'\n');
    Some(l)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(s: Option<&str>, d: &str) -> Caller {
        Caller {
            session: s.map(|s| s.as_bytes().to_vec()),
            dir: d.as_bytes().to_vec(),
            agent: None,
        }
    }

    fn ca(s: &str, d: &str, a: &str) -> Caller {
        Caller {
            agent: Some(a.as_bytes().to_vec()),
            ..c(Some(s), d)
        }
    }

    /// #502: with both agents named, one session's callers are one agent wherever each ran, and two
    /// in one directory; without, session + directory as before.
    #[test]
    fn callers_told_apart_by_agent_when_named() {
        let s = "1a2b3c4d";
        assert!(
            same(&ca(s, "/a", "x1"), &ca(s, "/b", "x1")),
            "one agent after a cd"
        );
        assert!(
            !same(&ca(s, "/a", "x1"), &ca(s, "/a", "x2")),
            "two subagents in one directory"
        );
        assert!(
            !same(&ca(s, "/a", "x1"), &ca("0000beef", "/a", "x1")),
            "another session"
        );
        assert!(
            same(&ca(s, "/a", "x1"), &c(Some(s), "/a")),
            "one not named: by directory"
        );
        assert!(!same(&ca(s, "/a", "x1"), &c(Some(s), "/b")));
    }

    #[test]
    fn a_used_line_with_its_agent_read_back() {
        let a = ca("1a2b3c4d", "/x/y z", "a04f1707ef12c996c");
        assert_eq!(line(&a), b"1a2b3c4d\t/x/y z\tagent=a04f1707ef12c996c\n");
        assert_eq!(parse(&line(&a)), Some(a));
        assert_eq!(
            parse(b"1a2b3c4d\t/x\tagent=not one\n").map(|c| c.agent),
            Some(None),
            "a tail that is no id stays the directory's"
        );
    }

    /// The hook reads any command: nesting without end stops, it does not run out of stack.
    #[test]
    fn a_command_nested_without_end() {
        for c in ["$(", "\"$(", "`\"", "bash -c \"$(", "`("] {
            assert!(!names_omabox(&c.repeat(200_000)), "{c}");
        }
        // (a `(` left open in backticks looped for ever)
        assert!(!names_omabox("echo `(` omabox"));
        assert!(names_omabox("echo `(`; omabox ls"));
    }

    /// The hook's mark, as the command line of the shell that runs the command has it.
    #[test]
    fn the_mark_read_from_a_command_line() {
        let l = b"/usr/bin/bash\0-c\0... && eval 'omabox up\n# omabox-agent=a04f1707ef12c996c' < /dev/null && pwd -P\0";
        assert_eq!(marked(l), Some(b"a04f1707ef12c996c".to_vec()));
        assert_eq!(
            marked(b"x # omabox-agent=a1\n# omabox-agent=main'"),
            Some(b"main".to_vec()),
            "the last one: the hook's comes last"
        );
        assert_eq!(marked(b"bash -c 'omabox up'"), None);
        assert_eq!(marked(b"# omabox-agent='"), None);
    }

    #[test]
    fn the_hook_marks_omabox_commands_only() {
        let run = |v: serde_json::Value| {
            hook_output(v.to_string().as_bytes())
                .map(|o| serde_json::from_slice::<serde_json::Value>(&o).unwrap())
        };
        let o = run(serde_json::json!({"tool_name": "Bash", "agent_id": "a04f", "agent_type": "general-purpose",
            "tool_input": {"command": "cd x && omabox up", "description": "d", "timeout": 5}}))
        .unwrap();
        let h = &o["hookSpecificOutput"];
        assert_eq!(h["hookEventName"], "PreToolUse");
        assert_eq!(
            h["updatedInput"],
            serde_json::json!({"command": "cd x && omabox up\n# omabox-agent=a04f", "description": "d", "timeout": 5})
        );
        assert!(
            h.get("permissionDecision").is_none(),
            "the rules decide, not the hook"
        );
        let main =
            run(serde_json::json!({"tool_name": "Bash", "tool_input": {"command": "omabox ls"}}))
                .unwrap();
        assert_eq!(
            main["hookSpecificOutput"]["updatedInput"]["command"],
            "omabox ls\n# omabox-agent=main"
        );
        assert!(
            run(serde_json::json!({"tool_name": "Bash", "tool_input": {"command": "ls"}}))
                .is_none()
        );
        assert!(run(serde_json::json!({"tool_name": "Bash", "cwd": "/omabox", "tool_input": {"command": "ls"}})).is_none());
        assert!(
            run(serde_json::json!({"tool_name": "Read", "tool_input": {"command": "omabox"}}))
                .is_none()
        );
        assert!(run(serde_json::json!({"tool_name": "Bash", "agent_id": "a b", "tool_input": {"command": "omabox"}})).is_none());
        assert!(hook_output(b"not json omabox").is_none());
        // a path through a folder named omabox is not a command naming it (#526)
        for c in [
            "cat crates/omabox/src/x.rs",
            "git diff -- crates/omabox/src",
            "ls ~/.cache/omabox-x",
            "cd /w/omabox-site && ls",
            "grep -r omaboxes .",
            // nor is the word in a string, an argument, a comment or a heredoc's body (#639)
            "grep -n 'omabox log' notes.txt",
            "git commit -m \"fix omabox note\"",
            "git commit -m \"One\n\nomabox up now; omabox down too (omabox ls)\" && git push",
            "git commit -F - <<'EOF'\nOne\n\nomabox up now\nEOF",
            "git commit -m \"$(cat <<'EOF'\nOne (it's)\n\nomabox up now\nEOF\n)\"",
            "cat > x.sh <<-EOF\n\tomabox up\n\tEOF\nls",
            "gh issue create --title 'a' --body 'x\nomabox up'",
            "ls # then omabox up",
            "command -v omabox; which omabox",
            "[ -x bin/omabox ] && echo omabox",
            "echo \"use \\`omabox up\\`\" | cat",
            "rg 'a|omabox' x; cd ~/code/omabox",
            "ls 2>/dev/null >omabox &>omabox",
            "bash x.sh omabox",
            "flock omabox ls",
            "flock l grep omabox x",
            "bash x.sh -c 'omabox ls'",
            "git commit -m \"omabox: fix `foo(` parsing\"",
            "gh issue create --title \"omabox\" --body \"calls `print(` twice\"",
        ] {
            assert!(
                run(serde_json::json!({"tool_name": "Bash", "tool_input": {"command": c}}))
                    .is_none(),
                "{c}"
            );
        }
        for c in [
            "bin/omabox ls",
            "~/code/omabox/build/omabox up --json",
            "x; omabox down",
            "a=$(omabox path)",
            "bash -c 'omabox ls'",
            "true|omabox",
            "bash -c 'cd x; omabox ls'",
            "bash -lc \"cd $(pwd) && omabox ls\"",
            "sh -euc 'omabox ls'",
            "bash --norc -euo pipefail -c 'omabox ls'",
            "timeout 60 bash -c 'omabox ls'",
            "timeout -k 5 10 omabox up",
            "timeout -s KILL 5 omabox up",
            "nice -n 19 ionice -c3 omabox up",
            "env -u X A=1 omabox up",
            "A='x y' B=2 exec omabox up",
            "time bin/omabox up",
            // #694: flock skips its options and its lock file
            "flock lock omabox up demo2",
            "flock -w 60 /tmp/a.lock omabox up",
            "flock -xw 60 /tmp/a.lock timeout 90 omabox up",
            "flock --timeout 60 -E 9 \"$HOME/l\" A=1 bin/omabox up",
            "flock --timeout=60 l bash -c 'omabox up'",
            "nice -n 19 flock l -c 'cd x && omabox up'",
            "(flock 9; omabox up) 9>l",
            "ls | xargs -I {} omabox down {}",
            "! omabox ls",
            "if omabox ls; then echo; fi",
            "for b in a b; do omabox down $b; done",
            "while true; do if x; then omabox ls; else omabox up; fi; done",
            "f() { omabox run -- \"$@\"; }; f x",
            "(cd x && omabox up)",
            "echo \"at $(omabox path) now\"",
            "echo `omabox path`",
            "x &\nomabox ls",
            "cd x && \\\n  omabox up",
            "ls 2>&1 | omabox run -- cat",
            "cat <<EOF >x\nit's\nEOF\nomabox ls",
            "cat <<<\"it's\"; omabox ls",
            "echo a # it's\nomabox ls",
            "\"$HOME/bin/omabox\" ls",
            "\"$(dirname \"$x\")/omabox\" ls",
            "'omabox' ls",
        ] {
            assert!(
                run(serde_json::json!({"tool_name": "Bash", "tool_input": {"command": c}}))
                    .is_some(),
                "{c}"
            );
        }
    }

    #[test]
    fn named_agents_described() {
        let me = ca("1a2b3c4d", "/w", "main");
        let t = |x: &Caller| String::from_utf8(describe(x, &me)).unwrap();
        assert_eq!(t(&ca("1a2b3c4d", "/a", "main")), "in /a (this agent)");
        assert_eq!(
            t(&ca("1a2b3c4d", "/a", "a04f")),
            "in /a (this agent session, subagent a04f)"
        );
        assert_eq!(
            t(&ca("0000beef", "/a", "main")),
            "in /a (agent session 0000beef, the main agent)"
        );
        assert_eq!(t(&c(Some("1a2b3c4d"), "/a")), "in /a (this agent session)");
    }

    fn tmp(tag: &str) -> String {
        let d = std::env::temp_dir().join(format!("omabox-whose-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("b")).unwrap();
        d.to_str().unwrap().to_string()
    }

    fn ctx_in(boxes: &str) -> Ctx {
        let mut ctx = Ctx::new(b"down", boxes.as_bytes().to_vec());
        ctx.name = b"b".to_vec();
        ctx.d = cat!(boxes, "/b");
        ctx
    }

    fn said(v: Option<Vec<u8>>) -> String {
        v.map(|v| String::from_utf8(v).unwrap())
            .unwrap_or_else(|| "none".into())
    }

    /// #471: a look's throwaway box, for the same caller's next command once it is gone.
    #[test]
    fn a_look_gone_named_to_its_caller() {
        let b = tmp("look");
        let ctx = ctx_in(&b);
        let me = c(Some("1a2b3c4d"), "/repo");
        assert_eq!(said(look_gone(&ctx, &me)), "none");
        write_look(&ctx, b"look-42", &me);
        assert_eq!(said(look_gone(&ctx, &me)), "look-42");
        assert_eq!(
            said(look_gone(&ctx, &c(Some("9z9z9z9z"), "/repo"))),
            "none",
            "...not to another caller"
        );
        std::fs::create_dir(format!("{b}/look-42")).unwrap();
        assert_eq!(
            said(look_gone(&ctx, &me)),
            "none",
            "...nor while it is there"
        );
        std::fs::remove_dir_all(&b).unwrap();
    }

    #[test]
    fn a_used_line_read_back() {
        let a = c(Some("1a2b3c4d"), "/x/y z");
        assert_eq!(parse(&line(&a)), Some(a));
        let n = c(None, "/x");
        assert_eq!(parse(&line(&n)), Some(n));
        assert_eq!(
            parse(b""),
            None,
            "an empty used file (a box from before): no one"
        );
    }

    #[test]
    fn callers_described_for_the_reader() {
        let me = c(Some("1a2b3c4d"), "/w");
        let t = |x: &Caller| String::from_utf8(describe(x, &me)).unwrap();
        assert_eq!(t(&c(Some("1a2b3c4d"), "/a")), "in /a (this agent session)");
        assert_eq!(
            t(&c(Some("0000beef"), "/a")),
            "in /a (agent session 0000beef)"
        );
        assert_eq!(t(&c(None, "")), "(no agent session)");
    }

    /// #295: B's down of the box A started in its scratch folder, A having used it a moment ago, is
    /// warned; the down of the one caller that started and used it is not; a box from before (no
    /// `session` in box.json) or one unused for over 10 minutes is not.
    #[test]
    fn a_down_of_another_callers_box_warned() {
        let b = tmp("warn");
        let ctx = ctx_in(&b);
        let me = c(Some("1a2b3c4d"), "/repo");
        let put_json = |j: &str| std::fs::write(format!("{b}/b/box.json"), j).unwrap();
        let used = |who: &Caller| std::fs::write(format!("{b}/b/used"), line(who)).unwrap();
        put_json(r#"{"name":"b","dir":"/repo/scratch-a","session":"1a2b3c4d"}"#);
        used(&c(Some("1a2b3c4d"), "/repo/scratch-a"));
        assert_eq!(
            said(down_warning(&ctx, &me)),
            "box 'b' may be another agent's: started in /repo/scratch-a (this agent session), used 0s ago; taking it down (its next command will say who did)"
        );
        used(&c(Some("0000beef"), "/repo"));
        assert!(
            said(down_warning(&ctx, &me))
                .contains("used 0s ago in /repo (agent session 0000beef);"),
            "...the last user named when another than its starter"
        );
        put_json(r#"{"name":"b","dir":"/repo","session":"1a2b3c4d"}"#);
        used(&me);
        assert_eq!(
            said(down_warning(&ctx, &me)),
            "none",
            "the caller that started and used it: no warning"
        );
        std::fs::write(format!("{b}/b/used"), "").unwrap();
        assert_eq!(
            said(down_warning(&ctx, &me)),
            "none",
            "...nor with no user said"
        );
        put_json(r#"{"name":"b","dir":"/repo","session":null}"#);
        assert!(
            said(down_warning(&ctx, &me)).contains("started in /repo (no agent session)"),
            "a box started outside any agent session, taken down by an agent: warned"
        );
        put_json(r#"{"name":"b","dir":"/elsewhere"}"#);
        assert_eq!(
            said(down_warning(&ctx, &me)),
            "none",
            "a box from before: none"
        );
        put_json(r#"{"name":"b","dir":"/elsewhere","session":"0000beef"}"#);
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(RECENT_S + 60);
        std::fs::File::options()
            .write(true)
            .open(format!("{b}/b/used"))
            .unwrap()
            .set_modified(old)
            .unwrap();
        assert_eq!(
            said(down_warning(&ctx, &me)),
            "none",
            "unused for over 10 minutes: none"
        );
        std::fs::remove_dir_all(&b).unwrap();
    }

    /// #638: one session, and only one side names its agent: said so, not guessed. Both named, or
    /// another session: another agent's, as before.
    #[test]
    fn a_down_with_one_side_unnamed_says_so() {
        let b = tmp("unnamed");
        let ctx = ctx_in(&b);
        let s = "1a2b3c4d";
        let start = |agent: &str| {
            std::fs::write(
                format!("{b}/b/box.json"),
                format!(r#"{{"name":"b","dir":"/a","session":"{s}"{agent}}}"#),
            )
            .unwrap()
        };
        let used = |who: &Caller| std::fs::write(format!("{b}/b/used"), line(who)).unwrap();
        start(r#","agent_id":"main""#);
        used(&ca(s, "/a", "main"));
        assert_eq!(
            said(down_warning(&ctx, &c(Some(s), "/b"))),
            "box 'b' was started in /a (this agent session, the main agent), used 0s ago; this command does not say which agent it is, so the box may be its own; taking it down (its next command will say who did)"
        );
        assert_eq!(said(down_warning(&ctx, &c(Some(s), "/a"))), "none");
        assert_eq!(said(down_warning(&ctx, &ca(s, "/b", "main"))), "none");
        // #694: its own, used last through a script or a variable, which carries no mark
        used(&c(Some(s), "/c"));
        assert_eq!(said(down_warning(&ctx, &ca(s, "/b", "main"))), "none");
        assert!(!by_another(&ctx.d, &ca(s, "/b", "main")), "...nor noted");
        used(&c(None, "/c"));
        assert!(
            said(down_warning(&ctx, &ca(s, "/b", "main"))).starts_with("box 'b' may be another"),
            "...by a command outside the session: warned"
        );
        used(&ca(s, "/a", "main"));
        assert!(
            said(down_warning(&ctx, &ca(s, "/a", "a04f"))).starts_with(
                "box 'b' may be another agent's: started in /a (this agent session, the main agent), used 0s ago;"
            ),
            "a sibling's: warned"
        );
        start("");
        used(&c(Some(s), "/a"));
        assert_eq!(
            said(down_warning(&ctx, &ca(s, "/b", "a04f"))),
            "box 'b' was started in /a (this agent session), used 0s ago; which agent did is not said, so the box may be this one's; taking it down (its next command will say who did)"
        );
        used(&ca(s, "/a", "main"));
        assert!(
            said(down_warning(&ctx, &ca(s, "/b", "a04f")))
                .starts_with("box 'b' may be another agent's:"),
            "last used by a sibling that is named: warned"
        );
        used(&c(Some("0000beef"), "/a"));
        assert!(
            said(down_warning(&ctx, &ca(s, "/b", "a04f")))
                .starts_with("box 'b' may be another agent's:"),
            "...or by another session"
        );
        std::fs::remove_dir_all(&b).unwrap();
    }

    #[test]
    fn the_down_noted_for_the_next_command() {
        let b = tmp("taken");
        let ctx = ctx_in(&b);
        let by = c(Some("1a2b3c4d"), "/repo");
        assert_eq!(said(taken_note(&ctx, &by)), "none");
        write_taken(&ctx, &by);
        let n = said(taken_note(&ctx, &c(Some("1a2b3c4d"), "/repo/scratch-a")));
        assert!(regex_like(&n), "the note says when and by what: {n}");
        std::fs::write(format!("{b}/.taken-b"), "2026-10-30 15:54:03\t-\t/home/x\n").unwrap();
        assert_eq!(
            said(taken_note(&ctx, &by)),
            "box 'b' was taken down at 2026-10-30 15:54:03 by an omabox down in /home/x (no agent session)",
            "...with its date when not today"
        );
        clear_taken(&ctx);
        assert_eq!(
            said(taken_note(&ctx, &by)),
            "none",
            "an up of the name clears it"
        );
        std::fs::remove_dir_all(&b).unwrap();
    }

    // Whether a down leaves its note (#295's own-down fix): only another caller's, at any age.
    #[test]
    fn only_another_callers_down_is_noted() {
        let b = tmp("own");
        let me = c(Some("1a2b3c4d"), "/repo");
        let put_json = |j: &str| std::fs::write(format!("{b}/b/box.json"), j).unwrap();
        let used = |who: &Caller| std::fs::write(format!("{b}/b/used"), line(who)).unwrap();
        let d = cat!(b.as_str(), "/b");
        put_json(r#"{"name":"b","dir":"/repo","session":"1a2b3c4d"}"#);
        used(&me);
        assert!(
            !by_another(&d, &me),
            "started and used by this caller: its own down"
        );
        std::fs::write(format!("{b}/b/used"), "").unwrap();
        assert!(!by_another(&d, &me), "...no user said: still its own");
        used(&c(Some("1a2b3c4d"), "/repo/scratch-a"));
        assert!(
            by_another(&d, &me),
            "last used in another directory: another's"
        );
        used(&me);
        put_json(r#"{"name":"b","dir":"/repo","session":"0000beef"}"#);
        assert!(by_another(&d, &me), "started by another session: another's");
        put_json(r#"{"name":"b","dir":"/repo","session":null}"#);
        assert!(
            by_another(&d, &me),
            "started outside any session: another's"
        );
        put_json(r#"{"name":"b","dir":"/repo"}"#);
        assert!(!by_another(&d, &me), "a box from before: none");
        std::fs::remove_dir_all(&b).unwrap();
    }

    /// `box 'b' was taken down at HH:MM:SS by an omabox down in /repo (this agent session)`.
    fn regex_like(n: &str) -> bool {
        let Some(r) = n.strip_prefix("box 'b' was taken down at ") else {
            return false;
        };
        let (t, rest) = r.split_at(8.min(r.len()));
        t.len() == 8
            && t.bytes().enumerate().all(|(i, c)| {
                if i == 2 || i == 5 {
                    c == b':'
                } else {
                    c.is_ascii_digit()
                }
            })
            && rest == " by an omabox down in /repo (this agent session)"
    }

    #[test]
    fn ls_says_who_started_it() {
        let b = tmp("ls");
        let me = c(Some("1a2b3c4d"), "/repo");
        let d = format!("{b}/b");
        std::fs::write(
            format!("{d}/box.json"),
            r#"{"dir":"/a","session":"1a2b3c4d"}"#,
        )
        .unwrap();
        std::fs::write(format!("{d}/used"), line(&c(Some("1a2b3c4d"), "/a"))).unwrap();
        assert_eq!(
            said(ls_line(d.as_bytes(), &me)),
            "  started in /a (this agent session; which agent is a guess, by directory)\n"
        );
        std::fs::write(format!("{d}/used"), line(&c(None, "/b"))).unwrap();
        assert_eq!(
            said(ls_line(d.as_bytes(), &me)),
            "  started in /a (this agent session; which agent is a guess, by directory); last used in /b (no agent session)\n"
        );
        std::fs::write(format!("{d}/box.json"), r#"{"dir":"/a"}"#).unwrap();
        assert_eq!(
            said(ls_line(d.as_bytes(), &me)),
            "none",
            "a box from before: no line"
        );
        std::fs::remove_dir_all(&b).unwrap();
    }

    // #619: a wait's marks fit the box's own limit, whole seconds apart at least one to spare.
    #[test]
    fn a_wait_marks_within_the_limit() {
        assert_eq!(mark_every(0), Duration::from_secs(30));
        assert_eq!(mark_every(-1), Duration::from_secs(30));
        assert_eq!(mark_every(7200), Duration::from_secs(30));
        assert_eq!(mark_every(120), Duration::from_secs(30));
        assert_eq!(mark_every(10), Duration::from_millis(2500));
        assert_eq!(mark_every(2), Duration::from_millis(500));
        assert_eq!(mark_every(i64::MAX), Duration::from_secs(30));
    }
}
