#!/usr/bin/env bash
# One-time host setup, or a deliberate upgrade to a reviewed revision.
# Run as root on the Splitscreen Club host with a full Warp commit SHA.
set -euo pipefail
if [[ $EUID != 0 || ! ${1:-} =~ ^[0-9a-f]{40}$ || $# != 1 ]]; then
    echo "Usage (as root): bash install-play-sync.sh WARP_COMMIT_SHA" >&2
    exit 2
fi

base="https://raw.githubusercontent.com/ontola/warp-game-engine/$1/engine/tools/host"
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
cd "$stage"
for file in promote-play.py gamenight-play-sync.service gamenight-play-sync.timer; do
    curl -fsS --retry 3 "$base/$file" -o "$file"
done
systemd-analyze verify gamenight-play-sync.{service,timer}
unset GAMENIGHT_SRV PLAY_PUBLIC_URL
/usr/bin/python3 -I promote-play.py auto --dry-run

# Install via rename so an in-flight invocation keeps its original script.
script=/opt/gamenight-cloud/promote-play.py
install -m 0755 promote-play.py "$script.new"
mv -fT "$script.new" "$script"
install -m 0644 gamenight-play-sync.{service,timer} /etc/systemd/system/
systemctl daemon-reload
systemctl enable --now gamenight-play-sync.timer
systemctl start gamenight-play-sync.service
systemctl list-timers --all gamenight-play-sync.timer
/usr/bin/python3 -I "$script" status
