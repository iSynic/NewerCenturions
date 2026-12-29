"""Builds the scripting codes manual as a PDF.

The Markdown source (docs/scripting-codes.md) becomes typeset HTML, which headless Edge or Chrome prints
to PDF. A first pass finds the page of every chapter and code so the contents list can carry page
numbers; a second pass prints the final file. Needs Edge or Chrome and the pypdf package.

    python tools/build_scripting_manual.py [output.pdf]
"""
from __future__ import annotations

import html
import json
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / "docs" / "scripting-codes.md"
DEFAULT_OUTPUT = ROOT / "dist" / "New-Centurions-Scripting-Codes.pdf"
TITLE = "New Centurions"
SUBTITLE = "Scripting Codes"
TAGLINE = "A reference for scenario authors"
EDITION = "Describes the 1.3.2 release"
AUTHOR = "The New Centurions project"
KEYWORDS = "New Centurions, scenario, scripting, codes, manual"

BROWSERS = [
    r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
    r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
    r"C:\Program Files\Google\Chrome\Application\chrome.exe",
    r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
    "/usr/bin/microsoft-edge",
    "/usr/bin/google-chrome",
    "/usr/bin/chromium",
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
]

CODE_HEADING = re.compile(r"^### Code (-?\d+): (.*)$")
FIELD = re.compile(r"^\*\*(ID|Use|Options):\*\*\s*(.*)$")
ECODES = re.compile(r"^\*\*E-Codes:\*\*\s*(.*)$")
CALLOUT = re.compile(r"^\*\*(Note|Example|Caution):\*\*\s*(.*)$")
NUMBERED = re.compile(r"^(\d+)\)\s+(.*)$")
EXPLAIN = re.compile(r"^(\d+)\)\s+(?:and\s+(\d+)\)\s+)?(.*)$")


def curl(text: str) -> str:
    """Curly quotes for a stretch of prose."""
    text = re.sub(r'(^|[\s(\[])"', r"\1“", text)
    text = text.replace('"', "”")
    text = re.sub(r"(^|[\s(\[])'", r"\1‘", text)
    return text.replace("'", "’")


def straight(text: str) -> str:
    return text.replace("’", "'").replace("‘", "'").replace("“", '"').replace("”", '"')


def inline(text: str) -> str:
    """Escapes a line of text and applies bold, code spans, name tokens and curly quotes."""
    parts = re.split(r"(`[^`]+`)", text)
    out = []
    for part in parts:
        if part.startswith("`") and part.endswith("`") and len(part) > 1:
            out.append(f"<code>{html.escape(part[1:-1], quote=False)}</code>")
            continue
        part = curl(html.escape(part, quote=False))
        part = re.sub(r"\^(\d)", r"<code>^\1</code>", part)
        part = re.sub(r"\*\*(.+?)\*\*", r"<strong>\1</strong>", part)
        out.append(part)
    return "".join(out)


class Document:
    """The parsed manual: HTML body pieces and the entries of the contents list."""

    def __init__(self) -> None:
        self.body: list[str] = []
        self.entries: list[tuple[str, str, str, str]] = []  # kind, id, number, title
        self.chapters: list[tuple[str, str]] = []
        self.open_code = False
        self.open_chapter = False

    def close_code(self) -> None:
        if self.open_code:
            self.body.append("</section>")
            self.open_code = False

    def close_chapter(self) -> None:
        self.close_code()
        if self.open_chapter:
            self.body.append("</section>")
            self.open_chapter = False

    def chapter(self, title: str) -> None:
        self.close_chapter()
        index = len(self.chapters)
        self.chapters.append((f"ch{index}", title))
        self.entries.append(("chapter", f"ch{index}", "", title))
        self.body.append(f'<section class="chapter" style="page: ch{index}">')
        self.body.append(f'<h1 class="chapter-title">{inline(title)}</h1>')
        self.open_chapter = True

    def code(self, number: str, title: str) -> None:
        self.close_code()
        identifier = f"c{number}"
        self.entries.append(("code", identifier, number, title))
        self.body.append(f'<section class="code" id="{identifier}">')
        self.body.append(
            f'<h3 class="code-head"><span class="code-number">Code {number}</span>'
            f'<span class="code-title">{inline(title)}</span></h3>'
        )
        self.open_code = True

    def subhead(self, title: str) -> None:
        self.close_code()
        self.body.append(f'<h2 class="subhead">{inline(title)}</h2>')

    def add(self, piece: str) -> None:
        self.body.append(piece)


