use irosashi::{Highlighter, HighlighterBuilder, TokenizeOptions};
use rscode::{
    editor::{
        commands::{
            comment::{self, Action as CommentAction, Comments},
            indentation::{self, Action as IndentAction, Tokens as IndentTokens},
            pairs, Settings,
        },
        folding::Provider,
        format::apply_result,
        model::{Cursor, TextModel},
        piece_tree::PieceTree,
        token_theme::TokenTheme,
    },
    languages,
    platform::{format_document, Document},
};
use std::{collections::HashSet, path::Path, sync::LazyLock};

static HIGHLIGHTER: LazyLock<Highlighter> = LazyLock::new(|| {
    let grammars = languages::grammars().expect("decompress bundled grammars");
    let mut builder = HighlighterBuilder::without_bundled_assets();
    for (name, bytes) in grammars {
        builder = builder
            .grammar(&name, bytes)
            .unwrap_or_else(|e| panic!("failed to register grammar {name}: {e}"));
    }
    builder
        .theme(
            "2026-dark",
            include_bytes!("../assets/2026-dark.json").as_slice(),
        )
        .expect("theme")
        .build()
        .expect("build highlighter")
});

static THEME: LazyLock<(TokenTheme, u32)> = LazyLock::new(|| {
    let raw: serde_json::Value =
        serde_json::from_str(include_str!("../assets/2026-dark.json")).unwrap();
    let mut rules = vec![serde_json::json!({
        "settings": {
            "foreground": raw["colors"]["editor.foreground"],
            "background": raw["colors"]["editor.background"]
        }
    })];
    rules.extend(raw["tokenColors"].as_array().unwrap().iter().cloned());
    let theme = TokenTheme::parse(&rules);
    let default_fg = theme.resolved(&[]).foreground.unwrap_or(0xd4d4d4);
    (theme, default_fg)
});

#[test]
fn registry_matches_vscode_builtin_set() {
    let all = languages::all();
    assert_eq!(
        all.len(),
        71,
        "expected plaintext + 70 VS Code built-in languages"
    );
    let visible = all.iter().filter(|l| !l.hidden).count();
    assert_eq!(
        visible, 67,
        "expected 67 visible languages in Language Mode picker"
    );
    assert_eq!(languages::plaintext().id, "plaintext");
    assert_eq!(languages::plaintext().label, "Plain Text");

    for excluded in ["prompt", "instructions", "chatagent", "skill"] {
        assert!(
            languages::by_id(excluded).is_none(),
            "AI-only language {excluded} should be excluded"
        );
    }

    assert_eq!(languages::canonical_id(""), "plaintext");
    assert_eq!(languages::canonical_id("rs"), "rust");
    assert_eq!(languages::by_id("rs").unwrap().id, "rust");
    assert_eq!(languages::by_id("").unwrap().id, "plaintext");
    assert_eq!(languages::by_id("python").unwrap().label, "Python");
    assert_eq!(
        languages::by_id("typescriptreact").unwrap().label,
        "TypeScript JSX"
    );
}

