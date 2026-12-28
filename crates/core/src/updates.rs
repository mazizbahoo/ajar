//! Which release is newer than this one, and whether its archive is really ours.

use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt;

/// `MAJOR.MINOR.PATCH`, perhaps with `-beta.N`, which leads to its release and so sorts below it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AppVersion {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub beta: Option<u64>,
}
impl AppVersion {
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        // Tags carry a `v`, the program doesn't.
        let (numbers, suffix) = match text.strip_prefix('v').unwrap_or(text).split_once('-') {
            Some((numbers, suffix)) => (numbers, Some(suffix)),
            None => (text.strip_prefix('v').unwrap_or(text), None),
        };
        let number = |s: &str| Some(s).filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))?.parse().ok();
        let numbers = numbers.split('.').map(number).collect::<Option<Vec<u64>>>()?;
        let [major, minor, patch] = numbers[..] else { return None };
        let beta = match suffix {
            Some(s) => Some(number(s.strip_prefix("beta.")?)?),
            None => None,
        };
        Some(Self { major, minor, patch, beta })
    }
    pub fn is_prerelease(&self) -> bool {
        self.beta.is_some()
    }
}
impl Ord for AppVersion {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        let rank = |v: &Self| (v.major, v.minor, v.patch, v.beta.is_none(), v.beta);
        rank(self).cmp(&rank(o))
    }
}
impl PartialOrd for AppVersion {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl fmt::Display for AppVersion {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        self.beta.map_or(Ok(()), |n| write!(f, "-beta.{n}"))
    }
}
impl Serialize for AppVersion {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}
impl<'de> Deserialize<'de> for AppVersion {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        Self::parse(&text).ok_or_else(|| serde::de::Error::custom("not a version"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Stable,
    /// Takes what comes first, and so the finished releases too: there is only one app.
    Beta,
    /// A build of one's own. It never updates itself.
    Development,
}
impl Channel {
    /// As the release workflow names it when it builds.
    pub fn named(name: Option<&str>) -> Self {
        match name {
            Some("stable") => Self::Stable,
            Some("beta") => Self::Beta,
            _ => Self::Development,
        }
    }
    pub fn updates_itself(self) -> bool {
        self != Self::Development
    }
    pub fn accepts(self, prerelease: bool) -> bool {
        match self {
            Self::Stable => !prerelease,
            Self::Beta => true,
            Self::Development => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Release {
    pub version: AppVersion,
    pub tag: String,
    /// The archive's own name, which its signature covers.
    pub asset: String,
    pub url: String,
    pub size: u64,
    pub signature_url: Option<String>,
}

pub fn archive_name(app: &str, version: &AppVersion, arch: &str) -> String {
    format!("{app}-{version}-{arch}.zip")
}

/// The newest release for this channel and processor. What can't be read is no release.
pub fn newest(feed: &[u8], channel: Channel, app: &str, arch: &str) -> Option<Release> {
    #[derive(Deserialize)]
    struct Entry {
        tag_name: String,
        prerelease: bool,
        draft: bool,
        assets: Vec<Asset>,
    }
    #[derive(Deserialize)]
    struct Asset {
        name: String,
        size: u64,
        browser_download_url: String,
    }
    let entries: Vec<Entry> = serde_json::from_slice(feed).ok()?;
    let release = |e: Entry| {
        let version = AppVersion::parse(&e.tag_name)?;
        // A beta published as finished is a mistake, not an update.
        if e.draft || !channel.accepts(e.prerelease) || version.is_prerelease() && !e.prerelease {
            return None;
        }
        let name = archive_name(app, &version, arch);
        let archive = e.assets.iter().find(|a| a.name == name)?;
        let signature = e.assets.iter().find(|a| a.name == format!("{name}.sig"));
        Some(Release {
            version,
            asset: name,
            url: archive.browser_download_url.clone(),
            size: archive.size,
            signature_url: signature.map(|a| a.browser_download_url.clone()),
            tag: e.tag_name,
        })
    };
    entries.into_iter().filter_map(release).max_by_key(|r| r.version)
}

/// What the release key signs: the archive's name, so an old one can't pass for a new one, and its content.
pub fn signed_text(asset: &str, archive: &[u8]) -> String {
    let hash: String = Sha256::digest(archive).iter().map(|b| format!("{b:02x}")).collect();
    format!("{asset}\n{hash}\n")
}
/// `signature` is a `.sig` file: 64 bytes in Base64.
pub fn is_signed(asset: &str, archive: &[u8], signature: &[u8], key: &[u8; 32]) -> bool {
    let decoded = std::str::from_utf8(signature).ok().and_then(|s| base64(s.trim()));
    let (Some(decoded), Ok(key)) = (decoded, VerifyingKey::from_bytes(key)) else { return false };
    let Ok(signature) = Signature::from_slice(&decoded) else { return false };
    key.verify_strict(signed_text(asset, archive).as_bytes(), &signature).is_ok()
}
/// The release key's public half as the build was given it.
pub fn public_key(text: Option<&str>) -> Option<[u8; 32]> {
    base64(text?.trim())?.try_into().ok()
}
fn base64(text: &str) -> Option<Vec<u8>> {
    use ::base64::Engine;
    ::base64::engine::general_purpose::STANDARD.decode(text).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use serde_json::json;

    fn v(text: &str) -> AppVersion {
        AppVersion::parse(text).unwrap()
    }
    fn entry(tag: &str, prerelease: bool, draft: bool, assets: &[&str]) -> serde_json::Value {
        let assets: Vec<_> = assets.iter().map(|n| json!({ "name": n, "size": 1024, "browser_download_url": format!("https://example.invalid/{n}") })).collect();
        json!({ "tag_name": tag, "prerelease": prerelease, "draft": draft, "assets": assets, "published_at": "2026-01-05T12:00:00Z" })
    }
    fn plain(tag: &str, prerelease: bool) -> serde_json::Value {
        entry(tag, prerelease, false, &[&format!("Ajar-{}-x64.zip", &tag[1..])])
    }
    fn newest_of(entries: Vec<serde_json::Value>, channel: Channel) -> Option<Release> {
        newest(serde_json::Value::from(entries).to_string().as_bytes(), channel, "Ajar", "x64")
    }
    fn feed() -> Vec<serde_json::Value> {
        vec![plain("v0.2.0", false), plain("v0.3.0", false), plain("v0.4.0-beta.1", true), plain("v0.4.0-beta.2", true)]
    }

    #[test]
    fn tags_are_read_and_written_plainly() {
        for (text, plain, prerelease) in [
            ("0.2.1", "0.2.1", false),
            ("v0.2.1", "0.2.1", false),
            (" 0.2.1 ", "0.2.1", false),
            ("0.2.0-beta.42", "0.2.0-beta.42", true),
            ("0.2.0-beta.1", "0.2.0-beta.1", true),
        ] {
            assert_eq!((v(text).to_string().as_str(), v(text).is_prerelease()), (plain, prerelease));
        }
        assert_eq!(v("0.2.0-beta.42").beta, Some(42));
        for bad in ["0.2", "0.2.1.3", "0.2.x", "0.2.-1", "0.2.0-alpha.1", "0.2.0-beta", "0.2.0-beta.x", "", "nightly"] {
            assert_eq!(AppVersion::parse(bad), None, "{bad}");
        }
    }
    #[test]
    fn versions_are_ordered_by_their_numbers() {
        for (later, earlier) in [
            ("1.10.0", "1.9.0"),
            ("2.0.0", "1.99.99"),
            ("0.2.1", "0.2.0"),
            ("1.0.0", "1.0.0-beta.5"),
            ("0.2.0-beta.10", "0.2.0-beta.9"),
            ("0.3.0-beta.1", "0.2.9"),
        ] {
            assert!(v(later) > v(earlier), "{later} {earlier}");
        }
        assert_eq!(v("0.2.1"), v("0.2.1"));
        assert_ne!(v("0.2.0-beta.1"), v("0.2.0"));
    }
    #[test]
    fn a_version_is_kept_as_its_text() {
        let text = serde_json::to_string(&v("0.2.0-beta.7")).unwrap();
        assert_eq!(text, r#""0.2.0-beta.7""#);
        assert_eq!(serde_json::from_str::<AppVersion>(&text).unwrap(), v("0.2.0-beta.7"));
        assert!(serde_json::from_str::<AppVersion>(r#""junk""#).is_err());
    }
    #[test]
    fn each_channel_takes_its_own_releases() {
        for (name, channel, updates) in
            [(Some("stable"), Channel::Stable, true), (Some("beta"), Channel::Beta, true), (Some("dev"), Channel::Development, false), (None, Channel::Development, false)]
        {
            assert_eq!((Channel::named(name), channel.updates_itself()), (channel, updates));
        }
        // Unlike the original, a beta takes a finished release: ours are one app, not two side by side.
        for (channel, prerelease, accepts) in [
            (Channel::Stable, false, true),
            (Channel::Stable, true, false),
            (Channel::Beta, true, true),
            (Channel::Beta, false, true),
            (Channel::Development, true, false),
            (Channel::Development, false, false),
        ] {
            assert_eq!(channel.accepts(prerelease), accepts);
        }
    }
    #[test]
    fn the_newest_release_is_found_with_what_was_published() {
        let stable = newest_of(feed(), Channel::Stable).unwrap();
        assert_eq!((stable.version, stable.tag.as_str(), stable.size), (v("0.3.0"), "v0.3.0", 1024));
        assert!(stable.url.ends_with("/Ajar-0.3.0-x64.zip"));
        let beta = newest_of(feed(), Channel::Beta).unwrap();
        assert_eq!(beta.version, v("0.4.0-beta.2"));
        assert!(beta.url.ends_with("/Ajar-0.4.0-beta.2-x64.zip"));
        assert_eq!(newest_of(feed(), Channel::Development), None);
        // The first beta carries no beta number.
        assert_eq!(newest_of(vec![plain("v0.1.0", true)], Channel::Beta).unwrap().version, v("0.1.0"));
        assert_eq!(newest_of(vec![plain("v0.1.0", true)], Channel::Stable), None);
    }
    #[test]
    fn what_cannot_be_installed_is_no_release() {
        for body in ["", "not json", "[]"] {
            assert_eq!(newest(body.as_bytes(), Channel::Stable, "Ajar", "x64"), None);
        }
        for bad in [
            entry("v0.3.0", false, true, &["Ajar-0.3.0-x64.zip"]),
            entry("v0.3.0", false, false, &[]),
            entry("v0.3.0", false, false, &["Ajar-0.3.0-x64-setup.exe"]),
            entry("v0.3.0", false, false, &["Ajar-0.3.0-arm64.zip"]),
            entry("v0.3.0", false, false, &["Ajar-0.2.0-x64.zip"]),
            entry("nightly", false, false, &["Ajar-nightly-x64.zip"]),
            plain("v0.3.0-beta.1", false),
        ] {
            assert_eq!(newest_of(vec![bad.clone()], Channel::Stable), None, "{bad}");
        }
        let one_bad = vec![plain("v0.3.0", false), entry("junk", false, false, &[])];
        assert_eq!(newest_of(one_bad, Channel::Stable).unwrap().version, v("0.3.0"));
    }
    #[test]
    fn an_archive_goes_with_its_own_signature() {
        let all = ["Ajar-1.0.0-arm64.zip", "Ajar-1.0.0-arm64.zip.sig", "Ajar-1.0.0-x64-setup.exe", "Ajar-1.0.0-x64.zip", "Ajar-1.0.0-x64.zip.sig"];
        let release = newest_of(vec![entry("v1.0.0", false, false, &all)], Channel::Stable).unwrap();
        assert!(release.url.ends_with("/Ajar-1.0.0-x64.zip"));
        assert!(release.signature_url.unwrap().ends_with("/Ajar-1.0.0-x64.zip.sig"));
        let release = newest_of(vec![entry("v1.0.0", false, false, &["Ajar-1.0.0-x64.zip", "Ajar-1.0.0-arm64.zip.sig"])], Channel::Stable).unwrap();
        assert_eq!(release.signature_url, None);
    }
    #[test]
    fn a_signature_must_match_the_name_the_archive_and_the_key() {
        use ::base64::Engine;
        let encode = |b: &[u8]| ::base64::engine::general_purpose::STANDARD.encode(b);
        let (key, other) = (SigningKey::from_bytes(&[7; 32]), SigningKey::from_bytes(&[8; 32]));
        let (name, archive) = ("Ajar-1.0.0-x64.zip", b"an update archive".as_slice());
        let signature = encode(&key.sign(signed_text(name, archive).as_bytes()).to_bytes());
        let public = key.verifying_key().to_bytes();
        assert!(is_signed(name, archive, signature.as_bytes(), &public));
        assert!(is_signed(name, archive, format!("{signature}\r\n").as_bytes(), &public));
        assert!(!is_signed(name, b"a tampered archive", signature.as_bytes(), &public));
        assert!(!is_signed("Ajar-2.0.0-x64.zip", archive, signature.as_bytes(), &public));
        assert!(!is_signed(name, archive, signature.as_bytes(), &other.verifying_key().to_bytes()));
        assert!(!is_signed(name, archive, b"not base64", &public));
        assert_eq!(public_key(Some(&encode(&public))), Some(public));
        assert_eq!((public_key(None), public_key(Some("")), public_key(Some("AAAA"))), (None, None, None));
    }
}
