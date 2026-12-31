#!/usr/bin/env python3
"""Holds the pages of the Package Handbook to code that is compiled and tested:

    ./handbook-samples/check.py <the folder of the handbook's Markdown>

Each fence of a page says where it is from, in words that the site never shows:

    ```rust title="src/lib.rs" from="handbook-samples/src/menu.rs"

`from` is a file of this repository. The sample stands in it line by line; a line that is a comment and begins with `…`
stands for what was left out. A page that shows a whole file names it `whole="yes"` in each of its fences, and every
line of the file is on the page then. `run="…"` names what follows the page's steps as a test. `why="…"` says why a
sample can't be compared, such as what a command prints.

It holds the pages to the site's own rules as well (front matter, links, no HTML), and every name of an API in the
text to the sources of the packages.
"""

import os
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
LANGUAGES = {"rust", "toml", "html", "css", "js", "sh", "text", "yaml", "typescript", "ini", "json", "sql"}
RUNS = {"first-package", "starter"}
# The crates that the names of an API come from: these, in the versions of the samples' lock file.
CRATES = re.compile(r'^name = "((?:laravel-rust|otwdesign-laravel-|spatie-laravel-)[^"]*)"\nversion = "([^"]+)"$', re.MULTILINE)
FENCE = re.compile(r"^(```+)(\S*)(.*)$")
LEFT_OUT = re.compile(r"^\s*(//|#|\{#|<!--|--)\s*…")
problems: list[str] = []
# The pages of the text's other sections that the handbook links to. Only their headings count here.
elsewhere: dict[pathlib.Path, "Page"] = {}


def say(page: pathlib.Path, line: int, what: str) -> None:
    problems.append(f"{page}:{line}: {what}")


def dedent(lines: list[str]) -> list[str]:
    kept = [line for line in lines if line.strip()]
    margin = min((len(line) - len(line.lstrip()) for line in kept), default=0)
    return [line[margin:].rstrip() for line in lines]


def pieces(sample: list[str]) -> list[list[str]]:
    """The sample, cut where something was left out."""
    cut, now = [], []
    for line in sample:
        if LEFT_OUT.match(line):
            cut.append(now)
            now = []
        else:
            now.append(line)
    cut.append(now)

    return [trimmed for piece in cut if (trimmed := trim(piece))]


def trim(lines: list[str]) -> list[str]:
    while lines and not lines[0].strip():
        lines = lines[1:]
    while lines and not lines[-1].strip():
        lines = lines[:-1]
    return lines


def stands(piece: list[str], source: list[str], after: int) -> int | None:
    """The line of `source` behind `piece`, which has to stand there whole and further down than `after`."""
    wanted = dedent(piece)
    for start in range(after, len(source) - len(piece) + 1):
        there = source[start : start + len(piece)]
        if there[0].strip() == piece[0].strip() and dedent(there) == wanted:
            return start + len(piece)

    return None


def attributes(page: pathlib.Path, line: int, text: str) -> dict[str, str]:
    found = dict(re.findall(r'(\w+)="([^"]*)"', text))
    if re.sub(r'\w+="[^"]*"', "", text).strip():
        say(page, line, f"the fence has words that are no name=\"value\": {text.strip()}")
    return found


