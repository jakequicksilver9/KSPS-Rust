//! The page's entry: fetch what the first ride needs, then start the game.
//!
//! `index.html` has checked for WebGPU and read the adapter's BC texture
//! support before it loads the wasm; it calls [`run`] with that answer and
//! provides the page functions this calls (`kspsProgress`, `kspsMessage`,
//! `kspsStarted`, `kspsExit`, `kspsFrame`). The progress bar is the page's.
//! The app is built and runs as soon as the wasm is in, while shared +
//! SEBASTIAN + the surfer download (`ksps_game::DeferredStart`): the
//! renderer comes up and makes the ride's render pipelines on stand-ins
//! meanwhile (`ksps_game::warm_up`), and the game starts on the first frame
//! its files are in. The screen stays up (`kspsStarted` comes later) until
//! the warm-up is over.

use std::sync::Arc;

use bevy::asset::AssetMetaCheck;
use bevy::prelude::*;
use bevy::render::error_handler::{RenderErrorHandler, RenderErrorPolicy};
use js_sys::{Array, Function, Object, Promise, Reflect};
use ksps_game::beach_switch::{BeachSwitch, ControlsCard, ExtraRow, MenuList, MenuRow, Preparation};
use ksps_game::data::GameData;
use ksps_game::engine_res::Engine;
use ksps_game::ride::{self, TickRecord};
use ksps_game::touch::{FullscreenRequest, Insets, TouchEnv, TouchMode, TouchShown};
use ksps_game::warm_up::WarmUp;
use ksps_game::{DeferredStart, GamePlugin, beach_stash};
use wasm_bindgen::prelude::*;

use crate::measure::{Longest, step_items};
use crate::replay::{self, Replay};
use crate::web_data::{BrowserFetch, WebData, mark, now_ms, page_pack_url};

/// The longest the page waits for the manifest before building the app.
const MANIFEST_WAIT_MS: f64 = 250.0;
use crate::{BEACH, SURFER, TITLE, query};

/// Call the page's function `name` with `args`, if the page has it.
pub(crate) fn page(name: &str, args: &[JsValue]) {
    let g = js_sys::global();
    if let Ok(f) = Reflect::get(&g, &JsValue::from_str(name))
        && let Some(f) = f.dyn_ref::<Function>()
    {
        let _ = f.apply(&g, &args.iter().cloned().collect::<Array>());
    }
}

async fn sleep(ms: i32) {
    let p = Promise::new(&mut |res, _| {
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&res, ms);
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(p).await;
}

fn search() -> String {
    web_sys::window().and_then(|w| w.location().search().ok()).unwrap_or_default()
}

/// The beach the game starts on: [`BEACH`], or a replay's `&beach=<id>`
/// (a developer switch: the same script on another beach, to compare two
/// runs of the page with each other; the native baseline is SEBASTIAN's).
fn start_beach() -> &'static str {
    static START: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    START.get_or_init(|| {
        let q = search();
        match query(&q, "beach") {
            Some(b) if query(&q, "replay").is_some() => b.to_ascii_uppercase(),
            _ => BEACH.to_string(),
        }
    })
}

