//! The pause menu's beach switch.
//!
//! Pausing (Esc / Start) opens a list of the beaches the beach map shows
//! (`BEACHDATA.DAT`'s rows whose stash is in the install, [`beach_entries`]).
//! Up / down (arrows or d-pad) move, Enter / A switches, Esc / Start
//! resumes. A row not yet checked against the real game says `beta`; a row
//! that could not be loaded says `couldn't load`, and choosing it again
//! retries.
//!
//! Preparing ([`Preparation`]): reading the stash, the texture index, the
//! decoded textures and converted meshes, in small steps. Natively the steps
//! run to completion on the async compute pool, and the menu prepares the
//! highlighted row and its neighbours (at most [`prefetch::CAP`]) while it is
//! open. In the browser ([`SwitchConfig::budget`]) they run on the main
//! thread a few milliseconds a frame, and the menu only asks for the
//! neighbours' files. The session's parts are read while preparing; the
//! session itself is built from them on the main thread at the switch
//! ([`SwitchConfig::make_session`]), which reads nothing.
//!
//! The latest choice wins: choosing a row drops every other preparation, so
//! two beaches never load at once. Selecting a prepared beach swaps it in at
//! once; one still being prepared shows a small spinning wheel until it is
//! ready. If it fails, the beach on screen stays. Resuming or switching drops
//! every preparation not chosen, and the old beach's entities, resources and
//! session go with the switch, which frees their assets (the handles are the
//! only owners); the files no beach on screen needs leave the install's
//! memory ([`GameData::evict`], [`evict_unneeded`]).

pub mod drift;
pub mod preparation;
pub mod switch_test;
mod ui;

#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use bevy::ecs::observer::Observer;
use bevy::ecs::resource::IsResource;
use bevy::ecs::system::RunSystemOnce;
use bevy::platform::time::Instant;
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task};
use bevy::window::PrimaryWindow;
use ksps_formats::beachdata::{Beach, Field};
use ksps_formats::engine::timeline::CHECKED_BEACHES;

pub use crate::menu;
use crate::menu::{BeachEntry, Extra, Menu};
pub use crate::prefetch;
pub use crate::viewer_types::{BeachGen, BeachOwned};
use crate::assets::LoadError;
use crate::data::{Data, GameData};
use crate::engine_res::{Engine, engine_model};
use crate::ride::{GameSeed, MakeSession};
pub use preparation::{Preparation, Prepared, Step, Timings};
pub use ui::{ControlsCard, ExtraRow, MenuList, MenuRow};

/// How the host starts a session and runs preparations.
#[derive(Resource, Clone)]
pub struct SwitchConfig {
    /// How the new beach's session is built.
    pub make_session: MakeSession,
    /// The seed for a new session.
    pub seed: fn() -> GameSeed,
    /// Prepare on the main thread, this long per frame (the browser);
    /// `None` runs each preparation to completion on the async compute pool.
    pub budget: Option<Duration>,
    /// Whether the open menu prepares the rows around the cursor (native),
    /// or only asks for their files (the browser, where preparing is on the
    /// main thread).
    pub prefetch_prepares: bool,
    /// The window title's prefix (`<prefix> — <stash file>`), if the title
    /// should follow the beach.
    pub window_title: Option<&'static str>,
}

/// The browser's per-frame preparation budget.
pub const WEB_BUDGET: Duration = Duration::from_millis(4);

impl Default for SwitchConfig {
    fn default() -> SwitchConfig {
        let web = cfg!(target_arch = "wasm32");
        SwitchConfig {
            make_session: crate::ride::fresh_session,
            seed: crate::ride::random_game_seed,
            budget: web.then_some(WEB_BUDGET),
            prefetch_prepares: !web,
            window_title: None,
        }
    }
}

/// What the host removes when a beach is forgotten, for resources only it
/// knows about.
#[derive(Resource, Default)]
pub struct ForgetHooks(pub Vec<fn(&mut World)>);

enum SlotState {
    /// Stepped on the main thread each frame.
    InFrame(Box<Preparation>),
    /// Running on the async compute pool; dropped, it stops at its next step.
    Task(Task<Result<Prepared, LoadError>>),
    Ready(Box<Prepared>),
    /// Its files asked for, nothing prepared (the browser's prefetch).
    Requested,
}

struct Slot {
    row: usize,
    state: SlotState,
    started: Instant,
}

