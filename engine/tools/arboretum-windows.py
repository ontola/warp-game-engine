"""Launch the latest main arboretum from a standalone Windows demo folder.

Copy this file and the desired starting pose (pine.json) to that folder.
Run with --repo PATH to an existing Warp clone. --prepare only updates it.
"""
import argparse
import contextlib
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time


def git(repo, *args):
    return subprocess.check_output(["git", "-C", repo, *args], text=True).strip()


def latest(repo):
    print("Warp bosdemo - main controleren...", flush=True)
    env = dict(os.environ, GIT_TERMINAL_PROMPT="0")
    subprocess.run(["git", "-C", repo, "fetch", "--quiet", "origin",
                    "refs/heads/main:refs/remotes/origin/main"], check=True, env=env, timeout=60)
    return git(repo, "rev-parse", "--verify", "origin/main^{commit}")


@contextlib.contextmanager
def checkout(repo, revision):
    # A private target/ keeps Rust builds independent of other playtests.
    parent = repo.parent / "wt"
    parent.mkdir(exist_ok=True)
    root = Path(tempfile.mkdtemp(prefix="bosdemo-", dir=parent)).resolve()
    git(repo, "worktree", "add", "--detach", root, revision)
    try:
        yield root
    finally:
        if (root.parent != parent.resolve() or Path(git(root, "rev-parse", "--show-toplevel")).resolve() != root
                or git(root, "rev-parse", "HEAD") != revision):
            raise RuntimeError(f"Onverwachte werkmap {root}")
        git(repo, "worktree", "remove", root)


def same_inputs(repo, old, revision):
    if old == revision:
        return True
    if len(old) != 40 or not all(c in "0123456789abcdef" for c in old):
        return False
    # A docs-only push does not warrant a fresh build and tree bake.
    return subprocess.run(["git", "-C", repo, "diff", "--quiet", old, revision, "--",
                           ".", ":(exclude)engine/docs/**", ":(exclude)**/*.md"],
                          cwd=repo).returncode == 0


def prepare(home, repo, revision):
    current = home / "current"
    exe = current / "arboretum.exe"
    marker = current / "revision.txt"
    if current.exists():
        if current.resolve() != current or not marker.is_file() or not exe.is_file():
            raise RuntimeError(f"Onbekende demo in {current}")
        old = marker.read_text().strip()
        if (current / "arboretum" / "textures").is_dir() and same_inputs(repo, old, revision):
            if old != revision:
                marker.write_text(revision + "\n")
            return exe
        # Windows denies write access while the image is in use. Leave
        # the running game and its assets together until the next launch.
        try:
            with exe.open("r+b"):
                pass
        except PermissionError as error:
            raise RuntimeError("Sluit de huidige bosdemo en probeer het opnieuw.") from error

    print(f"Nieuwe versie {revision[:8]} bouwen. Dit kan enkele minuten duren.", flush=True)
    with checkout(repo, revision) as root, tempfile.TemporaryDirectory(dir=home) as tmp:
        stage = Path(tmp).resolve()
        bundle = stage / "demo"
        bundle.mkdir()
        data = bundle / "arboretum"
        examples = root / "target/debug/examples"
        subprocess.run(["cargo", "build", "--locked", "-p", "app", "-p", "render",
                        "--example", "terrain_fly", "--example", "bake_woodland_tree"],
                       cwd=root, check=True)
        shutil.copyfile(examples / "terrain_fly.exe", bundle / exe.name)
        subprocess.run([sys.executable, "engine/tools/woodland.py", "--arboretum",
                        "--baker", examples / "bake_woodland_tree.exe", "--out", data],
                       cwd=root, check=True)
        shutil.copytree(root / "games/sideways/assets/textures", data / "textures")
        subprocess.run([bundle / exe.name, "--from", home / "pine.json", "--validate-world"],
                       cwd=home, check=True)
        (bundle / marker.name).write_text(revision + "\n")
        # Only retire a managed bundle after the replacement loads successfully.
        previous = stage / "previous"
        if current.exists():
            current.rename(previous)
        try:
            bundle.rename(current)
        except OSError:
            if previous.exists():
                previous.rename(current)
            raise
    return exe


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, required=True)
    parser.add_argument("--prepare", action="store_true")
    args = parser.parse_args()
    home = Path(__file__).resolve().parent
    repo = args.repo.resolve(strict=True)
    import msvcrt
    with (home / "update.lock").open("a+b") as lock:
        lock.seek(0)
        msvcrt.locking(lock.fileno(), msvcrt.LK_NBLCK, 1)
        while True:
            revision = latest(repo)
            started = time.monotonic()
            exe = prepare(home, repo, revision)
            # A build can span several pushes. Check once more after a
            # long update, while the normal launch only fetches once.
            if time.monotonic() - started < 30:
                break
        print(f"Warp bosdemo {revision[:8]}", flush=True)
        if not args.prepare:
            subprocess.Popen([exe, "--from", home / "pine.json", "--upscale", "native", "--taa", "0"],
                             cwd=home, creationflags=subprocess.CREATE_NO_WINDOW)


if __name__ == "__main__":
    try:
        main()
    except (OSError, RuntimeError, subprocess.SubprocessError) as error:
        print(f"Bijwerken van Warp bosdemo mislukt. {error}", file=sys.stderr)
        if sys.stdin.isatty() and "--prepare" not in sys.argv:
            input("Druk op Enter om te sluiten.")
        sys.exit(1)