#[test]
fn file_and_first_line_detection() {
    let ext_cases = [
        ("src/main.rs", "rust"),
        ("script.py", "python"),
        ("app.ts", "typescript"),
        ("App.tsx", "typescriptreact"),
        ("index.js", "javascript"),
        ("Button.jsx", "javascriptreact"),
        ("main.c", "c"),
        ("main.cpp", "cpp"),
        ("Program.cs", "csharp"),
        ("main.go", "go"),
        ("Main.java", "java"),
        ("index.html", "html"),
        ("styles.css", "css"),
        ("styles.scss", "scss"),
        ("styles.less", "less"),
        ("README.md", "markdown"),
        ("data.json", "json"),
        ("config.jsonc", "jsonc"),
        ("events.jsonl", "jsonl"),
        ("config.yaml", "yaml"),
        ("ci.yml", "yaml"),
        ("pom.xml", "xml"),
        ("query.sql", "sql"),
        ("deploy.sh", "shellscript"),
        ("setup.ps1", "powershell"),
        ("build.bat", "bat"),
        ("index.php", "php"),
        ("Rakefile", "ruby"),
        ("App.swift", "swift"),
        ("init.lua", "lua"),
        ("analysis.r", "r"),
        ("paper.tex", "latex"),
        ("patch.diff", "diff"),
        ("config.ini", "ini"),
        ("notes.txt", "plaintext"),
    ];
    for (path, expected) in ext_cases {
        let got = languages::detect(Some(Path::new(path)), None);
        assert_eq!(got.id, expected, "path {path}");
    }

    let filename_cases = [
        ("Dockerfile", "dockerfile"),
        ("Containerfile", "dockerfile"),
        ("Dockerfile.dev", "dockerfile"),
        ("Makefile", "makefile"),
        ("GNUmakefile", "makefile"),
        ("settings.json", "jsonc"),
        ("tasks.json", "jsonc"),
        ("tsconfig.json", "jsonc"),
        ("tsconfig.build.json", "jsonc"),
        ("language-configuration.json", "jsonc"),
        (".gitignore", "ignore"),
        ("docker-compose.yml", "dockercompose"),
    ];
    for (path, expected) in filename_cases {
        let got = languages::detect(Some(Path::new(path)), None);
        assert_eq!(got.id, expected, "filename {path}");
    }

    let first_line_cases = [
        ("#!/usr/bin/env python3", "python"),
        ("#!/bin/bash", "shellscript"),
        ("#!/usr/bin/env node", "javascript"),
        ("#!/usr/bin/ruby", "ruby"),
        ("<?xml version=\"1.0\" encoding=\"UTF-8\"?>", "xml"),
        ("#cloud-config", "yaml"),
    ];
    for (line, expected) in first_line_cases {
        let got = languages::detect(Some(Path::new("untitled")), Some(line));
        assert_eq!(got.id, expected, "first line {line:?}");
    }

    let mut doc = Document::untitled();
    assert_eq!(doc.language_id(), "plaintext");
    doc.language = Some("python".into());
    assert_eq!(doc.language_id(), "python");
    assert_eq!(doc.language_info().label, "Python");
    doc.language = Some("rs".into());
    assert_eq!(doc.language_id(), "rust");
}

#[test]
fn language_configurations_parse_for_all_languages() {
    for lang in languages::all() {
        let _settings = Settings::for_language(Some(&lang.id));
        let _rules = pairs::Language::native(&lang.id);
    }

    let py = Settings::for_language(Some("python"));
    assert_eq!(py.language_rules["comments"]["lineComment"], "#");

    let html = Settings::for_language(Some("html"));
    assert!(html.language_rules["comments"]["lineComment"].is_null());
    assert_eq!(
        html.language_rules["comments"]["blockComment"],
        serde_json::json!(["<!--", "-->"])
    );

    let sql = Settings::for_language(Some("sql"));
    assert_eq!(sql.language_rules["comments"]["lineComment"], "--");

    let plain = Settings::for_language(Some("plaintext"));
    assert!(plain.language_rules["comments"]["lineComment"].is_null());

    let json = Settings::for_language(Some("json"));
    assert_eq!(json.language_rules["comments"]["lineComment"], "//");

    let jsonc = Settings::for_language(Some("jsonc"));
    assert_eq!(jsonc.language_rules["comments"]["lineComment"], "//");
    assert_eq!(
        jsonc.language_rules["comments"]["blockComment"],
        serde_json::json!(["/*", "*/"])
    );

    let rust = Settings::for_language(Some("rust"));
    assert_eq!(rust.language_rules["comments"]["lineComment"], "//");
}

