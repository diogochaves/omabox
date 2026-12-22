-- A desk box's shell slot (#321 step 4, NOTES finding 703): the user's own shell, as a desk-shells/
-- profile finds it, run in the box's slot (share/shell.sh: its pid, restart-shell, its crash) instead
-- of by the user's config. desk.lua calls take(cmd) for each command the user's config starts, before
-- its drop table, and after_start() once the user's config has run, before the box's environment is
-- written (omabox.env: `up` reads the slot's files once that is there).
--
-- take(cmd) -> taken, why: true when the slot took the command, so the config does not run it (why
-- says what became of it, for desk.lua's log); false for a command that starts no shell omabox knows.
-- The first shell the config starts runs in the slot; a second one is dropped (one bar, not two);
-- with `up --shell CMD` (OMABOX_SHELL_CMD) the slot runs CMD and the config's shell is dropped; with
-- `up --no-shell` it is dropped too.
-- after_start(): nothing taken, the slot starts the guess `up` made (OMABOX_DESK_SHELL: a profile,
-- found by its systemd unit, say, which the config's `systemctl --user` would have started) by its
-- `start`, or by the unit's ExecStart when up read one (OMABOX_DESK_SHELL_START, #571); no guess: the slot is marked none, and `up` says so. A shell whose program the box does not
-- have (finding 701: one take dropped, the guess's, or one `up` left out, OMABOX_DESK_SHELL_MISSING)
-- is never started: the slot is marked missing, a box with no shell (up does not fail).
--
-- What the slot runs goes in $XDG_RUNTIME_DIR/omabox-shell.cmd, written here before shell.sh starts
-- (no quoting on the way), and how it got there in omabox-desk-shell: `config`, `guess`, `none` or
-- `missing`.
-- Both are the box's files: `up` and `ls` read them as such (plain, one line, bounded). A Hyprland
-- reload parses the config again: a command whose slot already runs (the file is there) is dropped,
-- not started twice.
--
-- M.dir: the profiles' folder (the suite's unit test points it at its own); M.exec: what starts the
-- slot, desk.lua's own unwrapped exec when it sets one (hl.exec_cmd otherwise).
--
-- Loaded with cmdline.lua's module as its argument (desk.lua: loadfile(...)(cmdline)); with none, the
-- box's copy of it.
local C = ... or dofile((os.getenv("XDG_RUNTIME_DIR") or "") .. "/omabox-cmdline.lua")
local M = { dir = "/opt/omabox/share/desk-shells", exec = nil }
-- (io.popen as it was when this loaded: desk.lua loads it before it wraps io.popen in its policy, so
-- reading the profiles' folder is omabox's own, never a line of the user's autostart.log)
local popen = io.popen
-- On Omarchy's base (finding 702) the shell is Omarchy's, started by shell.sh as in an Omarchy box:
-- no slot to fill, take() takes nothing and after_start() says nothing.
local omarchy_base = os.getenv("OMABOX_DESK_BASE") == "omarchy"

local function run_dir()
  return os.getenv("XDG_RUNTIME_DIR") or ""
end

-- parts(s) and strip(words): cmdline.lua's, the one reader the autostart policy uses too: a command
-- line's parts, each its words; what a part runs once what only starts it is taken off, a list of
-- argvs (`sh -c SCRIPT`: SCRIPT's parts, each stripped).
M.parts, M.strip = C.parts, C.strip
local base = C.base

-- The profiles, read once: { name, start, pats = { {words}, wild } } in name order.
local loaded
function M.profiles()
  if loaded then return loaded end
  loaded = {}
  local dir = M.dir
  local ls = popen("ls -1 -- '" .. dir:gsub("'", "'\\''") .. "' 2>/dev/null")
  local names = {}
  if ls then
    for n in ls:lines() do
      if n:match("^[a-z0-9][a-z0-9-]*$") then names[#names + 1] = n end
    end
    ls:close()
  end
  table.sort(names)
  for _, name in ipairs(names) do
    local f = io.open(dir .. "/" .. name)
    if f then
      local p = { name = name, start = nil, pats = {} }
      for line in f:lines() do
        local key, val = line:match("^%s*(%S+)%s+(.-)%s*$")
        if key == "start" or key == "match" then
          if key == "start" then p.start = val end
          local ws = {}
          for x in val:gmatch("%S+") do ws[#ws + 1] = x end
          local wild = false
          for _, x in ipairs(ws) do if x:match("^{.*}$") then wild = true end end
          p.pats[#p.pats + 1] = { words = ws, wild = wild }
        end
      end
      f:close()
      loaded[#loaded + 1] = p
    end
  end
  return loaded
end

-- profile_for(cmd): the profile whose start or match a part of cmd begins with (its program by its
-- name, then its words in order, `{name}` any one word), and that part's words (its program first);
-- a pattern with no `{...}` first, so a named Quickshell config's own profile wins over the generic
-- one. nil: none.
function M.profile_for(cmd)
  local runs = C.runs(cmd)
  local function fits(argv, pat)
    if #argv < #pat or base(argv[1]) ~= pat[1] then return false end
    for k = 2, #pat do
      if not pat[k]:match("^{.*}$") and argv[k] ~= pat[k] then return false end
    end
    return true
  end
  for _, wild in ipairs({ false, true }) do
    for _, p in ipairs(M.profiles()) do
      for _, pat in ipairs(p.pats) do
        if pat.wild == wild then
          for _, argv in ipairs(runs) do
            if fits(argv, pat.words) then return p, argv end
          end
        end
      end
    end
  end
  return nil
end

-- expand(cmd): cmd with each $NAME and ${NAME} the environment has put in its place (#627: `qs -c
-- $qsConfig`), for finding the shell in it; what runs is cmd as written. deskshell.rs's expand.
function M.expand(cmd)
  local function val(all, n)
    local v = os.getenv(n) or ""
    return v:match("^[%w%._-]+$") or all
  end
  return (cmd:gsub("(%${([%w_]+)})", val):gsub("(%$([%w_]+))", val))
end

-- installed(prog): whether the box finds prog, a command's first word (a name on the session's PATH,
-- or a path): sh's `command -v`, through the io.popen this loaded with, so never a line of the user's
-- autostart.log. A shell whose program is not there is never the slot's (finding 701: a unit link
-- left when its package went): it would only exit as it starts, and `up` with it.
function M.installed(prog)
  if type(prog) ~= "string" or prog == "" then return false end
  local h = popen("command -v -- '" .. prog:gsub("'", "'\\''") .. "' 2>/dev/null")
  if not h then return true end
  local out = h:read("*a") or ""
  h:close()
  return out ~= ""
end

local function read(name)
  local f = io.open(run_dir() .. "/" .. name)
  if not f then return nil end
  local v = f:read("*a") or ""
  f:close()
  return v
end

-- (renamed into place: `up` never reads half of one)
local function write(name, text)
  local p = run_dir() .. "/" .. name
  local f = io.open(p .. ".new", "w")
  if not f then return false end
  f:write(text, "\n")
  f:close()
  return os.rename(p .. ".new", p)
end

local function one_line(s)
  s = (s or ""):gsub("[%c]+", " ")
  if #s > 200 then s = s:sub(1, 200) .. "..." end
  return s
end

local taken
-- (a shell dropped as not installed: no slot is then `missing`, not `none`)
local dropped = false
local function start(cmd, from)
  taken = cmd
  write("omabox-shell.cmd", cmd)
  write("omabox-desk-shell", from)
  -- (`take`: shell.sh's token, which a desk box's slot needs to start from the file; the token of a
  -- restart-shell is its own)
  local exec = M.exec or hl.exec_cmd
  exec("/opt/omabox/share/shell.sh take")
end

function M.take(cmd)
  if type(cmd) ~= "string" or omarchy_base then return false end
  local p, argv = M.profile_for(M.expand(cmd))
  if not p then return false end
  if os.getenv("OMABOX_SHELL") == "0" then return true, "up --no-shell: no shell" end
  local over = os.getenv("OMABOX_SHELL_CMD") or ""
  if over ~= "" then return true, "a second shell: the slot runs " .. one_line(over) .. " (up --shell)" end
  local now = taken or (read("omabox-shell.cmd") or ""):gsub("\n$", "")
  if now ~= "" then
    if now == cmd then return true, "the slot runs it already" end
    return true, "a second shell: the slot runs " .. one_line(now)
  end
  if not M.installed(argv[1]) then
    dropped = true
    return true, "not started: its program " .. one_line(argv[1]) .. " is not installed"
  end
  start(cmd, "config")
  return true, "the slot runs it (" .. p.name .. ")"
end

function M.after_start()
  if omarchy_base then return end
  if os.getenv("OMABOX_SHELL") == "0" or (os.getenv("OMABOX_SHELL_CMD") or "") ~= "" then return end
  if taken or read("omabox-shell.cmd") then return end
  local guess = os.getenv("OMABOX_DESK_SHELL") or ""
  -- (what the guess runs: its unit's ExecStart when its systemd unit found it (#571, finding 897),
  -- the unit's arguments kept; else its profile's start)
  local unit_cmd = os.getenv("OMABOX_DESK_SHELL_START") or ""
  for _, p in ipairs(M.profiles()) do
    if p.name == guess and (p.start or unit_cmd ~= "") then
      local cmd = unit_cmd ~= "" and unit_cmd or p.start
      local run1 = C.runs(cmd)[1]
      if M.installed(run1 and run1[1]) then
        start(cmd, "guess")
        return
      end
      dropped = true
    end
  end
  local missing = dropped or (os.getenv("OMABOX_DESK_SHELL_MISSING") or "") ~= ""
  write("omabox-desk-shell", missing and "missing" or "none")
end

return M
