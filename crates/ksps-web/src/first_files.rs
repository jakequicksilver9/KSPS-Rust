//! The start's files failing: while the game waits for them
//! (`ksps_game::waiting`), a failure stops the app with the page saying
//! why (the loader's text: unreachable, damaged, not in the pack). Once the
//! game has started, a fetch that fails is the beach switch's to handle (it
//! marks the row failed; choosing it again retries), never a stop.

use bevy::prelude::*;

use crate::web_data::WebData;

/// The pack, for the app's systems.
#[derive(Resource)]
pub struct Pack(pub WebData);

/// The guard's set (the page's frame report runs after it).
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Guarded;

/// How the page is told why the game cannot start (`kspsMessage`).
#[derive(Resource, Clone, Copy)]
pub struct Say(pub fn(&str));

/// Stop the app when the start's files for `beach` cannot be had, while
/// the game waits for them.
pub fn guard(app: &mut App, pack: WebData, beach: &'static str, say: fn(&str)) {
    app.insert_resource(Pack(pack)).insert_resource(Say(say)).add_systems(
        Last,
        (move |pack: Res<Pack>, say: Res<Say>, exit: MessageWriter<AppExit>, stopped: Local<bool>| {
            stop_on_a_failed_fetch(beach, pack, say, exit, stopped)
        })
        .run_if(ksps_game::waiting)
        .in_set(Guarded),
    );
}

fn stop_on_a_failed_fetch(
    beach: &str,
    pack: Res<Pack>,
    say: Res<Say>,
    mut exit: MessageWriter<AppExit>,
    mut stopped: Local<bool>,
) {
    if *stopped {
        return;
    }
    if let Some(e) = pack.0.beach_error(beach) {
        *stopped = true;
        // Said here, before the app's exit makes the page say only that it
        // stopped (the page keeps the first message).
        (say.0)(&e.message());
        exit.write(AppExit::error());
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use bevy::mesh::skinning::SkinnedMeshInverseBindposes;

    use super::*;
    use crate::loader::tests::manifest_of;
    use crate::loader::{FetchError, hash_of};
    use crate::web_data::{Done, Fetch};

    /// Answers the manifest and `ok` files; the rest only after `open`,
    /// as a network that drops.
    struct Net {
        answers: Vec<(String, Vec<u8>)>,
        down: Mutex<bool>,
    }

    impl Fetch for Net {
        fn fetch(&self, url: String, done: Done) {
            if *self.down.lock().unwrap() {
                return done(Err(FetchError::Unreachable("offline".into())));
            }
            let hit = self.answers.iter().find(|(k, _)| url.ends_with(k.as_str())).map(|(_, b)| b.clone());
            done(hit.ok_or(FetchError::Status(404)));
        }
    }

    static SAID: Mutex<Vec<String>> = Mutex::new(Vec::new());

    fn app(pack: WebData, ready: bool) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default(), bevy::input::InputPlugin));
        app.init_asset::<Mesh>()
            .init_asset::<Image>()
            .init_asset::<StandardMaterial>()
            .init_asset::<SkinnedMeshInverseBindposes>()
            .init_asset::<bevy::shader::Shader>();
        app.insert_resource(ksps_game::DeferredStart { ready: Box::new(move || ready) });
        app.add_plugins(ksps_game::GamePlugin {
            data: Arc::new(pack.clone()),
            beach: "B".into(),
            surfer: "S".into(),
            seed: 1,
        });
        guard(&mut app, pack, "B", |m| SAID.lock().unwrap().push(m.to_string()));
        app
    }

    fn pack(down: bool) -> (WebData, Arc<Net>) {
        let (a, b) = (b"aaaa".to_vec(), b"bbbbbb".to_vec());
        let m = manifest_of(&[("SYSTEM.ST2", &a), ("BEACHES/X.ST2", &b)], 1);
        let lh = |x: &[u8]| format!("f/{}.br", hash_of(x));
        let net = Arc::new(Net {
            answers: vec![("manifest.json".into(), m), (lh(&a), a.clone())],
            down: Mutex::new(down),
        });
        let wd = WebData::boot("mem://p", net.clone());
        wd.want_beach("B");
        (wd, net)
    }

    #[test]
    fn a_failed_first_fetch_stops_with_its_reason_but_not_after_the_start() {
        // Waiting: BEACHES/X.ST2 is a 404, so the app stops and says why.
        let (wd, _) = pack(false);
        let mut a = app(wd, false);
        a.update();
        assert!(a.should_exit().is_some(), "a start that cannot be had stops");
        assert_eq!(SAID.lock().unwrap().last().map(String::as_str), Some(crate::loader::UNREACHABLE));
        // Started (the data said ready): a later failure is the switch's.
        SAID.lock().unwrap().clear();
        let (wd, net) = pack(false);
        let mut a = app(wd.clone(), true);
        a.update();
        assert!(!ksps_game_waiting(&mut a));
        *net.down.lock().unwrap() = true;
        wd.retry("BEACHES/X.ST2");
        assert!(wd.beach_error("B").is_some());
        for _ in 0..3 {
            a.update();
        }
        assert!(a.should_exit().is_none(), "the network dropping after the start stops nothing");
        assert!(SAID.lock().unwrap().is_empty());
    }

    fn ksps_game_waiting(app: &mut App) -> bool {
        use bevy::ecs::system::RunSystemOnce;
        app.world_mut().run_system_once(ksps_game::waiting).unwrap()
    }
}
