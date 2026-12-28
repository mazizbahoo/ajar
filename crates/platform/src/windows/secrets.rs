//! Passwords and sign-ins, kept in Windows' Credential Manager.

use crate::windows::wide;
use crate::{Error, Result};
use ajar_core::{brand, tr};
use std::sync::LazyLock;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Security::Credentials::*;

/// The most one of them holds. A longer secret is kept in several.
const PART: usize = CRED_MAX_CREDENTIAL_BLOB_SIZE as usize;
fn part(name: &str, i: usize) -> Vec<u16> {
    let more = if i == 0 { String::new() } else { format!("#{i}") };
    wide(&format!("{}{name}{more}", start()))
}
/// A portable copy keeps its own, so that removing an installed one leaves them alone.
fn start() -> &'static str {
    static START: LazyLock<String> = LazyLock::new(|| {
        let is_portable = std::env::current_exe().is_ok_and(|p| p.with_file_name("portable").exists());
        format!("{}{}/", brand::NAME, if is_portable { " portable" } else { "" })
    });
    &START
}
fn read_part(name: &str, i: usize) -> Option<Vec<u8>> {
    let target = part(name, i);
    let mut found = std::ptr::null_mut();
    unsafe {
        CredReadW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None, &mut found).ok()?;
        let c = &*found;
        let blob = match c.CredentialBlobSize {
            0 => vec![],
            n => std::slice::from_raw_parts(c.CredentialBlob, n as usize).to_vec(),
        };
        CredFree(found as _);
        Some(blob)
    }
}
pub fn read(name: &str) -> Option<String> {
    let mut all = read_part(name, 0)?;
    for i in 1.. {
        // A part that isn't full is the last one.
        if all.len() < i * PART {
            break;
        }
        all.extend(read_part(name, i).unwrap_or_default());
    }
    String::from_utf8(all).ok()
}
pub fn write(name: &str, secret: Option<&str>) -> Result<()> {
    let mut kept = 0;
    if let Some(secret) = secret {
        // One that is exactly full is followed by an empty one, which ends it.
        let bytes = secret.as_bytes();
        for (i, start) in (0..=bytes.len()).step_by(PART).enumerate() {
            let (mut target, mut user) = (part(name, i), wide(brand::NAME));
            let mut blob = bytes[start..bytes.len().min(start + PART)].to_vec();
            let c = CREDENTIALW {
                Type: CRED_TYPE_GENERIC,
                TargetName: PWSTR(target.as_mut_ptr()),
                UserName: PWSTR(user.as_mut_ptr()),
                CredentialBlob: blob.as_mut_ptr(),
                CredentialBlobSize: blob.len() as u32,
                Persist: CRED_PERSIST_LOCAL_MACHINE,
                ..Default::default()
            };
            unsafe { CredWriteW(&c, 0) }.map_err(|_| Error(tr!("Windows could not store this in the Credential Manager.")))?;
            kept = i + 1;
        }
    }
    // What a longer one left behind.
    for i in kept.. {
        if unsafe { CredDeleteW(PCWSTR(part(name, i).as_ptr()), CRED_TYPE_GENERIC, None) }.is_err() {
            break;
        }
    }
    Ok(())
}
/// The flag the uninstaller starts the program with when the data goes too.
pub const FORGET: &str = "--forget-secrets";
/// Every one of them is gone afterwards.
pub fn forget_all() {
    forget(start());
}
fn forget(start: &str) {
    let filter = wide(&format!("{start}*"));
    let (mut n, mut all) = (0, std::ptr::null_mut());
    unsafe {
        if CredEnumerateW(PCWSTR(filter.as_ptr()), None, &mut n, &mut all).is_err() {
            return;
        }
        for c in std::slice::from_raw_parts(all, n as usize) {
            let _ = CredDeleteW(PCWSTR((**c).TargetName.0), (**c).Type, None);
        }
        CredFree(all as _);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_secret_of_any_length_comes_back_whole() {
        let name = format!("test/{}", std::process::id());
        for length in [0, 5, PART - 1, PART, PART + 1, 3 * PART + 7, 9] {
            let secret: String = "aé".chars().cycle().take(length).collect();
            write(&name, Some(&secret)).unwrap();
            assert_eq!(read(&name).as_deref(), Some(secret.as_str()), "{length}");
        }
        write(&name, None).unwrap();
        assert_eq!(read(&name), None);
        assert_eq!(read_part(&name, 1), None);
        write(&name, None).unwrap();
    }
    #[test]
    fn all_of_ours_are_forgotten_and_no_other() {
        let name = |n: &str| format!("test-{}/{n}", std::process::id());
        for n in ["a/1", "a/2", "b"] {
            write(&name(n), Some("x")).unwrap();
        }
        forget(&format!("{}/{}", brand::NAME, name("a/")));
        assert_eq!(["a/1", "a/2", "b"].map(|n| read(&name(n)).is_some()), [false, false, true]);
        write(&name("b"), None).unwrap();
    }
}