def render_block(document: Document, block: list[str]) -> None:
    """Renders one blank-line separated block of the Markdown source."""
    first = block[0]
    if first.startswith("# "):
        return
    if first.startswith("## "):
        document.chapter(first[3:].strip())
        return
    match = CODE_HEADING.match(first)
    if match:
        document.code(match.group(1), match.group(2).strip())
        return
    if first.startswith("### "):
        document.subhead(first[4:].strip())
        return
    match = FIELD.match(first)
    if match:
        text = " ".join([match.group(2), *[line.strip() for line in block[1:]]]).strip()
        document.add(
            f'<div class="field"><div class="label">{match.group(1)}</div>'
            f'<div class="value">{inline(text)}</div></div>'
        )
        return
    match = ECODES.match(first)
    if match:
        items: list[tuple[str, str]] = []
        remainder = match.group(1).strip()
        lines = block[1:]
        if NUMBERED.match(remainder):
            lines = [remainder, *lines]
            remainder = ""
        for line in lines:
            numbered = NUMBERED.match(line)
            if numbered:
                items.append((numbered.group(1), numbered.group(2)))
            elif items:
                items[-1] = (items[-1][0], items[-1][1] + " " + line.strip())
        if items:
            rows = "".join(
                f'<li><span class="en">{index}</span><span class="et">{inline(text)}</span></li>'
                for index, text in items
            )
            document.add(
                f'<div class="field"><div class="label">E-Codes</div>'
                f'<div class="value"><ol class="ecodes">{rows}</ol></div></div>'
            )
        else:
            document.add(
                f'<div class="field"><div class="label">E-Codes</div>'
                f'<div class="value">{inline(remainder)}</div></div>'
            )
        return
    match = CALLOUT.match(first)
    if match:
        kind = match.group(1)
        text = " ".join([match.group(2), *[line.strip() for line in block[1:]]]).strip()
        document.add(
            f'<aside class="callout {kind.lower()}"><span class="callout-label">{kind}</span>'
            f"<p>{inline(text)}</p></aside>"
        )
        return
    if all(line.startswith("- ") or line.startswith("  ") for line in block):
        items = []
        for line in block:
            if line.startswith("- "):
                items.append(line[2:].strip())
            else:
                items[-1] += " " + line.strip()
        document.add("<ul>" + "".join(f"<li>{inline(item)}</li>" for item in items) + "</ul>")
        return
    if re.match(r"^\d+\.\s", first):
        items = []
        for line in block:
            numbered = re.match(r"^\d+\.\s+(.*)$", line)
            if numbered:
                items.append(numbered.group(1))
            else:
                items[-1] += " " + line.strip()
        document.add("<ol>" + "".join(f"<li>{inline(item)}</li>" for item in items) + "</ol>")
        return
    explain = EXPLAIN.match(first)
    if explain:
        label = explain.group(1) if not explain.group(2) else f"{explain.group(1)}, {explain.group(2)}"
        text = " ".join([explain.group(3), *[line.strip() for line in block[1:]]])
        document.add(
            f'<p class="explain"><span class="en">{label}</span>'
            f'<span class="et">{inline(text)}</span></p>'
        )
        return
    # A paragraph that opens with prose and goes on into a list.
    paragraph: list[str] = []
    rest = list(block)
    while rest and not rest[0].startswith("- "):
        paragraph.append(rest.pop(0).strip())
    document.add(f"<p>{inline(' '.join(paragraph))}</p>")
    if rest:
        render_block(document, rest)


def parse(markdown: str) -> Document:
    document = Document()
    block: list[str] = []
    for line in markdown.splitlines() + [""]:
        if line.strip():
            block.append(line.rstrip())
        elif block:
            render_block(document, block)
            block = []
    document.close_chapter()
    return document