#[test]
fn all_bundled_grammars_register_and_tokenize() {
    let grammars = languages::grammars().expect("decompress bundled grammars");
    assert_eq!(
        grammars.len(),
        83,
        "expected all 83 VS Code TextMate grammars"
    );

    let mut checked = 0usize;
    for lang in languages::all() {
        let Some(grammar) = lang.grammar.as_deref() else {
            continue;
        };
        let mut session = HIGHLIGHTER
            .session(grammar)
            .unwrap_or_else(|e| panic!("failed to start session for {} ({grammar}): {e}", lang.id));
        let sample = match lang.id.as_str() {
            "python" => "def greet(name: str) -> str: return f'hi {name}' # comment",
            "rust" => "pub fn main() { let x = 42; println!(\"{x}\"); }",
            "json" | "jsonc" => "{\"key\": [1, true, \"value\"]}",
            "html" => "<div class=\"hero\">Hello</div>",
            "sql" => "SELECT id, name FROM users WHERE active = 1;",
            _ => "let value = \"hello\" + 123; // test",
        };
        let state = session.initial_state();
        let result = session.tokenize_line(sample, &state, true, TokenizeOptions::default());
        assert!(
            !result.tokens.is_empty(),
            "expected tokens for {} ({grammar})",
            lang.id
        );
        checked += 1;
    }
    assert!(
        checked >= 60,
        "expected at least 60 languages with grammars, got {checked}"
    );
}

