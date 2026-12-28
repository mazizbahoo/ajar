//! What Ajar and the program that listens tell each other: a length, then that many bytes of JSON. After `ready` come
//! the samples themselves.

use super::Model;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::io::{Error, ErrorKind, Read, Result, Write};
use std::path::PathBuf;
use uuid::Uuid;

pub const SAMPLE_RATE: usize = 16_000;
/// Five minutes.
pub const MAXIMUM_SAMPLES: usize = SAMPLE_RATE * 60 * 5;
const MAXIMUM_MESSAGE: usize = 64_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub id: Uuid,
    pub model: Model,
    pub directory: PathBuf,
    pub sample_count: usize,
    pub language: Option<String>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Ready,
    Result,
    Failed,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Response {
    pub id: Uuid,
    pub status: Status,
    pub text: String,
}

pub fn write(to: &mut impl Write, message: &impl Serialize) -> Result<()> {
    let body = serde_json::to_vec(message)?;
    if body.len() > MAXIMUM_MESSAGE {
        return Err(ErrorKind::InvalidData.into());
    }
    to.write_all(&(body.len() as u32).to_le_bytes())?;
    to.write_all(&body)?;
    to.flush()
}
/// Nothing once the other side closed its end.
pub fn read<T: DeserializeOwned>(from: &mut impl Read) -> Result<Option<T>> {
    let mut length = [0; 4];
    match from.read_exact(&mut length) {
        Err(e) if e.kind() == ErrorKind::UnexpectedEof => return Ok(None),
        done => done?,
    }
    let length = u32::from_le_bytes(length) as usize;
    if length > MAXIMUM_MESSAGE {
        return Err(ErrorKind::InvalidData.into());
    }
    let mut body = vec![0; length];
    from.read_exact(&mut body)?;
    serde_json::from_slice(&body).map(Some).map_err(Error::from)
}
