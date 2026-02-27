use log::{info, warn};
use std::ffi::OsStr;
use std::fmt;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;
use walkdir::WalkDir;

mod lrclib;

#[derive(Debug)]
enum LrcFetcherError {
    ClientBuildError(reqwest::Error),
}

impl fmt::Display for LrcFetcherError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LrcFetcherError::ClientBuildError(e) => write!(f, "Client build error: {}", e),
        }
    }
}

impl std::error::Error for LrcFetcherError {}

#[derive(Debug, Default)]
struct RunSummary {
    total_files_scanned: usize,
    files_with_lyrics: usize,
    files_processed: usize,
    lyrics_found: usize,
    lyrics_not_found: usize,
    metadata_errors: usize,
    io_errors: usize,
    api_errors: usize,
}

impl fmt::Display for RunSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "=== Run Summary ===")?;
        writeln!(f, "Total FLAC files scanned: {}", self.total_files_scanned)?;
        writeln!(f, "Already had lyrics: {}", self.files_with_lyrics)?;
        writeln!(
            f,
            "Files processed (missing lyrics): {}",
            self.files_processed
        )?;
        writeln!(f, "-------------------")?;
        writeln!(f, "Synced lyrics downloaded: {}", self.lyrics_found)?;
        writeln!(f, "Lyrics not found (API/Empty): {}", self.lyrics_not_found)?;
        writeln!(f, "Metadata read errors: {}", self.metadata_errors)?;
        writeln!(f, "API connection errors: {}", self.api_errors)?;
        writeln!(f, "File I/O errors: {}", self.io_errors)?;
        Ok(())
    }
}

fn find_available_lyrics(mnt: &str) -> Result<RunSummary, LrcFetcherError> {
    let mut summary = RunSummary::default();
    let mut files_to_process: Vec<PathBuf> = Vec::new();

    for entry in WalkDir::new(mnt)
        .follow_links(true)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
    {
        let path = entry.path().to_owned();
        if let Some(ext) = path.extension().and_then(OsStr::to_str) {
            if ext.to_ascii_lowercase() == "flac" {
                summary.total_files_scanned += 1;
                // Check if corresponding .lrc exists
                let lrc_path = path.with_extension("lrc");
                if !lrc_path.exists() {
                    files_to_process.push(path);
                } else {
                    summary.files_with_lyrics += 1;
                    info!("Lyrics exist for {:?}", path);
                }
            }
        }
    }

    summary.files_processed = files_to_process.len();

    let client = reqwest::blocking::Client::builder()
        .user_agent("lrc_fetcher/0.1.0")
        .build()
        .map_err(LrcFetcherError::ClientBuildError)?;

    for path in files_to_process {
        info!("Processing: {:?}", path);

        let tag = match metaflac::Tag::read_from_path(&path) {
            Ok(tag) => tag,
            Err(e) => {
                warn!("Failed to read FLAC metadata from {:?}: {}", path, e);
                summary.metadata_errors += 1;
                continue;
            }
        };

        let vorbis = match tag.vorbis_comments() {
            Some(v) => v,
            None => {
                warn!("No Vorbis comments found in {:?}", path);
                summary.metadata_errors += 1;
                continue;
            }
        };

        let artist = vorbis.artist().and_then(|v| v.first()).map(|s| s.as_str());
        let title = vorbis.title().and_then(|v| v.first()).map(|s| s.as_str());
        let album = vorbis.album().and_then(|v| v.first()).map(|s| s.as_str());

        let stream_info = tag.get_streaminfo();
        let duration = if let Some(info) = stream_info {
            if info.sample_rate > 0 {
                info.total_samples as f64 / info.sample_rate as f64
            } else {
                0.0
            }
        } else {
            0.0
        };

        if let (Some(artist), Some(title), Some(album)) = (artist, title, album) {
            let request = lrclib::LrcRequestLyric {
                artist_name: artist.to_string(),
                track_name: title.to_string(),
                album_name: album.to_string(),
                duration,
            };

            // be nice to lrclib (is this enough? should increase?)
            thread::sleep(Duration::from_millis(600));

            match lrclib::get_lyrics(&client, &request) {
                Ok(response) => {
                    if let Some(synced_lyrics) = response.synced_lyrics {
                        if !synced_lyrics.is_empty() {
                            let lrc_path = path.with_extension("lrc");
                            match File::create(&lrc_path) {
                                Ok(mut file) => {
                                    if let Err(e) = file.write_all(synced_lyrics.as_bytes()) {
                                        warn!("Failed to write lyrics to {:?}: {}", lrc_path, e);
                                        summary.io_errors += 1;
                                    } else {
                                        info!("Saved synced lyrics to {:?}", lrc_path);
                                        summary.lyrics_found += 1;
                                    }
                                }
                                Err(e) => {
                                    warn!("Failed to create file {:?}: {}", lrc_path, e);
                                    summary.io_errors += 1;
                                }
                            }
                        } else {
                            info!("Synced lyrics empty for {:?}", path);
                            summary.lyrics_not_found += 1;
                        }
                    } else {
                        info!("No synced lyrics found for {:?}", path);
                        summary.lyrics_not_found += 1;
                    }
                }
                Err(lrclib::LrcLibError::NotFound) => {
                    info!("Lyrics not found in API for {:?}", path);
                    summary.lyrics_not_found += 1;
                }
                Err(e) => {
                    warn!("Failed to fetch lyrics for {:?}: {}", path, e);
                    summary.api_errors += 1;
                }
            }
        } else {
            warn!("Missing metadata (Artist/Title/Album) for {:?}", path);
            summary.metadata_errors += 1;
        }
    }

    Ok(summary)
}

fn main() {
    env_logger::init();
    info!("Starting lrc_fetcher");

    let path = match std::env::var("LRCSRCH_FOLDER") {
        Ok(val) => val,
        Err(_) => {
            eprintln!("Error: LRCSRCH_FOLDER environment variable is not set.");
            std::process::exit(1);
        }
    };

    match find_available_lyrics(&path) {
        Ok(summary) => {
            println!("{}", summary);
        }
        Err(e) => {
            eprintln!("Error: {}", e);
            std::process::exit(1);
        }
    }
}
