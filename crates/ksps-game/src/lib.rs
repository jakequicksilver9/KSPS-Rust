//! Game code shared by the native viewer and the browser build.
pub mod anim;
pub mod assets;
pub mod beach_switch;
pub mod bindings;
pub mod board_anim;
pub mod camera;
pub mod chase_cam;
pub mod data;
pub mod demo;
pub mod dev_env;
pub mod engine_res;
pub mod face_symbol;
pub mod fall;
pub mod game_types;
pub mod guide;
pub mod input;
pub mod level;
pub mod look;
pub mod menu;
pub mod mirror;
pub mod pause;
pub mod prefetch;
pub mod prepare;
pub mod ride;
pub mod rider;
pub mod shader_lets;
pub mod spray;
pub mod textures;
pub mod touch;
#[cfg(test)]
pub mod test_dir;
pub mod underwater;
pub mod viewer_types;
pub mod warm_up;
pub mod wave;

use std::sync::Arc;

use bevy::prelude::*;

use crate::assets::RideHooks;
use crate::beach_switch::{BeachSwitchPlugin, SwitchConfig};
use crate::data::{Data, GameData};
use crate::ride::GameSeed;
use crate::viewer_types::{AMBIENT_BRIGHTNESS, Palette, Request, View, ViewSystems};

/// The whole game: the install, the beach and its ride, the look, the input,
/// the pause menu with its beach switch, the controls guide.
///
/// A host adds it after `DefaultPlugins`, and may insert these first to
/// steer it (each is otherwise the game's default):
/// - [`Request`]: the stash to load, with a mesh and clip to show (else
///   [`GamePlugin::beach`]'s stash);
/// - [`RideHooks`]: what a beach load adds for the rider (else
///   [`RideHooks::game`]);
/// - [`SwitchConfig`]: how sessions are built and beaches prepared (else
///   [`SwitchConfig::default`], whose sessions reseed from
///   [`ride::random_seed`] at every respawn);
/// - [`GameSeed`]: the first session's seed (else [`GamePlugin::seed`], not
///   fixed);
/// - [`NoSession`]: no engine session (the viewer's old rider model rides);
/// - [`DeferredStart`]: the data is still on its way; the game starts when
///   it is in (the browser);
/// - the beach switch's dev runs ([`beach_switch::drift::DriftSwitch`],
///   [`beach_switch::switch_test::SwitchTest`]).
///
/// Developer switches ([`dev_env::set`]) must be set before the plugin is
/// built.
pub struct GamePlugin {
    pub data: Arc<dyn GameData>,
    /// The beach: its `.BEACH` id (`SEBASTIAN`) or its stash
    /// (`BEACHES/SEBASTIA.ST2`).
    pub beach: String,
    /// The surfer's stash (`SURFERS/KELLYSLA.ST2`), asked for with the beach.
    pub surfer: String,
    /// The first session's seed when the host inserts no [`GameSeed`].
    pub seed: u32,
}

/// Inserted by the host before [`GamePlugin`]: start no engine session.
#[derive(Resource)]
pub struct NoSession;

impl GamePlugin {
    /// The defaults: SEBASTIAN, the title character, a random seed.
    pub fn new(data: Arc<dyn GameData>) -> GamePlugin {
        GamePlugin {
            data,
            beach: "SEBASTIAN".into(),
            surfer: "SURFERS/KELLYSLA.ST2".into(),
            seed: ride::random_seed(),
        }
    }
}

/// The stash of `beach`: the `.BEACH` id's row in `BEACHDATA.DAT`, else
/// `beach` itself taken as a stash path.
pub fn beach_stash(data: &dyn GameData, beach: &str) -> String {
    beach_switch::beach_entries(data)
        .into_iter()
        .find(|e| e.id.eq_ignore_ascii_case(beach))
        .map_or_else(|| beach.to_string(), |e| e.stash.to_string_lossy().replace('\\', "/"))
}