impl Slot {
    fn ready(&self) -> bool {
        matches!(self.state, SlotState::Ready(_))
    }
    fn running(&self) -> bool {
        matches!(self.state, SlotState::InFrame(_) | SlotState::Task(_))
    }
}

/// The switch's state: a non-send resource on the main thread (a
/// preparation stepped in frame is not `Sync`).
pub struct BeachSwitch {
    pub menu: Menu,
    slots: Vec<Slot>,
    /// Whether the menu is showing (the clock is paused by the player).
    pub open: bool,
    /// The menu shows what the touch controls do, in place of its rows.
    pub controls: bool,
    /// The row chosen, waiting for its preparation.
    pub chosen: Option<usize>,
    /// Rows whose last preparation or session start failed.
    pub failed: HashSet<usize>,
    /// Frames to watch after a switch, for the frame-time report.
    watch: Option<(u32, f32, Instant)>,
    /// The first frame times after a switch, ms.
    first_frames: Vec<f32>,
    /// The longest frame while the menu was open and preparing, ms.
    open_worst: f32,
}

impl BeachSwitch {
    pub fn new(menu: Menu) -> BeachSwitch {
        BeachSwitch {
            menu,
            slots: Vec::new(),
            open: false,
            controls: false,
            chosen: None,
            failed: HashSet::new(),
            watch: None,
            first_frames: Vec::new(),
            open_worst: 0.0,
        }
    }

    /// The rows held (being prepared, prepared, or asked for).
    pub fn held_rows(&self) -> Vec<usize> {
        self.slots.iter().map(|s| s.row).collect()
    }

    /// The rows being prepared right now.
    pub fn running_rows(&self) -> Vec<usize> {
        self.slots.iter().filter(|s| s.running()).map(|s| s.row).collect()
    }

    /// Drop every preparation (resume, or after a switch).
    fn drop_all(&mut self) {
        self.slots.clear();
    }

    /// Prepared beaches held, ready.
    pub fn ready_count(&self) -> usize {
        self.slots.iter().filter(|s| s.ready()).count()
    }

    /// Choose `row`: the latest choice wins, so every other preparation is
    /// dropped; a row that failed is tried again.
    pub fn choose(&mut self, row: usize) {
        self.chosen = Some(row);
        self.failed.remove(&row);
        self.slots.retain(|s| s.row == row);
    }
}

/// Whether row `row` of `BEACHDATA.DAT` is on the real game's beach map:
/// column 43 is not 0, and it is not row 24 (`0x465f7b`, `0x46a520`,
/// `0x46a4e7`).
pub fn on_beach_map(row: usize, beach: &Beach) -> bool {
    let shown = match beach.fields.get(43) {
        Some(Field::Float(v)) => *v != 0.0,
        Some(Field::Int(v)) => *v != 0,
        Some(Field::Hex(v)) => *v != 0,
        _ => false,
    };
    row != 24 && shown
}

/// The menu's rows: `BEACHDATA.DAT`'s rows on the beach map whose stash is
/// in the install, in table order.
pub fn beach_entries(data: &dyn GameData) -> Vec<BeachEntry> {
    let table = crate::data::beachdata_in(data).unwrap_or_default();
    let rows: Vec<(String, String, String)> = table
        .iter()
        .enumerate()
        .filter(|(i, b)| on_beach_map(*i, b))
        .map(|(_, b)| {
            (
                b.stash().replace(' ', ""),
                b.id().to_string(),
                b.display_name().to_string(),
            )
        })
        .collect();
    let stem = |p: &Path| {
        p.file_stem()
            .map_or_else(String::new, |s| s.to_string_lossy().to_ascii_uppercase())
    };
    let stashes: Vec<PathBuf> = crate::data::list_in(data, "BEACHES", "st2")
        .into_iter()
        .map(PathBuf::from)
        .filter(|p| rows.iter().any(|(s, _, _)| stem(p).eq_ignore_ascii_case(s.trim())))
        .collect();
    menu::entries(&rows, &stashes)
}

/// Whether a beach's timeline has been checked against the real game (a row
/// that has not is marked `beta`).
pub fn checked(id: &str) -> bool {
    CHECKED_BEACHES.iter().any(|c| c.eq_ignore_ascii_case(id))
}

pub struct BeachSwitchPlugin;

