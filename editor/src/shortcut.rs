//! A shortcut (`.lnk`) as bytes, after Microsoft's description of the format
//! (MS-SHLLINK). Written like any other file, it is taken back like one.

use std::path::Path;

/// A shortcut that starts `target` in the folder `dir`.
pub fn bytes(target: &Path, dir: &Path, about: &str) -> Vec<u8> {
    const HAS_LINK_INFO: u32 = 0x02;
    const HAS_NAME: u32 = 0x04;
    const HAS_WORKING_DIR: u32 = 0x10;
    const IS_UNICODE: u32 = 0x80;
    const FILE_ATTRIBUTE_ARCHIVE: u32 = 0x20;
    const DRIVE_FIXED: u32 = 3;

    let mut out = Vec::new();
    let put = |out: &mut Vec<u8>, v: &[u32]| v.iter().for_each(|v| out.extend(v.to_le_bytes()));
    put(&mut out, &[0x4c]);
    out.extend([0x01, 0x14, 0x02, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46]);
    put(&mut out, &[HAS_LINK_INFO | HAS_NAME | HAS_WORKING_DIR | IS_UNICODE, FILE_ATTRIBUTE_ARCHIVE]);
    // Three times and the size of the target (not stated), the first icon, a
    // normal window, no hot key, and what is reserved.
    put(&mut out, &[0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0]);

    let text = target.to_string_lossy();
    let mut ansi: Vec<u8> = text.chars().map(|c| if c.is_ascii() { c as u8 } else { b'?' }).collect();
    ansi.push(0);
    let wide: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    const HEAD: u32 = 0x24;
    const VOLUME: u32 = 0x11;
    let path = HEAD + VOLUME;
    let end = path + ansi.len() as u32; // an empty rest of the path
    let wide_at = (end + 1).next_multiple_of(2);
    let wide_end = wide_at + wide.len() as u32;
    let start = out.len();
    put(&mut out, &[wide_end + 2, HEAD, 1, HEAD, path, 0, end, wide_at, wide_end]);
    put(&mut out, &[VOLUME, DRIVE_FIXED, 0, 0x10]);
    out.push(0); // the drive has no name
    out.extend(&ansi);
    out.resize(start + wide_at as usize, 0);
    out.extend(&wide);
    out.extend([0, 0]);

    for s in [about, &dir.to_string_lossy()] {
        let w: Vec<u16> = s.encode_utf16().collect();
        out.extend((w.len() as u16).to_le_bytes());
        out.extend(w.iter().flat_map(|c| c.to_le_bytes()));
    }
    put(&mut out, &[0]);
    out
}