/// Start fetching shared + SEBASTIAN + the surfer, with the page's progress
/// bar, and build and run the game, which starts once they are in. `bc`:
/// the WebGPU adapter offers `texture-compression-bc` (else every DXT
/// texture is decoded to RGBA8). Returns once the app runs (the browser
/// drives its frames), or after the page was told why it cannot.
#[wasm_bindgen]
pub async fn run(bc: bool) {
    mark("run");
    ksps_game::textures::set_bc_supported(bc);
    // `?plainwater=1` (a developer switch): the water's standard shader, not
    // ripple_fade.wesl, to tell whether a browser refuses that one.
    if query(&search(), "plainwater").is_some_and(|v| v == "1") {
        ksps_game::look::ripple_fade::set_plain(true);
    }
    web_sys::console::log_1(&format!("textures: BC {}", if bc { "on the GPU" } else { "decoded to RGBA8" }).into());
    let data = WebData::boot(&page_pack_url(), Arc::new(BrowserFetch));
    data.want_beach(start_beach());
    // The manifest's answer in before the app's build takes the main
    // thread (about 0.3 s), so the files' fetches start now rather than
    // after it: a short wait, at most MANIFEST_WAIT_MS.
    let t = now_ms();
    while !data.manifest_ready() && data.error().is_none() && now_ms() - t < MANIFEST_WAIT_MS {
        sleep(5).await;
    }
    mark("manifest-wait-over");
    // `?measure=` (diagnosis) measures with the files in, before the app.
    if let Some(list) = query(&search(), "measure") {
        if !progress(&data).await {
            return;
        }
        measure(&data, &list).await;
    } else {
        wasm_bindgen_futures::spawn_local(progress_until_in(data.clone()));
    }

    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: TITLE.into(),
                    canvas: Some("#bevy".into()),
                    fit_canvas_to_parent: true,
                    ..default()
                }),
                ..default()
            })
            // The game reads nothing through the asset server's files.
            .set(AssetPlugin {
                meta_check: AssetMetaCheck::Never,
                ..default()
            }),
    );
    // Bevy quits on a WGPU validation error; the page says so instead of
    // freezing on the last frame.
    app.insert_resource(RenderErrorHandler(|error, main_world, _| {
        error!("render error: {:?}: {}", error.ty, error.description);
        page("kspsExit", &[format!("{:?} error in the renderer: {}", error.ty, error.description).into()]);
        main_world.write_message(AppExit::error());
        RenderErrorPolicy::StopRendering
    }));
    // `?replay=<input>&seed=<n>&capture=1`: the drift check's test mode.
    let replay = Replay::from_query(&search());
    if let Some(r) = &replay
        && let Err(e) = replay::install(&mut app, r, start_beach())
    {
        warn!("replay: {e}");
        page("kspsMessage", &[format!("The replay cannot start: {e}").into()]);
        return;
    }
    if replay.is_none() && !ksps_game::dev_env::set(crate::web_flags(), default()) {
        warn!("boot: the developer switches were read before the page set them");
    }
    // The ride's pipelines are made behind the loading screen, before the
    // first engine tick (ksps_game::warm_up), on stand-ins while the files
    // download; the page hides its screen when that is over (`publish`).
    app.insert_resource(WarmUp::default());
    // The screen as the page sees it (touch mode starts on a coarse
    // pointer), kept current each frame; the game's fullscreen asks go back.
    let mut env_v = 0.0;
    app.insert_resource(read_env(&mut env_v).unwrap_or_default())
        .insert_resource(EnvVersion(env_v))
        .add_systems(First, sync_env);
    let gate = data.clone();
    app.insert_resource(DeferredStart {
        ready: Box::new(move || gate.beach_ready(start_beach())),
    });
    crate::first_files::guard(&mut app, data.clone(), start_beach(), |m| page("kspsMessage", &[m.into()]));
    app.add_plugins(GamePlugin {
        data: Arc::new(data),
        beach: start_beach().into(),
        surfer: SURFER.into(),
        seed: ride::random_seed(),
    })
    .add_systems(Last, publish.after(crate::first_files::Guarded));
    if replay.is_some() {
        replay::after_game(&mut app);
    }
    mark("app-built");
    app.run();
}

/// The `v` of the page's `kspsEnv` last read.
#[derive(Resource)]
struct EnvVersion(f64);

/// `window.kspsEnv` (index.html) as a [`TouchEnv`], when its `v` is not
/// `*seen` (which it then becomes).
fn read_env(seen: &mut f64) -> Option<TouchEnv> {
    let e = Reflect::get(&js_sys::global(), &"kspsEnv".into()).ok().filter(|e| e.is_object())?;
    let get = |k: &str| Reflect::get(&e, &k.into()).unwrap_or(JsValue::UNDEFINED);
    let v = get("v").as_f64().unwrap_or(0.0);
    if v == *seen {
        return None;
    }
    *seen = v;
    let safe: Vec<f32> = get("safe")
        .dyn_into::<Array>()
        .map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0) as f32).collect())
        .unwrap_or_default();
    let at = |i: usize| safe.get(i).copied().unwrap_or(0.0);
    let fs = get("fullscreen");
    Some(TouchEnv {
        coarse: get("coarse").is_truthy(),
        safe: Insets { top: at(0), right: at(1), bottom: at(2), left: at(3) },
        fullscreen: if fs.is_null() || fs.is_undefined() { None } else { Some(fs.is_truthy()) },
        phone_portrait: get("portrait").is_truthy(),
        release: get("release").as_f64().unwrap_or(0.0) as u32,
    })
}

