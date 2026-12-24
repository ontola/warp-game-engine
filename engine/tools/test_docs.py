"""The docs an agent or a person navigates by: links work, guides are listed.

Run: python3 -m unittest discover -s engine/tools -p "test_docs.py"
Dated logs and history folders are evidence and may point at files that are gone.
"""
import pathlib
import re
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[2]
DOCS = ROOT / "engine/docs"
SKIP = {"vendor", "node_modules", "target", "build", "history", "log", ".git", "source"}


def pages():
    found = [ROOT / "README.md", ROOT / "AGENTS.md", ROOT / "INDEX.md", DOCS / "log/README.md"]
    for top in ("engine", "games", "lobbies", "website", "examples"):
        for path in (ROOT / top).rglob("*.md"):
            if not SKIP & set(path.relative_to(ROOT).parts[:-1]):
                found.append(path)
    return found


def prose(text):
    text = re.sub(r"^```.*?^```", "", text, flags=re.S | re.M)
    return re.sub(r"`[^`\n]*`", "", text)


def anchors(path):
    """The heading anchors GitHub gives a page."""
    seen, out = {}, set()
    for heading in re.findall(r"^#{1,6} (.*)$", re.sub(r"^```.*?^```", "", path.read_text(encoding="utf-8", errors="replace"), flags=re.S | re.M), re.M):
        heading = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", heading.strip()).lower()
        slug = re.sub(r"[^\w\- ]", "", heading).replace(" ", "-")
        n = seen.get(slug, 0)
        seen[slug] = n + 1
        out.add(f"{slug}-{n}" if n else slug)
    return out


class DocsTest(unittest.TestCase):
    def test_links_lead_somewhere(self):
        broken = []
        for page in pages():
            for link in re.findall(r"\]\(([^)\s]+)\)", prose(page.read_text(encoding="utf-8", errors="replace"))):
                if re.match(r"[a-z]+:", link) or link.startswith("/"):
                    continue
                file, _, anchor = link.partition("#")
                target = page.parent / file if file else page
                if not target.exists() or (anchor and target.suffix == ".md" and anchor not in anchors(target)):
                    broken.append(f"{page.relative_to(ROOT)}: {link}")
        if broken:
            self.fail(f"links that lead nowhere: {broken}")

    def test_every_guide_is_in_the_guide_index(self):
        index = (DOCS / "README.md").read_text(encoding="utf-8", errors="replace")
        missing = [p.name for p in sorted(DOCS.glob("*.md")) if p.name != "README.md" and f"]({p.name}" not in index]
        if missing:
            self.fail(f"engine/docs/README.md does not list {missing}: add a row that says when to read each")

    def test_the_page_every_session_reads_stays_short(self):
        size = (ROOT / "AGENTS.md").stat().st_size
        self.assertLess(size, 14_000, "AGENTS.md is read at the start of every session: move detail to a guide and link it")


if __name__ == "__main__":
    unittest.main()
