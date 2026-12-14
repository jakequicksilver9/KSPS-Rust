//! The pause menu's beach switch.
//!
//! Pausing (Esc / Start) opens a list of every beach the data holds
//! (`BEACHDATA.DAT`'s rows whose `BEACHES/*.ST2` exists, by their display
//! names). Up / down (arrows or d-pad) move, Enter / A switches, Esc / Start
//! resumes.
//!
//! Memory: while riding, only the beach on screen is held. While the menu is
//! open, the highlighted beach and its neighbours (at most [`prefetch::CAP`])
//! are prepared on worker threads (`prepare`: the session, the texture
//! index, the decoded textures and converted meshes). Selecting a prepared
//! beach swaps it in at once; selecting one still being prepared shows a
//! small spinning wheel until it is ready. Resuming or switching drops every
//! preparation not chosen, and the old beach's entities, resources and
//! session go with the switch, which frees their assets (the handles are the
//! only owners).

pub mod menu;
mod drift;
mod measure;
pub mod prefetch;
pub mod prepare;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

use bevy::platform::time::Instant;

use bevy::ecs::observer::Observer;
use bevy::ecs::resource::IsResource;
use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::*;
use bevy::text::FontSize;
use bevy::window::PrimaryWindow;

use menu::Menu;
use prepare::Prepared;

/// Marks every entity a beach load spawned, so a switch can take the beach
/// away again.
#[derive(Component, Default)]
pub struct BeachOwned;

/// Bumped by every switch: systems that load something once per beach watch
/// it change (`look::sky`, `look::spray`).
#[derive(Resource, Default)]
pub struct BeachGen(pub u64);

enum SlotState {
    Running {
        cancel: Arc<AtomicBool>,
        rx: Receiver<Option<Prepared>>,
        started: Instant,
    },
    Ready(Box<Prepared>),
    /// The worker gave up (cancelled, or the stash is not a beach).
    Failed,
}

struct Slot {
    row: usize,
    state: SlotState,
}

impl Slot {
    fn ready(&self) -> bool {
        matches!(self.state, SlotState::Ready(_))
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        if let SlotState::Running { cancel, .. } = &self.state {
            cancel.store(true, Ordering::Relaxed);
        }
    }
}

/// The switch's state. Not `Send + Sync` (a preparation's record holds
/// `Send`-only values), so a non-send resource on the main thread.
pub struct BeachSwitch {
    pub menu: Menu,
    root: PathBuf,
    slots: Vec<Slot>,
    /// Whether the menu is showing (the clock is paused).
    open: bool,
    /// The row chosen, waiting for its preparation.
    chosen: Option<usize>,
    /// Frames to watch after a switch, for the frame-time report.
    watch: Option<(u32, f32, Instant)>,
    /// The first frame times after a switch, ms.
    first_frames: Vec<f32>,
    /// The longest frame while the menu was open and preparing, ms.
    open_worst: f32,
}

impl BeachSwitch {
    fn held_rows(&self) -> Vec<usize> {
        self.slots.iter().map(|s| s.row).collect()
    }

    /// Drop every preparation (resume, or after a switch).
    fn drop_all(&mut self) {
        self.slots.clear();
    }

    /// Prepared beaches held, ready.
    pub fn ready_count(&self) -> usize {
        self.slots.iter().filter(|s| s.ready()).count()
    }
}

/// The beach rows from the data: `BEACHDATA.DAT` and `BEACHES/*.ST2`.
fn beach_entries(root: &std::path::Path) -> Vec<menu::BeachEntry> {
    let dir = root.join("BEACHES");
    let mut stashes: Vec<PathBuf> = crate::data::read_dir(&dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("st2")))
                .collect()
        })
        .unwrap_or_default();
    stashes.sort();
    let rows: Vec<(String, String, String)> = crate::find_beachdata(root)
        .unwrap_or_default()
        .iter()
        .map(|b| {
            (
                b.stash().replace(' ', ""),
                b.id().to_string(),
                b.display_name().to_string(),
            )
        })
        .collect();
    menu::entries(&rows, &stashes)
}

