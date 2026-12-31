#!/bin/bash
# What starts a `run -d` job in the box and keeps its exit status (#215). Started by `run -d` as a
# session of its own (setsid -f), so nothing of the caller's ends it: it starts the command as a
# session of its own too (the job: its pid is its session's, as `run -d --replace` finds it), says
# that pid on fd 3, and waits for it to write its exit status (bash's: 128+N for signal N) to
# STATUS_FILE. The command's words come NUL-separated on fd 4, never as arguments here: a `pgrep -f`
# of the app's name in the box finds the app, not this.
# run-job.sh STATUS_FILE
set -u
mapfile -d '' -u 4 argv
exec 4<&-
[ ${#argv[@]} -gt 0 ] || exit 125
# The log is the job's: this script's stderr goes elsewhere before the job starts, or bash writes
# "run-job.sh: line N: PID Killed ( ... )" in it as it reaps a job a signal ended (#695).
# That line is also the only word on whether a signal ended the job or it exited with such a status
# itself (`exit 129`, git's for a bad option): it goes to a file with no name, looked at below.
exec 5>&2 2>/dev/null
exec 2>"$1.err" && /usr/bin/rm -f -- "$1.err"
# A background job of a shell without job control ignores SIGINT and SIGQUIT: the job gets them back.
(trap - INT QUIT; exec 3>&- 2>&5 5>&-; exec setsid -- "${argv[@]}") &
pid=$!
echo "$pid" >&3
exec 3>&-
wait "$pid"
rc=$?
# What bash's line was good for, said plainly: how a signal ended it, on a line of its own (after
# output that ended in none), before the status, so whoever sees that finds this. Nothing for the
# signals bash said nothing of: `omabox stop`'s TERM, INT and PIPE.
if [ "$rc" -gt 128 ] && [ -s "/proc/$$/fd/2" ] && sig=$(kill -l "$rc") && [[ $sig != @(TERM|INT|PIPE) ]]; then
  log=/proc/$$/fd/1
  [ ! -f "$log" ] || [ -z "$(tail -c1 "$log")" ] || echo
  echo "omabox: the command was killed by SIG$sig ($rc)"
fi
echo "$rc" > "$1"
