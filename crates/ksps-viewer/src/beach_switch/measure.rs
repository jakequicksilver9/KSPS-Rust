//! Load-time measurements for one beach, step by step (`cargo test -p
//! ksps-viewer --release measure_beach_load -- --ignored --nocapture`).

#[cfg(test)]
mod tests {
    use bevy::platform::time::Instant;

    use bevy::asset::AssetPlugin;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::mesh::skinning::SkinnedMeshInverseBindposes;
    use bevy::prelude::*;
    use ksps_formats::st2;

    use ksps_formats::install::Install;

    /// An install whose file list is read once.
    struct Listed {
        files: Vec<String>,
        inner: std::sync::Arc<dyn crate::data::GameData>,
    }

    impl Install for Listed {
        fn files(&self) -> Vec<String> {
            self.files.clone()
        }
        fn read(&self, path: &str) -> Option<std::sync::Arc<[u8]>> {
            self.inner.read(path)
        }
        fn exe_tables(&self) -> Option<ksps_formats::engine::exe_tables::ExeTables> {
            self.inner.exe_tables()
        }
    }

    #[test]
    #[ignore]
    fn measure_beach_load() {
        let root = crate::data_root();
        let beach = crate::dev_env::var("KSPS_MEASURE_BEACH").unwrap_or_else(|_| "BEACHES/JAWS.ST2".into());
        let stash = root.join(&beach);
        if !crate::data::is_file(&stash) {
            ksps_formats::engine::testdata::skip("no game install");
            return;
        }
        let t = Instant::now();
        let bytes = crate::data::read(&stash).unwrap();
        let read = t.elapsed();
        let t = Instant::now();
        let parsed = st2::Stash::parse(&bytes).unwrap();
        let parse = t.elapsed();
        let t = Instant::now();
        let mut index = crate::textures::TextureIndex::build(
            &(std::sync::Arc::new(crate::data::DirData::new(&root)) as std::sync::Arc<dyn crate::data::GameData>),
            &crate::install_path(&root, &stash).unwrap(),
        );
        let index_t = t.elapsed();
        // Every texture of this stash, read and decoded.
        let t = Instant::now();
        let mut n = 0;
        let mut px = 0usize;
        for e in &parsed.entries {
            let Ok(name) = e.name() else { continue };
            if !(name.ends_with(".DDS") || name.ends_with(".TGA")) {
                continue;
            }
            let stem = name.rsplit_once('.').unwrap().0;
            if let Some(img) = index.resolve(stem).and_then(|(b, l)| crate::textures::decode(&b, &l)) {
                n += 1;
                px += img.data.as_ref().map_or(0, Vec::len);
            }
        }
        let decode = t.elapsed();
        let t = Instant::now();
        let inst = crate::data::DirData::new(&root);
        let (id, _) = ksps_game::ride::beach_id(&inst, &ksps_game::assets::beach_stem(&beach));
        let engine = ksps_game::ride::start_with(&inst, &id, crate::engine_mode::game_seed(), crate::engine_mode::make_session);
        let session = t.elapsed();
        drop(engine);
        // The whole startup loader, headless.
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()));
        app.init_asset::<Mesh>()
            .init_asset::<Image>()
            .init_asset::<StandardMaterial>()
            .init_asset::<SkinnedMeshInverseBindposes>()
            .init_asset::<AudioSource>();
        app.insert_resource(crate::Request { stash: crate::install_path(&root, &stash).unwrap(), mesh: None, clip: None })
            .insert_resource(crate::data::Data(std::sync::Arc::new(crate::data::DirData::new(&root))))
            .insert_resource(crate::ride_hooks())
            .init_resource::<crate::View>()
            .init_resource::<crate::Palette>();
        let t = Instant::now();
        app.world_mut().run_system_once(crate::load_mesh).unwrap();
        let load_mesh = t.elapsed();
        let t = Instant::now();
        app.world_mut().flush();
        let flush = t.elapsed();
        let meshes = app.world().resource::<Assets<Mesh>>();
        let mesh_bytes: usize = meshes
            .iter()
            .map(|(_, m)| m.attributes().map(|(_, v)| v.get_bytes().len()).sum::<usize>())
            .sum();
        let images = app.world().resource::<Assets<Image>>();
        let image_bytes: usize = images.iter().map(|(_, i)| i.data.as_ref().map_or(0, Vec::len)).sum();
        // Prepared in steps (as a worker runs it), the session started on the
        // main thread, then replayed as the swap does.
        let gdata: std::sync::Arc<dyn crate::data::GameData> =
            std::sync::Arc::new(crate::data::DirData::new(&root));
        let rel = crate::install_path(&root, &stash).unwrap();
        let t = Instant::now();
        let prep = ksps_game::beach_switch::Preparation::new(gdata.clone(), &rel).run().unwrap();
        let prep_t = t.elapsed();
        let t = Instant::now();
        let engine = ksps_game::ride::start_from_parts(
            prep.parts.clone(),
            prep.clip_names.clone(),
            ksps_game::ride::GameSeed { seed: 1, fixed: true },
            crate::engine_mode::make_session,
        );
        let session_main = t.elapsed();
        assert!(engine.is_ok(), "no session on {}", prep.beach);
        drop(engine);
        // The browser's way: 4 ms a frame.
        let mut stepped = ksps_game::beach_switch::Preparation::new(gdata.clone(), &rel);
        let mut frames = 0u32;
        let t = Instant::now();
        let mut worst = std::time::Duration::ZERO;
        loop {
            frames += 1;
            let f = Instant::now();
            let step = stepped.step(ksps_game::beach_switch::WEB_BUDGET);
            worst = worst.max(f.elapsed());
            match step {
                ksps_game::beach_switch::Step::Working => {}
                ksps_game::beach_switch::Step::Done(_) => break,
                ksps_game::beach_switch::Step::Failed(e) => panic!("{e}"),
            }
        }
        let stepped_t = t.elapsed();
        // The browser's install: the pack's derived tables over the files,
        // one item a step, the longest item of each stage.
        // The file list is listed once, as the browser's manifest is (a
        // directory walk per `files()` would be measured otherwise).
        let tables = crate::data::pack_tables_for(&*gdata).expect("derived tables");
        let listed = std::sync::Arc::new(Listed {
            files: gdata.files(),
            inner: gdata.clone(),
        });
        let packed: std::sync::Arc<dyn crate::data::GameData> =
            std::sync::Arc::new(crate::data::Tabled::new(listed, tables));
        let mut one = ksps_game::beach_switch::Preparation::new(packed, &rel);
        let mut longest: Vec<(String, std::time::Duration)> = Vec::new();
        loop {
            let stage = one.stage();
            let f = Instant::now();
            let step = one.step(std::time::Duration::ZERO);
            let d = f.elapsed();
            match longest.iter_mut().find(|(s, _)| *s == stage) {
                Some((_, m)) => *m = (*m).max(d),
                None => longest.push((stage, d)),
            }
            match step {
                ksps_game::beach_switch::Step::Working => {}
                ksps_game::beach_switch::Step::Done(_) => break,
                ksps_game::beach_switch::Step::Failed(e) => panic!("{e}"),
            }
        }
        println!("{beach}: with the pack's tables, the longest item of each stage: {longest:?}");
        let held = prep.bytes();
        let (images_n, meshes_n) = (prep.record.images.len(), prep.record.meshes.len());
        let mut app2 = App::new();
        app2.add_plugins((MinimalPlugins, AssetPlugin::default()));
        app2.init_asset::<Mesh>()
            .init_asset::<Image>()
            .init_asset::<StandardMaterial>()
            .init_asset::<SkinnedMeshInverseBindposes>()
            .init_asset::<AudioSource>();
        app2.insert_resource(crate::Request { stash: crate::install_path(&root, &stash).unwrap(), mesh: None, clip: None })
            .insert_resource(crate::data::Data(std::sync::Arc::new(crate::data::DirData::new(&root))))
            .insert_resource(crate::ride_hooks())
            .insert_resource(ksps_game::assets::ProvidedIndex(Some(prep.index)))
            .init_resource::<crate::View>()
            .init_resource::<crate::Palette>();
        let t = Instant::now();
        ksps_game::prepare::with_replay(prep.record, || {
            app2.world_mut().run_system_once(crate::load_mesh).unwrap();
        });
        let replay = t.elapsed();
        println!(
            "{beach}: prepare {prep_t:?} ({:?}); holds {} MB in {images_n} images, {meshes_n} meshes and the index; \
             main-thread session {session_main:?}, main-thread replay {replay:?}; at 4 ms a frame {frames} frames \
             ({stepped_t:?}, longest step {worst:?})",
            prep.timings,
            held >> 20
        );
        println!(
            "{beach}: read {:?} ({} MB), parse {:?}, texture index {:?}, decode {n} textures {:?} ({} MB), \
             session {:?}, load_mesh {:?} (+flush {:?}); {} meshes {} MB, {} images {} MB, {} entities",
            read,
            bytes.len() >> 20,
            parse,
            index_t,
            decode,
            px >> 20,
            session,
            load_mesh,
            flush,
            meshes.len(),
            mesh_bytes >> 20,
            images.len(),
            image_bytes >> 20,
            app.world().entities().len(),
        );
    }
}