/// The switch over the beaches `Data` has, the requested one current.
fn switch_for(world: &World) -> BeachSwitch {
    let entries = world.get_resource::<Data>().map(|d| beach_entries(&*d.0)).unwrap_or_default();
    let current = world
        .get_resource::<crate::viewer_types::Request>()
        .map(|r| PathBuf::from(&r.stash))
        .unwrap_or_default();
    BeachSwitch::new(Menu::new(entries, &current))
}

/// The switch made afresh once the data is in (a deferred start,
/// `crate::DeferredStart`: when the plugin was built there was none to list).
pub fn menu_for_the_data(world: &mut World) {
    let sw = switch_for(world);
    world.insert_non_send(sw);
}

impl Plugin for BeachSwitchPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<SwitchConfig>() {
            app.insert_resource(SwitchConfig::default());
        }
        let sw = switch_for(app.world());
        app.insert_non_send(sw)
            .init_resource::<MenuTap>()
            .init_resource::<crate::touch::TouchMode>()
            .init_resource::<crate::touch::TouchEnv>()
            .init_resource::<crate::touch::TouchTaps>()
            .init_resource::<crate::touch::FullscreenRequest>()
            .init_resource::<crate::touch::PortraitHold>()
            .init_resource::<BeachGen>()
            .init_resource::<ForgetHooks>()
            .add_systems(Startup, ui::spawn_menu)
            .add_systems(
                Update,
                (menu_input, run_prefetch, drive, ui::style_menu, ui::draw_menu, ui::scroll_menu, watch_frames)
                    .chain()
                    .run_if(engine_model),
            )
            // At the top of the frame, when no system has commands pending
            // against the beach about to be taken away.
            .add_systems(First, switch_when_ready.run_if(engine_model));
        // The host's dev runs, inserted before this plugin is built.
        if app.world().contains_resource::<drift::DriftSwitch>() {
            app.add_systems(Update, drift::run.before(menu_input).run_if(engine_model));
        }
        if app.world().contains_resource::<switch_test::SwitchTest>() {
            app.add_systems(Update, switch_test::run.before(menu_input).run_if(engine_model));
        }
    }
}

/// Load the beach named on the command line at start-up, marking what it
/// spawns (in place of running `load_mesh` directly).
pub fn first_load(world: &mut World) {
    load_marked(world);
}

/// Run `load_mesh` and mark every entity it spawned [`BeachOwned`].
fn load_marked(world: &mut World) {
    let before: HashSet<Entity> = world.query::<Entity>().iter(world).collect();
    if let Err(e) = world.run_system_once(crate::assets::load_mesh) {
        error!("beach load: {e}");
    }
    // Resources are entities too; they are removed by type, not despawned.
    let new: Vec<Entity> = world
        .query_filtered::<Entity, (Without<IsResource>, Without<Observer>)>()
        .iter(world)
        .filter(|e| !before.contains(e))
        .collect();
    for e in new {
        world.entity_mut(e).insert(BeachOwned);
    }
}

// ---------------------------------------------------------------------------
// Input, prefetch and preparing
// ---------------------------------------------------------------------------

/// A row tapped or clicked (`ui`), taken by [`menu_input`].
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub enum MenuTap {
    #[default]
    None,
    Beach(usize),
    Extra(Extra),
    /// The controls view was tapped: back to the rows.
    CloseControls,
}

/// The rows above the beaches now: Resume and Controls in touch mode, Exit
/// fullscreen while fullscreen.
pub fn extras(touch: bool, fullscreen: Option<bool>) -> Vec<Extra> {
    let mut v = Vec::new();
    if touch {
        v.push(Extra::Resume);
        v.push(Extra::Controls);
    }
    if fullscreen == Some(true) {
        v.push(Extra::ExitFullscreen);
    }
    v
}

