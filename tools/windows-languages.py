"""End-to-end Windows native tests for multi-language highlighting, picking, commenting, and formatting."""
import ctypes as ct
import pathlib
import tempfile
import time
from windows_fixture import Window, user, wt


def save(w, path, expected):
    w.click(53, 17)
    w.click(76, 127)
    until = time.monotonic() + 5
    while time.monotonic() < until:
        try:
            if path.read_text(encoding="utf-8") == expected:
                return
        except (PermissionError, FileNotFoundError):
            pass
        time.sleep(0.05)
    raise AssertionError((path.name, path.read_text(encoding="utf-8"), expected))


def main():
    with tempfile.TemporaryDirectory(prefix="rscode-languages-") as td:
        root = pathlib.Path(td)
        ws = root / "ws"
        ws.mkdir()

        # 1. Plain Text -> Python via bottom-right Language Mode picker search box
        #    (click inside search box, type with mistake + Backspace, press Enter, then comment)
        txt = ws / "note.txt"
        txt.write_text('print("hello")\n', encoding="utf-8")
        with Window(root / "h1", ws, txt) as w:
            rect = wt.RECT()
            user.GetClientRect(w.hwnd, ct.byref(rect))
            w.click(w.width - 35, rect.bottom / w.scale - 17)
            time.sleep(0.2)
            # Clicking inside the search input box must keep the picker open and focused
            w.click(w.width / 2, 22)
            time.sleep(0.15)
            for ch in "pyz":
                w.key(ord(ch.upper()))
            w.key(0x08)  # Backspace
            for ch in "thon":
                w.key(ord(ch.upper()))
            time.sleep(0.15)
            w.key(0x0D)
            time.sleep(0.2)
            w.palette("editor.action.commentLine")
            save(w, txt, '# print("hello")\n')

        # 2. Auto-detected SQL file comments with '-- '
        sql = ws / "query.sql"
        sql.write_text("SELECT 1;\n", encoding="utf-8")
        with Window(root / "h2", ws, sql) as w:
            w.palette("editor.action.commentLine")
            save(w, sql, "-- SELECT 1;\n")

        # 3. JSONC Format Document preserves comments and formats indentation
        jsonc = ws / "settings.json"
        jsonc.write_text('{\n// keep\n"a":1,"b":[2,3,]}\n', encoding="utf-8")
        with Window(root / "h3", ws, jsonc) as w:
            w.palette("editor.action.formatDocument")
            time.sleep(0.3)
            save(
                w,
                jsonc,
                '{\n    // keep\n    "a": 1,\n    "b": [\n        2,\n        3,\n    ]\n}',
            )

        # 4. HTML Format Document formats nested tags and preserves void/inline tags
        html = ws / "index.html"
        html.write_text("<html><body><div><p>hi</p><br></div></body></html>", encoding="utf-8")
        with Window(root / "h4", ws, html) as w:
            w.palette("editor.action.formatDocument")
            time.sleep(0.3)
            save(
                w,
                html,
                "<html>\n    <body>\n        <div>\n            <p>hi</p>\n            <br>\n        </div>\n    </body>\n</html>",
            )

        # 5. CSS Format Document formats rules and properties
        css = ws / "styles.css"
        css.write_text("body{margin:0;color:red;}", encoding="utf-8")
        with Window(root / "h5", ws, css) as w:
            w.palette("editor.action.formatDocument")
            time.sleep(0.3)
            save(w, css, "body {\n    margin: 0;\n    color: red;\n}")

        # 6. Rust Format Document via rustfmt
        rs = ws / "lib.rs"
        rs.write_text("fn main(){let x=1+2;}\n", encoding="utf-8")
        with Window(root / "h6", ws, rs) as w:
            w.palette("editor.action.formatDocument")
            time.sleep(0.5)
            save(w, rs, "fn main() {\n    let x = 1 + 2;\n}\n")

    print("PASS: native multi-language picker, commenting, and formatting (Python, SQL, JSONC, HTML, CSS, Rust)")


if __name__ == "__main__":
    main()
