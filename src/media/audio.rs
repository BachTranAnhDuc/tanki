use crate::error::Result;
use std::path::Path;
use std::process::Child;

/// Build the headless-playback argument list for the `mpv` subprocess.
pub fn mpv_args(path: &Path) -> Vec<String> {
    vec![
        "--no-video".to_string(),
        "--really-quiet".to_string(),
        "--no-terminal".to_string(),
        path.to_string_lossy().to_string(),
    ]
}

/// Plays audio files through a background `mpv` subprocess.
///
/// Only one clip plays at a time: starting a new `play` stops any previous
/// clip first, and dropping the player stops playback.
pub struct AudioPlayer {
    child: Option<Child>,
}

impl Default for AudioPlayer {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioPlayer {
    pub fn new() -> AudioPlayer {
        AudioPlayer { child: None }
    }

    /// Stop any current playback and start playing `path`.
    pub fn play(&mut self, path: &Path) -> Result<()> {
        self.stop();
        let child = std::process::Command::new("mpv")
            .args(mpv_args(path))
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()?;
        self.child = Some(child);
        Ok(())
    }

    /// Stop current playback, if any.
    pub fn stop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    /// Best-effort: play the first available file from `files`, resolved
    /// against `dir`. Playback errors (e.g. missing `mpv`) are ignored.
    pub fn play_all(&mut self, dir: &Path, files: &[String]) {
        if let Some(first) = files.first() {
            let _ = self.play(&dir.join(first));
        }
    }
}

impl Drop for AudioPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mpv_args_are_headless() {
        let args = mpv_args(Path::new("/media/word.mp3"));
        assert!(args.contains(&"--no-video".to_string()));
        assert!(args.iter().any(|a| a == "/media/word.mp3"));
    }
}