#[allow(clippy::too_many_arguments)]
fn menu_input(
    mut sw: NonSendMut<BeachSwitch>,
    time: Res<Time<Virtual>>,
    input: Res<crate::input::PlayerInput>,
    data: Option<Res<Data>>,
    mode: Res<crate::touch::TouchMode>,
    env: Res<crate::touch::TouchEnv>,
    mut tap: ResMut<MenuTap>,
    mut taps: ResMut<crate::touch::TouchTaps>,
    mut fullscreen: ResMut<crate::touch::FullscreenRequest>,
    hold: Option<Res<crate::touch::PortraitHold>>,
) {
    let tapped = std::mem::take(&mut *tap);
    // The portrait panel's pause is not the player's: no menu, no fetching.
    let paused = time.is_paused() && !hold.is_some_and(|h| h.0);
    if paused != sw.open {
        sw.open = paused;
        sw.controls = false;
        if paused {
            sw.menu.reset_cursor();
        } else {
            // Resumed: nothing prepared is kept.
            sw.chosen = None;
            sw.drop_all();
            if let Some(data) = data.as_deref() {
                evict_unneeded(&sw, &*data.0);
            }
        }
    }
    if !sw.open {
        return;
    }
    let extras = extras(mode.on, env.fullscreen);
    sw.menu.drop_hidden_focus(&extras);
    // The controls view: a tap, or a menu key, goes back to the rows.
    if sw.controls {
        if !mode.on || tapped == MenuTap::CloseControls || input.select || input.menu_up || input.menu_down {
            sw.controls = false;
        }
        return;
    }
    if input.menu_up {
        sw.menu.up_with(&extras);
    }
    if input.menu_down {
        sw.menu.down_with(&extras);
    }
    let chosen = match tapped {
        MenuTap::Beach(row) if row < sw.menu.entries.len() => {
            sw.menu.focus = None;
            sw.menu.cursor = row;
            Some(MenuTap::Beach(row))
        }
        MenuTap::Extra(e) if extras.contains(&e) => Some(MenuTap::Extra(e)),
        _ if input.select => Some(match sw.menu.focus {
            Some(e) => MenuTap::Extra(e),
            None => MenuTap::Beach(sw.menu.cursor),
        }),
        _ => None,
    };
    match chosen {
        Some(MenuTap::Beach(row)) => sw.choose(row),
        Some(MenuTap::Extra(Extra::Resume)) => taps.pause = true,
        Some(MenuTap::Extra(Extra::Controls)) => sw.controls = true,
        Some(MenuTap::Extra(Extra::ExitFullscreen)) => fullscreen.0 = true,
        _ => {}
    }
}

fn start_preparing(data: &Arc<dyn GameData>, stash: &str, budget: Option<Duration>) -> SlotState {
    let mut prep = Preparation::new(data.clone(), stash);
    if budget.is_some() {
        return SlotState::InFrame(Box::new(prep));
    }
    let task = AsyncComputeTaskPool::get().spawn(async move {
        loop {
            match prep.step(Duration::from_millis(20)) {
                // Natively a file is there or it is not: one that is not
                // ready never will be (as `Preparation::run`).
                Step::Working if prep.waiting() => {
                    let missing = prep.not_ready().unwrap_or(prep.stash()).to_string();
                    return Err(LoadError::Missing(missing));
                }
                Step::Working => bevy::tasks::futures_lite::future::yield_now().await,
                Step::Done(p) => return Ok(p),
                Step::Failed(e) => return Err(e),
            }
        }
    });
    SlotState::Task(task)
}

fn run_prefetch(
    mut sw: NonSendMut<BeachSwitch>,
    data: Option<Res<Data>>,
    cfg: Res<SwitchConfig>,
    warm: Option<Res<crate::warm_up::WarmUp>>,
) {
    // The warm-up holds the clock too, but no one opened the menu: nothing
    // is fetched for it (the browser's start would download beaches it then
    // drops).
    if !sw.open || warm.is_some_and(|w| w.holds_clock()) {
        return;
    }
    let Some(data) = data else { return };
    let sw = &mut *sw;
    // A choice waiting: only it. Else the rows around the cursor.
    let wanted = match sw.chosen {
        Some(c) if Some(c) != sw.menu.current => vec![c],
        Some(_) => Vec::new(),
        None => prefetch::wanted(
            sw.menu.entries.len(),
            sw.menu.cursor,
            sw.menu.current,
            prefetch::CAP,
        ),
    };
    let held = sw.held_rows();
    for row in prefetch::evict(&held, &wanted) {
        sw.slots.retain(|s| s.row != row);
    }
    for row in wanted {
        let Some(entry) = sw.menu.entries.get(row) else { continue };
        let stash = entry.stash.to_string_lossy().replace('\\', "/");
        let prepare = Some(row) == sw.chosen || cfg.prefetch_prepares;
        match sw.slots.iter_mut().find(|s| s.row == row) {
            Some(slot) if prepare && matches!(slot.state, SlotState::Requested) => {
                slot.state = start_preparing(&data.0, &stash, cfg.budget);
                slot.started = Instant::now();
            }
            Some(_) => {}
            // A row that failed is not tried again until it is chosen.
            None if sw.failed.contains(&row) => {}
            None => {
                let state = if prepare {
                    start_preparing(&data.0, &stash, cfg.budget)
                } else {
                    data.0.request(&stash);
                    SlotState::Requested
                };
                sw.slots.push(Slot {
                    row,
                    state,
                    started: Instant::now(),
                });
            }
        }
    }
}

