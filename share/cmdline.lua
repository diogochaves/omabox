-- What a command line runs (#530 shell-9, finding 874): the one reader of a shell command that the
-- desk box's autostart policy (autostart.lua) and its shell slot (desk-shell.lua) both use, so the
-- two never read the same line two ways again (findings 830 and 831 were that drift).
-- crates/omabox/src/deskshell.rs's parts and strip are its twin on the host (a desk copy reads the
-- config with them before the box runs it); test/desk/cmdline-cases.tsv is asked of both.
--
-- Pure Lua, nothing of Hyprland's: the suite runs it on the host's lua. The box's copy is
-- $XDG_RUNTIME_DIR/omabox-cmdline.lua (start-hyprland.sh's list); desk.lua hands it to the other two.
-- Good enough for a config's commands; not a shell (no expansion, no redirections understood).
local M = {}

-- parts(s): the shell command s split into its parts, on ; | & and newlines (so && and || too) and
-- on parentheses (a subshell's, and a $(...)'s: what is inside runs too), outside quotes; each a list
-- of its words, quotes taken off as sh takes them (single; double, where a backslash escapes only
-- \ " $ and `; a backslash outside them, a backslash-newline joining lines). Each part also has
-- .text, its own text as written, trimmed (the policy's log names the part that dropped a command).
-- Empty parts are left out.
function M.parts(s)
  local parts, words, w, have = {}, {}, {}, false
  local i, n, from = 1, #s, 1
  local function word()
    if have then words[#words + 1] = table.concat(w) end
    w, have = {}, false
  end
  local function part(at)
    word()
    if #words > 0 then
      words.text = s:sub(from, at - 1):match("^%s*(.-)%s*$")
      parts[#parts + 1] = words
    end
    words, from = {}, at + 1
  end
  while i <= n do
    local c = s:sub(i, i)
    if c == "'" then
      local j = s:find("'", i + 1, true) or (n + 1)
      w[#w + 1] = s:sub(i + 1, j - 1)
      have, i = true, j + 1
    elseif c == '"' then
      i = i + 1
      while i <= n and s:sub(i, i) ~= '"' do
        local d = s:sub(i, i)
        if d == "\\" and i < n and s:sub(i + 1, i + 1):match('[\\"$`]') then
          i = i + 1
          d = s:sub(i, i)
        end
        w[#w + 1] = d
        i = i + 1
      end
      have, i = true, i + 1
    elseif c == "\\" then
      if i < n and s:sub(i + 1, i + 1) ~= "\n" then w[#w + 1] = s:sub(i + 1, i + 1); have = true end
      i = i + 2
    elseif c == ";" or c == "|" or c == "&" or c == "\n" or c == "(" or c == ")" then
      part(i)
      i = i + 1
    elseif c:match("%s") then
      word()
      i = i + 1
    else
      w[#w + 1] = c
      have, i = true, i + 1
    end
  end
  part(n + 1)
  return parts
end

-- base(w): a word's last path component, the program's name in argv0.
function M.base(w)
  return ((w or ""):gsub("^.*/", ""))
end

-- The wrappers' options that take the next word as their value: `uwsm app -s b -- X` runs X, not b
-- (finding 830); `systemd-run --user -u bar waybar` runs waybar (831). deskshell.rs's VALUED_*
-- consts hold the same lists (its unit test reads them from here: one option a line, as below).
M.VALUED = {
  launcher = {
    ["-s"] = true, ["-t"] = true, ["-a"] = true, ["-u"] = true, ["-d"] = true, ["-p"] = true, ["-S"] = true,
  },
  env = {
    ["-u"] = true, ["--unset"] = true, ["-C"] = true, ["--chdir"] = true,
  },
  ["systemd-run"] = {
    ["-p"] = true, ["-u"] = true, ["-E"] = true, ["-H"] = true, ["-M"] = true, ["-C"] = true,
    ["--unit"] = true, ["--property"] = true, ["--setenv"] = true, ["--slice"] = true, ["--description"] = true,
    ["--uid"] = true, ["--gid"] = true, ["--nice"] = true, ["--working-directory"] = true, ["--host"] = true,
    ["--machine"] = true, ["--service-type"] = true, ["--capsule"] = true,
  },
}

local function assign(w)
  return w:match("^[%a_][%w_]*=") ~= nil
end

-- argv(words): a part's words past what only starts another command: A=B words, exec, nohup, env
-- (its options, -u NAME, and A=B), setsid (its options), uwsm-app / `uwsm app` / app2unit and
-- systemd-run (to their -- when the words have one, else past their options); one inside another as
-- often as written. A new list (empty: nothing runs).
function M.argv(words)
  local i = 1
  -- (a launcher's options (DASHDASH): up to its `--` when the words have one. Else options up to the
  -- first word that is none, or past a `--`; one of VALUED takes its value along; with ASSIGN, A=B
  -- words among them too, as env's.)
  local function opts(valued, with_assign, dashdash)
    if dashdash then
      for k = i, #words do
        if words[k] == "--" then i = k + 1; return end
      end
    end
    while words[i] and (words[i]:sub(1, 1) == "-" or (with_assign and assign(words[i]))) do
      local o = words[i]
      i = i + 1
      if o == "--" then return end
      if valued[o] and words[i] then i = i + 1 end
    end
  end
  while words[i] do
    local w = words[i]
    local b = M.base(w)
    if assign(w) or b == "exec" or b == "nohup" then
      i = i + 1
    elseif b == "setsid" then
      i = i + 1
      opts({})
    elseif b == "env" then
      i = i + 1
      opts(M.VALUED.env, true)
    elseif b == "uwsm" and words[i + 1] == "app" then
      i = i + 2
      opts(M.VALUED.launcher, false, true)
    elseif b == "uwsm-app" or b == "app2unit" then
      i = i + 1
      opts(M.VALUED.launcher, false, true)
    elseif b == "systemd-run" then
      i = i + 1
      opts(M.VALUED["systemd-run"], false, true)
    else
      break
    end
  end
  local rest = {}
  for k = i, #words do rest[#rest + 1] = words[k] end
  return rest
end

-- script(argv): the script a shell runs, when argv is `sh -c SCRIPT` (bash, dash, zsh; other options
-- before the -c too, as `bash -l -c` or `sh -ec`); nil otherwise.
function M.script(argv)
  local b = M.base(argv[1])
  if b ~= "sh" and b ~= "bash" and b ~= "dash" and b ~= "zsh" then return nil end
  for j = 2, #argv do
    if argv[j]:match("^%-%a*c%a*$") then return argv[j + 1] end
    if argv[j]:sub(1, 1) ~= "-" then return nil end
  end
  return nil
end

-- strip(words): what a part runs, as a list of argvs: its argv past the wrappers ({} when nothing),
-- or, for `sh -c SCRIPT`, SCRIPT's parts, each stripped.
function M.strip(words)
  local argv = M.argv(words)
  local script = M.script(argv)
  if script then
    local out = {}
    for _, p in ipairs(M.parts(script)) do
      for _, q in ipairs(M.strip(p)) do out[#out + 1] = q end
    end
    return out
  end
  if #argv == 0 then return {} end
  return { argv }
end

-- runs(cmd): every argv a command line runs, a part at a time (each part stripped).
function M.runs(cmd)
  local out = {}
  for _, p in ipairs(M.parts(cmd)) do
    for _, q in ipairs(M.strip(p)) do out[#out + 1] = q end
  end
  return out
end

return M
