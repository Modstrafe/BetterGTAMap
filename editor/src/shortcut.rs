//! A shortcut (`.lnk`) as bytes, after Microsoft's description of the format
//! (MS-SHLLINK). Written like any other file, it is taken back like one.

use std::path::Path;

/// A shortcut that starts `target`, a file on a drive, in the folder `dir`.
pub fn bytes(target: &Path, dir: &Path, about: &str) -> Vec<u8> {
    const HAS_ITEMS: u32 = 0x01;
    const HAS_NAME: u32 = 0x04;
    const HAS_WORKING_DIR: u32 = 0x10;
    const IS_UNICODE: u32 = 0x80;
    const FILE_ATTRIBUTE_ARCHIVE: u32 = 0x20;

    let mut out = Vec::new();
    let put = |out: &mut Vec<u8>, v: &[u32]| v.iter().for_each(|v| out.extend(v.to_le_bytes()));
    put(&mut out, &[0x4c]);
    out.extend([0x01, 0x14, 0x02, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46]);
    put(&mut out, &[HAS_ITEMS | HAS_NAME | HAS_WORKING_DIR | IS_UNICODE, FILE_ATTRIBUTE_ARCHIVE]);
    // Three times and the size of the target (not stated), the first icon, a
    // normal window, no hot key, and what is reserved.
    put(&mut out, &[0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0]);

    // Where the target is, as Explorer goes there: "This PC", the drive, the
    // folders, the file. Windows finds the target by nothing else.
    let mut items = Vec::new();
    let mut item = |data: &[u8]| {
        items.extend((data.len() as u16 + 2).to_le_bytes());
        items.extend(data);
    };
    item(&[0x1f, 0x50, 0xe0, 0x4f, 0xd0, 0x20, 0xea, 0x3a, 0x69, 0x10, 0xa2, 0xd8, 0x08, 0x00, 0x2b, 0x30, 0x30, 0x9d]);
    let text = target.to_string_lossy();
    let parts: Vec<&str> = text.split(['\\', '/']).filter(|p| !p.is_empty()).collect();
    for (n, part) in parts.iter().enumerate() {
        if n == 0 {
            let mut drive = format!("\u{2f}{part}\\").into_bytes();
            drive.resize(23, 0);
            item(&drive);
            continue;
        }
        // A folder or a file with a name in wide text; its size and time are not stated.
        let (kind, attributes) = if n + 1 < parts.len() { (0x35, 0x10) } else { (0x36, 0x20) };
        let mut data = vec![kind, 0, 0, 0, 0, 0, 0, 0, 0, 0, attributes, 0];
        data.extend(part.encode_utf16().chain([0, 0]).flat_map(u16::to_le_bytes));
        item(&data);
    }
    items.extend([0, 0]);
    out.extend((items.len() as u16).to_le_bytes());
    out.extend(items);

    for s in [about, &dir.to_string_lossy()] {
        let w: Vec<u16> = s.encode_utf16().collect();
        out.extend((w.len() as u16).to_le_bytes());
        out.extend(w.iter().flat_map(|c| c.to_le_bytes()));
    }
    put(&mut out, &[0]);
    out
}

/// What Windows makes of it: asked without a window, of the same part of it that
/// Explorer uses.
#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn windows_finds_the_target() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("M\u{f4}j prie\u{10d}inok \u{65e5}\u{672c}");
        std::fs::create_dir(&dir).unwrap();
        let target = dir.join("Vodka Edit.exe");
        std::fs::write(&target, "x").unwrap();
        let link = d.path().join("a.lnk");
        std::fs::write(&link, bytes(&target, &dir, "About it")).unwrap();
        // Not through WScript.Shell: it knows only the letters of the computer's
        // own code page, and so reads other names wrongly.
        let ask = "[Console]::OutputEncoding = [Text.Encoding]::UTF8; \
            $f = (New-Object -ComObject Shell.Application).NameSpace((Split-Path $env:LINK_TO_READ)); \
            $s = $f.ParseName((Split-Path -Leaf $env:LINK_TO_READ)).GetLink; \
            $s.Path; $s.WorkingDirectory; $s.Description";
        let o =
            std::process::Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", ask]).env("LINK_TO_READ", &link).output().unwrap();
        let said = String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n");
        // A folder for temporary files may be named by a short name.
        let long = |p: &Path| std::fs::canonicalize(p).unwrap();
        let lines: Vec<&str> = said.lines().collect();
        assert_eq!(lines.len(), 3, "{said}{}", String::from_utf8_lossy(&o.stderr));
        assert_eq!(long(Path::new(lines[0])), long(&target));
        assert_eq!((long(Path::new(lines[1])), lines[2]), (long(&dir), "About it"));
    }
}
