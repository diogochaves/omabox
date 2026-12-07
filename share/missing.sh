# shellcheck shell=bash
# Sourced by share/session.sh (#453, finding 797): bash's not-found hook, exported to everything the
# box starts, so a program a script, an `sh -c`, a shell plugin's Process or a Hyprland exec tried to
# run and that is not installed is a line of ~/missing.log (`omabox log missing`), even when the
# shell's own "command not found" went to /dev/null or to a pipe nobody reads. Nothing runs until a
# command is missing (an exported function costs a bash start nothing measurable); the shell prints
# bash's own message and returns 127, as without it. A program that clears its environment (env -i)
# loses it; bash's interactive rc files may set their own (a terminal's typing is not what this is
# for). Bash's hook only: where sh is dash, an `sh -c` runs without it (its line in a log is all
# `log missing` sees), and drops the exported function for everything below it, so session.sh also
# names a file that sources this as BASH_ENV, which dash keeps (#550). A line: epoch seconds, the shell's pid, its parent's pid and name, the program,
# its arguments, the shell's command line; tabs and newlines as spaces, each field cut at 300 bytes.
#
# The hook runs in the shell's child, with the caller's options: no step of it may fail or speak
# (finding 833: a `set -e` script whose parent had exited lost its message, its line and its 127 to a
# failed read of the parent's name), and it runs no program (a missing one would call it again).
# The log is bounded (finding 834): once a write leaves it past CAP bytes (4 MiB), its older half is
# dropped, so a plugin polling a missing program in a box kept for days keeps it a few MiB.
#
#   . missing.sh LOG [CAP]
omabox_missing_hook() {
  local log cap=${2:-4194304}
  log=$(printf %q "$1")
  [[ $cap =~ ^[0-9]+$ ]] || cap=4194304
  eval "command_not_found_handle() {
  local -a c=() l=(); local p= a w f fd pos= IFS=\$' \\t\\n'
  { mapfile -d '' c < /proc/\$\$/cmdline; } 2>/dev/null || c=()
  { read -r p < /proc/\$PPID/comm; } 2>/dev/null || p=
  a=\${*:2}
  w=\"\${c[*]}\"
  set -- \"\$1\" \"\$a\" \"\$w\" \"\$p\"
  local out=\$EPOCHSECONDS\$'\t'\$\$\$'\t'\$PPID
  for f in \"\$4\" \"\$1\" \"\$2\" \"\$3\"; do
    f=\${f//[\$'\t\n\r']/ }
    out+=\$'\t'\${f:0:300}
  done
  { { printf '%s\n' \"\$out\" >&\"\$fd\"; read -r _ pos < \"/proc/\$BASHPID/fdinfo/\$fd\"; } {fd}>> $log; } 2>/dev/null || pos=
  if [[ \$pos =~ ^[0-9]+\$ ]] && (( pos > $cap )); then
    { mapfile -t l < $log && printf '%s\n' \"\${l[@]:\${#l[@]}/2}\" >| $log; } 2>/dev/null || :
  fi
  if [[ \$- == *i* ]]; then
    printf '%s: %s: command not found\n' \"\$0\" \"\$1\" >&2 || :
  else
    printf '%s: line %s: %s: command not found\n' \"\$0\" \"\${BASH_LINENO[0]}\" \"\$1\" >&2 || :
  fi
  return 127
}"
  export -f command_not_found_handle
}
omabox_missing_hook "$@"
unset -f omabox_missing_hook