/// Step the preparations on the main thread (within the budget) and collect
/// what the workers finished.
fn drive(mut sw: NonSendMut<BeachSwitch>, cfg: Res<SwitchConfig>) {
    let sw = &mut *sw;
    let frame = Instant::now();
    let budget = cfg.budget.unwrap_or(Duration::ZERO);
    // The chosen row first.
    let chosen = sw.chosen;
    sw.slots.sort_by_key(|s| Some(s.row) != chosen);
    let mut failed = Vec::new();
    for slot in &mut sw.slots {
        let result = match &mut slot.state {
            SlotState::InFrame(p) => {
                let left = budget.saturating_sub(frame.elapsed());
                if left.is_zero() {
                    continue;
                }
                match p.step(left) {
                    Step::Working => continue,
                    Step::Done(p) => Ok(p),
                    Step::Failed(e) => Err(e),
                }
            }
            SlotState::Task(t) => {
                if !t.is_finished() {
                    continue;
                }
                match bevy::tasks::block_on(bevy::tasks::poll_once(t)) {
                    Some(r) => r,
                    None => continue,
                }
            }
            _ => continue,
        };
        let name = sw.menu.entries.get(slot.row).map_or("", |e| e.id.as_str());
        match result {
            Ok(p) => {
                info!(
                    "beach switch: {name} ready in {:.0} ms over {} step(s) (fetch {:.0}, read {:.0}, \
                     index {:.0}, textures + meshes {:.0}); holds {:.1} MB",
                    slot.started.elapsed().as_secs_f64() * 1e3,
                    p.timings.steps,
                    p.timings.fetch.as_secs_f64() * 1e3,
                    p.timings.read.as_secs_f64() * 1e3,
                    p.timings.index.as_secs_f64() * 1e3,
                    p.timings.items.as_secs_f64() * 1e3,
                    p.bytes() as f64 / 1048576.0
                );
                slot.state = SlotState::Ready(Box::new(p));
            }
            Err(e) => {
                warn!("beach switch: {name} couldn't load: {e}");
                failed.push(slot.row);
            }
        }
    }
    for row in failed {
        sw.slots.retain(|s| s.row != row);
        sw.failed.insert(row);
        if sw.chosen == Some(row) {
            sw.chosen = None;
        }
    }
}

/// The files to drop from memory when only the beach on screen is needed:
/// every menu beach's files ([`GameData::beach_files`]) but the current
/// beach's, and never a surfer's (`SURFERS/`). What no beach names (the
/// shared files) is never a candidate. Sorted, without repeats.
pub fn unneeded_files(sw: &BeachSwitch, data: &dyn GameData) -> Vec<String> {
    let norm = |p: &str| p.replace('\\', "/");
    let key = |p: &str| norm(p).to_ascii_uppercase();
    let stash = |i: usize| sw.menu.entries.get(i).map(|e| norm(&e.stash.to_string_lossy()));
    let keep: HashSet<String> = sw
        .menu
        .current
        .and_then(stash)
        .map(|s| data.beach_files(&s).iter().map(|f| key(f)).collect())
        .unwrap_or_default();
    let mut out: Vec<String> = (0..sw.menu.entries.len())
        .filter_map(stash)
        .flat_map(|s| data.beach_files(&s))
        .filter(|f| !keep.contains(&key(f)) && !key(f).starts_with("SURFERS/"))
        .map(|f| norm(&f))
        .collect();
    out.sort_by_key(|f| key(f));
    out.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    out
}

/// Ask the install to drop [`unneeded_files`].
pub fn evict_unneeded(sw: &BeachSwitch, data: &dyn GameData) {
    for f in unneeded_files(sw, data) {
        data.evict(&f);
    }
}

// ---------------------------------------------------------------------------
// The switch
// ---------------------------------------------------------------------------

