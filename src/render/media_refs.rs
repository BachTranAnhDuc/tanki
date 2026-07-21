use regex::Regex;

pub fn extract_images(html: &str) -> Vec<String> {
    let re = Regex::new(r#"<img[^>]*\ssrc\s*=\s*["']([^"']+)["']"#).unwrap();
    re.captures_iter(html).map(|c| c[1].to_string()).collect()
}

pub fn extract_audio(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    // [sound:FILE] tokens (raw Anki media syntax)
    let sound = Regex::new(r"\[sound:([^\]]+)\]").unwrap();
    for c in sound.captures_iter(html) {
        out.push(c[1].to_string());
    }
    // replay button attributes pointing at audio files
    let attr = Regex::new(r#"(?:data-file|src)\s*=\s*["']([^"']+\.(?:mp3|ogg|wav|m4a|flac))["']"#)
        .unwrap();
    for c in attr.captures_iter(html) {
        let f = c[1].to_string();
        if !out.contains(&f) {
            out.push(f);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_img_src() {
        let html = r#"<div><img src="cube-ab.svg"> and <img src='x.png'></div>"#;
        assert_eq!(extract_images(html), vec!["cube-ab.svg", "x.png"]);
    }

    #[test]
    fn extracts_sound_tokens() {
        let html = r#"<p>hi [sound:hello.mp3] there</p>"#;
        assert_eq!(extract_audio(html), vec!["hello.mp3"]);
    }

    #[test]
    fn extracts_replay_button_audio() {
        let html = r#"<a class="replay-button" data-file="word.ogg"><svg></svg></a>"#;
        assert_eq!(extract_audio(html), vec!["word.ogg"]);
    }

    #[test]
    fn ignores_non_audio_src() {
        let html = r#"<img src="pic.jpg"><a data-file="clip.mp3"></a>"#;
        assert_eq!(extract_audio(html), vec!["clip.mp3"]);
    }

    #[test]
    fn dedupes_file_matched_by_both_mechanisms() {
        let html = r#"[sound:clip.mp3]<a class="replay-button" data-file="clip.mp3"></a>"#;
        assert_eq!(extract_audio(html), vec!["clip.mp3"]);
    }
}
