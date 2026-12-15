# Host scripts for /play/ and /playtests/

## Enable continuous delivery

Run the following once as an administrator on the Splitscreen Club host.
Use a reviewed full Warp commit SHA for `REV`. Repeat to upgrade the host
code. The timer only fetches game bundles, so publishing a new host script
in Git does not replace the installed script.

```sh
REV=REPLACE_WITH_40_HEX_COMMIT
url="https://raw.githubusercontent.com/ontola/warp-game-engine/$REV/engine/tools/host"
curl -fsSLo install-play-sync.sh "$url/install-play-sync.sh" &&
  sudo bash install-play-sync.sh "$REV"
```

The installer checks the units and performs a dry run against the existing
live release. It installs `/opt/gamenight-cloud/promote-play.py`, enables
`gamenight-play-sync.timer` and starts the first check immediately. Expect
an active timer and matching local and public versions. Check the live
commit in [release.json](https://splitscreen.club/play/release.json).
See [the release guide](../../docs/play-release.md) for rollback and pause.

GitHub Actions has no production login. The preview key stays restricted to
`playtest-receive.py`, which writes only under `/srv/gamenight/playtests/`.

## Local checks on Linux

```sh
python3 -m unittest discover -s engine/tools/host -p 'test_*.py'
systemd-analyze verify engine/tools/host/gamenight-play-sync.{service,timer}
bash -n engine/tools/host/install-play-sync.sh
```
