use regex::Regex;

pub fn extract_images(html: &str) -> Vec<String> {
    let re = Regex::new(r#"<img[^>]*\ssrc\s*=\s*["']([^"']+)["']"#).unwrap();
    re.captures_iter(html).map(|c| c[1].to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_img_src() {
        let html = r#"<div><img src="cube-ab.svg"> and <img src='x.png'></div>"#;
        assert_eq!(extract_images(html), vec!["cube-ab.svg", "x.png"]);
    }
}
