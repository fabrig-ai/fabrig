//! The focused world's Whiteboard cut, before opening (temper/docs/design/protocol/setup/playground-laying.md, 6).
use super::{Driver, ForgeStand, Numbers, Prepared, START, Screenplay, Store};
use temper_engine_domain_world::store::laid::{Parts, REWRITE, Unreadable};
use temper_playground::stories::WHITEBOARD_LAID;

pub(in super::super) fn open() -> (Driver, Numbers, Screenplay) {
    load(WHITEBOARD_LAID).unwrap_or_else(|error| panic!("{error}")).open()
}

fn load(bytes: &[u8]) -> Result<Prepared, Unreadable> {
    let parts = Parts::read(bytes)?;
    let screenplay = super::whiteboard::load().expect("expand Whiteboard");
    let (mut config, limits) = super::configuration(&screenplay);
    super::whiteboard_configuration(&mut config, &limits, &screenplay);
    let (store, header) = Store::rebuild_laid(&limits, &parts)?;
    let numbers = super::laying::number(screenplay.arrival(), &header);
    if numbers.deployments().1 != store.header() {
        return Err(Unreadable("numbered deployment differs from laid header"));
    }
    let doc = super::forge_document(&screenplay);
    let [repo] = doc.repositories() else { panic!("one Whiteboard repository") };
    let (setup, bounds) = super::forge_setup(repo, 2);
    let forge = ForgeStand::from_image(&[setup], bounds, START, parts.forge)
        .map_err(|_| Unreadable("forge image"))?
        .with_hooks();
    Ok(Prepared { store, config, limits, forge, numbers, screenplay })
}

fn image(forge: &mut ForgeStand) -> Box<[u8]> {
    let (domain, _) = forge.laying();
    domain.image().expect("settled Whiteboard forge image")
}

#[test]
fn whiteboard_laid_image_matches_fresh_laying() {
    let (mut laying, _) = super::prepare(None, false, true);
    let header = laying.numbers.deployments().0;
    let fresh = laying.store.take_laid(&image(&mut laying.forge), header);
    let kept = if temper_test_env::rewrite() {
        let path = skein_scratch::paths::tree().join("crates/temper-playground/stories/whiteboard/laid.bin");
        std::fs::write(path, &fresh).expect("write Whiteboard's laid state");
        fresh.as_slice()
    } else {
        check_drift(WHITEBOARD_LAID, &fresh);
        WHITEBOARD_LAID
    };
    let kept = load(kept).unwrap_or_else(|error| panic!("{error}"));
    compare(laying, kept);
}

fn check_drift(kept: &[u8], fresh: &[u8]) {
    if kept == fresh {
        return;
    }
    let new = Parts::read(fresh).expect("fresh Whiteboard image");
    let part = match Parts::read(kept) {
        Ok(old) if old.store != new.store => "store",
        Ok(old) if old.forge != new.forge => "forge",
        Ok(_) => "numbers",
        Err(error) => error.0,
    };
    panic!(
        "Whiteboard laid image differs: kept {} bytes, fresh {} bytes; first difference: {part}; {REWRITE}",
        kept.len(),
        fresh.len()
    );
}

fn compare(fresh: Prepared, kept: Prepared) {
    assert_same_rows(&fresh.store, &kept.store);
    let (mut fresh, _, _) = fresh.open();
    let (mut kept, _, _) = kept.open();
    assert_same_rows(&fresh.store, &kept.store);
    assert!(
        image(fresh.forge.as_mut().expect("fresh forge")) == image(kept.forge.as_mut().expect("kept forge")),
        "fresh and kept forge images after the restart differ"
    );
}

fn assert_same_rows(fresh: &Store, kept: &Store) {
    assert_eq!(fresh.applied, kept.applied, "last commit");
    assert_eq!(fresh.rows.len(), kept.rows.len(), "typed row count");
    for (key, row) in &fresh.rows {
        assert!(kept.rows.get(key) == Some(row), "fresh and kept rows at {key:?} differ");
    }
}
