//! Passwords and sign-ins, kept in Windows' Credential Manager.

use crate::windows::wide;
use crate::{Error, Result};
use ajar_core::{brand, tr};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Security::Credentials::*;

/// The most one of them holds. A longer secret is kept in several.
const PART: usize = CRED_MAX_CREDENTIAL_BLOB_SIZE as usize;
fn part(name: &str, i: usize) -> Vec<u16> {
    let more = if i == 0 { String::new() } else { format!("#{i}") };
    wide(&format!("{}/{name}{more}", brand::NAME))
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
}