STYLE = """
@page { size: Letter; margin: 0.95in 0.9in 1in 0.9in;
  @bottom-center { content: counter(page); font: 9pt "Palatino Linotype", Georgia, serif; color: #44505c; }
  @bottom-left { content: "%(title)s: %(subtitle)s"; font: italic 8.5pt "Palatino Linotype", Georgia, serif; color: #6b7480; }
}
@page cover { margin: 0; @bottom-center { content: none; } @bottom-left { content: none; } }
@page toc { @top-left { content: "Contents"; font: small-caps 9pt "Palatino Linotype", Georgia, serif; color: #6b7480; } }
%(chapter_pages)s
* { box-sizing: border-box; }
html { -webkit-print-color-adjust: exact; print-color-adjust: exact; }
body { margin: 0; font-family: "Palatino Linotype", "Book Antiqua", Palatino, Georgia, serif;
  font-size: 10.5pt; line-height: 1.42; color: #15191e; }
code { font-family: Consolas, "Courier New", monospace; font-size: 9.5pt; background: #eef0f2; padding: 0 2px; }
p { margin: 0 0 7pt; orphans: 3; widows: 3; }

.cover { page: cover; height: 11in; width: 8.5in; padding: 0.7in; position: relative; break-after: page;
  background: #f3efe6; }
.cover .window { border: 2px solid #15191e; background: #fff; height: 9.55in; position: relative;
  box-shadow: 6px 6px 0 #15191e; }
.cover .titlebar { height: 26px; border-bottom: 2px solid #15191e; position: relative;
  background: repeating-linear-gradient(#fff 0 2px, #15191e 2px 3px); }
.cover .titlebar .name { position: absolute; left: 50%%; top: 3px; transform: translateX(-50%%); background: #fff;
  padding: 0 14px; font: bold 10pt "Palatino Linotype", Georgia, serif; }
.cover .titlebar .box { position: absolute; top: 5px; width: 14px; height: 14px; border: 2px solid #15191e; background: #fff; }
.cover .titlebar .box.l { left: 8px; } .cover .titlebar .box.r { right: 8px; }
.cover .inner { padding: 1.3in 0.9in 0 0.9in; text-align: center; }
.cover .rule { height: 6px; border-top: 3px solid #15191e; border-bottom: 1px solid #15191e; margin: 22px auto; width: 70%%; }
.cover h1 { font: bold 44pt "Palatino Linotype", Georgia, serif; letter-spacing: 1px; margin: 0; }
.cover h2 { font: italic 28pt "Palatino Linotype", Georgia, serif; margin: 6px 0 0; color: #223244; }
.cover .tag { font: small-caps 13pt "Palatino Linotype", Georgia, serif; letter-spacing: 2px; color: #6b4a1a; margin-top: 30px; }
.cover .edition { position: absolute; bottom: 0.5in; left: 0; right: 0; text-align: center; font-size: 10pt; color: #44505c; }

.toc { page: toc; break-after: page; }
.toc h1 { font: bold 24pt "Palatino Linotype", Georgia, serif; margin: 0 0 14pt; padding-bottom: 6pt; border-bottom: 3px double #15191e; }
.toc .row { display: flex; align-items: baseline; font-size: 10pt; line-height: 1.5; text-decoration: none; color: inherit; }
.toc .row .dots { flex: 1; border-bottom: 1px dotted #8a929a; margin: 0 4px; position: relative; top: -3px; }
.toc .row .page { min-width: 1.6em; text-align: right; }
.toc .chapter-row { font-weight: bold; margin-top: 9pt; font-size: 10.5pt; }
.toc .code-row { padding-left: 1.1em; }
.toc .code-row .n { display: inline-block; min-width: 3.1em; color: #6b4a1a; font-variant-numeric: tabular-nums; }

.chapter { break-before: page; }
.chapter-title { font: bold 26pt "Palatino Linotype", Georgia, serif; margin: 0 0 14pt; padding-bottom: 7pt;
  border-bottom: 3px double #15191e; break-after: avoid; }
.subhead { font: bold 15pt "Palatino Linotype", Georgia, serif; margin: 16pt 0 6pt; color: #223244; break-after: avoid; }
ul, ol { margin: 0 0 8pt 0; padding-left: 1.4em; }
li { margin-bottom: 3pt; }

.code { margin: 0 0 18pt; }
.code-head { display: flex; align-items: stretch; margin: 20pt 0 8pt; break-after: avoid; font-weight: normal; }
.code-number { background: #223244; color: #fff; font: bold 11pt "Palatino Linotype", Georgia, serif; letter-spacing: 1px;
  text-transform: uppercase; padding: 5pt 11pt; white-space: nowrap; border: 2px solid #15191e; border-right: none; }
.code-title { flex: 1; font: bold 15pt "Palatino Linotype", Georgia, serif; padding: 3pt 11pt;
  border: 2px solid #15191e; background: #f3efe6; }
.field { display: flex; gap: 10pt; margin: 0 0 5pt; orphans: 2; widows: 2; }
.field .label { flex: 0 0 62pt; font: small-caps bold 10pt "Palatino Linotype", Georgia, serif; letter-spacing: 0.5px;
  color: #6b4a1a; text-align: right; padding-top: 1pt; }
.field .value { flex: 1; }
.ecodes { list-style: none; margin: 0; padding: 0; }
.ecodes li { display: flex; gap: 8pt; margin: 0 0 2pt; }
.en { flex: 0 0 1.3em; font-weight: bold; color: #223244; font-variant-numeric: tabular-nums; }
.explain { display: flex; gap: 8pt; margin: 0 0 6pt 72pt; }
.explain .en { flex: 0 0 2.2em; }
.callout { margin: 6pt 0 8pt 72pt; padding: 6pt 10pt 1pt 10pt; border-left: 4px solid #223244; background: #f1f3f6; break-inside: avoid; }
.callout p { margin: 0 0 5pt; }
.callout-label { display: block; font: small-caps bold 9.5pt "Palatino Linotype", Georgia, serif; letter-spacing: 1px; color: #223244; }
.callout.example { border-left-color: #6b4a1a; background: #f6f1e7; }
.callout.example .callout-label { color: #6b4a1a; }
.callout.caution { border-left-color: #8a1c1c; background: #fbeeee; }
.callout.caution .callout-label { color: #8a1c1c; }
"""