#[test]
fn syntax_highlighting_produces_theme_colors_and_multiline_states() {
    let (theme, default_fg) = &*THEME;
    let samples: &[(&str, &[&str])] = &[
        (
            "rust",
            &[
                "pub fn add(a: i32, b: i32) -> i32 {",
                "    /* sum */ let label = \"ok\"; // note",
                "    a + b + 42",
                "}",
            ],
        ),
        (
            "python",
            &[
                "def greet(name: str) -> str:",
                "    \"\"\"multi-line",
                "    docstring\"\"\"",
                "    return f\"hi {name}\" # comment",
            ],
        ),
        (
            "javascript",
            &[
                "export async function load(id) {",
                "  const msg = `item-${id}`; // note",
                "  return 123;",
                "}",
            ],
        ),
        (
            "typescript",
            &[
                "export interface User { id: number; name: string; }",
                "const u: User = { id: 1, name: \"Ada\" }; // comment",
            ],
        ),
        (
            "typescriptreact",
            &[
                "export const Card = ({ title }: { title: string }) => (",
                "  <section className=\"card\"><h1>{title}</h1></section>",
                ");",
            ],
        ),
        (
            "c",
            &[
                "#include <stdio.h>",
                "int main(void) { /* hi */ printf(\"%d\\n\", 42); return 0; }",
            ],
        ),
        (
            "cpp",
            &[
                "#include <string>",
                "std::string greet(int n) { return \"hi\"; /* comment */ }",
            ],
        ),
        (
            "csharp",
            &[
                "public class App {",
                "    public static int Run(string name) => 42; // ok",
                "}",
            ],
        ),
        (
            "go",
            &[
                "package main",
                "func main() { msg := \"hello\"; _ = msg /* ok */ }",
            ],
        ),
        (
            "java",
            &[
                "public class Main {",
                "    public static void main(String[] args) { int x = 7; String s = \"hi\"; }",
                "}",
            ],
        ),
        (
            "html",
            &[
                "<!DOCTYPE html>",
                "<!-- banner",
                "still comment -->",
                "<div id=\"app\" class=\"main\">Hello</div>",
            ],
        ),
        (
            "css",
            &[
                "/* theme */",
                ".card:hover { color: #ff5500; font-size: 14px; }",
            ],
        ),
        (
            "scss",
            &[
                "$accent: #00aaff; // var",
                ".btn { &:hover { color: $accent; } }",
            ],
        ),
        (
            "json",
            &["{\"name\": \"rscode\", \"version\": 1, \"enabled\": true}"],
        ),
        (
            "jsonc",
            &[
                "{",
                "  // editor settings",
                "  \"tabSize\": 4,",
                "  \"name\": \"rsCode\",",
                "}",
            ],
        ),
        (
            "yaml",
            &["# config", "name: rscode", "port: 8080", "debug: true"],
        ),
        (
            "dockercompose",
            &[
                "services:",
                "  web:",
                "    image: \"nginx:latest\"",
                "    ports: [\"80:80\"]",
            ],
        ),
        (
            "xml",
            &[
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>",
                "<!-- comment -->",
                "<project name=\"rscode\"><item id=\"1\">ok</item></project>",
            ],
        ),
        (
            "sql",
            &[
                "-- fetch users",
                "SELECT id, name FROM users WHERE age >= 18 AND role = 'admin';",
            ],
        ),
        (
            "markdown",
            &[
                "# Heading",
                "Use `rscode` for **fast** editing [docs](https://example.com).",
            ],
        ),
        (
            "shellscript",
            &[
                "#!/bin/bash",
                "NAME=\"world\" # greeting",
                "if [ -n \"$NAME\" ]; then echo \"$NAME\"; fi",
            ],
        ),
        (
            "powershell",
            &[
                "# script",
                "$name = 'rsCode'",
                "if ($name -eq 'rsCode') { Write-Host 42 }",
            ],
        ),
        (
            "bat",
            &[
                "@echo off",
                "REM comment",
                "set NAME=rsCode",
                "if \"%NAME%\"==\"rsCode\" echo ok",
            ],
        ),
        (
            "php",
            &[
                "<?php",
                "function greet(string $n): string { return \"hi $n\"; } // ok",
            ],
        ),
        (
            "ruby",
            &[
                "# greet",
                "def greet(name)",
                "  puts \"hi #{name}\" if 1 < 2",
                "end",
            ],
        ),
        (
            "swift",
            &["func greet(name: String) -> String { return \"hi\" } // ok"],
        ),
        (
            "lua",
            &[
                "-- greet",
                "local function add(a, b) return \"ok\", a + 1 end",
            ],
        ),
        (
            "r",
            &[
                "# stats",
                "fn <- function(x) { return(x + 1); msg <- \"ok\" }",
            ],
        ),
        (
            "latex",
            &["% note", "\\section{Intro}", "\\textbf{Hello} $x + y = 1$"],
        ),
        (
            "diff",
            &[
                "--- a/main.rs",
                "+++ b/main.rs",
                "@@ -1,1 +1,1 @@",
                "-old",
                "+new",
            ],
        ),
        ("ini", &["; comment", "[section]", "key = \"value\""]),
        (
            "dockerfile",
            &[
                "# image",
                "FROM rust:1.80 AS builder",
                "ENV APP=\"rscode\"",
                "RUN cargo build",
            ],
        ),
        (
            "makefile",
            &["# build", "CC := gcc", "all:", "\t$(CC) -O2 main.c -o app"],
        ),
        (
            "dart",
            &["class App { final String name = 'rsCode'; int count = 3; } // ok"],
        ),
        (
            "fsharp",
            &["// fn", "let add x y = let msg = \"ok\" in x + y + 1"],
        ),
        (
            "clojure",
            &["; fn", "(defn greet [name] (str \"hi \" name 42))"],
        ),
        (
            "julia",
            &["# fn", "function add(x::Int) return \"ok\", x + 1 end"],
        ),
    ];

    for &(lang_id, lines) in samples {
        let info = languages::by_id(lang_id).unwrap_or_else(|| panic!("missing {lang_id}"));
        let grammar = info
            .grammar
            .as_deref()
            .unwrap_or_else(|| panic!("{lang_id} should have a grammar"));
        let mut session = HIGHLIGHTER.session(grammar).unwrap();
        let mut state = session.initial_state();
        let mut colors = HashSet::new();
        for (idx, line) in lines.iter().enumerate() {
            let res = session.tokenize_line(line, &state, idx == 0, TokenizeOptions::default());
            for tok in &res.tokens {
                let scopes = session.scopes_vec(tok.scopes);
                let style = theme.resolved(&scopes);
                if let Some(fg) = style.foreground {
                    colors.insert(fg);
                }
            }
            state = res.state;
        }
        let non_default: Vec<_> = colors
            .iter()
            .copied()
            .filter(|&c| c != *default_fg)
            .collect();
        assert!(
            non_default.len() >= 2,
            "{lang_id} ({grammar}) should highlight with >=2 non-default theme colors, got {non_default:?}"
        );
    }

    // Verify multi-line state propagation in Python triple-quoted string and HTML block comment.
    {
        let mut session = HIGHLIGHTER.session("python").unwrap();
        let s0 = session.initial_state();
        let r1 = session.tokenize_line("\"\"\"start", &s0, true, TokenizeOptions::default());
        let r2 = session.tokenize_line(
            "inside (not code)",
            &r1.state,
            false,
            TokenizeOptions::default(),
        );
        let has_string_scope = r2.tokens.iter().any(|t| {
            session
                .scopes_vec(t.scopes)
                .iter()
                .any(|s| s.contains("string"))
        });
        assert!(
            has_string_scope,
            "Python multi-line docstring should preserve string scope on line 2"
        );
    }
    {
        let mut session = HIGHLIGHTER.session("html").unwrap();
        let s0 = session.initial_state();
        let r1 = session.tokenize_line("<!-- start", &s0, true, TokenizeOptions::default());
        let r2 = session.tokenize_line(
            "<div>commented out</div>",
            &r1.state,
            false,
            TokenizeOptions::default(),
        );
        let has_comment_scope = r2.tokens.iter().any(|t| {
            session
                .scopes_vec(t.scopes)
                .iter()
                .any(|s| s.contains("comment"))
        });
        assert!(
            has_comment_scope,
            "HTML multi-line comment should preserve comment scope on line 2"
        );
    }
}

