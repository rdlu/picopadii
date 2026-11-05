#!/usr/bin/env python3
"""Check the links of the built docs site (`mise run docs:check`).

    docs-check.py [PUBLIC]

PUBLIC is the output of `hugo --gc --minify` (default: site/public). The
build itself fails on a Markdown link to a .md file that goes to no page
(site/layouts/_markup/render-link.html, refLinksErrorLevel). This script
checks the rest, in every HTML file:

- an internal link (`href`, `src`) goes to a file of the site;
- its fragment (`#...`) is an `id` in the target page;
- a link to a file of this repository on the forge
  (`<repo>/blob/main/<path>`, `<repo>/tree/main/<path>`) names a file or
  a directory that exists.

Other external links are not checked: the check needs no network.
"""

import sys
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parent.parent
REPO = "https://github.com/rdlu/picopadii"


class Page(HTMLParser):
    """The ids and the links of one HTML file."""

    def __init__(self) -> None:
        super().__init__(convert_charrefs=True)
        self.ids: set[str] = set()
        self.links: list[str] = []

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        a = dict(attrs)
        for key in ("id", "name") if tag == "a" else ("id",):
            if a.get(key):
                self.ids.add(a[key])
        for key in ("href", "src"):
            value = a.get(key)
            if value is None:
                continue
            # A <link> to a font or a script preload is a file; a canonical
            # or an alternate link names the site's own URL.
            if tag == "link" and a.get("rel") in ("canonical", "alternate"):
                continue
            self.links.append(value)


def target_file(public: Path, page: Path, path: str) -> Path | None:
    """The file in PUBLIC that a site path names, or None."""
    path = unquote(path)
    base = public if path.startswith("/") else page.parent
    candidate = (base / path.lstrip("/")).resolve()
    if candidate.is_dir():
        candidate = candidate / "index.html"
    if candidate.is_file():
        return candidate
    if not candidate.suffix and (candidate / "index.html").is_file():
        return candidate / "index.html"
    return None


def main() -> int:
    public = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "site" / "public").resolve()
    if not public.is_dir():
        print(f"docs-check: {public} does not exist; run hugo first", file=sys.stderr)
        return 2

    pages: dict[Path, Page] = {}
    for html in sorted(public.rglob("*.html")):
        parser = Page()
        parser.feed(html.read_text(encoding="utf-8"))
        pages[html.resolve()] = parser

    errors: list[str] = []
    checked = 0
    for html, parser in pages.items():
        where = html.relative_to(public)
        for link in parser.links:
            parts = urlsplit(link)
            if parts.scheme in ("mailto", "javascript", "data"):
                continue
            if parts.scheme or parts.netloc:
                for kind in ("/blob/main/", "/tree/main/"):
                    prefix = REPO + kind
                    if link.startswith(prefix):
                        checked += 1
                        rel = unquote(urlsplit(link[len(prefix) :]).path)
                        if not (ROOT / rel).exists():
                            errors.append(f"{where}: {link}: no file {rel} in the repository")
                continue
            checked += 1
            if parts.path:
                target = target_file(public, html, parts.path)
                if target is None:
                    errors.append(f"{where}: {link}: no such file on the site")
                    continue
            else:
                target = html
            if parts.fragment and target.suffix == ".html":
                fragment = unquote(parts.fragment)
                if fragment not in pages[target].ids:
                    errors.append(f"{where}: {link}: no anchor #{fragment} in {target.relative_to(public)}")

    for error in errors:
        print(error)
    print(f"docs-check: {len(pages)} pages, {checked} links checked, {len(errors)} broken")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
