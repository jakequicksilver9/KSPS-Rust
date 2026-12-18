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

/// The game's developer switches on the web (not a replay, which sets its
/// own): the defaults, but no debug panel (the rolled timeline's report,
/// `ksps_game::assets::spawn_timeline_overlay`); the page shows only the
/// game and its controls guide.
pub fn web_flags() -> ksps_game::dev_env::DevFlags {
    ksps_game::dev_env::DevFlags {
        no_overlay: true,
        ..Default::default()
    }
}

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

    /// The deployed wasm comes from the build's pack host (`?pack=` moves it
    /// only on a local page) and runs only if its SHA-256 is the build's
    /// (`tools/drift/web_check.py wasmpin` runs it in a browser).
    #[test]
    fn the_page_runs_only_the_builds_wasm() {
        let at = INDEX_HTML.find("async function fetchWasm").expect("fetchWasm");
        let f = &INDEX_HTML[at..];
        let f = &f[..f.find("\n}").expect("its end")];
        assert!(INDEX_HTML.contains(r#"const LOCAL_PAGE = ["localhost", "127.0.0.1", "[::1]"].includes(location.hostname);"#));
        assert!(f.contains(r#"const q = LOCAL_PAGE ? new URLSearchParams(location.search).get("pack") : null;"#));
        assert_eq!(f.matches("location.search").count(), 1, "the query is read once, behind LOCAL_PAGE");
        assert!(f.contains(r#"if (!/^[0-9a-f]{64}$/.test(app.sha256 || ""))"#), "no hash, no wasm");
        assert!(f.contains(r#"hex(await crypto.subtle.digest("SHA-256", bytes))"#));
        assert!(f.contains("if (got !== app.sha256)"));
        let check = f.find("if (got !== app.sha256)").unwrap();
        assert!(!f[..check].contains("return module"), "the module is handed on after the check only");
    }

    /// Touch: the canvas takes every touch (no scroll, zoom, pull-to-refresh
    /// or long-press menu), the safe area is read, fullscreen is offered
    /// only where the API is, and the no-WebGPU message names a fix per
    /// device.
    #[test]
    fn the_page_is_ready_for_touch() {
        assert!(INDEX_HTML.contains("viewport-fit=cover"));
        let canvas = &INDEX_HTML[INDEX_HTML.find("#bevy {").unwrap()..];
        let canvas = &canvas[..canvas.find('}').unwrap()];
        assert!(canvas.contains("touch-action: none"), "{canvas}");
        assert!(INDEX_HTML.contains("overscroll-behavior: none"));
        assert!(INDEX_HTML.contains("-webkit-touch-callout: none"));
        assert!(INDEX_HTML.contains("env(safe-area-inset-top)"));
        assert!(INDEX_HTML.contains(r#"matchMedia("(pointer: coarse)")"#));
        assert!(INDEX_HTML.contains("document.fullscreenEnabled || document.webkitFullscreenEnabled"));
        assert!(INDEX_HTML.contains("e.fullscreen = fsEnabled && !installedFs.matches ? !!fsElement() : null;"));
        assert!(INDEX_HTML.contains("window.kspsToggleFullscreen"));
        assert!(INDEX_HTML.contains("function deviceLine("));
        for want in ["iOS or iPadOS 26", "open this page in Chrome", "Android 12"] {
            assert!(INDEX_HTML.contains(want), "{want}");
        }
        assert!(INDEX_HTML.contains("msg === NO_WEBGPU ? deviceLine("));
    }

    /// iPhone Safari (no Fullscreen API): the Home Screen opens the page
    /// without browser bars, and a first-visit alert says so.
    #[test]
    fn iphone_safari_is_pointed_at_the_home_screen() {
        for want in [
            r#"<meta name="apple-mobile-web-app-capable" content="yes">"#,
            r#"<link rel="apple-touch-icon" href="/apple-touch-icon.png">"#,
            r#"<link data-trunk rel="copy-file" href="apple-touch-icon.png">"#,
            "Safari on iPhone doesn’t allow fullscreen.",
            r#"id="ios-fs-dismiss">Dismiss<"#,
            r#"id="ios-fs-add" class="preferred">Add to Home Screen<"#,
            "if (seen || fsEnabled || navigator.standalone || !iphoneSafari(navigator.userAgent)) return;",
        ] {
            assert!(INDEX_HTML.contains(want), "{want}");
        }
        assert!(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("apple-touch-icon.png").exists());
    }

    /// Installed from Chrome, the app opens fullscreen (the manifest), and
    /// the page then offers no fullscreen to enter or leave.
    #[test]
    fn the_installed_app_opens_fullscreen() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let m: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("manifest.webmanifest")).unwrap()).unwrap();
        assert_eq!(m["display"], "fullscreen");
        assert_eq!(m["start_url"], "/");
        for i in m["icons"].as_array().unwrap() {
            let f = i["src"].as_str().unwrap().trim_start_matches('/');
            assert!(dir.join(f).exists(), "{f}");
            assert!(INDEX_HTML.contains(&format!(r#"<link data-trunk rel="copy-file" href="{f}">"#)), "{f}");
        }
        assert!(INDEX_HTML.contains(r#"<link rel="manifest" href="/manifest.webmanifest">"#));
        assert!(INDEX_HTML.contains(r#"<link data-trunk rel="copy-file" href="manifest.webmanifest">"#));
        assert!(INDEX_HTML.contains(r#"matchMedia("(display-mode: fullscreen)")"#));
    }

    #[test]
    fn the_web_shows_no_debug_panel() {
        let f = web_flags();
        assert!(f.no_overlay);
        assert!(!f.hide_guide, "the controls guide stays");
    }

    #[test]
    fn query_values() {
        assert_eq!(query("?pack=x&measure=JAWS,INDOOR", "measure").as_deref(), Some("JAWS,INDOOR"));
        assert_eq!(query("measure=", "measure"), None);
        assert_eq!(query("", "measure"), None);
    }
}