/// Each frame: the page's screen into [`TouchEnv`], and the menu's "Exit
/// fullscreen" to the page (which enters fullscreen itself, on the corner
/// button's release: `cornerRect`, [`publish`]).
fn sync_env(mut seen: ResMut<EnvVersion>, mut env: ResMut<TouchEnv>, mut req: ResMut<FullscreenRequest>) {
    if let Some(e) = read_env(&mut seen.0) {
        env.set_if_neq(e);
    }
    if std::mem::take(&mut req.0) {
        page("kspsToggleFullscreen", &[]);
    }
}

/// The page's progress bar until the start's files are in (true) or one
/// failed (false, and the page says why).
async fn progress(data: &WebData) -> bool {
    loop {
        if let Some(e) = data.beach_error(start_beach()) {
            warn!("boot: {e}");
            page("kspsMessage", &[e.message().into()]);
            return false;
        }
        let (done, total) = data.progress();
        page("kspsProgress", &[(done as f64).into(), (total as f64).into()]);
        if data.beach_ready(start_beach()) {
            mark("pack-ready");
            return true;
        }
        sleep(50).await;
    }
}

async fn progress_until_in(data: WebData) {
    progress(&data).await;
}

/// Each frame: tell the page the game is alive, with what the rider and
/// the menu are doing (`window.__ksps`, for the page's watchdog and the
/// browser checks); and on an exit, that it stopped.
fn publish(
    mut frame: Local<u64>,
    mut started: Local<bool>,
    warm: Option<Res<WarmUp>>,
    tick: Option<Res<TickRecord>>,
    engine: Option<NonSend<Engine>>,
    sw: Option<NonSend<BeachSwitch>>,
    time: Res<Time<Virtual>>,
    touch: Option<Res<TouchMode>>,
    env: Option<Res<TouchEnv>>,
    shown: Option<Res<TouchShown>>,
    rows: Query<(Option<&MenuRow>, Option<&ExtraRow>, &ComputedNode, &UiGlobalTransform, &InheritedVisibility)>,
    card: Query<(&ComputedNode, &UiGlobalTransform, &InheritedVisibility), With<ControlsCard>>,
    list: Query<(&ComputedNode, &UiGlobalTransform), With<MenuList>>,
    mut exits: MessageReader<AppExit>,
) {
    if let Some(e) = exits.read().next() {
        page("kspsExit", &[format!("The game stopped ({e:?}).").into()]);
        return;
    }
    *frame += 1;
    if *frame == 1 {
        mark("first-frame");
    }
    // The loading screen goes once the warm-up is over.
    if !*started && warm.is_none_or(|w| w.done) {
        *started = true;
        mark("warm-up-done");
        page("kspsStarted", &[]);
    }
    let o = Object::new();
    let set = |k: &str, v: JsValue| {
        let _ = Reflect::set(&o, &k.into(), &v);
    };
    set("frame", (*frame as f64).into());
    set("paused", time.is_paused().into());
    if let Some(t) = tick {
        set("tick", (t.tick as f64).into());
        set("state", t.state.into());
        set("pos", t.pos.iter().map(|&v| JsValue::from(v)).collect::<Array>().into());
        set("buttons", t.buttons.into());
        set("stick", [t.stick_x, t.stick_y].iter().map(|&v| JsValue::from(v)).collect::<Array>().into());
    }
    if let Some(e) = engine {
        set("beach", e.beach.as_str().into());
    }
    set("touchMode", touch.is_some_and(|t| t.on).into());
    if let Some(env) = env {
        set("fullscreen", env.fullscreen.map_or(JsValue::NULL, JsValue::from));
        set("portrait", env.phone_portrait.into());
    }
    // The Fullscreen corner button's rect while it shows (the page enters
    // fullscreen on a release there), and whether the portrait panel shows.
    if let Some(s) = shown {
        let rect = s.corner.map_or(JsValue::NULL, |r| css_rect(r.min, r.size()).into());
        set("cornerRect", rect);
        set("cornerShown", s.corner.is_some().into());
        set("portraitPanel", s.panel.into());
    }
    // Where each shown menu row is (CSS px: x, y, width, height), for the
    // browser checks' taps: beach rows by index, then the extra rows by name.
    if sw.as_ref().is_some_and(|s| s.open) {
        let rects = Object::new();
        for (row, extra, node, at, vis) in &rows {
            let key = match (row, extra) {
                (Some(r), _) => r.0.to_string(),
                (_, Some(e)) => e.0.label().to_string(),
                _ => continue,
            };
            if !vis.get() || node.size.x <= 0.0 {
                continue;
            }
            let k = node.inverse_scale_factor;
            let (c, s) = (at.translation * k, node.size * k);
            let r: Array = [c.x - s.x / 2.0, c.y - s.y / 2.0, s.x, s.y].iter().map(|&v| JsValue::from(v)).collect();
            let _ = Reflect::set(&rects, &key.into(), &r);
        }
        set("menuRects", rects.into());
        let controls = card.iter().find(|(n, _, v)| v.get() && n.size.x > 0.0).map(|(n, at, _)| {
            let k = n.inverse_scale_factor;
            css_rect(at.translation * k - n.size * k / 2.0, n.size * k)
        });
        set("controlsRect", controls.map_or(JsValue::NULL, JsValue::from));
        // The rows' scrolling view: a row outside it is clipped.
        if let Ok((n, at)) = list.single() {
            let k = n.inverse_scale_factor;
            set("listRect", css_rect(at.translation * k - n.size * k / 2.0, n.size * k).into());
        }
    }
    if let Some(sw) = sw {
        set("menuFocus", sw.menu.focus.map_or(JsValue::NULL, |f| f.label().into()));
        set("menuOpen", sw.open.into());
        set("menuControls", sw.controls.into());
        set("menuCursor", (sw.menu.cursor as u32).into());
        set("menuCurrent", sw.menu.current.map_or(JsValue::NULL, |c| (c as u32).into()));
        set(
            "menu",
            sw.menu.entries.iter().map(|e| JsValue::from(e.id.as_str())).collect::<Array>().into(),
        );
    }
    page("kspsFrame", &[o.into()]);
}

