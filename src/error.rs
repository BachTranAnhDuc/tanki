use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("AnkiConnect returned an error: {0}")]
    AnkiConnect(String),
    #[error("could not reach Anki at {0} (is Anki running with AnkiConnect?)")]
    Unreachable(String),
    #[error("unexpected AnkiConnect response: {0}")]
    BadResponse(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("config error: {0}")]
    Config(String),
    #[error("media error: {0}")]
    Media(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ankiconnect_error_display_mentions_message() {
        let e = Error::AnkiConnect("deck not found".into());
        assert!(e.to_string().contains("deck not found"));
    }
}