def build_html(document: Document, pages: dict[str, int] | None) -> str:
    chapter_pages = "\n".join(
        f'@page {identifier} {{ @top-left {{ content: "{title}"; font: small-caps 9pt "Palatino Linotype", Georgia, serif; '
        f"color: #6b7480; }} }}"
        for identifier, title in document.chapters
    )
    style = STYLE % {"title": TITLE, "subtitle": SUBTITLE, "chapter_pages": chapter_pages}
    rows = []
    for kind, identifier, number, title in document.entries:
        page = pages.get(identifier, 0) if pages else 0
        target = f"#{identifier}" if kind == "code" else ""
        label = f'<span class="n">{html.escape(number)}</span>' if kind == "code" else ""
        css = "chapter-row" if kind == "chapter" else "code-row"
        rows.append(
            f'<a class="row {css}" href="{target or "#"}">{label}<span>{inline(title)}</span>'
            f'<span class="dots"></span><span class="page">{page if page else ""}</span></a>'
        )
    cover = f"""<div class="cover"><div class="window">
<div class="titlebar"><span class="box l"></span><span class="name">{TITLE} {SUBTITLE}</span><span class="box r"></span></div>
<div class="inner"><h1>{TITLE}</h1><div class="rule"></div><h2>{SUBTITLE}</h2>
<div class="tag">{TAGLINE}</div></div>
<div class="edition">{EDITION}</div></div></div>"""
    toc = '<div class="toc"><h1>Contents</h1>' + "".join(rows) + "</div>"
    return (
        f'<!doctype html><html lang="en"><head><meta charset="utf-8"><title>{TITLE} {SUBTITLE}</title>'
        f"<style>{style}</style></head><body>{cover}{toc}{''.join(document.body)}</body></html>"
    )


def find_browser() -> str:
    for candidate in BROWSERS:
        if Path(candidate).exists():
            return candidate
    for name in ("msedge", "google-chrome", "chromium", "chrome"):
        found = shutil.which(name)
        if found:
            return found
    raise SystemExit("Edge or Chrome is needed to print the PDF")


def print_pdf(browser: str, source: Path, output: Path) -> None:
    command = [
        browser,
        "--headless=new",
        "--disable-gpu",
        "--no-pdf-header-footer",
        "--generate-pdf-document-outline",
        "--run-all-compositor-stages-before-draw",
        f"--print-to-pdf={output}",
        source.resolve().as_uri(),
    ]
    subprocess.run(command, check=True, capture_output=True, timeout=300)
    if not output.exists() or output.stat().st_size == 0:
        raise SystemExit("The browser did not write a PDF")


def find_pdfcraft() -> str | None:
    found = shutil.which("pdfcraft-cli")
    if found:
        return found
    for candidate in (r"C:\Program Files\PdfCraft\pdfcraft-cli.exe", "/usr/bin/pdfcraft-cli", "/usr/local/bin/pdfcraft-cli"):
        if Path(candidate).exists():
            return candidate
    return None


def clean_outline(nodes: list[dict]) -> list[dict]:
    """The browser's outline reads "CODE 31Title"; this gives "Code 31: Title" and a single cover entry."""
    cleaned = []
    for node in nodes:
        title = node["title"].strip()
        match = re.match(r"^CODE (-?\d+)(.*)$", title, re.IGNORECASE)
        if match:
            title = f"Code {match.group(1)}: {match.group(2).strip()}"
        node = dict(node, title=title)
        if "children" in node:
            node["children"] = clean_outline(node["children"])
        cleaned.append(node)
    return cleaned


