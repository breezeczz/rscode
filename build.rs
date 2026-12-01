use std::{env, fs, path::PathBuf};

fn push_res_record(out: &mut Vec<u8>, res_type: u16, res_id: u16, flags: u16, data: &[u8]) {
    let data_size = data.len() as u32;
    let header_size = 32u32;
    out.extend_from_slice(&data_size.to_le_bytes());
    out.extend_from_slice(&header_size.to_le_bytes());
    // TYPE (ordinal)
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&res_type.to_le_bytes());
    // NAME (ordinal)
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&res_id.to_le_bytes());
    // DataVersion, MemoryFlags, LanguageId, Version, Characteristics
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&0x0409u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(data);
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
}

fn build_icon_res(ico: &[u8]) -> Result<Vec<u8>, String> {
    if ico.len() < 6 {
        return Err("ICO header too short".into());
    }
    let reserved = u16::from_le_bytes([ico[0], ico[1]]);
    let kind = u16::from_le_bytes([ico[2], ico[3]]);
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    if reserved != 0 || kind != 1 || count == 0 {
        return Err("Invalid ICO header".into());
    }
    if ico.len() < 6 + count * 16 {
        return Err("Truncated ICO directory".into());
    }

    let mut res = Vec::with_capacity(ico.len() + 256);
    // 32-byte Win32 .res signature record
    res.extend_from_slice(&[
        0, 0, 0, 0, 32, 0, 0, 0, 0xFF, 0xFF, 0, 0, 0xFF, 0xFF, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0,
    ]);

    let mut group = Vec::with_capacity(6 + count * 14);
    group.extend_from_slice(&0u16.to_le_bytes());
    group.extend_from_slice(&1u16.to_le_bytes());
    group.extend_from_slice(&(count as u16).to_le_bytes());

    for idx in 0..count {
        let dir = &ico[6 + idx * 16..6 + (idx + 1) * 16];
        let bytes_in_res = u32::from_le_bytes([dir[8], dir[9], dir[10], dir[11]]) as usize;
        let offset = u32::from_le_bytes([dir[12], dir[13], dir[14], dir[15]]) as usize;
        if offset + bytes_in_res > ico.len() {
            return Err(format!("ICO entry {idx} out of bounds"));
        }
        let icon_id = (idx + 1) as u16;
        // RT_ICON = 3, MOVEABLE | DISCARDABLE = 0x1010
        push_res_record(
            &mut res,
            3,
            icon_id,
            0x1010,
            &ico[offset..offset + bytes_in_res],
        );
        // GRPICONDIRENTRY: first 12 bytes match ICONDIRENTRY, followed by u16 resource ID
        group.extend_from_slice(&dir[0..12]);
        group.extend_from_slice(&icon_id.to_le_bytes());
    }

    // RT_GROUP_ICON = 14, ID = 1, MOVEABLE | PURE | DISCARDABLE = 0x1030
    push_res_record(&mut res, 14, 1, 0x1030, &group);
    Ok(res)
}

fn main() {
    println!("cargo:rerun-if-changed=assets/rscode.ico");
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os == "windows" && target_env == "msvc" {
        let ico = fs::read("assets/rscode.ico").expect("read assets/rscode.ico");
        let res = build_icon_res(&ico).expect("build rscode.res");
        let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
        let res_path = out_dir.join("rscode.res");
        fs::write(&res_path, res).expect("write rscode.res");
        println!("cargo:rustc-link-arg-bin=rscode={}", res_path.display());
    }
}