/// A rect as the page reads one: `[x, y, width, height]`, CSS px.
fn css_rect(min: Vec2, size: Vec2) -> Array {
    [min.x, min.y, size.x, size.y].iter().map(|&v| JsValue::from(v)).collect()
}

/// `?measure=JAWS,INDOOR`: prepare each beach one item a step and log the
/// longest step of each stage (`window.__kspsMeasure` too), then drop its
/// files again.
async fn measure(data: &WebData, list: &str) {
    let gd: Arc<dyn GameData> = Arc::new(data.clone());
    let results = Array::new();
    for beach in list.split(',').filter(|b| !b.is_empty()) {
        let stash = beach_stash(&*gd, beach);
        let mut prep = Preparation::new(gd.clone(), &stash);
        let mut longest = Longest::default();
        let t = bevy::platform::time::Instant::now();
        let outcome = loop {
            if let Some(r) = step_items(&mut prep, &*gd, &mut longest) {
                break r;
            }
            sleep(20).await;
        };
        let worst = longest.worst().cloned().unwrap_or_default();
        let line = format!(
            "measure {beach}: {:?} in {:.0} ms; longest step {} {:.1} ms; each stage: {}",
            outcome,
            t.elapsed().as_secs_f64() * 1e3,
            worst.0,
            worst.1.as_secs_f64() * 1e3,
            longest.line()
        );
        info!("{line}");
        web_sys::console::log_1(&line.as_str().into());
        results.push(&line.into());
        if !beach.eq_ignore_ascii_case(BEACH) {
            data.evict_for_switch(beach, BEACH);
        }
    }
    let _ = Reflect::set(&js_sys::global(), &"__kspsMeasure".into(), &results);
}