class Page:
    def __init__(self, path: pathlib.Path, folder: pathlib.Path):
        self.path, self.name = path, path.relative_to(folder)
        self.lines = path.read_text(encoding="utf-8").split("\n")
        self.fences: list[tuple[int, str, dict[str, str], list[str]]] = []
        self.prose: list[tuple[int, str]] = []
        self.front: dict[str, str] = {}
        self.read()

    def read(self) -> None:
        body = 0
        if self.lines[0] == "---" and "---" in self.lines[1:]:
            body = self.lines.index("---", 1) + 1
            for number, line in enumerate(self.lines[1 : body - 1], 2):
                key, _, value = line.partition(":")
                self.front[key] = value.strip().strip('"')
                if key not in ("title", "description", "order"):
                    say(self.name, number, f"`{key}` is no line of the front matter")
        for key in ("title", "description", "order"):
            if not self.front.get(key):
                say(self.name, 1, f"the front matter has no {key}")
        inside = None
        for number, line in enumerate(self.lines[body:], body + 1):
            fence = FENCE.match(line.strip())
            if inside is None and fence:
                inside = (number, fence[2], attributes(self.name, number, fence[3]), [], fence[1])
            elif inside is not None and line.strip() == inside[4]:
                self.fences.append((inside[0], inside[1], inside[2], dedent(inside[3])))
                inside = None
            elif inside is not None:
                inside[3].append(line)
            else:
                self.prose.append((number, line))
        if inside is not None:
            say(self.name, inside[0], "this fence is never closed")

    def anchors(self) -> set[str]:
        seen: dict[str, int] = {}
        found = set()
        for _, line in self.prose:
            if heading := re.match(r"^#{2,6} (.*)$", line):
                text = re.sub(r"[`*]", "", re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", heading[1]))
                name = re.sub(r"[^\w\- ]", "", text.strip().lower()).replace(" ", "-")
                count = seen.get(name, 0)
                seen[name] = count + 1
                found.add(f"{name}-{count}" if count else name)
        return found


def check_fences(page: Page) -> None:
    covered: dict[str, set[int]] = {}
    for number, language, said, sample in page.fences:
        if language not in LANGUAGES:
            say(page.name, number, f"`{language}` is none of the languages: {', '.join(sorted(LANGUAGES))}")
        if sum(key in said for key in ("from", "run", "why")) != 1:
            say(page.name, number, "a sample says one of from, run and why")
            continue
        if said.get("run", "starter") not in RUNS:
            say(page.name, number, f"nothing runs `{said['run']}`: {', '.join(sorted(RUNS))}")
        if "from" not in said:
            continue
        file = ROOT / said["from"]
        if not file.is_file():
            say(page.name, number, f"there is no file {said['from']}")
            continue
        source = [line.rstrip() for line in file.read_text(encoding="utf-8").split("\n")]
        at = 0
        for piece in pieces(sample):
            behind = stands(piece, source, at)
            if behind is None:
                say(page.name, number, f"{said['from']} has no such lines (after its line {at}): {piece[0].strip()} …")
                break
            if said.get("whole"):
                covered.setdefault(said["from"], set()).update(range(behind - len(piece), behind))
            at = behind
    for name, lines in covered.items():
        source = (ROOT / name).read_text(encoding="utf-8").split("\n")
        for number, line in enumerate(source):
            if line.strip() and number not in lines:
                say(page.name, 1, f"it shows {name} whole, and leaves out its line {number + 1}: {line.strip()}")
                break


def check_prose(page: Page, pages: dict[pathlib.Path, Page], known: set[str]) -> None:
    for number, line in page.prose:
        bare = re.sub(r"`[^`]*`", "", line)
        if re.match(r"^# ", line):
            say(page.name, number, "the title is the page's first heading: begin at ##")
        if re.search(r"<[A-Za-z/!]", bare):
            say(page.name, number, "HTML in the text")
        if re.search(r"!\[", bare):
            say(page.name, number, "a picture")
        if len(line) > 0 and "\t" in line:
            say(page.name, number, "a tab")
        for target in re.findall(r"\]\(([^)]+)\)", bare):
            if target.startswith(("https://", "/llms", "/search", "/news", "/packages", "/reference")):
                continue
            file, _, anchor = target.partition("#")
            there = page.path if not file else (page.path.parent / file).resolve()
            if there not in pages and there not in elsewhere and there.suffix == ".md" and there.is_file():
                said = len(problems)
                elsewhere[there] = Page(there, there.parent)
                # Its samples are written by its own section's rules, and another check holds them to those.
                del problems[said:]
            leads_to = pages.get(there) or elsewhere.get(there)
            if leads_to is None:
                say(page.name, number, f"the link {target} leads nowhere")
            elif anchor and anchor not in leads_to.anchors():
                say(page.name, number, f"the link {target} leads to no heading of that page")
        for code in re.findall(r"`([^`]+)`", line):
            # `Resource::find`, `begin_again(..)`, `ListQuery`: each word of a path has to be somewhere in the code.
            if re.fullmatch(r"[A-Za-z_]\w*(::[A-Za-z_]\w*)+(\(.*\))?!?|[a-z]\w*_\w+\(.*\)|[A-Z][a-z]+([A-Z][a-z]+)+", code):
                for word in re.findall(r"[A-Za-z_]\w*", code.split("(")[0]):
                    if known and word not in known:
                        say(page.name, number, f"`{code}`: no source has the name {word}")


def names() -> set[str]:
    """Every word of the sources that a page may speak of."""
    found: set[str] = set()
    folders = [ROOT / "src", ROOT / "site/src", ROOT / "tests", ROOT / "handbook-samples"]
    cargo = pathlib.Path(os.environ.get("CARGO_HOME") or pathlib.Path.home() / ".cargo")
    lock = (ROOT / "handbook-samples/Cargo.lock").read_text(encoding="utf-8")
    for name, version in CRATES.findall(lock):
        if there := list(cargo.glob(f"registry/src/*/{name}-{version}/src")):
            folders += there
        else:
            print(f"{name} {version} isn't here, so its names aren't known. `cargo fetch` in this folder gets it.", file=sys.stderr)
    for folder in folders:
        for file in folder.rglob("*.rs"):
            if "target" not in file.parts:
                found |= set(re.findall(r"[A-Za-z_]\w*", file.read_text(encoding="utf-8")))

    return found


def main() -> None:
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    folder = pathlib.Path(sys.argv[1]).resolve()
    pages = {path.resolve(): Page(path, folder) for path in sorted(folder.rglob("*.md"))}
    if not pages:
        sys.exit(f"{folder} has no Markdown")
    known = names()
    orders: dict[tuple[pathlib.Path, str], str] = {}
    for path, page in pages.items():
        if not (path.parent / "index.md").is_file():
            say(page.name, 1, "its folder has no index.md")
        if not re.fullmatch(r"([a-z0-9-]+/)*[a-z0-9-]+\.md", str(page.name)):
            say(page.name, 1, "a name has lowercase letters, digits and `-`")
        above = path.parent.parent if path.name == "index.md" else path.parent
        place = (above, page.front.get("order", ""))
        if place in orders:
            say(page.name, 1, f"it has the order of {orders[place]}")
        orders[place] = str(page.name)
        check_fences(page)
        check_prose(page, pages, known)
    if problems:
        sys.exit("\n".join(problems) + f"\n{len(problems)} problems")
    compared = sum("from" in said for page in pages.values() for _, _, said, _ in page.fences)
    print(f"{len(pages)} pages. {compared} samples stand in code that is compiled and tested.")


if __name__ == "__main__":
    main()
