// Copyright (c) Microsoft Corporation. MIT license.
// Port of VS Code SUPPORTED_ENCODINGS (src/vs/workbench/services/textfile/common/encoding.ts).
// Uses Windows system ICU (icu.dll) for 46 encodings and compact 128-entry tables for the 3
// single-byte encodings not shipped in Windows ICU (ISO-8859-16, KOI8-RU, KOI8-T).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Backend {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    Icu(&'static str),
    Table(&'static [u16; 128]),
}

#[derive(Clone, Copy, Debug)]
pub struct Encoding {
    pub id: &'static str,
    pub label_long: &'static str,
    pub label_short: &'static str,
    pub encode_only: bool,
    backend: Backend,
}

impl PartialEq for Encoding {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}
impl Eq for Encoding {}

impl Encoding {
    pub fn is_utf8(&self) -> bool {
        matches!(self.backend, Backend::Utf8 | Backend::Utf8Bom)
    }
    pub fn has_utf8_bom(&self) -> bool {
        matches!(self.backend, Backend::Utf8Bom)
    }
}

const ISO8859_16: [u16; 128] = [
    0x0080, 0x0081, 0x0082, 0x0083, 0x0084, 0x0085, 0x0086, 0x0087, 0x0088, 0x0089, 0x008a, 0x008b,
    0x008c, 0x008d, 0x008e, 0x008f, 0x0090, 0x0091, 0x0092, 0x0093, 0x0094, 0x0095, 0x0096, 0x0097,
    0x0098, 0x0099, 0x009a, 0x009b, 0x009c, 0x009d, 0x009e, 0x009f, 0x00a0, 0x0104, 0x0105, 0x0141,
    0x20ac, 0x201e, 0x0160, 0x00a7, 0x0161, 0x00a9, 0x0218, 0x00ab, 0x0179, 0x00ad, 0x017a, 0x017b,
    0x00b0, 0x00b1, 0x010c, 0x0142, 0x017d, 0x201d, 0x00b6, 0x00b7, 0x017e, 0x010d, 0x0219, 0x00bb,
    0x0152, 0x0153, 0x0178, 0x017c, 0x00c0, 0x00c1, 0x00c2, 0x0102, 0x00c4, 0x0106, 0x00c6, 0x00c7,
    0x00c8, 0x00c9, 0x00ca, 0x00cb, 0x00cc, 0x00cd, 0x00ce, 0x00cf, 0x0110, 0x0143, 0x00d2, 0x00d3,
    0x00d4, 0x0150, 0x00d6, 0x015a, 0x0170, 0x00d9, 0x00da, 0x00db, 0x00dc, 0x0118, 0x021a, 0x00df,
    0x00e0, 0x00e1, 0x00e2, 0x0103, 0x00e4, 0x0107, 0x00e6, 0x00e7, 0x00e8, 0x00e9, 0x00ea, 0x00eb,
    0x00ec, 0x00ed, 0x00ee, 0x00ef, 0x0111, 0x0144, 0x00f2, 0x00f3, 0x00f4, 0x0151, 0x00f6, 0x015b,
    0x0171, 0x00f9, 0x00fa, 0x00fb, 0x00fc, 0x0119, 0x021b, 0x00ff,
];

const KOI8_T: [u16; 128] = [
    0x049b, 0x0493, 0x201a, 0x0492, 0x201e, 0x2026, 0x2020, 0x2021, 0xfffd, 0x2030, 0x04b3, 0x2039,
    0x04b2, 0x04b7, 0x04b6, 0xfffd, 0x049a, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013, 0x2014,
    0xfffd, 0x2122, 0xfffd, 0x203a, 0xfffd, 0xfffd, 0xfffd, 0xfffd, 0xfffd, 0x04ef, 0x04ee, 0x0451,
    0x00a4, 0x04e3, 0x00a6, 0x00a7, 0xfffd, 0xfffd, 0xfffd, 0x00ab, 0x00ac, 0x00ad, 0x00ae, 0xfffd,
    0x00b0, 0x00b1, 0x00b2, 0x0401, 0xfffd, 0x04e2, 0x00b6, 0x00b7, 0xfffd, 0x2116, 0xfffd, 0x00bb,
    0xfffd, 0xfffd, 0xfffd, 0x00a9, 0x044e, 0x0430, 0x0431, 0x0446, 0x0434, 0x0435, 0x0444, 0x0433,
    0x0445, 0x0438, 0x0439, 0x043a, 0x043b, 0x043c, 0x043d, 0x043e, 0x043f, 0x044f, 0x0440, 0x0441,
    0x0442, 0x0443, 0x0436, 0x0432, 0x044c, 0x044b, 0x0437, 0x0448, 0x044d, 0x0449, 0x0447, 0x044a,
    0x042e, 0x0410, 0x0411, 0x0426, 0x0414, 0x0415, 0x0424, 0x0413, 0x0425, 0x0418, 0x0419, 0x041a,
    0x041b, 0x041c, 0x041d, 0x041e, 0x041f, 0x042f, 0x0420, 0x0421, 0x0422, 0x0423, 0x0416, 0x0412,
    0x042c, 0x042b, 0x0417, 0x0428, 0x042d, 0x0429, 0x0427, 0x042a,
];