fn switch_when_ready(world: &mut World) {
    let taken = {
        let Some(mut sw) = world.get_non_send_mut::<BeachSwitch>() else { return };
        let Some(row) = sw.chosen else { return };
        if Some(row) == sw.menu.current {
            // The beach on screen: just resume.
            sw.chosen = None;
            None
        } else {
            match sw.slots.iter().position(|s| s.row == row && s.ready()) {
                Some(i) => {
                    let mut slot = sw.slots.swap_remove(i);
                    match std::mem::replace(&mut slot.state, SlotState::Requested) {
                        SlotState::Ready(p) => Some((row, p)),
                        _ => None,
                    }
                }
                None => return,
            }
        }
    };
    if let Some((row, prepared)) = taken {
        // The session first: a beach without one cannot be ridden, and the
        // beach on screen stays.
        let cfg = world.get_resource::<SwitchConfig>().cloned().unwrap_or_default();
        let t = Instant::now();
        let Prepared {
            stash,
            beach,
            index,
            record,
            parts,
            clip_names,
            ..
        } = *prepared;
        let engine = crate::ride::start_from_parts(parts, clip_names, (cfg.seed)(), cfg.make_session);
        let session = t.elapsed();
        let engine = match engine {
            Ok(e) => e,
            Err(e) => {
                warn!("beach switch: no session on {beach} ({e}); staying");
                if let Some(mut sw) = world.get_non_send_mut::<BeachSwitch>() {
                    sw.failed.insert(row);
                    sw.chosen = None;
                }
                return;
            }
        };
        let t = Instant::now();
        swap_in(world, stash, index, record, engine, cfg.window_title);
        let took = t.elapsed();
        if let Some(mut sw) = world.get_non_send_mut::<BeachSwitch>() {
            sw.menu.current = Some(row);
            sw.chosen = None;
            sw.watch = Some((0, 0.0, Instant::now()));
            let name = sw.menu.entries.get(row).map_or(String::new(), |e| e.name.clone());
            info!(
                "beach switch: {name} swapped in on the main thread in {:.1} ms (session {:.1} ms){}",
                took.as_secs_f64() * 1e3,
                session.as_secs_f64() * 1e3,
                switch_test::memory_note()
            );
        }
    }
    resume(world);
}

/// Close the menu and run the clock again; every preparation goes, and the
/// beaches not on screen leave the install's memory.
fn resume(world: &mut World) {
    if let Some(mut sw) = world.get_non_send_mut::<BeachSwitch>() {
        sw.drop_all();
        sw.open = false;
    }
    let data = world.get_resource::<Data>().cloned();
    if let (Some(sw), Some(data)) = (world.get_non_send::<BeachSwitch>(), data) {
        evict_unneeded(sw, &*data.0);
    }
    if let Some(mut time) = world.get_resource_mut::<Time<Virtual>>() {
        time.unpause();
    }
    let mut banner = world.query_filtered::<&mut Visibility, With<crate::pause::PauseBanner>>();
    for mut v in banner.iter_mut(world) {
        *v = Visibility::Hidden;
    }
}