fn run_format(
    lang: &str,
    src: &str,
    eol: &'static str,
    indent: usize,
    spaces: bool,
) -> Result<String, String> {
    let mut model = TextModel::new(src);
    let _ = model.set_eol(eol);
    let version = model.version;
    let text = model.buffer.text();
    let res = format_document(lang, &text, None, eol, indent, spaces)?;
    apply_result(&mut model, version, res)?;
    Ok(model.buffer.text())
}

#[test]
fn formatting_across_languages() {
    // JSON (spaces & tabs)
    assert_eq!(
        run_format("json", "{\"a\":1,\"b\":[2,3]}", "\n", 2, true).unwrap(),
        "{\n  \"a\": 1,\n  \"b\": [\n    2,\n    3\n  ]\n}"
    );
    assert_eq!(
        run_format("json", "{\"a\":1}", "\n", 4, false).unwrap(),
        "{\n\t\"a\": 1\n}"
    );
    // JSON matches VS Code's node-jsonc-parser: tolerates comments, trailing commas, BOM,
    // multiple root JSON values separated by space/comma/newline, and partial syntax errors.
    assert_eq!(
        run_format("json", "\u{feff}{\"a\":1,}", "\n", 2, true).unwrap(),
        "{\n  \"a\": 1,\n}"
    );
    // Two JSON objects separated by a space
    assert_eq!(
        run_format("json", "{\"a\":1} {\"b\":2}", "\n", 2, true).unwrap(),
        "{\n  \"a\": 1\n} {\n  \"b\": 2\n}"
    );
    // Two JSON objects separated by a comma
    assert_eq!(
        run_format("json", "{\"a\":1},{\"b\":2}", "\n", 2, true).unwrap(),
        "{\n  \"a\": 1\n},\n{\n  \"b\": 2\n}"
    );
    // Two JSON objects separated by a newline
    assert_eq!(
        run_format("json", "{\"a\":1}\n{\"b\":2}", "\n", 2, true).unwrap(),
        "{\n  \"a\": 1\n}\n{\n  \"b\": 2\n}"
    );
    // Pasted literal BOM inside buffer text is also handled cleanly without offset drift
    {
        let mut model = TextModel::new("");
        let _ = model.set_eol("\n");
        model.insert("\u{feff}{\"a\":1,}", false).unwrap();
        let v = model.version;
        let t = model.buffer.text();
        let res = format_document("json", &t, None, "\n", 2, true).unwrap();
        apply_result(&mut model, v, res).unwrap();
        assert_eq!(model.buffer.text(), "\u{feff}{\n  \"a\": 1,\n}");
    }
    assert!(run_format("json", "{\"a\": // note\n1}", "\n", 2, true).is_ok());

    // JSONC (preserves inline comments, standalone line comments, block comments, trailing commas)
    let jsonc_in =
        "{// open-note\n// header\n\"a\":1,// inline\n/* block */\n\"b\":[1,2,],\"empty\":{},}";
    let jsonc_out = run_format("jsonc", jsonc_in, "\n", 2, true).unwrap();
    assert_eq!(
        jsonc_out,
        "{ // open-note\n  // header\n  \"a\": 1, // inline\n  /* block */\n  \"b\": [\n    1,\n    2,\n  ],\n  \"empty\": {},\n}"
    );
    // Malformed fragment preserves surrounding regions without crashing (matching VS Code)
    let partial = run_format(
        "jsonc",
        "{\"ok\":1,\"bad\":oops,\"arr\":[2,3]}",
        "\n",
        2,
        true,
    )
    .unwrap();
    assert!(partial.contains("\"ok\": 1,"));
    assert!(partial.contains("[\n    2,\n    3\n  ]"));

    // JSONL
    let jsonl_in = "{ \"a\" : 1 , \"b\" : [ 2 , 3 ] }\n\n{\"ok\":true}\n";
    let jsonl_out = run_format("jsonl", jsonl_in, "\n", 2, true).unwrap();
    assert_eq!(jsonl_out, "{\"a\":1,\"b\":[2,3]}\n\n{\"ok\":true}\n");
    assert!(run_format("jsonl", "{\"ok\":true}\n{bad}\n", "\n", 2, true).is_err());

    // HTML (nested tags, inline text, void tags, comments, raw <script>)
    let html_in = "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>rsCode</title></head><body><!-- main --><div class=\"box\"><p>Hello</p><br><script>if(a<b){x();}</script></div></body></html>";
    let html_out = run_format("html", html_in, "\n", 2, true).unwrap();
    assert_eq!(
        html_out,
        concat!(
            "<!DOCTYPE html>\n",
            "<html>\n",
            "  <head>\n",
            "    <meta charset=\"utf-8\">\n",
            "    <title>rsCode</title>\n",
            "  </head>\n",
            "  <body>\n",
            "    <!-- main -->\n",
            "    <div class=\"box\">\n",
            "      <p>Hello</p>\n",
            "      <br>\n",
            "      <script>if(a<b){x();}</script>\n",
            "    </div>\n",
            "  </body>\n",
            "</html>"
        )
    );

    // XML (processing instruction, CDATA, self-closing, nested)
    let xml_in = "<?xml version=\"1.0\"?><root><!-- note --><item id=\"1\" /><msg><![CDATA[a < b]]></msg></root>";
    let xml_out = run_format("xml", xml_in, "\n", 2, true).unwrap();
    assert_eq!(
        xml_out,
        concat!(
            "<?xml version=\"1.0\"?>\n",
            "<root>\n",
            "  <!-- note -->\n",
            "  <item id=\"1\" />\n",
            "  <msg>\n",
            "    <![CDATA[a < b]]>\n",
            "  </msg>\n",
            "</root>"
        )
    );

    // CSS & SCSS (rules, pseudo-selectors, @media nesting, data URLs, comments)
    let css_in = "/* reset */body{margin:0;color:red;}a:hover{background:url(\"data:image/svg+xml;utf8,<svg/>\");}@media (min-width: 600px){.box{padding:8px;}}";
    let css_out = run_format("css", css_in, "\n", 2, true).unwrap();
    assert_eq!(
        css_out,
        concat!(
            "/* reset */\n",
            "body {\n",
            "  margin: 0;\n",
            "  color: red;\n",
            "}\n",
            "a:hover {\n",
            "  background: url(\"data:image/svg+xml;utf8,<svg/>\");\n",
            "}\n",
            "@media (min-width: 600px) {\n",
            "  .box {\n",
            "    padding: 8px;\n",
            "  }\n",
            "}"
        )
    );
    let scss_in = "// button\n.btn{&:hover{color:#fff;}}";
    let scss_out = run_format("scss", scss_in, "\n", 2, true).unwrap();
    assert_eq!(
        scss_out,
        "// button\n.btn {\n  &:hover {\n    color: #fff;\n  }\n}"
    );

    // Rust (via rustfmt)
    let rs_out = run_format(
        "rust",
        "fn main(){let x=1+2;println!(\"{x}\");}\n",
        "\n",
        4,
        true,
    )
    .expect("rustfmt should format Rust");
    assert!(
        rs_out.contains("fn main() {\n    let x = 1 + 2;"),
        "unexpected rustfmt output: {rs_out:?}"
    );

    // Plain Text returns clear unsupported error
    let err = run_format("plaintext", "hello", "\n", 4, true).unwrap_err();
    assert!(
        err.contains("No formatter registered for Plain Text"),
        "unexpected plaintext error: {err}"
    );
}

