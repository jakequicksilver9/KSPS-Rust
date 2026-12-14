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
        let engine = crate::engine_mode::load(&root, &stash);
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
        // Prepared off the main thread, then replayed as the swap does.
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let t = Instant::now();
        let prep = super::super::prepare::prepare(&root, &stash, &cancel).unwrap();
        let prep_t = t.elapsed();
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
            .insert_resource(super::super::prepare::ProvidedIndex(Some(prep.index)))
            .init_resource::<crate::View>()
            .init_resource::<crate::Palette>();
        let t = Instant::now();
        super::super::prepare::with_replay(prep.record, || {
            app2.world_mut().run_system_once(crate::load_mesh).unwrap();
        });
        let replay = t.elapsed();
        println!(
            "{beach}: prepare {prep_t:?} ({:?}); holds {} MB in {images_n} images, {meshes_n} meshes and the index; \
             main-thread replay {replay:?}",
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

