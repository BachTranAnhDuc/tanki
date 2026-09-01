# `src/media/audio.rs`

Plays a card's audio clip through a background `mpv` subprocess, one clip at a time.

## Public surface

| Signature | Purpose |
|---|---|
| `pub fn mpv_args(path: &Path) -> Vec<String>` | build the headless-playback argument list for the `mpv` subprocess |
| `pub struct AudioPlayer { .. }` | owns at most one running `mpv` child process |
| `impl Default for AudioPlayer` / `pub fn new() -> AudioPlayer` | construct an `AudioPlayer` with no playback in progress |
| `pub fn play(&mut self, path: &Path) -> Result<()>` | stop any current clip, spawn `mpv` on `path` |
| `pub fn stop(&mut self)` | kill and reap the current `mpv` child, if any |
| `pub fn play_all(&mut self, dir: &Path, files: &[String])` | best-effort: play the first file in `files`, resolved against `dir` |
| `impl Drop for AudioPlayer` | stops playback when the player is dropped |

## Internal walkthrough

`mpv_args` builds the exact argv tanki spawns `mpv` with: `--no-video`, `--really-quiet`, `--no-terminal`, then the target path stringified via `to_string_lossy`. Pulling this into its own function rather than inlining it in `play` serves two purposes — it's re-exported (via `media::mod`) so other code (and tests) can assert on the argument shape without spawning a real process, and it keeps the "headless, silent" contract in one place if another caller ever needs to shell out to `mpv` differently.

`AudioPlayer` wraps a single `Option<Child>`. The struct's doc comment states the invariant directly: only one clip plays at a time. `play` enforces that by calling `self.stop()` unconditionally as its first line, before spawning anything — there's no "is something already playing" branch, because stopping an already-stopped player is a no-op (`self.child.take()` on `None` does nothing). The spawned `Command` redirects stdin/stdout/stderr all to `Stdio::null()`, so `mpv` can never block on or pollute the TUI's own terminal I/O; the child handle is stored in `self.child` and `?` propagates a spawn failure (e.g. `mpv` not installed) as `Error` up to the caller.

`stop` is the inverse: `take()` the child out of the `Option` (so a second call is a safe no-op), `kill()` it, and `wait()` to reap the zombie — both results discarded with `let _ =` because a failure to kill/wait an already-dead process isn't actionable.

`play_all` is the method `App` actually calls from the review flow, and its contract is explicitly best-effort per the doc comment: it plays only `files.first()`, not every file in the list, and swallows whatever error `play` returns (e.g. `mpv` missing from `PATH`) rather than surfacing it to the caller. That's a deliberate product decision, not an oversight — a missing audio player must never block or interrupt reviewing a card. Callers that need to guarantee "no stale clip carries over" (like flipping from front to back) call `self.audio.stop()` explicitly beforehand rather than relying on `play_all`'s internal `play`-implies-`stop` behavior, since `play_all` no-ops entirely when `files` is empty and would otherwise leave a previous clip running.

`impl Drop for AudioPlayer` just calls `self.stop()`, so an `AudioPlayer` going out of scope (e.g. the whole `App` being torn down on quit) can never leak a running `mpv` process.

## Key excerpts

```rust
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
```

```rust
/// Best-effort: play the first available file from `files`, resolved
/// against `dir`. Playback errors (e.g. missing `mpv`) are ignored.
pub fn play_all(&mut self, dir: &Path, files: &[String]) {
    if let Some(first) = files.first() {
        let _ = self.play(&dir.join(first));
    }
}
```

## Callers / callees

Called from `App::enter_front`/`App::reveal`/the review-advance path in [Review actions](/walkthrough/app/review-actions) (`self.audio.play_all(&self.media_dir, &front.audio)` and similar, gated on `Config::autoplay`), with filenames sourced from [Media refs](/walkthrough/render/media-refs). Shells out to the external `mpv` binary; propagates spawn errors through [Error](/walkthrough/error).

## Tests

`#[cfg(test)] mod tests` has one test, `mpv_args_are_headless`: it calls `mpv_args` on a sample path and asserts the returned argv contains `"--no-video"` and the path string itself, pinning the headless-flag contract without spawning a real `mpv` process. `AudioPlayer`'s process-spawning behavior (`play`/`stop`/`play_all`/`Drop`) has no automated test — it depends on an external binary and process lifecycle, which isn't exercised here.

## See also

- [Media](/architecture/media)
