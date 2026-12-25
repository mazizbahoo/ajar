//! Hands a film or a sound to the player piece by piece, as it asks.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

/// The most one answer carries, so a long film never sits in memory.
const PIECE: u64 = 2 << 20;

pub struct Part {
    pub status: u16,
    pub bytes: Vec<u8>,
    kind: &'static str,
    from: u64,
    total: u64,
}
impl Part {
    pub fn headers(&self) -> Vec<(&'static str, String)> {
        let mut out = vec![("Content-Type", self.kind.to_owned()), ("Accept-Ranges", "bytes".to_owned())];
        if self.status == 206 {
            let last = self.from + (self.bytes.len() as u64).max(1) - 1;
            out.push(("Content-Range", format!("bytes {}-{last}/{}", self.from, self.total)));
        }
        out
    }
}

/// Answers a `Range` header such as `bytes=100-`. A start past the end finds nothing.
pub fn read(path: &str, range: Option<&str>) -> Option<Part> {
    let mut file = File::open(path).ok()?;
    let total = file.metadata().ok()?.len();
    let asked = range.and_then(|r| r.strip_prefix("bytes=")?.split_once('-'));
    let (from, to) = match asked {
        Some(("", tail)) => (total.saturating_sub(tail.parse().ok()?), total),
        Some((from, to)) => (from.parse().ok()?, to.parse::<u64>().map_or(total, |t| t.saturating_add(1))),
        None => (0, total),
    };
    if from >= total {
        return None;
    }
    let length = to.min(total).saturating_sub(from).min(PIECE);
    let mut bytes = vec![];
    file.seek(SeekFrom::Start(from)).ok()?;
    file.take(length).read_to_end(&mut bytes).ok()?;
    // Cut short without being asked in parts still has to say so.
    let status = if asked.is_some() || length < total { 206 } else { 200 };
    Some(Part { status, bytes, kind: kind(path), from, total })
}
fn kind(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or_default().to_lowercase().as_str() {
        "mp4" | "m4v" | "mov" => "video/mp4",
        "webm" => "video/webm",
        "ogv" => "video/ogg",
        "mp3" => "audio/mpeg",
        "m4a" | "aac" => "audio/mp4",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "ogg" | "oga" | "opus" => "audio/ogg",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_player_gets_the_part_it_asks_for() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.MP3");
        std::fs::write(&path, b"0123456789").unwrap();
        let path = path.to_str().unwrap();
        let read = |range| super::read(path, range).map(|p| (p.status, String::from_utf8(p.bytes.clone()).unwrap(), p.headers()));
        assert_eq!(read(None).unwrap().1, "0123456789");
        let (status, text, headers) = read(Some("bytes=2-4")).unwrap();
        assert_eq!((status, text.as_str()), (206, "234"));
        assert!(headers.contains(&("Content-Range", "bytes 2-4/10".into())));
        assert!(headers.contains(&("Content-Type", "audio/mpeg".into())));
        assert_eq!(read(Some("bytes=-3")).unwrap().1, "789");
        assert!(read(Some("bytes=10-")).is_none());
        assert!(read(Some("bytes=x-")).is_none());
    }
}