const KOI8_RU: [u16; 128] = [
    0x2500, 0x2502, 0x250c, 0x2510, 0x2514, 0x2518, 0x251c, 0x2524, 0x252c, 0x2534, 0x253c, 0x2580,
    0x2584, 0x2588, 0x258c, 0x2590, 0x2591, 0x2592, 0x2593, 0x2320, 0x25a0, 0x2219, 0x221a, 0x2248,
    0x2264, 0x2265, 0x00a0, 0x2321, 0x00b0, 0x00b2, 0x00b7, 0x00f7, 0x2550, 0x2551, 0x2552, 0x0451,
    0x0454, 0x2554, 0x0456, 0x0457, 0x2557, 0x2558, 0x2559, 0x255a, 0x255b, 0x0491, 0x045e, 0x255e,
    0x255f, 0x2560, 0x2561, 0x0401, 0x0404, 0x2563, 0x0406, 0x0407, 0x2566, 0x2567, 0x2568, 0x2569,
    0x256a, 0x0490, 0x040e, 0x00a9, 0x044e, 0x0430, 0x0431, 0x0446, 0x0434, 0x0435, 0x0444, 0x0433,
    0x0445, 0x0438, 0x0439, 0x043a, 0x043b, 0x043c, 0x043d, 0x043e, 0x043f, 0x044f, 0x0440, 0x0441,
    0x0442, 0x0443, 0x0436, 0x0432, 0x044c, 0x044b, 0x0437, 0x0448, 0x044d, 0x0449, 0x0447, 0x044a,
    0x042e, 0x0410, 0x0411, 0x0426, 0x0414, 0x0415, 0x0424, 0x0413, 0x0425, 0x0418, 0x0419, 0x041a,
    0x041b, 0x041c, 0x041d, 0x041e, 0x041f, 0x042f, 0x0420, 0x0421, 0x0422, 0x0423, 0x0416, 0x0412,
    0x042c, 0x042b, 0x0417, 0x0428, 0x042d, 0x0429, 0x0427, 0x042a,
];

macro_rules! enc {
    ($id:literal, $long:literal, $short:literal, $backend:expr) => {
        Encoding {
            id: $id,
            label_long: $long,
            label_short: $short,
            encode_only: false,
            backend: $backend,
        }
    };
}

