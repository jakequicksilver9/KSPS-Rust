//! The browser build: the page (`index.html`) checks for WebGPU and loads
//! the wasm, [`boot`] fetches what the first ride needs over the pack's
//! loader ([`web_data::WebData`]) with a progress bar on the page and runs
//! the game (`ksps_game::GamePlugin`), which starts once that is in.

#[cfg(target_arch = "wasm32")]
pub mod boot;
pub mod first_files;
pub mod loader;
pub mod measure;
pub mod replay;
pub mod web_data;

/// The page's and the window's title.
pub const TITLE: &str = "Pro Surfer — web";
/// The first beach (its `.BEACH` id).
pub const BEACH: &str = "SEBASTIAN";
/// The surfer.
pub const SURFER: &str = "SURFERS/KELLYSLA.ST2";
/// What the page says when the browser has no WebGPU.
pub const NO_WEBGPU: &str = "This needs WebGPU: current Chrome, Edge, Safari or Firefox";
/// The page.
pub const INDEX_HTML: &str = include_str!("../index.html");

/// The value of `key` in a page query (`search`, with or without the
/// leading `?`), if given and not empty. No percent-decoding.
pub fn query(search: &str, key: &str) -> Option<String> {
    search.trim_start_matches('?').split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        (k == key && !v.is_empty()).then(|| v.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_says_what_the_build_says() {
        assert!(!TITLE.contains("Kelly"));
        assert!(INDEX_HTML.contains(&format!("<title>{TITLE}</title>")));
        assert!(INDEX_HTML.contains(NO_WEBGPU), "the no-WebGPU message is the page's own");
        assert!(INDEX_HTML.contains("id=\"bevy\""), "the canvas the window takes");
        assert!(!INDEX_HTML.contains("Kelly Slater"));
    }

    #[test]
    fn query_values() {
        assert_eq!(query("?pack=x&measure=JAWS,INDOOR", "measure").as_deref(), Some("JAWS,INDOOR"));
        assert_eq!(query("measure=", "measure"), None);
        assert_eq!(query("", "measure"), None);
    }
}