impl Plugin for GamePlugin {
    fn build(&self, app: &mut App) {
        let data = self.data.clone();
        let deferred = app.world_mut().remove_resource::<DeferredStart>();
        if deferred.is_none() {
            ask_for_the_beach(app.world_mut(), &*data, &self.beach, &self.surfer);
        }
        if !app.world().contains_resource::<RideHooks>() {
            app.insert_resource(RideHooks::game());
        }
        if !app.world().contains_resource::<SwitchConfig>() {
            app.insert_resource(SwitchConfig::default());
        }
        // A deferred start holds the host's `Startup` aside while the game
        // is built: what the game adds to it (the beach load and the rest)
        // is the game's own, run when the data is in.
        let host_startup = match deferred {
            Some(_) => app.world_mut().resource_mut::<Schedules>().remove(Startup),
            None => None,
        };
        app.insert_resource(Data(data.clone()))
            .insert_resource(GlobalAmbientLight {
                brightness: AMBIENT_BRIGHTNESS,
                ..default()
            })
            .init_resource::<View>()
            .init_resource::<Palette>()
            // Flip the finished picture to the real game's left-handed sense.
            .add_plugins(mirror::MirrorPlugin)
            .add_plugins(look::LookPlugin)
            .add_plugins(input::PlayerInputPlugin)
            .add_plugins(pause::PausePlugin)
            .add_plugins(guide::GuidePlugin)
            // After the input chain's plugin: touch is its last link.
            .add_plugins(touch::TouchPlugin)
            // The beach switch reads `Request` and `Data`; it marks what
            // `load_mesh` spawns so a beach can be taken away again.
            .add_plugins(BeachSwitchPlugin)
            .add_plugins(underwater::UnderwaterPlugin)
            .add_plugins(warm_up::WarmUpPlugin)
            // Bevy's shaders as Safari takes them (no texture or sampler `let`).
            .add_plugins(shader_lets::ShaderLetsPlugin)
            .add_systems(Startup, beach_switch::first_load)
            .add_systems(
                Update,
                (
                    // The player's camera; a host's orbit joins the set after it.
                    // The camera waits for a warm-up, as the engine does.
                    camera::chase_camera.in_set(ViewSystems::Orbit).run_if(warm_up::idle),
                    wave::wave_view.in_set(ViewSystems::WaveView).after(ViewSystems::Orbit),
                    wave::run_foam.after(ViewSystems::WaveView),
                ),
            )
            .add_systems(
                Update,
                (anim::follow_view, anim::pose)
                    .chain()
                    .run_if(resource_exists::<anim::Rig>),
            );
        let session = !app.world().contains_resource::<NoSession>();
        if let Some(deferred) = deferred {
            // The ride's systems now; its session when the data is in.
            if session {
                ride::install_systems(app);
            }
            let startup = app.world_mut().resource_mut::<Schedules>().remove(Startup);
            if let Some(s) = host_startup {
                app.world_mut().resource_mut::<Schedules>().insert(s);
            }
            // Nothing moves before the start: the clock that every engine
            // tick and animation reads stays at 0 until then.
            app.world_mut().resource_mut::<Time<Virtual>>().pause();
            app.insert_resource(PendingStart {
                ready: deferred.ready,
                beach: self.beach.clone(),
                surfer: self.surfer.clone(),
                seed: self.seed,
                startup,
            });
            app.world_mut()
                .resource_mut::<bevy::app::MainScheduleOrder>()
                .insert_before(First, GameStart);
            app.add_systems(GameStart, start_when_ready);
            return;
        }
        // The ride: a session on the beach, when the stash is one.
        if session && let Some(engine) = start_session(app.world_mut(), &*data, self.seed) {
            ride::install(app, engine);
        }
    }
}

/// Inserted by a host before [`GamePlugin`] when the data is still on its
/// way (the browser starts the app while the pack downloads, so the
/// renderer comes up and compiles meanwhile). The game builds what needs no
/// data; on the first frame `ready()` holds it starts as it would have at
/// build time (the files asked for, the session, the beach switch's menu)
/// and runs its own `Startup` systems (the beach load), before that frame's
/// `First`. Until then [`waiting`] holds, the virtual clock is paused, and
/// nothing of the ride runs.
#[derive(Resource)]
pub struct DeferredStart {
    pub ready: Box<dyn Fn() -> bool + Send + Sync>,
}

/// A deferred start not made yet.
#[derive(Resource)]
pub struct PendingStart {
    ready: Box<dyn Fn() -> bool + Send + Sync>,
    beach: String,
    surfer: String,
    seed: u32,
    /// The game's `Startup` systems, held out of the app's.
    startup: Option<Schedule>,
}

/// Runs before `First`, each frame; acts once (a deferred start).
#[derive(bevy::ecs::schedule::ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct GameStart;

/// A deferred start is waiting for its data.
pub fn waiting(p: Option<Res<PendingStart>>) -> bool {
    p.is_some()
}

/// The deferred start, on the first frame its data is in.
fn start_when_ready(world: &mut World) {
    if !world.get_resource::<PendingStart>().is_some_and(|p| (p.ready)()) {
        return;
    }
    let Some(p) = world.remove_resource::<PendingStart>() else { return };
    let data = world.resource::<Data>().0.clone();
    ask_for_the_beach(world, &*data, &p.beach, &p.surfer);
    beach_switch::menu_for_the_data(world);
    // What stood in while the data came is gone before the beach loads.
    warm_up::end_early(world);
    if !world.contains_resource::<NoSession>()
        && let Some(engine) = start_session(world, &*data, p.seed)
    {
        ride::insert_engine(world, engine);
    }
    if let Some(mut startup) = p.startup {
        startup.run(world);
    }
    // With no warm-up to hold it, the clock runs from here.
    if !world.contains_resource::<warm_up::WarmUp>() {
        world.resource_mut::<Time<Virtual>>().unpause();
    }
}

/// The beach's [`Request`] (unless the host gave one) and its files and the
/// surfer's asked for (the browser fetches them; natively a no-op).
fn ask_for_the_beach(world: &mut World, data: &dyn GameData, beach: &str, surfer: &str) {
    if !world.contains_resource::<Request>() {
        world.insert_resource(Request {
            stash: beach_stash(data, beach),
            mesh: None,
            clip: None,
        });
    }
    let stash = world.resource::<Request>().stash.clone();
    for f in data.beach_files(&stash) {
        data.request(&f);
    }
    data.request(surfer);
}

/// The first session, on the requested stash when it is a beach (`None`,
/// logged, when that beach's session does not start).
fn start_session(world: &mut World, data: &dyn GameData, seed: u32) -> Option<engine_res::Engine> {
    let seed = world.get_resource::<GameSeed>().copied().unwrap_or(GameSeed { seed, fixed: false });
    let make = world.resource::<SwitchConfig>().make_session;
    let stash = world.resource::<Request>().stash.clone();
    let (id, is_beach) = ride::beach_id(data, &assets::beach_stem(&stash));
    match ride::start_with(data, &id, seed, make) {
        Ok(engine) => Some(engine),
        Err(e) if is_beach => {
            error!("no session on {id} ({e})");
            None
        }
        Err(_) => None,
    }
}