pub const ENCODINGS: &[Encoding] = &[
    enc!("utf8", "UTF-8", "UTF-8", Backend::Utf8),
    Encoding {
        id: "utf8bom",
        label_long: "UTF-8 with BOM",
        label_short: "UTF-8 with BOM",
        encode_only: true,
        backend: Backend::Utf8Bom,
    },
    enc!("utf16le", "UTF-16 LE", "UTF-16 LE", Backend::Utf16Le),
    enc!("utf16be", "UTF-16 BE", "UTF-16 BE", Backend::Utf16Be),
    enc!(
        "windows1252",
        "Western (Windows 1252)",
        "Windows 1252",
        Backend::Icu("windows-1252\0")
    ),
    enc!(
        "iso88591",
        "Western (ISO 8859-1)",
        "ISO 8859-1",
        Backend::Icu("ISO-8859-1\0")
    ),
    enc!(
        "iso88593",
        "Western (ISO 8859-3)",
        "ISO 8859-3",
        Backend::Icu("ISO-8859-3\0")
    ),
    enc!(
        "iso885915",
        "Western (ISO 8859-15)",
        "ISO 8859-15",
        Backend::Icu("ISO-8859-15\0")
    ),
    enc!(
        "macroman",
        "Western (Mac Roman)",
        "Mac Roman",
        Backend::Icu("macintosh\0")
    ),
    enc!("cp437", "DOS (CP 437)", "CP437", Backend::Icu("IBM437\0")),
    enc!(
        "windows1256",
        "Arabic (Windows 1256)",
        "Windows 1256",
        Backend::Icu("windows-1256\0")
    ),
    enc!(
        "iso88596",
        "Arabic (ISO 8859-6)",
        "ISO 8859-6",
        Backend::Icu("ISO-8859-6\0")
    ),
    enc!(
        "windows1257",
        "Baltic (Windows 1257)",
        "Windows 1257",
        Backend::Icu("windows-1257\0")
    ),
    enc!(
        "iso88594",
        "Baltic (ISO 8859-4)",
        "ISO 8859-4",
        Backend::Icu("ISO-8859-4\0")
    ),
    enc!(
        "iso885914",
        "Celtic (ISO 8859-14)",
        "ISO 8859-14",
        Backend::Icu("ISO-8859-14\0")
    ),
    enc!(
        "windows1250",
        "Central European (Windows 1250)",
        "Windows 1250",
        Backend::Icu("windows-1250\0")
    ),
    enc!(
        "iso88592",
        "Central European (ISO 8859-2)",
        "ISO 8859-2",
        Backend::Icu("ISO-8859-2\0")
    ),
    enc!(
        "cp852",
        "Central European (CP 852)",
        "CP 852",
        Backend::Icu("IBM852\0")
    ),
    enc!(
        "windows1251",
        "Cyrillic (Windows 1251)",
        "Windows 1251",
        Backend::Icu("windows-1251\0")
    ),
    enc!(
        "cp866",
        "Cyrillic (CP 866)",
        "CP 866",
        Backend::Icu("IBM866\0")
    ),
    enc!(
        "cp1125",
        "Cyrillic (CP 1125)",
        "CP 1125",
        Backend::Icu("cp1125\0")
    ),
    enc!(
        "iso88595",
        "Cyrillic (ISO 8859-5)",
        "ISO 8859-5",
        Backend::Icu("ISO-8859-5\0")
    ),
    enc!(
        "koi8r",
        "Cyrillic (KOI8-R)",
        "KOI8-R",
        Backend::Icu("KOI8-R\0")
    ),
    enc!(
        "koi8u",
        "Cyrillic (KOI8-U)",
        "KOI8-U",
        Backend::Icu("KOI8-U\0")
    ),
    enc!(
        "iso885913",
        "Estonian (ISO 8859-13)",
        "ISO 8859-13",
        Backend::Icu("ISO-8859-13\0")
    ),
    enc!(
        "windows1253",
        "Greek (Windows 1253)",
        "Windows 1253",
        Backend::Icu("windows-1253\0")
    ),
    enc!(
        "iso88597",
        "Greek (ISO 8859-7)",
        "ISO 8859-7",
        Backend::Icu("ISO-8859-7\0")
    ),
    enc!(
        "windows1255",
        "Hebrew (Windows 1255)",
        "Windows 1255",
        Backend::Icu("windows-1255\0")
    ),
    enc!(
        "iso88598",
        "Hebrew (ISO 8859-8)",
        "ISO 8859-8",
        Backend::Icu("ISO-8859-8\0")
    ),
    enc!(
        "iso885910",
        "Nordic (ISO 8859-10)",
        "ISO 8859-10",
        Backend::Icu("ISO-8859-10\0")
    ),
    enc!(
        "iso885916",
        "Romanian (ISO 8859-16)",
        "ISO 8859-16",
        Backend::Table(&ISO8859_16)
    ),
    enc!(
        "windows1254",
        "Turkish (Windows 1254)",
        "Windows 1254",
        Backend::Icu("windows-1254\0")
    ),
    enc!(
        "iso88599",
        "Turkish (ISO 8859-9)",
        "ISO 8859-9",
        Backend::Icu("ISO-8859-9\0")
    ),
    enc!(
        "cp857",
        "Turkish (CP 857)",
        "CP 857",
        Backend::Icu("IBM857\0")
    ),
    enc!(
        "windows1258",
        "Vietnamese (Windows 1258)",
        "Windows 1258",
        Backend::Icu("windows-1258\0")
    ),
    enc!(
        "gbk",
        "Simplified Chinese (GBK)",
        "GBK",
        Backend::Icu("GBK\0")
    ),
    enc!(
        "gb18030",
        "Simplified Chinese (GB18030)",
        "GB18030",
        Backend::Icu("GB18030\0")
    ),
    enc!(
        "cp950",
        "Traditional Chinese (Big5)",
        "Big5",
        Backend::Icu("Big5\0")
    ),
    enc!(
        "big5hkscs",
        "Traditional Chinese (Big5-HKSCS)",
        "Big5-HKSCS",
        Backend::Icu("Big5-HKSCS\0")
    ),
    enc!(
        "shiftjis",
        "Japanese (Shift JIS)",
        "Shift JIS",
        Backend::Icu("Shift_JIS\0")
    ),
    enc!(
        "eucjp",
        "Japanese (EUC-JP)",
        "EUC-JP",
        Backend::Icu("EUC-JP\0")
    ),
    enc!(
        "euckr",
        "Korean (EUC-KR)",
        "EUC-KR",
        Backend::Icu("EUC-KR\0")
    ),
    enc!(
        "windows874",
        "Thai (Windows 874)",
        "Windows 874",
        Backend::Icu("windows-874\0")
    ),
    enc!(
        "iso885911",
        "Latin/Thai (ISO 8859-11)",
        "ISO 8859-11",
        Backend::Icu("ISO-8859-11\0")
    ),
    enc!(
        "koi8ru",
        "Cyrillic (KOI8-RU)",
        "KOI8-RU",
        Backend::Table(&KOI8_RU)
    ),
    enc!("koi8t", "Tajik (KOI8-T)", "KOI8-T", Backend::Table(&KOI8_T)),
    enc!(
        "gb2312",
        "Simplified Chinese (GB 2312)",
        "GB 2312",
        Backend::Icu("GB2312\0")
    ),
    enc!(
        "cp865",
        "Nordic DOS (CP 865)",
        "CP 865",
        Backend::Icu("IBM865\0")
    ),
    enc!(
        "cp850",
        "Western European DOS (CP 850)",
        "CP 850",
        Backend::Icu("IBM850\0")
    ),
];

