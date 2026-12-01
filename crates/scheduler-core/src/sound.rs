//! Sound playback (wav/mp3/ogg/flac) on the default output device.

use std::path::PathBuf;
use std::time::Duration;

use anyhow::{anyhow, Result};
use tokio_util::sync::CancellationToken;

/// Play a file (or the built-in chime when `path` is None) to completion.
pub async fn play(path: Option<PathBuf>, cancel: CancellationToken) -> Result<String> {
    let stop = cancel.clone();
    let label = path.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "chime".into());
    tokio::task::spawn_blocking(move || -> Result<()> {
        use rodio::Source;
        let sink = rodio::DeviceSinkBuilder::open_default_sink().map_err(|e| anyhow!("No audio output device: {e}"))?;
        let player = rodio::Player::connect_new(sink.mixer());
        match &path {
            Some(p) => {
                let file = std::fs::File::open(p).map_err(|e| anyhow!("Cannot open {}: {e}", p.display()))?;
                let decoder = rodio::Decoder::try_from(file).map_err(|e| anyhow!("Unsupported audio file: {e}"))?;
                player.append(decoder);
            }
            None => {
                // Two-tone chime.
                for (freq, ms) in [(880.0, 180u64), (1320.0, 320u64)] {
                    player.append(
                        rodio::source::SineWave::new(freq)
                            .amplify(0.18)
                            .take_duration(Duration::from_millis(ms))
                            .fade_in(Duration::from_millis(10)),
                    );
                }
            }
        }
        while !player.empty() {
            if stop.is_cancelled() {
                player.stop();
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Ok(())
    })
    .await??;
    if cancel.is_cancelled() {
        return Err(anyhow!("Cancelled"));
    }
    Ok(format!("Played {label}"))
}
