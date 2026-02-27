use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use std::fmt;

const BASE_URL: &str = "https://lrclib.net";
const LYRIC_ENDPOINT: &str = "/api/get";

#[derive(Debug)]
pub enum LrcLibError {
    SearchError(String),
    ConnectionError(reqwest::Error),
    JsonParseError(reqwest::Error),
    NotFound,
}

impl fmt::Display for LrcLibError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LrcLibError::SearchError(msg) => write!(f, "Search error: {}", msg),
            LrcLibError::ConnectionError(e) => write!(f, "Connection error: {}", e),
            LrcLibError::JsonParseError(e) => write!(f, "JSON parse error: {}", e),
            LrcLibError::NotFound => write!(f, "Lyrics not found"),
        }
    }
}

impl std::error::Error for LrcLibError {}

#[derive(Serialize)]
pub struct LrcRequestLyric {
    pub track_name: String,
    pub artist_name: String,
    pub album_name: String,
    pub duration: f64,
}

#[derive(Deserialize, Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LrcResponseLyric {
    pub id: usize,
    pub track_name: String,
    pub artist_name: String,
    pub album_name: String,
    pub duration: f64,
    pub instrumental: bool,
    pub plain_lyrics: Option<String>,
    pub synced_lyrics: Option<String>,
}

pub fn get_lyrics(
    client: &Client,
    request: &LrcRequestLyric,
) -> Result<LrcResponseLyric, LrcLibError> {
    let url = format!("{}{}", BASE_URL, LYRIC_ENDPOINT);

    let response = client
        .get(&url)
        .query(request)
        .send()
        .map_err(LrcLibError::ConnectionError)?;

    // info!("Request URL: {}", response.url().as_str());

    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Err(LrcLibError::NotFound);
    }

    if !response.status().is_success() {
        return Err(LrcLibError::SearchError(format!(
            "API returned status: {}",
            response.status()
        )));
    }

    let lyric_data = response
        .json::<LrcResponseLyric>()
        .map_err(LrcLibError::JsonParseError)?;

    Ok(lyric_data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::blocking::Client;

    #[test]
    fn test_get_lyrics_integration() {
        let client = Client::builder()
            .user_agent("lyriclib-fetcher-test/0.1.0")
            .build()
            .expect("Failed to create client");

        let req = LrcRequestLyric {
            track_name: "Bohemian Rhapsody".to_string(),
            artist_name: "Queen".to_string(),
            album_name: "A Night at the Opera".to_string(),
            duration: 354.0,
        };

        match get_lyrics(&client, &req) {
            Ok(lyrics) => {
                println!(
                    "Found lyrics for: {} - {}",
                    lyrics.artist_name, lyrics.track_name
                );
                assert_eq!(lyrics.artist_name, "Queen");
                assert!(lyrics.plain_lyrics.is_some() || lyrics.synced_lyrics.is_some());
            }
            Err(LrcLibError::NotFound) => {
                println!("Song not found, which is possible but unexpected for this famous song.");
            }
            Err(e) => panic!("Test failed with error: {}", e),
        }
    }
}