/// What the host removes when a beach is forgotten, for resources only it knows
/// about (the older rider model's `Surfer`, the demo player).
#[derive(Resource, Default)]
pub struct ForgetHooks(pub Vec<fn(&mut World)>);

pub struct BeachSwitchPlugin;

impl Plugin for BeachSwitchPlugin {
    fn build(&self, app: &mut App) {
        let root = crate::data_root();
        let current = app
            .world()
            .get_resource::<crate::Request>()
            .map(|r| r.stash.clone())
            .unwrap_or_default();
        let menu = Menu::new(beach_entries(&root), &current);
        app.insert_non_send(BeachSwitch {
            menu,
            root,
            slots: Vec::new(),
            open: false,
            chosen: None,
            watch: None,
            first_frames: Vec::new(),
            open_worst: 0.0,
        })
        .init_resource::<BeachGen>()
        .init_resource::<ForgetHooks>()
        .add_systems(Startup, spawn_menu)
        .add_systems(
            Update,
            (menu_input, run_prefetch, draw_menu, watch_frames)
                .chain()
                .run_if(crate::engine_mode::engine_model),
        )
        // At the top of the frame, when no system has commands pending
        // against the beach about to be taken away.
        .add_systems(
            First,
            switch_when_ready.run_if(crate::engine_mode::engine_model),
        );
        if let Some(d) = drift::DriftSwitch::from_env() {
            app.insert_resource(d).add_systems(
                Update,
                drift::run
                    .before(menu_input)
                    .run_if(crate::engine_mode::engine_model),
            );
        }
        if let Some(test) = SwitchTest::from_env() {
            app.insert_resource(test).add_systems(
                Update,
                run_switch_test
                    .before(menu_input)
                    .run_if(crate::engine_mode::engine_model),
            );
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
    if let Err(e) = world.run_system_once(crate::load_mesh) {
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
// Input and prefetch
// ---------------------------------------------------------------------------

fn menu_input(
    mut sw: NonSendMut<BeachSwitch>,
    time: Res<Time<Virtual>>,
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
) {
    let paused = time.is_paused();
    if paused != sw.open {
        sw.open = paused;
        if paused {
            sw.menu.reset_cursor();
        } else {
            // Resumed: nothing prepared is kept.
            sw.chosen = None;
            sw.drop_all();
        }
    }
    if !sw.open || sw.chosen.is_some() {
        return;
    }
    let pad = |b: GamepadButton| pads.iter().any(|p| p.just_pressed(b));
    if keys.just_pressed(KeyCode::ArrowUp) || pad(GamepadButton::DPadUp) {
        sw.menu.up();
    }
    if keys.just_pressed(KeyCode::ArrowDown) || pad(GamepadButton::DPadDown) {
        sw.menu.down();
    }
    if keys.just_pressed(KeyCode::Enter)
        || keys.just_pressed(KeyCode::NumpadEnter)
        || pad(GamepadButton::South)
    {
        sw.chosen = Some(sw.menu.cursor);
    }
}

fn run_prefetch(mut sw: NonSendMut<BeachSwitch>) {
    if !sw.open {
        return;
    }
    let sw = &mut *sw;
    // The chosen row stays wanted until it is swapped in.
    let mut wanted = prefetch::wanted(
        sw.menu.entries.len(),
        sw.menu.cursor,
        sw.menu.current,
        prefetch::CAP,
    );
    if let Some(c) = sw.chosen
        && Some(c) != sw.menu.current
        && !wanted.contains(&c)
    {
        wanted.insert(0, c);
        wanted.truncate(prefetch::CAP);
    }
    let held = sw.held_rows();
    for row in prefetch::evict(&held, &wanted) {
        sw.slots.retain(|s| s.row != row);
    }
    for row in prefetch::start(&held, &wanted) {
        let Some(entry) = sw.menu.entries.get(row) else { continue };
        let (tx, rx) = std::sync::mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let (root, stash, flag) = (sw.root.clone(), entry.stash.clone(), cancel.clone());
        let spawned = std::thread::Builder::new()
            .name(format!("beach-prep {}", entry.id))
            .spawn(move || {
                let _ = tx.send(prepare::prepare(&root, &stash, &flag));
            });
        if let Err(e) = spawned {
            error!("cannot start preparing {}: {e}", entry.id);
            continue;
        }
        sw.slots.push(Slot {
            row,
            state: SlotState::Running {
                cancel,
                rx,
                started: Instant::now(),
            },
        });
    }
    for slot in &mut sw.slots {
        let SlotState::Running { rx, started, .. } = &slot.state else { continue };
        let next = match rx.try_recv() {
            Ok(Some(p)) => {
                let name = sw.menu.entries.get(slot.row).map_or("", |e| e.id.as_str());
                info!(
                    "beach switch: {name} ready in {:.0} ms on a worker (session {:.0}, index {:.0}, \
                     textures + meshes {:.0}); holds {:.1} MB",
                    started.elapsed().as_secs_f64() * 1e3,
                    p.timings.session.as_secs_f64() * 1e3,
                    p.timings.index.as_secs_f64() * 1e3,
                    p.timings.record.as_secs_f64() * 1e3,
                    p.bytes() as f64 / 1048576.0
                );
                if p.engine.is_some() {
                    SlotState::Ready(Box::new(p))
                } else {
                    warn!("beach switch: {name} has no session; it cannot be ridden");
                    SlotState::Failed
                }
            }
            Ok(None) | Err(TryRecvError::Disconnected) => SlotState::Failed,
            Err(TryRecvError::Empty) => continue,
        };
        slot.state = next;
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
            match sw.slots.iter().position(|s| s.row == row) {
                Some(i) if sw.slots[i].ready() => {
                    let mut slot = sw.slots.swap_remove(i);
                    match std::mem::replace(&mut slot.state, SlotState::Failed) {
                        SlotState::Ready(p) => Some((row, p)),
                        _ => None,
                    }
                }
                Some(i) if matches!(sw.slots[i].state, SlotState::Failed) => {
                    // Cannot be ridden: stay, and let the menu say so.
                    sw.chosen = None;
                    return;
                }
                _ => return,
            }
        }
    };
    if let Some((row, prepared)) = taken {
        let t = Instant::now();
        swap_in(world, *prepared);
        let took = t.elapsed();
        if let Some(mut sw) = world.get_non_send_mut::<BeachSwitch>() {
            sw.menu.current = Some(row);
            sw.chosen = None;
            sw.watch = Some((0, 0.0, Instant::now()));
            let name = sw.menu.entries.get(row).map_or(String::new(), |e| e.name.clone());
            info!(
                "beach switch: {name} swapped in on the main thread in {:.1} ms{}",
                took.as_secs_f64() * 1e3,
                memory_note()
            );
        }
    }
    // Resume: every other preparation goes.
    if let Some(mut sw) = world.get_non_send_mut::<BeachSwitch>() {
        sw.drop_all();
        sw.open = false;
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
fn swap_in(world: &mut World, prepared: Prepared) {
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
    let Prepared {
        stash,
        index,
        record,
        engine,
        ..
    } = prepared;
    if let Some(engine) = engine {
        crate::engine_mode::replace_engine(world, engine.into_inner());
    }
    if let Some(mut view) = world.get_resource_mut::<crate::View>() {
        view.cam = crate::chase_cam::ChaseCam::default();
        view.chase_look = Vec2::ZERO;
    }
    if let Some(mut req) = world.get_resource_mut::<crate::Request>() {
        req.stash = stash.clone();
    }
    world.insert_resource(prepare::ProvidedIndex(Some(index)));
    prepare::with_replay(record, || load_marked(world));
    world.remove_resource::<prepare::ProvidedIndex>();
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
    let title = format!(
        "KSPS viewer — {}",
        stash.file_name().unwrap_or_default().to_string_lossy()
    );
    let mut windows = world.query_filtered::<&mut Window, With<PrimaryWindow>>();
    for mut w in windows.iter_mut(world) {
        w.title.clone_from(&title);
    }
}

/// Remove the resources a beach load inserts, so a resource the next beach
/// does not insert (a demo, a rider light, the foam) is not left over.
fn forget_beach_resources(world: &mut World) {
    world.remove_resource::<crate::wave::Timeline>();
    world.remove_resource::<crate::wave::WaveOscillators>();
    world.remove_resource::<crate::spray::Spray>();
    world.remove_resource::<crate::WaveFraming>();
    world.remove_resource::<crate::Framing>();
    world.remove_resource::<crate::AssetIndex>();
    world.remove_resource::<crate::look::rider::RiderLight>();
    world.remove_resource::<crate::wave::BreakCurves>();
    let hooks = world.get_resource::<ForgetHooks>().map(|h| h.0.clone()).unwrap_or_default();
    for hook in hooks {
        hook(world);
    }
    world.remove_resource::<crate::wave::WarpState>();
    world.remove_resource::<crate::wave::Foam>();
    world.remove_resource::<crate::Tricks>();
    world.remove_resource::<crate::Sounds>();
    world.remove_resource::<crate::RiderClips>();
    world.remove_resource::<crate::anim::Rig>();
    crate::look::spray::forget(world);
    world.insert_resource(GlobalAmbientLight {
        brightness: crate::AMBIENT_BRIGHTNESS,
        ..default()
    });
}

// ---------------------------------------------------------------------------
// The menu on screen
// ---------------------------------------------------------------------------

#[derive(Component)]
struct MenuPanel;

#[derive(Component)]
struct MenuRow(usize);

#[derive(Component)]
struct Wheel;

#[derive(Component)]
struct MenuStatus;

const ROW_COLOUR: Color = Color::srgb(0.85, 0.88, 0.92);
const HIGHLIGHT: Color = Color::srgb(1.0, 0.85, 0.3);
const CURRENT: Color = Color::srgb(0.55, 0.85, 1.0);

fn spawn_menu(mut commands: Commands, sw: NonSend<BeachSwitch>) {
    let panel = commands
        .spawn((
            MenuPanel,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(40.0),
                right: Val::Px(40.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(12.0)),
                row_gap: Val::Px(2.0),
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.05, 0.08, 0.82)),
            Visibility::Hidden,
        ))
        .id();
    commands.spawn((
        Text::new("Beach  -  up / down, Enter / A to go"),
        TextFont {
            font_size: FontSize::Px(16.0),
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            margin: UiRect::bottom(Val::Px(6.0)),
            ..default()
        },
        ChildOf(panel),
    ));
    for (i, e) in sw.menu.entries.iter().enumerate() {
        commands.spawn((
            MenuRow(i),
            Text::new(e.name.clone()),
            TextFont {
                font_size: FontSize::Px(15.0),
                ..default()
            },
            TextColor(ROW_COLOUR),
            ChildOf(panel),
        ));
    }
    let status = commands
        .spawn((
            Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: Val::Px(8.0),
                margin: UiRect::top(Val::Px(6.0)),
                min_height: Val::Px(22.0),
                ..default()
            },
            ChildOf(panel),
        ))
        .id();
    // The wheel: a ring with one bright quarter, turned each frame.
    commands.spawn((
        Wheel,
        Node {
            width: Val::Px(18.0),
            height: Val::Px(18.0),
            border: UiRect::all(Val::Px(3.0)),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BorderColor {
            top: Color::WHITE,
            right: Color::srgba(1.0, 1.0, 1.0, 0.2),
            bottom: Color::srgba(1.0, 1.0, 1.0, 0.2),
            left: Color::srgba(1.0, 1.0, 1.0, 0.2),
        },
        UiTransform::default(),
        Visibility::Hidden,
        ChildOf(status),
    ));
    commands.spawn((
        MenuStatus,
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(13.0),
            ..default()
        },
        TextColor(Color::srgb(0.8, 0.8, 0.8)),
        ChildOf(status),
    ));
}

#[allow(clippy::type_complexity)]
fn draw_menu(
    sw: NonSend<BeachSwitch>,
    real: Res<Time<Real>>,
    mut panel: Query<&mut Visibility, (With<MenuPanel>, Without<Wheel>)>,
    mut rows: Query<(&MenuRow, &mut TextColor, &mut Text), Without<MenuStatus>>,
    mut wheel: Query<(&mut Visibility, &mut UiTransform), (With<Wheel>, Without<MenuPanel>)>,
    mut status: Query<&mut Text, (With<MenuStatus>, Without<MenuRow>)>,
) {
    let show = sw.open;
    for mut v in &mut panel {
        let want = if show { Visibility::Visible } else { Visibility::Hidden };
        if *v != want {
            *v = want;
        }
    }
    if !show {
        return;
    }
    for (row, mut colour, mut text) in &mut rows {
        let e = &sw.menu.entries[row.0];
        let here = sw.menu.current == Some(row.0);
        let want_colour = if row.0 == sw.menu.cursor {
            HIGHLIGHT
        } else if here {
            CURRENT
        } else {
            ROW_COLOUR
        };
        if colour.0 != want_colour {
            colour.0 = want_colour;
        }
        let mark = if row.0 == sw.menu.cursor { "> " } else { "  " };
        let want = format!("{mark}{}{}", e.name, if here { "  (here)" } else { "" });
        if text.0 != want {
            text.0 = want;
        }
    }
    let waiting = sw.chosen.is_some();
    let failed = sw
        .slots
        .iter()
        .any(|s| s.row == sw.menu.cursor && matches!(s.state, SlotState::Failed));
    for (mut v, mut t) in &mut wheel {
        let want = if waiting { Visibility::Inherited } else { Visibility::Hidden };
        if *v != want {
            *v = want;
        }
        if waiting {
            t.rotation = Rot2::radians(real.elapsed_secs() * std::f32::consts::TAU * 1.2);
        }
    }
    let line = if waiting {
        "loading".to_string()
    } else if failed {
        "this beach has no session".to_string()
    } else if sw
        .slots
        .iter()
        .any(|s| s.row == sw.menu.cursor && s.ready())
    {
        "ready".to_string()
    } else {
        String::new()
    };
    for mut t in &mut status {
        if t.0 != line {
            t.0.clone_from(&line);
        }
    }
}

/// The frames after a switch, for the hitch report: the longest of the next
/// 30 real frames.
fn watch_frames(mut sw: NonSendMut<BeachSwitch>, real: Res<Time<Real>>) {
    let dt = real.delta_secs() * 1e3;
    if sw.open && sw.slots.iter().any(|s| matches!(s.state, SlotState::Running { .. })) {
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

// ---------------------------------------------------------------------------
// Memory, and the switch test
// ---------------------------------------------------------------------------

/// The process's working set and private commit, in bytes.
#[cfg(windows)]
pub fn process_memory() -> Option<(usize, usize)> {
    #[repr(C)]
    #[derive(Default)]
    struct Counters {
        cb: u32,
        page_faults: u32,
        peak_working_set: usize,
        working_set: usize,
        quota_peak_paged: usize,
        quota_paged: usize,
        quota_peak_nonpaged: usize,
        quota_nonpaged: usize,
        pagefile: usize,
        peak_pagefile: usize,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(process: isize, counters: *mut Counters, cb: u32) -> i32;
    }
    let mut c = Counters {
        cb: std::mem::size_of::<Counters>() as u32,
        ..Default::default()
    };
    // SAFETY: a pseudo-handle to this process and a correctly sized,
    // writable PROCESS_MEMORY_COUNTERS.
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
    (ok != 0).then_some((c.working_set, c.pagefile))
}

#[cfg(not(windows))]
pub fn process_memory() -> Option<(usize, usize)> {
    None
}

fn memory_note() -> String {
    process_memory().map_or(String::new(), |(ws, private)| {
        format!(
            "; process working set {:.0} MB, private {:.0} MB",
            ws as f64 / 1048576.0,
            private as f64 / 1048576.0
        )
    })
}

/// `KSPS_SWITCH_TEST=<n>`: measure memory with one beach, with the menu's
/// prefetch full, then switch `n` times and measure again, and exit.
#[derive(Resource)]
struct SwitchTest {
    switches: u32,
    done: u32,
    stage: TestStage,
    at: Instant,
    baseline: Option<usize>,
    /// The row the test started on; the last switch goes back to it, so the
    /// final figure compares like with like.
    home: Option<usize>,
}

#[derive(PartialEq, Debug)]
enum TestStage {
    Settle,
    Prefetch,
    Switching,
    Riding,
    Final,
}

impl SwitchTest {
    fn from_env() -> Option<SwitchTest> {
        let n = crate::dev_env::var("KSPS_SWITCH_TEST").ok()?.trim().parse().ok()?;
        Some(SwitchTest {
            switches: n,
            done: 0,
            stage: TestStage::Settle,
            at: Instant::now(),
            baseline: None,
            home: None,
        })
    }
}

fn run_switch_test(
    mut test: ResMut<SwitchTest>,
    mut sw: NonSendMut<BeachSwitch>,
    mut time: ResMut<Time<Virtual>>,
    mut exit: MessageWriter<AppExit>,
) {
    let wait = |d: f32, t: &SwitchTest| t.at.elapsed() >= Duration::from_secs_f32(d);
    let mem = || process_memory().map_or(0, |m| m.1);
    let mb = |b: usize| b as f64 / 1048576.0;
    match test.stage {
        TestStage::Settle if wait(6.0, &test) => {
            test.baseline = Some(mem());
            test.home = sw.menu.current;
            info!("switch test: one beach, private {:.0} MB{}", mb(mem()), memory_note());
            time.pause();
            test.stage = TestStage::Prefetch;
            test.at = Instant::now();
        }
        TestStage::Prefetch if sw.ready_count() >= prefetch::CAP.min(sw.menu.entries.len() - 1) => {
            info!(
                "switch test: one beach + {} prepared, private {:.0} MB (+{:.0}){}",
                sw.ready_count(),
                mb(mem()),
                mb(mem()) - mb(test.baseline.unwrap_or(0)),
                memory_note()
            );
            sw.menu.down();
            if Some(sw.menu.cursor) == sw.menu.current {
                sw.menu.down();
            }
            sw.chosen = Some(sw.menu.cursor);
            test.stage = TestStage::Switching;
            test.at = Instant::now();
        }
        TestStage::Switching if !time.is_paused() => {
            test.done += 1;
            info!(
                "switch test: switch {} ({:.2} s from choosing), private {:.0} MB",
                test.done,
                test.at.elapsed().as_secs_f32(),
                mb(mem())
            );
            test.stage = TestStage::Riding;
            test.at = Instant::now();
        }
        TestStage::Riding if wait(2.0, &test) => {
            if test.done >= test.switches {
                test.stage = TestStage::Final;
                test.at = Instant::now();
            } else {
                // Choose the next beach straight away: it is not prepared
                // yet, so this goes through the wheel.
                time.pause();
                sw.open = true;
                sw.menu.down();
                if Some(sw.menu.cursor) == sw.menu.current {
                    sw.menu.down();
                }
                if test.done + 1 == test.switches
                    && let Some(home) = test.home
                {
                    sw.menu.cursor = home;
                }
                sw.chosen = Some(sw.menu.cursor);
                test.stage = TestStage::Switching;
                test.at = Instant::now();
            }
        }
        TestStage::Final if wait(4.0, &test) => {
            let base = test.baseline.unwrap_or(0);
            info!(
                "switch test: after {} switches private {:.0} MB, one-beach baseline {:.0} MB ({:+.0}){}",
                test.done,
                mb(mem()),
                mb(base),
                mb(mem()) - mb(base),
                memory_note()
            );
            exit.write(AppExit::Success);
        }
        _ => {}
    }
}