/// Take the old beach away and put the prepared one in its place.
fn swap_in(
    world: &mut World,
    stash: String,
    index: crate::textures::TextureIndex,
    record: crate::prepare::Record,
    engine: Engine,
    title: Option<&str>,
) {
    // The 3D camera stays (the mirror renders it to its image); the new load
    // spawns its own, whose projection it takes.
    let old_cams: Vec<Entity> = world
        .query_filtered::<Entity, With<Camera3d>>()
        .iter(world)
        .collect();
    let owned: Vec<Entity> = world
        .query_filtered::<Entity, (With<BeachOwned>, Without<Camera3d>)>()
        .iter(world)
        .collect();
    for e in owned {
        if let Ok(em) = world.get_entity_mut(e) {
            em.despawn();
        }
    }
    forget_beach_resources(world);
    crate::ride::replace_engine(world, engine);
    if let Some(mut view) = world.get_resource_mut::<crate::viewer_types::View>() {
        view.cam = crate::chase_cam::ChaseCam::default();
        view.chase_look = Vec2::ZERO;
    }
    if let Some(mut req) = world.get_resource_mut::<crate::viewer_types::Request>() {
        req.stash.clone_from(&stash);
    }
    world.insert_resource(crate::assets::ProvidedIndex(Some(index)));
    crate::prepare::with_replay(record, || load_marked(world));
    world.remove_resource::<crate::assets::ProvidedIndex>();
    let misses = crate::prepare::take_misses();
    if !misses.is_empty() {
        info!("beach switch: {} item(s) not prepared, computed at the swap", misses.len());
    }
    // Keep the old camera; give it the new one's projection and place.
    let new_cams: Vec<Entity> = world
        .query_filtered::<Entity, With<Camera3d>>()
        .iter(world)
        .filter(|e| !old_cams.contains(e))
        .collect();
    if let (Some(&old), Some(&new)) = (old_cams.first(), new_cams.first()) {
        let proj = world.get::<Projection>(new).cloned();
        let place = world.get::<Transform>(new).copied();
        if let Some(p) = proj {
            world.entity_mut(old).insert(p);
        }
        if let Some(t) = place {
            world.entity_mut(old).insert(t);
        }
        for e in new_cams {
            world.despawn(e);
        }
    }
    world.resource_mut::<BeachGen>().0 += 1;
    if let Some(prefix) = title {
        let file = stash.rsplit('/').next().unwrap_or(&stash);
        let title = format!("{prefix} — {file}");
        let mut windows = world.query_filtered::<&mut Window, With<PrimaryWindow>>();
        for mut w in windows.iter_mut(world) {
            w.title.clone_from(&title);
        }
    }
}

/// Remove the resources a beach load inserts, so a resource the next beach
/// does not insert (a demo, a rider light, the foam) is not left over.
fn forget_beach_resources(world: &mut World) {
    use crate::viewer_types::{AMBIENT_BRIGHTNESS, AssetIndex, Framing, WaveFraming};
    world.remove_resource::<crate::wave::Timeline>();
    world.remove_resource::<crate::wave::WaveOscillators>();
    world.remove_resource::<crate::spray::Spray>();
    world.remove_resource::<WaveFraming>();
    world.remove_resource::<Framing>();
    world.remove_resource::<AssetIndex>();
    world.remove_resource::<crate::look::rider::RiderLight>();
    world.remove_resource::<crate::wave::BreakCurves>();
    // The look's per-row inputs: a load that takes the no-scene path
    // inserts neither, and must not keep the last beach's row or flare.
    world.remove_resource::<crate::viewer_types::BeachRow>();
    world.remove_resource::<crate::look::flare::FlareSource>();
    crate::look::flare::forget(world);
    // A beach with no shipped demo inserts none: the last beach's must not
    // stay (its recording would play, or name the surfer, on this one).
    world.remove_resource::<crate::demo::Demo>();
    let hooks = world.get_resource::<ForgetHooks>().map(|h| h.0.clone()).unwrap_or_default();
    for hook in hooks {
        hook(world);
    }
    world.remove_resource::<crate::wave::WarpState>();
    world.remove_resource::<crate::wave::Foam>();
    world.remove_resource::<crate::game_types::RiderClips>();
    world.remove_resource::<crate::anim::Rig>();
    crate::look::spray::forget(world);
    world.insert_resource(GlobalAmbientLight {
        brightness: AMBIENT_BRIGHTNESS,
        ..default()
    });
}

/// The frames after a switch, for the hitch report: the longest of the next
/// 30 real frames.
fn watch_frames(mut sw: NonSendMut<BeachSwitch>, real: Res<Time<Real>>) {
    let dt = real.delta_secs() * 1e3;
    if sw.open && sw.slots.iter().any(Slot::running) {
        sw.open_worst = sw.open_worst.max(dt);
    } else if !sw.open && sw.open_worst > 0.0 {
        info!(
            "beach switch: longest frame while preparing in the background {:.1} ms",
            sw.open_worst
        );
        sw.open_worst = 0.0;
    }
    let Some((n, worst, since)) = sw.watch else { return };
    let worst = worst.max(dt);
    if n < 8 {
        sw.first_frames.push(dt);
    }
    if n >= 30 {
        info!(
            "beach switch: longest frame in the 30 after the switch {worst:.1} ms ({:.2} s); first frames {:?} ms",
            since.elapsed().as_secs_f32(),
            sw.first_frames.iter().map(|f| f.round() as i32).collect::<Vec<_>>()
        );
        sw.first_frames.clear();
        sw.watch = None;
    } else {
        sw.watch = Some((n + 1, worst, since));
    }
}
