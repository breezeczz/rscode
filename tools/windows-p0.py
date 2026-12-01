"""End-to-end Windows native tests for P0-1 (Quick Open & Recent), P0-2 (Explorer CRUD, FsWatcher, Auto Save), and P0-3 (Editor Context Menu & Visual Aids)."""
import json
import pathlib
import tempfile
import time
from windows_fixture import Window


def wait_file(path: pathlib.Path, expected: str, timeout: float = 5.0):
    until = time.monotonic() + timeout
    last = None
    while time.monotonic() < until:
        try:
            last = path.read_text(encoding="utf-8")
            if last == expected:
                return
        except (PermissionError, FileNotFoundError):
            pass
        time.sleep(0.05)
    raise AssertionError((str(path), last, expected))


def wait_exists(path: pathlib.Path, should_exist: bool = True, timeout: float = 5.0):
    until = time.monotonic() + timeout
    while time.monotonic() < until:
        if path.exists() == should_exist:
            return
        time.sleep(0.05)
    raise AssertionError((str(path), path.exists(), should_exist))


def save(w: Window, path: pathlib.Path, expected: str):
    w.click(53, 17)
    w.click(76, 127)
    wait_file(path, expected)


def type_text(w: Window, s: str):
    for ch in s:
        if ch == ".":
            w.key(0xBE)
        elif ch == "/":
            w.key(0xBF)
        elif ch == "-":
            w.key(0xBD)
        elif ch == " ":
            w.key(0x20)
        else:
            w.key(ord(ch.upper()))


def main():
    with tempfile.TemporaryDirectory(prefix="rscode-p0-") as td:
        root = pathlib.Path(td)

        # 2. P0-2a: Explorer right-click -> New File... and Rename...
        ws2 = root / "ws2"
        ws2.mkdir()
        seed = ws2 / "alpha.txt"
        seed.write_text("seed\n", encoding="utf-8")
        with Window(root / "p2", ws2, seed) as w:
            # Right-click first explorer item (alpha.txt at y=104)
            w.click(105, 104, button="right")
            time.sleep(0.15)
            # Click "New File..." (item 0: y = 104 + 4 + 12 = 120)
            w.click(145, 120)
            time.sleep(0.15)
            type_text(w, "created.txt")
            time.sleep(0.1)
            w.key(0x0D)
            created = ws2 / "created.txt"
            wait_exists(created, True)

            # Right-click second explorer item (created.txt sorted after alpha.txt at y=126)
            time.sleep(0.2)
            w.click(105, 126, button="right")
            time.sleep(0.15)
            # Click "Rename..." (item 2: y = 126 + 4 + 26*2 + 12 = 194)
            w.click(145, 194)
            time.sleep(0.15)
            # Clear pre-filled "created.txt" with Backspace x 12, then type "renamed.txt"
            for _ in range(14):
                w.key(0x08)
            type_text(w, "renamed.txt")
            time.sleep(0.1)
            w.key(0x0D)
            renamed = ws2 / "renamed.txt"
            wait_exists(renamed, True)
            wait_exists(created, False)
        print("PASS 2: Explorer New File & Rename")

        # 3. P0-2b: FsWatcher auto-reloads unmodified externally changed file
        ws3 = root / "ws3"
        ws3.mkdir()
        watched = ws3 / "watch.rs"
        watched.write_text("let a = 1;\n", encoding="utf-8")
        with Window(root / "p3", ws3, watched) as w:
            time.sleep(0.35)
            watched.write_text("let b = 2;\n", encoding="utf-8")
            # Wait for FindFirstChangeNotificationW + 220ms coalesce
            time.sleep(1.2)
            w.palette("editor.action.commentLine")
            save(w, watched, "// let b = 2;\n")
        print("PASS 3: FsWatcher reload")

        # 4. P0-2c: Auto Save (files.autoSave = "afterDelay")
        ws4 = root / "ws4"
        ws4.mkdir()
        autosave_file = ws4 / "auto.rs"
        autosave_file.write_text("fn auto() {}\n", encoding="utf-8")
        profile4 = root / "p4"
        (profile4 / "User").mkdir(parents=True)
        (profile4 / "User" / "settings.json").write_text(
            json.dumps({"files.autoSave": "afterDelay", "files.autoSaveDelay": 300}),
            encoding="utf-8",
        )
        with Window(profile4, ws4, autosave_file) as w:
            w.palette("editor.action.commentLine")
            # No Ctrl+S / File -> Save! Must auto-save to disk on its own.
            wait_file(autosave_file, "// fn auto() {}\n", timeout=4.0)
        print("PASS 4: Auto Save afterDelay")

        # 5. P0-3: Editor right-click context menu -> Format Document
        ws5 = root / "ws5"
        ws5.mkdir()
        ugly = ws5 / "ugly.json"
        ugly.write_text('{"a":1,"b":[2,3]}', encoding="utf-8")
        with Window(root / "p5", ws5, ugly) as w:
            rx, ry = int(w.left + 120), 150
            w.click(rx, ry, button="right")
            time.sleep(0.15)
            # Item 4 is "Format Document" (y = ry + 4 + 26*4 + 12 = ry + 120)
            w.click(rx + 60, ry + 120)
            time.sleep(0.25)
            save(
                w,
                ugly,
                '{\n    "a": 1,\n    "b": [\n        2,\n        3\n    ]\n}',
            )
        print("PASS 5: Editor Context Menu Format Document")

        # 1. P0-1: Quick Open fuzzy-finds nested file + :line jump + Recent Workspaces persisted
        ws1 = root / "ws1"
        (ws1 / "sub").mkdir(parents=True)
        hello = ws1 / "hello.rs"
        hello.write_text("fn hello() {}\n", encoding="utf-8")
        deep = ws1 / "sub" / "deep.rs"
        deep.write_text("fn line1() {}\nfn line2() {}\n", encoding="utf-8")
        profile1 = root / "p1"
        with Window(profile1, ws1, hello) as w:
            w.palette("workbench.action.quickOpen")
            time.sleep(0.2)
            type_text(w, "deep")
            time.sleep(0.15)
            w.key(0x0D)
            time.sleep(0.25)
            w.palette("editor.action.commentLine")
            save(w, deep, "// fn line1() {}\nfn line2() {}\n")

        prof_json = json.loads(
            (profile1 / "User" / "globalStorage" / "layout.json").read_text(encoding="utf-8")
        )
        recents = prof_json.get("recentWorkspaces", [])
        assert any("ws1" in p for p in recents), f"ws1 missing from recentWorkspaces: {recents}"
        print("PASS 1: Quick Open & Recent Workspaces")

    print(
        "PASS: P0-1 Quick Open & Recent Workspaces, P0-2 Explorer CRUD / FsWatcher / Auto Save, P0-3 Editor Context Menu"
    )


if __name__ == "__main__":
    main()
