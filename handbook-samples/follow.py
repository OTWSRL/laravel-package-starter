#!/usr/bin/env python3
"""Does what a page of the handbook says, step by step, in an empty folder, and opens the site it ends with:

    ./handbook-samples/follow.py <the folder of the handbook's Markdown> first-package | starter

It takes this repository's last commit for the one the page clones, and the admin from beside it.
"""

import http.cookiejar
import os
import pathlib
import re
import secrets
import signal
import subprocess
import sys
import tempfile
import time
import urllib.parse
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
PAGES = {"first-package": "getting-started/your-first-package.md", "starter": "getting-started/the-starter-package.md"}
LISTS = {"first-package": "links", "starter": "recipes"}
ADDRESS = "https://github.com/OTWSRL/laravel-package-starter"
FENCE = re.compile(r"^( *)```(\S+)(.*)$")


def fences(page: pathlib.Path):
    inside = None
    for line in page.read_text(encoding="utf-8").split("\n"):
        if inside is None and (fence := FENCE.match(line)):
            inside = (len(fence[1]), fence[2], dict(re.findall(r'(\w+)="([^"]*)"', fence[3])), [])
        elif inside is not None and line.strip() == "```":
            yield inside[1], inside[2], "\n".join(inside[3])
            inside = None
        elif inside is not None:
            inside[3].append(line[inside[0] :])


def write(place: pathlib.Path, said: dict[str, str], text: str, begun: set[pathlib.Path]) -> None:
    file = place / said["title"]
    if below := said.get("below"):
        lines = file.read_text(encoding="utf-8").split("\n")
        at = [number for number, line in enumerate(lines) if line.strip() == below]
        assert len(at) == 1, f"{file} has {len(at)} lines `{below}`"
        margin = lines[at[0]][: len(lines[at[0]]) - len(lines[at[0]].lstrip())]
        lines.insert(at[0] + 1, margin + text)
        file.write_text("\n".join(lines), encoding="utf-8")
        return
    file.parent.mkdir(parents=True, exist_ok=True)
    before = file.read_text(encoding="utf-8") + "\n" if file in begun else ""
    file.write_text(before + text + "\n", encoding="utf-8")
    begun.add(file)


def opens(address: str, password: str, name: str) -> None:
    """Signs in as the page says, and looks for the list in the menu and at its address."""
    jar = http.cookiejar.CookieJar()
    browser = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(jar))
    for _ in range(240):
        try:
            browser.open(f"{address}/login").read()
            break
        except OSError:
            time.sleep(0.5)
    token = next(cookie.value for cookie in jar if cookie.name == "XSRF-TOKEN")
    form = urllib.parse.urlencode({"email": "editor@example.test", "password": password}).encode()
    browser.open(urllib.request.Request(f"{address}/login", form, {"X-XSRF-TOKEN": urllib.parse.unquote(token or "")}))
    page = browser.open(f"{address}/{name}").read().decode()
    assert f"/admin/{name}/new" in page or f'"slug":"{name}"' in page, f"{address}/{name} is no list"
    print(f"\n== {address}/{name} is there for the editor")


def main() -> None:
    if len(sys.argv) != 3 or sys.argv[2] not in PAGES:
        sys.exit(__doc__)
    page, name = pathlib.Path(sys.argv[1]) / PAGES[sys.argv[2]], sys.argv[2]
    password = secrets.token_urlsafe(16)
    with tempfile.TemporaryDirectory() as folder:
        place = pathlib.Path(folder).resolve()
        (place / "laravel-admin-rust").symlink_to(ROOT.parent / "laravel-admin-rust")
        environment = os.environ | {
            "GIT_CONFIG_COUNT": "1",
            "GIT_CONFIG_KEY_0": f"url.file://{urllib.parse.quote(str(ROOT))}.insteadOf",
            "GIT_CONFIG_VALUE_0": ADDRESS,
        }
        begun: set[pathlib.Path] = set()
        at = place
        for language, said, text in fences(page):
            if language != "sh":
                if said.get("whole") or said.get("run") == name:
                    write(place, said, text, begun)
                continue
            if said.get("run") != name:
                continue
            serves = "./tools/serve.sh" in text
            # Nobody is here to type, so what `read` would take is handed to it.
            script = text.replace("./tools/serve.sh", "exec ./tools/serve.sh")
            print(f"\n== {text}", flush=True)
            shell = subprocess.Popen(
                ["bash", "-ec", f"{script}\npwd > '{place}/at'"],
                cwd=at, env=environment, stdin=subprocess.PIPE, stdout=subprocess.PIPE if serves else None, text=True,
                start_new_session=True,
            )
            if not serves:
                shell.communicate()
                assert shell.returncode == 0, f"exit {shell.returncode}"
                at = pathlib.Path((place / "at").read_text().strip())
                continue
            try:
                shell.stdin.write(f"{password}\n")
                shell.stdin.close()
                address = None
                for line in shell.stdout:
                    print(line, end="")
                    if re.fullmatch(r"http://127\.0\.0\.1:\d+/admin\n", line):
                        address = line.strip()
                        break
                assert address, "the script printed no address"
                opens(address, password, LISTS[name])
            finally:
                os.killpg(shell.pid, signal.SIGTERM)
                shell.wait()


if __name__ == "__main__":
    main()
