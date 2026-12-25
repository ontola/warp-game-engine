#!/usr/bin/env python3
"""Check a branch before pushing: the cheap things that turn CI red.

    python3 engine/tools/preflight.py          # check, and print CI's commands
    python3 engine/tools/preflight.py --fix    # also repair the copies

Compares your commits, edits and new files with --base (origin/main). Takes
seconds: it reads files and never compiles. It
  - keeps files that live twice equal (the starter and games/hello-warp, the
    shader override list of run-frame-scenario.py),
  - runs the docs and INDEX.md tests,
  - prints the compile and test commands CI runs for these changes.
Exits with 1 when something is wrong.
"""
import argparse
from pathlib import Path
import re
import subprocess
import sys
import unittest

ROOT = Path(__file__).resolve().parents[2]
STARTER = "engine/crates/warp/starter"
HELLO = "games/hello-warp"
SHADERS = "engine/crates/render/src/shaders.rs"
SCENARIO = "engine/tools/run-frame-scenario.py"


def git(*args, root=ROOT):
    done = subprocess.run(["git", *args], cwd=root, capture_output=True, text=True, encoding="utf-8")
    return done.stdout if done.returncode == 0 else None


def changed_files(base):
    """Paths that differ from the merge base with `base`, edits and new files
    included; None when that base is not there."""
    fork = git("merge-base", base, "HEAD") or git("rev-parse", "--verify", base)
    if not fork:
        return None
    paths = git("diff", "--name-only", "--no-renames", "-z", fork.strip(), "--") or ""
    new = git("ls-files", "--others", "--exclude-standard", "-z") or ""
    return sorted({p for p in (paths + new).split("\0") if p})


def starter_copies(root, changed, fix):
    """Problems with files that must be equal in the starter and hello-warp."""
    source = (root / "engine/crates/warp/src/starter.rs").read_text(encoding="utf-8")
    files = re.findall(r'^\s*\("([^"]+)", include_str!\("\.\./starter/', source.split("pub const FILES", 1)[1].split("];", 1)[0], re.M)
    problems = []
    for rel in files:
        a, b = root / STARTER / rel, root / HELLO / rel
        if b.is_file() and a.read_bytes() == b.read_bytes():
            continue
        # The side that was edited wins; the starter does when neither says.
        ours, theirs = f"{STARTER}/{rel}" in changed, f"{HELLO}/{rel}" in changed
        if ours and theirs:
            problems.append(f"{rel}: edited differently in {STARTER} and {HELLO}; make them equal by hand")
        elif not fix:
            problems.append(f"{rel}: {STARTER} and {HELLO} differ (--fix copies the edited one)")
        else:
            src, dst = (b, a) if theirs else (a, b)
            dst.write_bytes(src.read_bytes())
            print(f"fixed: copied {src.relative_to(root)} to {dst.relative_to(root)}")
    return problems


def shader_list(root, fix):
    """Problems with run-frame-scenario.py's copy of the renderer's shader list."""
    rust = (root / SHADERS).read_text(encoding="utf-8")
    names = re.findall(r'\("([^"/]+\.wgsl)",\s*include_str!', rust.split("const BUILT_IN:", 1)[1].split("];", 1)[0])
    path = root / SCENARIO
    text = path.read_text(encoding="utf-8")
    head, rest = text.split("SHADER_OVERRIDE_NAMES = (\n", 1)
    body, tail = rest.split("\n)\n", 1)
    listed = re.findall(r'"([^"]+)"', body)
    missing, extra = [n for n in names if n not in listed], [n for n in listed if n not in names]
    if not missing and not extra:
        return []
    if not fix:
        return [f"{SCENARIO}: SHADER_OVERRIDE_NAMES differs from BUILT_IN in {SHADERS}: "
                f"missing {missing}, extra {extra} (--fix updates it)"]
    for name in extra:
        body = re.sub(rf'[ \t]*"{re.escape(name)}",', "", body)
    body = "\n".join(line for line in body.split("\n") if line.strip())
    if missing:
        body += "\n    " + " ".join(f'"{n}",' for n in missing)
    path.write_bytes(f"{head}SHADER_OVERRIDE_NAMES = (\n{body}\n)\n{tail}".encode())
    print(f"fixed: {SCENARIO} lists {missing or 'no new shaders'}, dropped {extra or 'none'}")
    return []


def doc_tests():
    sys.path.insert(0, str(ROOT / "engine/tools"))
    suite = unittest.defaultTestLoader.loadTestsFromNames(["test_docs", "test_index"])
    result = unittest.TextTestRunner(stream=open("/dev/null" if sys.platform != "win32" else "nul", "w")).run(suite)
    return [trace.strip().split("\n")[-1] for _, trace in result.failures + result.errors]


def plan(paths):
    """The commands CI runs for these paths, from its own selector."""
    sys.path.insert(0, str(ROOT / ".github/scripts"))
    import ci_scope
    scope = ci_scope.plan(paths, ci_scope.workspace())
    lines = []
    if scope["workspace"] or scope["packages"]:
        which = "--workspace" if scope["workspace"] else " ".join(f"-p {p}" for p in scope["packages"])
        lines.append(f"cargo check --locked {which} --all-targets")
    lines += [" ".join(c).replace("cargo nextest run", "cargo test").replace(" --all-targets --no-fail-fast", " --no-fail-fast")
              for c in ci_scope.commands(scope)]
    if scope["tools"]:
        lines.append('python3 -m unittest discover -s engine/tools -p "test_*.py"')
    if any(p.startswith(".github/scripts/") for p in paths or ()):
        lines.append("python3 -m unittest discover -s .github/scripts")
    if scope["web"]:
        lines.append("python3 engine/tools/build-web.py --warp --check")
    if scope["page"]:
        lines.append("node --test --test-concurrency=1 engine/tools/test_*.cjs")
    return lines


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--fix", action="store_true", help="repair the copies")
    ap.add_argument("--base", default="origin/main", help="what to compare with (default origin/main)")
    args = ap.parse_args()

    changed = changed_files(args.base)
    if changed is None:
        print(f"note: no {args.base} here (git fetch origin main); the plan below is the full one")
    problems = starter_copies(ROOT, set(changed or ()), args.fix) + shader_list(ROOT, args.fix)
    problems += doc_tests()
    if args.fix:
        changed = changed_files(args.base)  # the repairs count too

    behind = (git("rev-list", "--count", f"HEAD..{args.base}") or "0").strip()
    if behind != "0":
        print(f"note: {args.base} has {behind} commits you lack; CI tests the merge, so merge it before testing")
    commands = plan(changed) if changed != [] else []
    print(f"\nCI runs this for your {'changes' if changed is None else f'{len(changed)} changed files'}:")
    print("\n".join(f"  {c}" for c in commands) or "  nothing")
    print()
    for p in problems:
        print(f"PROBLEM: {p}")
    print("preflight: " + (f"{len(problems)} problem(s)" if problems else "ok"))
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
