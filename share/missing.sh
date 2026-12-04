# shellcheck shell=bash
# Sourced by share/session.sh (#453, finding 797): bash's not-found hook, exported to everything the
# box starts, so a program a script, an `sh -c`, a shell plugin's Process or a Hyprland exec tried to
# run and that is not installed is a line of ~/missing.log (`omabox log missing`), even when the
# shell's own "command not found" went to /dev/null or to a pipe nobody reads. Nothing runs until a
# command is missing (an exported function costs a bash start nothing measurable); the shell prints
# bash's own message and returns 127, as without it. A program that clears its environment (env -i)
# loses it; bash's interactive rc files may set their own (a terminal's typing is not what this is
# for). A line: epoch seconds, the shell's pid, its parent's pid and name, the program, its
# arguments, the shell's command line; tabs and newlines as spaces, each field cut at 300 bytes.
#
#   . missing.sh LOG
omabox_missing_hook() {
  local log
  log=$(printf %q "$1")
  eval "command_not_found_handle() {
  local -a c=(); local p= a w
  mapfile -d '' c < /proc/\$\$/cmdline 2>/dev/null
  read -r p < /proc/\$PPID/comm 2>/dev/null
  a=\${*:2}
  w=\"\${c[*]}\"
  set -- \"\$1\" \"\$a\" \"\$w\" \"\$p\"
  local f out=\$EPOCHSECONDS\$'\t'\$\$\$'\t'\$PPID
  for f in \"\$4\" \"\$1\" \"\$2\" \"\$3\"; do
    f=\${f//[\$'\t\n\r']/ }
    out+=\$'\t'\${f:0:300}
  done
  printf '%s\n' \"\$out\" >> $log 2>/dev/null
  if [[ \$- == *i* ]]; then
    printf '%s: %s: command not found\n' \"\$0\" \"\$1\" >&2
  else
    printf '%s: line %s: %s: command not found\n' \"\$0\" \"\${BASH_LINENO[0]}\" \"\$1\" >&2
  fi
  return 127
}"
  export -f command_not_found_handle
}
omabox_missing_hook "$1"
unset -f omabox_missing_hook
