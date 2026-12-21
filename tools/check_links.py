"""Fail if any relative Markdown link in the repository points to a missing file."""
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
LINK = re.compile(r"\[[^\]]*\]\(([^)\s]+)\)")
broken = []
for md in ROOT.rglob("*.md"):
    if {".git", "node_modules", "target", ".superpowers"} & set(md.parts):
        continue
    for target in LINK.findall(md.read_text(encoding="utf-8")):
        if re.match(r"^[a-z][a-z0-9+.-]*:", target) or target.startswith("#"):
            continue  # external URL, custom scheme or in-page anchor
        path = (md.parent / target.split("#")[0]).resolve()
        if not path.exists():
            broken.append(f"{md.relative_to(ROOT)} -> {target}")
print("\n".join(broken) or "All relative links resolve.")
sys.exit(1 if broken else 0)