pub fn utf8() -> &'static Encoding {
    &ENCODINGS[0]
}
pub fn utf8_bom() -> &'static Encoding {
    &ENCODINGS[1]
}
pub fn utf16_le() -> &'static Encoding {
    &ENCODINGS[2]
}
pub fn utf16_be() -> &'static Encoding {
    &ENCODINGS[3]
}
pub fn by_id(id: &str) -> Option<&'static Encoding> {
    ENCODINGS.iter().find(|e| e.id == id)
}

pub fn detect_bom(bytes: &[u8]) -> Option<(&'static Encoding, usize)> {
    if bytes.starts_with(&[0xef, 0xbb, 0xbf]) {
        Some((utf8_bom(), 3))
    } else if bytes.starts_with(&[0xff, 0xfe]) {
        Some((utf16_le(), 2))
    } else if bytes.starts_with(&[0xfe, 0xff]) {
        Some((utf16_be(), 2))
    } else {
        None
    }
}

/// Detect encoding from file bytes following VS Code's BOM and zero-byte UTF-16 heuristics.
pub fn detect(bytes: &[u8]) -> Result<&'static Encoding, String> {
    if let Some((enc, _)) = detect_bom(bytes) {
        return Ok(enc);
    }
    let sample = &bytes[..bytes.len().min(512)];
    let mut could_be_le = true;
    let mut could_be_be = true;
    let mut has_zero = false;
    for (i, &b) in sample.iter().enumerate() {
        let odd = i % 2 == 1;
        let zero = b == 0;
        if zero {
            has_zero = true;
        }
        if could_be_le && ((odd && !zero) || (!odd && zero)) {
            could_be_le = false;
        }
        if could_be_be && ((odd && zero) || (!odd && !zero)) {
            could_be_be = false;
        }
        if zero && !could_be_le && !could_be_be {
            break;
        }
    }
    if has_zero {
        if could_be_le {
            return Ok(utf16_le());
        }
        if could_be_be {
            return Ok(utf16_be());
        }
        return Err("Binary file".into());
    }
    if bytes.iter().take(8192).any(|&b| b == 0) {
        return Err("Binary file".into());
    }
    if std::str::from_utf8(bytes).is_ok() {
        return Ok(utf8());
    }
    Ok(system_fallback())
}

