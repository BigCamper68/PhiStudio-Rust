#![forbid(unsafe_code)]

pub mod animation;
pub mod frame;
pub mod layout;
pub mod manifest;

use serde::de::DeserializeOwned;
use std::{fmt, fs::File, io::BufReader, path::Path};

#[derive(Debug)]
pub struct Error(String);

impl Error {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

pub fn read_json<T: DeserializeOwned>(path: impl AsRef<Path>) -> Result<T> {
    let path = path.as_ref();
    let file =
        File::open(path).map_err(|error| Error::new(format!("{}: {error}", path.display())))?;
    serde_json::from_reader(BufReader::new(file))
        .map_err(|error| Error::new(format!("{}: {error}", path.display())))
}