def polish(pdfcraft: str, source: Path, output: Path) -> None:
    """Tidies the bookmarks and sets the document information with PdfCraft."""
    with tempfile.TemporaryDirectory() as folder:
        work = Path(folder)
        shutil.copy(source, work / "in.pdf")
        (work / "export.json").write_text(
            json.dumps(
                [
                    {"tool": "doc_open", "args": {"path": "in.pdf"}},
                    {"tool": "bookmark_export", "args": {"doc": 1, "out": "bookmarks.json"}},
                ]
            ),
            encoding="utf-8",
        )
        run = [pdfcraft, "run", "--script", "export.json", "--root", str(work)]
        subprocess.run(run, check=True, capture_output=True, timeout=120, cwd=work)
        tree = json.loads((work / "bookmarks.json").read_text(encoding="utf-8"))["bookmarks"]
        tree[0] = dict(tree[0], title="Cover")
        tree[0].pop("children", None)
        (work / "clean.json").write_text(json.dumps({"bookmarks": clean_outline(tree)}), encoding="utf-8")
        steps = [{"tool": "doc_open", "args": {"path": "in.pdf"}}]
        steps += [{"tool": "bookmark_delete", "args": {"doc": 1, "path": [1]}} for _ in tree]
        steps.append({"tool": "bookmark_import", "args": {"doc": 1, "file": "clean.json"}})
        for key, value in (
            ("Title", f"{TITLE} {SUBTITLE}"),
            ("Author", AUTHOR),
            ("Subject", f"{TAGLINE}. {EDITION}."),
            ("Keywords", KEYWORDS),
            ("Creator", "tools/build_scripting_manual.py"),
        ):
            steps.append({"tool": "doc_set_info", "args": {"doc": 1, "key": key, "value": value}})
        steps.append({"tool": "doc_save", "args": {"doc": 1, "path": "out.pdf", "full": True}})
        (work / "polish.json").write_text(json.dumps(steps), encoding="utf-8")
        run = [pdfcraft, "run", "--script", "polish.json", "--root", str(work)]
        subprocess.run(run, check=True, capture_output=True, timeout=120, cwd=work)
        shutil.copy(work / "out.pdf", output)


def page_numbers(pdf: Path, document: Document) -> dict[str, int]:
    """The page of each contents entry, read from the PDF's own heading outline."""
    from pypdf import PdfReader

    reader = PdfReader(str(pdf))
    titles: dict[str, int] = {}

    def walk(items) -> None:
        for item in items:
            if isinstance(item, list):
                walk(item)
            else:
                titles.setdefault(straight(item.title.strip()).lower(), reader.get_destination_page_number(item) + 1)

    walk(reader.outline)
    found: dict[str, int] = {}
    for kind, identifier, number, title in document.entries:
        key = title if kind == "chapter" else f"Code {number}{title}"
        if key.lower() not in titles:
            raise SystemExit(f"No outline entry for {key!r}")
        found[identifier] = titles[key.lower()]
    return found


def main() -> None:
    output = Path(sys.argv[1]) if len(sys.argv) > 1 else DEFAULT_OUTPUT
    output.parent.mkdir(parents=True, exist_ok=True)
    document = parse(SOURCE.read_text(encoding="utf-8"))
    browser = find_browser()
    with tempfile.TemporaryDirectory() as folder:
        work = Path(folder)
        draft = work / "manual.html"
        draft.write_text(build_html(document, None), encoding="utf-8")
        first = work / "pass1.pdf"
        print_pdf(browser, draft, first)
        pages = page_numbers(first, document)
        draft.write_text(build_html(document, pages), encoding="utf-8")
        printed = work / "printed.pdf"
        print_pdf(browser, draft, printed)
        # The contents list is the same length in both passes, so its numbers still hold.
        check = page_numbers(printed, document)
        if check != pages:
            draft.write_text(build_html(document, check), encoding="utf-8")
            print_pdf(browser, draft, printed)
        pdfcraft = find_pdfcraft()
        if pdfcraft:
            polish(pdfcraft, printed, output)
        else:
            shutil.copy(printed, output)
            print("PdfCraft not found: bookmarks keep the browser's titles")
    print(f"{output}  ({output.stat().st_size // 1024} KB, {len(document.entries)} contents entries)")


if __name__ == "__main__":
    main()
