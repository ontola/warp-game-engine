#!/bin/bash
# After the go only. Keep the a0b10dba exe, check out HEAD_WANTED, build Sideways.
set -e
cd /c/dev/wt/render-costs; H=${1:-aed9ac24}
[ -z "$(git status --short)" ] || { echo "worktree not clean"; exit 1; }
R=target/release; [ -f $R/sideways-a0b10dba.exe ] || { [ "$(git rev-parse --short=8 HEAD)" = a0b10dba ] && cp $R/sideways.exe $R/sideways-a0b10dba.exe; }
git fetch -q origin claude/project-thread-fz1roy; git checkout -q --detach $H; git log -1 --format='%h %s'
cargo build --release --locked -p cli --bin sideways 2>&1 | tail -2; ls -la $R/sideways*.exe