#[cfg(windows)]
fn system_fallback() -> &'static Encoding {
    let cp = unsafe { windows_sys::Win32::Globalization::GetACP() };
    let id = match cp {
        936 | 54936 => "gb18030",
        950 => "cp950",
        932 => "shiftjis",
        949 => "euckr",
        874 => "windows874",
        1250 => "windows1250",
        1251 => "windows1251",
        1253 => "windows1253",
        1254 => "windows1254",
        1255 => "windows1255",
        1256 => "windows1256",
        1257 => "windows1257",
        1258 => "windows1258",
        _ => "windows1252",
    };
    by_id(id).unwrap_or_else(utf8)
}
#[cfg(not(windows))]
fn system_fallback() -> &'static Encoding {
    by_id("windows1252").unwrap_or_else(utf8)
}

pub fn decode(enc: &'static Encoding, bytes: &[u8]) -> Result<String, String> {
    match enc.backend {
        Backend::Utf8 | Backend::Utf8Bom => {
            let body = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
            let mut s = String::from_utf8_lossy(body).into_owned();
            if enc.has_utf8_bom() {
                s.insert(0, '\u{feff}');
            }
            Ok(s)
        }
        Backend::Utf16Le => {
            let body = bytes.strip_prefix(&[0xff, 0xfe]).unwrap_or(bytes);
            let units: Vec<u16> = body
                .chunks_exact(2)
                .map(|p| u16::from_le_bytes([p[0], p[1]]))
                .collect();
            Ok(String::from_utf16_lossy(&units))
        }
        Backend::Utf16Be => {
            let body = bytes.strip_prefix(&[0xfe, 0xff]).unwrap_or(bytes);
            let units: Vec<u16> = body
                .chunks_exact(2)
                .map(|p| u16::from_be_bytes([p[0], p[1]]))
                .collect();
            Ok(String::from_utf16_lossy(&units))
        }
        Backend::Table(table) => {
            let mut out = String::with_capacity(bytes.len());
            for &b in bytes {
                if b < 0x80 {
                    out.push(b as char);
                } else {
                    out.push(
                        char::from_u32(u32::from(table[(b - 0x80) as usize])).unwrap_or('\u{fffd}'),
                    );
                }
            }
            Ok(out)
        }
        Backend::Icu(name) => icu_decode(name, bytes),
    }
}

pub fn encode(enc: &'static Encoding, text: &str) -> Result<Vec<u8>, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    match enc.backend {
        Backend::Utf8 => Ok(text.as_bytes().to_vec()),
        Backend::Utf8Bom => {
            let mut out = Vec::with_capacity(3 + text.len());
            out.extend_from_slice(&[0xef, 0xbb, 0xbf]);
            out.extend_from_slice(text.as_bytes());
            Ok(out)
        }
        Backend::Utf16Le => {
            let mut out = Vec::with_capacity(2 + text.len() * 2);
            out.extend_from_slice(&[0xff, 0xfe]);
            for u in text.encode_utf16() {
                out.extend_from_slice(&u.to_le_bytes());
            }
            Ok(out)
        }
        Backend::Utf16Be => {
            let mut out = Vec::with_capacity(2 + text.len() * 2);
            out.extend_from_slice(&[0xfe, 0xff]);
            for u in text.encode_utf16() {
                out.extend_from_slice(&u.to_be_bytes());
            }
            Ok(out)
        }
        Backend::Table(table) => {
            let mut out = Vec::with_capacity(text.len());
            for ch in text.chars() {
                let cp = ch as u32;
                if cp < 0x80 {
                    out.push(cp as u8);
                } else if let Some(i) = u16::try_from(cp)
                    .ok()
                    .and_then(|u| table.iter().position(|&t| t == u && t != 0xfffd))
                {
                    out.push(0x80 + i as u8);
                } else {
                    out.push(b'?');
                }
            }
            Ok(out)
        }
        Backend::Icu(name) => icu_encode(name, text),
    }
}

