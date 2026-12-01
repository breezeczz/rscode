use rscode::encoding::{self, ENCODINGS};
use rscode::platform::Document;

#[test]
fn all_49_vscode_encodings_roundtrip() {
    assert_eq!(ENCODINGS.len(), 49);
    for enc in ENCODINGS {
        let encoded = encoding::encode(enc, "Hello, ASCII 123!\n").unwrap();
        let decoded = encoding::decode(enc, &encoded).unwrap();
        let stripped = decoded.strip_prefix('\u{feff}').unwrap_or(&decoded);
        assert_eq!(
            stripped, "Hello, ASCII 123!\n",
            "ASCII failed for {}",
            enc.id
        );
    }

    let cases: &[(&str, &str)] = &[
        ("utf8", "你好世界 😀 café naïve\n"),
        ("utf8bom", "你好世界 😀\r\n"),
        ("utf16le", "你好世界 😀 UTF-16LE\r\n"),
        ("utf16be", "你好世界 😀 UTF-16BE\n"),
        ("gbk", "简体中文测试：编码转换！"),
        ("gb18030", "简体中文测试：𠀀😀编码！"),
        ("gb2312", "简体中文测试"),
        ("cp950", "繁體中文測試"),
        ("big5hkscs", "繁體中文香港測試"),
        ("shiftjis", "日本語テスト：こんにちは世界"),
        ("eucjp", "日本語テスト：こんにちは世界"),
        ("euckr", "한국어 테스트 안녕하세요"),
        ("windows1252", "café naïve € résumé"),
        ("windows1251", "Привет, мир!"),
        ("koi8r", "Привет, мир!"),
        ("koi8u", "Привіт, світ! Їжак є ґанок"),
        ("koi8ru", "Прывітанне, свет! ўЎ іІ єЄ"),
        ("koi8t", "Салом, ҷаҳон! ғҒ қҚ ҳҲ"),
        ("iso885916", "Română: Șș Țț Ăă Ââ Îî €"),
        ("macroman", "café naïve résumé"),
        ("cp437", "café naïve ± ≤ ≥"),
        ("windows874", "สวัสดีชาวโลก"),
    ];
    for &(id, sample) in cases {
        let enc = encoding::by_id(id).unwrap_or_else(|| panic!("missing {id}"));
        let bytes = encoding::encode(enc, sample).unwrap_or_else(|e| panic!("{id} encode: {e}"));
        let back = encoding::decode(enc, &bytes).unwrap_or_else(|e| panic!("{id} decode: {e}"));
        let back = back.strip_prefix('\u{feff}').unwrap_or(&back);
        assert_eq!(back, sample, "roundtrip mismatch for {id}");
    }
}

#[test]
fn bom_detection_and_document_reopen_save() {
    let dir = std::env::temp_dir().join(format!("rscode-enc-test-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("sample.txt");

    // Save as GBK, reopen explicitly with GBK, then convert and save as UTF-16 LE.
    let gbk = encoding::by_id("gbk").unwrap();
    let utf16le = encoding::by_id("utf16le").unwrap();
    std::fs::write(
        &path,
        encoding::encode(gbk, "你好，世界\r\n第二行").unwrap(),
    )
    .unwrap();

    let mut doc = Document::open(&path).unwrap();
    doc.reopen_with_encoding(gbk).unwrap();
    assert_eq!(doc.encoding, gbk);
    assert_eq!(doc.model.buffer.text(), "你好，世界\r\n第二行");

    assert!(doc.set_encoding(utf16le));
    assert!(doc.model.dirty());
    doc.save(&path).unwrap();

    let disk = std::fs::read(&path).unwrap();
    assert!(disk.starts_with(&[0xff, 0xfe]));
    let reopened = Document::open(&path).unwrap();
    assert_eq!(reopened.encoding, utf16le);
    assert_eq!(reopened.model.buffer.text(), "你好，世界\r\n第二行");

    // Binary file with random NUL bytes is still rejected.
    let bin_path = dir.join("bin.dat");
    std::fs::write(&bin_path, [0x89, 0x50, 0x4e, 0x47, 0x00, 0x00, 0x01, 0x02]).unwrap();
    assert!(Document::open(&bin_path).is_err());

    let _ = std::fs::remove_dir_all(&dir);
}
