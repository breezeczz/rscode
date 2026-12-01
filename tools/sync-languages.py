"""Extract all built-in language definitions, configs, and TextMate grammars from pinned VS Code."""
import json
import pathlib
import plistlib
import re
import sys
import tempfile
import zlib

COMMIT = "661626d0e72f97806550790a98fb87116c9db825"
EXCLUDED = {"prompt", "instructions", "chatagent", "skill"}


def clean_jsonc(s: str):
    out, i, n = [], 0, len(s)
    while i < n:
        c = s[i]
        if c == '"':
            j = i + 1
            while j < n:
                if s[j] == "\\":
                    j += 2
                elif s[j] == '"':
                    j += 1
                    break
                else:
                    j += 1
            out.append(s[i:j])
            i = j
        elif s[i : i + 2] == "//":
            j = s.find("\n", i)
            i = n if j < 0 else j
        elif s[i : i + 2] == "/*":
            j = s.find("*/", i + 2)
            i = n if j < 0 else j + 2
        else:
            out.append(c)
            i += 1
    cleaned = re.sub(r",(\s*[}\]])", r"\1", "".join(out))
    return json.loads(cleaned)


def main():
    root = pathlib.Path(
        sys.argv[1]
        if len(sys.argv) > 1
        else pathlib.Path(tempfile.gettempdir()) / "rscode-reference-tools" / COMMIT
    )
    ext_root = root / "extensions"
    if not ext_root.is_dir():
        raise SystemExit(f"Missing VS Code extensions directory: {ext_root}")

    langs = {}
    grammars_by_scope = {}
    lang_primary_scope = {}

    for d in sorted(ext_root.iterdir()):
        pkg_p = d / "package.json"
        if not pkg_p.is_file():
            continue
        pkg = json.loads(pkg_p.read_text(encoding="utf8"))
        c = pkg.get("contributes", {})
        for l in c.get("languages", []):
            lid = l["id"]
            if lid in EXCLUDED:
                continue
            cur = langs.setdefault(
                lid,
                {
                    "id": lid,
                    "aliases": [],
                    "extensions": [],
                    "filenames": [],
                    "filenamePatterns": [],
                    "firstLine": None,
                    "grammar": None,
                    "hidden": False,
                    "config": None,
                },
            )
            for k in ("aliases", "extensions", "filenames", "filenamePatterns"):
                for v in l.get(k, []):
                    if v not in cur[k]:
                        cur[k].append(v)
            if l.get("firstLine"):
                cur["firstLine"] = l["firstLine"]
            if l.get("configuration"):
                cp = d / l["configuration"]
                if cp.is_file():
                    cur["config"] = clean_jsonc(cp.read_text(encoding="utf8"))
        for g in c.get("grammars", []):
            if not g.get("path"):
                continue
            if g.get("language") in EXCLUDED:
                continue
            gp = d / g["path"]
            if not gp.is_file():
                continue
            raw = gp.read_bytes()
            data = (
                plistlib.loads(raw)
                if raw.lstrip().startswith(b"<?xml")
                else json.loads(raw.decode("utf8"))
            )
            scope = g["scopeName"]
            if g.get("injectTo") and "injectTo" not in data:
                data["injectTo"] = g["injectTo"]
            if "scopeName" not in data:
                data["scopeName"] = scope
            # Key grammar in irosashi by language id when primary, otherwise by scopeName.
            lang_id = g.get("language")
            if lang_id and lang_id not in lang_primary_scope:
                lang_primary_scope[lang_id] = scope
                gname = lang_id
            else:
                gname = scope
            grammars_by_scope[scope] = (gname, data)

    # Deduplicate grammar names cleanly and map every language's scope to its final key.
    grammars_out = {}
    scope_to_key = {}
    for scope, (gname, data) in grammars_by_scope.items():
        key = gname if gname not in grammars_out else scope
        grammars_out[key] = data
        scope_to_key[scope] = key
    lang_primary_grammar = {
        lid: scope_to_key[scope]
        for lid, scope in lang_primary_scope.items()
        if scope in scope_to_key
    }

    # Add Plain Text to match VS Code's built-in plaintext language.
    entries = [
        {
            "id": "plaintext",
            "label": "Plain Text",
            "aliases": ["Plain Text", "text"],
            "extensions": [".txt"],
            "filenames": [],
            "filenamePatterns": [],
            "firstLine": None,
            "grammar": None,
            "hidden": False,
            "config": {
                "brackets": [["(", ")"], ["[", "]"], ["{", "}"]],
                "surroundingPairs": [
                    ["{", "}"],
                    ["[", "]"],
                    ["(", ")"],
                    ["<", ">"],
                    ['"', '"'],
                    ["'", "'"],
                    ["`", "`"],
                ],
            },
        }
    ]

    for lid, info in langs.items():
        aliases = info["aliases"]
        hidden = len(aliases) == 0
        label = aliases[0] if aliases else lid
        entries.append(
            {
                "id": lid,
                "label": label,
                "aliases": aliases,
                "extensions": info["extensions"],
                "filenames": info["filenames"],
                "filenamePatterns": info["filenamePatterns"],
                "firstLine": info["firstLine"],
                "grammar": lang_primary_grammar.get(lid),
                "hidden": hidden,
                "config": info["config"],
            }
        )

    entries.sort(key=lambda x: x["label"].lower())

    repo = pathlib.Path(__file__).resolve().parents[1]
    assets = repo / "assets"
    (assets / "languages.json").write_bytes(
        json.dumps(entries, separators=(",", ":"), ensure_ascii=False).encode("utf8")
    )
    gram_json = json.dumps(grammars_out, separators=(",", ":"), ensure_ascii=False).encode("utf8")
    (assets / "grammars.zlib").write_bytes(zlib.compress(gram_json, 9))
    visible = sum(1 for e in entries if not e["hidden"])
    print(
        f"Synced {len(entries)} languages ({visible} visible), {len(grammars_out)} grammars "
        f"(languages.json={round((assets / 'languages.json').stat().st_size / 1024)} KB, "
        f"grammars.zlib={round((assets / 'grammars.zlib').stat().st_size / 1024)} KB)"
    )


if __name__ == "__main__":
    main()