#[test]
fn comments_pairs_indentation_and_folding_across_languages() {
    // 1. Line comments toggle on & off across language families
    let line_comment_cases = [
        ("python", "x = 1", "# x = 1"),
        ("shellscript", "echo hi", "# echo hi"),
        ("yaml", "port: 80", "# port: 80"),
        ("ruby", "puts 1", "# puts 1"),
        ("dockerfile", "RUN echo hi", "# RUN echo hi"),
        ("makefile", "all:", "# all:"),
        ("powershell", "$x = 1", "# $x = 1"),
        ("sql", "SELECT 1;", "-- SELECT 1;"),
        ("lua", "local x = 1", "-- local x = 1"),
        ("rust", "let x = 1;", "// let x = 1;"),
        ("javascript", "const x = 1;", "// const x = 1;"),
        (
            "typescript",
            "const x: number = 1;",
            "// const x: number = 1;",
        ),
        ("cpp", "int x = 1;", "// int x = 1;"),
        ("go", "x := 1", "// x := 1"),
        ("java", "int x = 1;", "// int x = 1;"),
        ("jsonc", "\"a\": 1", "// \"a\": 1"),
        ("bat", "echo hi", "@REM  echo hi"),
        ("latex", "\\section{A}", "% \\section{A}"),
        ("clojure", "(+ 1 2)", ";; (+ 1 2)"),
    ];
    for (lang, src, expected) in line_comment_cases {
        let cfg = Comments::language(&Settings::for_language(Some(lang)).language_rules);
        let mut m = TextModel::new(src);
        m.cursors = vec![Cursor::at(0)];
        comment::run(&mut m, CommentAction::Toggle, &cfg, 4, true, false, false).unwrap();
        assert_eq!(m.buffer.text(), expected, "comment toggle on for {lang}");
        comment::run(&mut m, CommentAction::Toggle, &cfg, 4, true, false, false).unwrap();
        assert_eq!(m.buffer.text(), src, "comment toggle off for {lang}");
    }

    // Block comments for languages without line comments (HTML, XML, CSS)
    let block_comment_cases = [
        ("html", "<div>hi</div>", "<!-- <div>hi</div> -->"),
        ("xml", "<item/>", "<!-- <item/> -->"),
        ("css", "color: red;", "/* color: red; */"),
    ];
    for (lang, src, expected) in block_comment_cases {
        let cfg = Comments::language(&Settings::for_language(Some(lang)).language_rules);
        let mut m = TextModel::new(src);
        m.cursors = vec![Cursor {
            anchor: 0,
            active: src.len(),
        }];
        comment::run(&mut m, CommentAction::Block, &cfg, 4, true, false, false).unwrap();
        assert_eq!(
            m.buffer.text(),
            expected,
            "block comment toggle on for {lang}"
        );
        comment::run(&mut m, CommentAction::Block, &cfg, 4, true, false, false).unwrap();
        assert_eq!(m.buffer.text(), src, "block comment toggle off for {lang}");
    }

    // 2. Auto-closing pairs across languages
    let has_pair = |lang: &str, open: &str, close: &str| {
        let o: Vec<u16> = open.encode_utf16().collect();
        let c: Vec<u16> = close.encode_utf16().collect();
        pairs::Language::native(lang)
            .pairs
            .iter()
            .any(|p| p.open == o && p.close == c)
    };
    assert!(has_pair("python", "(", ")"));
    assert!(has_pair("python", "\"", "\""));
    assert!(has_pair("python", "'", "'"));
    assert!(has_pair("typescript", "`", "`"));
    assert!(has_pair("typescript", "{", "}"));
    assert!(has_pair("html", "\"", "\""));
    assert!(has_pair("html", "<!--", "-->"));

    // 3. Auto-indentation on Enter across languages
    let enter_cases = [
        ("rust", "fn main() {", 11, "fn main() {\n    "),
        ("python", "def greet():", 12, "def greet():\n    "),
        ("javascript", "if (ok) {", 9, "if (ok) {\n    "),
        ("typescript", "class App {", 11, "class App {\n    "),
        ("go", "func main() {", 13, "func main() {\n    "),
        ("json", "{}", 1, "{\n    \n}"),
        ("jsonc", "{}", 1, "{\n    \n}"),
    ];
    for (lang, src, pos, expected) in enter_cases {
        let mut m = TextModel::new(src);
        let _ = m.set_eol("\n");
        m.cursors = vec![Cursor::at(pos)];
        let opts = Settings::for_language(Some(lang));
        indentation::execute(
            &mut m,
            IndentAction::Enter(false),
            &opts,
            false,
            4,
            |_, _| IndentTokens::default(),
        )
        .unwrap();
        assert_eq!(m.buffer.text(), expected, "Enter auto-indent for {lang}");
    }

    // 4. Per-language folding markers & offSide rules
    let py_code =
        "# region setup\nx = 1\n# endregion\ndef f():\n    return 1\n\ndef g():\n    return 2\n";
    let py_folds = Provider::for_extension("python", false)
        .compute_for_language("python", &PieceTree::new(py_code), 100, 4, || true)
        .unwrap();
    let py_ranges: Vec<_> = (0..py_folds.len())
        .map(|i| (py_folds.start(i), py_folds.end(i)))
        .collect();
    assert!(
        py_ranges.contains(&(1, 3)),
        "Python # region/# endregion should fold lines 1..3, got {py_ranges:?}"
    );
    assert!(
        py_ranges.contains(&(4, 5)),
        "Python offSide should fold def f() ending at line 5 before blank line, got {py_ranges:?}"
    );

    let html_code = "<!-- #region header -->\n<div>hi</div>\n<!-- #endregion -->\n";
    let html_folds = Provider::for_extension("html", false)
        .compute_for_language("html", &PieceTree::new(html_code), 100, 4, || true)
        .unwrap();
    assert_eq!(
        (html_folds.start(0), html_folds.end(0)),
        (1, 3),
        "HTML <!-- #region --> should fold lines 1..3"
    );

    let cpp_code = "#pragma region core\nint x = 1;\n#pragma endregion\n";
    let cpp_folds = Provider::for_extension("cpp", false)
        .compute_for_language("cpp", &PieceTree::new(cpp_code), 100, 4, || true)
        .unwrap();
    assert_eq!(
        (cpp_folds.start(0), cpp_folds.end(0)),
        (1, 3),
        "C++ #pragma region should fold lines 1..3"
    );

    let css_code = "/* #region theme */\nbody { color: red; }\n/* #endregion */\n";
    let css_folds = Provider::for_extension("css", false)
        .compute_for_language("css", &PieceTree::new(css_code), 100, 4, || true)
        .unwrap();
    assert_eq!(
        (css_folds.start(0), css_folds.end(0)),
        (1, 3),
        "CSS /* #region */ should fold lines 1..3"
    );

    let jsonc_code = "{\n  \"a\": {\n    \"b\": 1\n  }\n}\n";
    let jsonc_provider = Provider::for_extension("jsonc", false);
    assert_eq!(jsonc_provider, Provider::Syntax);
    let jsonc_folds = jsonc_provider
        .compute_for_language("jsonc", &PieceTree::new(jsonc_code), 100, 4, || true)
        .unwrap();
    assert!(
        jsonc_folds.len() >= 2,
        "JSONC syntax provider should fold nested objects"
    );
}
