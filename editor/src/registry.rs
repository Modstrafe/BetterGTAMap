//! The entry in Windows' list of installed programs, for this user only.

use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The values of the entry: texts and numbers.
pub type Entry = BTreeMap<String, Value>;

/// Where the entry is.
pub enum Registry {
    /// The user's part of the registry.
    User,
    /// A registry of its own in a file, which Windows opens for this program
    /// only. For tests: the same calls, and nothing of the user's is touched.
    File(PathBuf),
}

#[cfg(windows)]
mod imp {
    use super::*;
    use windows_sys::Win32::{Foundation::ERROR_FILE_NOT_FOUND, System::Registry::*};

    const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\MapMaster";

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    fn done(code: u32) -> Result<(), String> {
        match code {
            0 => Ok(()),
            n => Err(format!("the registry: {}", std::io::Error::from_raw_os_error(n as i32))),
        }
    }

    /// An open key, closed when it goes.
    struct Key(HKEY);
    impl Drop for Key {
        fn drop(&mut self) {
            // SAFETY: opened by this module and closed once.
            unsafe { RegCloseKey(self.0) };
        }
    }

    impl Registry {
        fn root(&self) -> Result<Key, String> {
            match self {
                // Closing this one does nothing.
                Registry::User => Ok(Key(HKEY_CURRENT_USER)),
                Registry::File(path) => {
                    let mut key = 0;
                    // SAFETY: a path that ends in a zero and a place for the key.
                    done(unsafe { RegLoadAppKeyW(wide(&path.to_string_lossy()).as_ptr(), &mut key, KEY_ALL_ACCESS, 0, 0) })?;
                    Ok(Key(key))
                }
            }
        }

        /// The entry as it is; `None` when there is none.
        pub fn read(&self) -> Result<Option<Entry>, String> {
            let root = self.root()?;
            let mut raw = 0;
            // SAFETY: as above.
            match unsafe { RegOpenKeyExW(root.0, wide(KEY).as_ptr(), 0, KEY_READ, &mut raw) } {
                ERROR_FILE_NOT_FOUND => return Ok(None),
                code => done(code)?,
            }
            let key = Key(raw);
            let mut out = Entry::new();
            for n in 0.. {
                let mut name = [0u16; 256];
                let mut data = vec![0u8; 8192];
                let (mut name_len, mut len, mut kind) = (name.len() as u32, data.len() as u32, 0);
                // SAFETY: the lengths are those of the buffers.
                let code = unsafe { RegEnumValueW(key.0, n, name.as_mut_ptr(), &mut name_len, std::ptr::null(), &mut kind, data.as_mut_ptr(), &mut len) };
                if code == windows_sys::Win32::Foundation::ERROR_NO_MORE_ITEMS {
                    break;
                }
                done(code)?;
                let data = &data[..len as usize];
                let value = match kind {
                    REG_DWORD if data.len() == 4 => Value::from(u32::from_le_bytes(data.try_into().expect("four bytes"))),
                    REG_SZ => {
                        let w: Vec<u16> = data.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
                        Value::from(String::from_utf16_lossy(&w))
                    }
                    _ => continue,
                };
                out.insert(String::from_utf16_lossy(&name[..name_len as usize]), value);
            }
            Ok(Some(out))
        }

        /// Makes the entry what is given; `None` removes it.
        pub fn set(&self, entry: Option<&Entry>) -> Result<(), String> {
            let root = self.root()?;
            // SAFETY: as above.
            match unsafe { RegDeleteTreeW(root.0, wide(KEY).as_ptr()) } {
                ERROR_FILE_NOT_FOUND => {}
                code => done(code)?,
            }
            let Some(entry) = entry else { return Ok(()) };
            let mut raw = 0;
            // SAFETY: as above.
            done(unsafe {
                RegCreateKeyExW(
                    root.0,
                    wide(KEY).as_ptr(),
                    0,
                    std::ptr::null(),
                    REG_OPTION_NON_VOLATILE,
                    KEY_ALL_ACCESS,
                    std::ptr::null(),
                    &mut raw,
                    std::ptr::null_mut(),
                )
            })?;
            let key = Key(raw);
            for (name, value) in entry {
                let (kind, data) = match value {
                    Value::Number(n) => (REG_DWORD, (n.as_u64().unwrap_or(0) as u32).to_le_bytes().to_vec()),
                    v => (REG_SZ, wide(v.as_str().unwrap_or("")).into_iter().flat_map(u16::to_le_bytes).collect()),
                };
                // SAFETY: the length is that of the data.
                done(unsafe { RegSetValueExW(key.0, wide(name).as_ptr(), 0, kind, data.as_ptr(), data.len() as u32) })?;
            }
            Ok(())
        }
    }
}

#[cfg(not(windows))]
impl Registry {
    pub fn read(&self) -> Result<Option<Entry>, String> {
        Ok(None)
    }
    pub fn set(&self, _: Option<&Entry>) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn an_entry_is_written_read_and_removed() {
        let d = tempfile::tempdir().unwrap();
        let r = Registry::File(d.path().join("registry.dat"));
        assert_eq!(r.read().unwrap(), None);
        let e = |v: &str| {
            Entry::from([("DisplayName".into(), Value::from("MapMaster \u{e1}")), ("DisplayVersion".into(), v.into()), ("EstimatedSize".into(), 12345.into())])
        };
        r.set(Some(&e("1"))).unwrap();
        assert_eq!(r.read().unwrap(), Some(e("1")));
        r.set(Some(&Entry::from([("DisplayName".into(), "x".into())]))).unwrap();
        assert_eq!(r.read().unwrap().unwrap().len(), 1, "what was there before is gone");
        r.set(None).unwrap();
        r.set(None).unwrap();
        assert_eq!(r.read().unwrap(), None);
    }
}