#[cfg(windows)]
#[link(name = "icu")]
extern "C" {
    fn ucnv_open(converter_name: *const u8, err: *mut i32) -> *mut std::ffi::c_void;
    fn ucnv_close(converter: *mut std::ffi::c_void);
    fn ucnv_toUChars(
        cnv: *mut std::ffi::c_void,
        dest: *mut u16,
        dest_capacity: i32,
        src: *const u8,
        src_length: i32,
        err: *mut i32,
    ) -> i32;
    fn ucnv_fromUChars(
        cnv: *mut std::ffi::c_void,
        dest: *mut u8,
        dest_capacity: i32,
        src: *const u16,
        src_length: i32,
        err: *mut i32,
    ) -> i32;
}

const U_BUFFER_OVERFLOW_ERROR: i32 = 15;

#[cfg(windows)]
fn icu_decode(name: &'static str, bytes: &[u8]) -> Result<String, String> {
    if bytes.is_empty() {
        return Ok(String::new());
    }
    let src_len =
        i32::try_from(bytes.len()).map_err(|_| "File is too large for encoding conversion")?;
    unsafe {
        let mut err = 0i32;
        let cnv = ucnv_open(name.as_ptr(), &mut err);
        if cnv.is_null() || err > 0 {
            if !cnv.is_null() {
                ucnv_close(cnv);
            }
            return Err(format!(
                "Unsupported encoding: {}",
                name.trim_end_matches('\0')
            ));
        }
        let mut units = vec![0u16; bytes.len() + 1];
        err = 0;
        let needed = ucnv_toUChars(
            cnv,
            units.as_mut_ptr(),
            units.len() as i32,
            bytes.as_ptr(),
            src_len,
            &mut err,
        );
        let len = if err == U_BUFFER_OVERFLOW_ERROR {
            units.resize(needed as usize + 1, 0);
            err = 0;
            ucnv_toUChars(
                cnv,
                units.as_mut_ptr(),
                units.len() as i32,
                bytes.as_ptr(),
                src_len,
                &mut err,
            )
        } else {
            needed
        };
        ucnv_close(cnv);
        if err > 0 || len < 0 {
            return Err(format!(
                "Failed to decode with {}",
                name.trim_end_matches('\0')
            ));
        }
        units.truncate(len as usize);
        Ok(String::from_utf16_lossy(&units))
    }
}

#[cfg(windows)]
fn icu_encode(name: &'static str, text: &str) -> Result<Vec<u8>, String> {
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let units: Vec<u16> = text.encode_utf16().collect();
    let src_len =
        i32::try_from(units.len()).map_err(|_| "File is too large for encoding conversion")?;
    unsafe {
        let mut err = 0i32;
        let cnv = ucnv_open(name.as_ptr(), &mut err);
        if cnv.is_null() || err > 0 {
            if !cnv.is_null() {
                ucnv_close(cnv);
            }
            return Err(format!(
                "Unsupported encoding: {}",
                name.trim_end_matches('\0')
            ));
        }
        let mut out = vec![0u8; units.len().saturating_mul(2).max(16) + 1];
        err = 0;
        let needed = ucnv_fromUChars(
            cnv,
            out.as_mut_ptr(),
            out.len() as i32,
            units.as_ptr(),
            src_len,
            &mut err,
        );
        let len = if err == U_BUFFER_OVERFLOW_ERROR {
            out.resize(needed as usize + 1, 0);
            err = 0;
            ucnv_fromUChars(
                cnv,
                out.as_mut_ptr(),
                out.len() as i32,
                units.as_ptr(),
                src_len,
                &mut err,
            )
        } else {
            needed
        };
        ucnv_close(cnv);
        if err > 0 || len < 0 {
            return Err(format!(
                "Failed to encode with {}",
                name.trim_end_matches('\0')
            ));
        }
        out.truncate(len as usize);
        Ok(out)
    }
}

#[cfg(not(windows))]
fn icu_decode(_: &'static str, bytes: &[u8]) -> Result<String, String> {
    Ok(String::from_utf8_lossy(bytes).into_owned())
}
#[cfg(not(windows))]
fn icu_encode(_: &'static str, text: &str) -> Result<Vec<u8>, String> {
    Ok(text.as_bytes().to_vec())
}
