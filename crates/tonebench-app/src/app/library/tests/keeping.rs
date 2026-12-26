//! What happens to the player's work when something goes wrong.

use std::time::Duration;

use super::*;

/// Draws frames until something is the case, however long files take.
fn until(harness: &mut Harness, what: &str, is_so: impl Fn(&Harness) -> bool) {
    for _ in 0..4000 {
        if is_so(harness) {
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
        harness.frame();
    }
    panic!("never happened: {what}");
}

fn notice(harness: &Harness) -> String {
    let notice = harness.shell.notice.as_ref();
    notice.map(|notice| notice.text.clone()).unwrap_or_default()
}

/// How many blocks each of the kept edits has.
fn kept(harness: &Harness) -> Vec<usize> {
    let drafts = harness.shell.library.drafts();
    let blocks = drafts.iter().map(|kept| {
        let draft = kept.draft.as_ref().unwrap();
        draft.preset.blocks.len()
    });
    blocks.collect()
}

/// Puts something in the way of the next files for unsaved edits, as a full disk
/// is. Returns what that is.
fn obstruct(harness: &mut Harness, root: &Path) -> Vec<PathBuf> {
    harness.shell.library.last_draft = 8_000_000_000_000;
    let names = (1..9).map(|n| root.join(format!("drafts/800000000000{n}.toml")));
    let names: Vec<_> = names.collect();
    for name in &names {
        fs::create_dir_all(name).unwrap();
    }
    names
}

/// Asks to close the window with edits that were not saved, and not to save them.
fn quit_without_saving(harness: &mut Harness) {
    harness.close_requested = true;
    harness.frame();
    harness.settle().unwrap();
    click(harness, "Don't save");
}

fn edited() -> (TempDir, Harness) {
    let (root, mut harness) = with_presets(&["A"]);
    plain(&mut harness, Key::PageDown);
    add(&mut harness, "reverb");
    wait(&mut harness);
    assert!(root.path().join("drafts/live-0.toml").exists());
    (root, harness)
}

#[test]
fn quitting_does_not_destroy_edits_that_cannot_be_kept() {
    let (root, mut harness) = edited();
    obstruct(&mut harness, root.path());
    quit_without_saving(&mut harness);
    // The computer may stop now.
    drop(harness);
    let harness = start(root.path());
    assert_eq!(harness.shell.session.chain().len(), 2);
}

#[test]
fn the_player_decides_about_edits_that_cannot_be_kept() {
    let (root, mut harness) = edited();
    let obstacles = obstruct(&mut harness, root.path());
    quit_without_saving(&mut harness);
    assert!(!harness.shell.is_closing());
    click(&mut harness, "Cancel");
    assert!(harness.shell.popup.is_none());
    assert_eq!(harness.shell.session.chain().len(), 2);

    quit_without_saving(&mut harness);
    for obstacle in obstacles {
        fs::remove_dir(obstacle).unwrap();
    }
    click(&mut harness, "Try again");
    assert!(harness.shell.is_closing());
    drop(harness);
    let harness = start(root.path());
    assert_eq!(notice(&harness), "");
    assert_eq!(kept(&harness), [2]);
}

#[test]
fn closing_anyway_leaves_the_copy_that_there_is() {
    let (root, mut harness) = edited();
    obstruct(&mut harness, root.path());
    // Too new to have been copied.
    add(&mut harness, "eq");
    quit_without_saving(&mut harness);
    click(&mut harness, "Close anyway");
    assert!(harness.shell.is_closing());
    drop(harness);
    let harness = start(root.path());
    assert_eq!(notice(&harness), "", "it did not stop unexpectedly");
    assert_eq!(kept(&harness), [3]);
}

#[test]
fn saving_and_closing_at_once_is_not_a_crash() {
    let (root, mut harness) = edited();
    add(&mut harness, "eq");
    command(&mut harness, Key::S);
    assert!(!harness.shell.session.is_modified());
    harness.close_requested = true;
    harness.frame();
    assert!(!harness.commands.contains(&ViewportCommand::CancelClose));
    drop(harness);
    let harness = start(root.path());
    assert_eq!(notice(&harness), "");
    assert!(harness.shell.session.chain().is_empty());
}

#[test]
fn a_bug_in_the_background_does_not_end_saving() {
    let (root, mut harness) = with_presets(&["A"]);
    plain(&mut harness, Key::PageDown);
    // As if this were what goes wrong while renaming.
    harness.shell.document.start_renaming();
    harness.shell.files.with_library(|_| panic!("a bug"));
    until(&mut harness, "a message", |h| h.shell.notice.is_some());
    add(&mut harness, "reverb");
    harness.press(Modifiers::COMMAND, Key::S);
    until(&mut harness, "saved", |h| !h.shell.session.is_modified());
    let saved = files::read(&root.path().join("presets/A.toml")).unwrap().0;
    assert_eq!(saved.blocks.len(), 2);
}

#[test]
fn a_bug_while_adding_models_does_not_end_adding_them() {
    let (_root, mut harness) = with_presets(&["A"]);
    let ctx = harness.ctx.clone();
    harness.shell.library.adding += 1;
    harness.shell.files.with_models(|_| panic!("a bug"));
    until(&mut harness, "a message", |h| h.shell.notice.is_some());
    assert_eq!(harness.shell.library.adding, 0);
    harness.shell.files.alongside(&ctx, || panic!("a bug"));
    let amp = fixture("lstm.nam");
    harness.shell.take_files(&ctx, [amp.as_path()].into_iter());
    until(&mut harness, "an amp", |h| {
        !h.shell.session.chain().is_empty() && !h.shell.files.is_busy()
    });
}

#[test]
fn a_capture_saved_before_it_was_loaded_is_still_checked() {
    let (root, mut harness) = with_presets(&["A"]);
    plain(&mut harness, Key::PageDown);
    let capture = root.path().join("Amp.nam");
    fs::copy(fixture("lstm.nam"), &capture).unwrap();
    let amp = harness.shell.session.new_id();
    let nam = effects::find("nam").unwrap();
    harness.shell.session.insert(amp, nam, 1).unwrap();
    harness.shell.session.set_file(amp, &capture);
    harness.shell.session.commit();
    let ctx = harness.ctx.clone();
    harness.shell.save(&ctx);
    until(&mut harness, "saved", |h| !h.shell.session.is_modified());
    drop(harness);

    fs::copy(fixture("wavenet.nam"), &capture).unwrap();
    let mut harness = start(root.path());
    let path = root.path().join("presets/A.toml");
    harness.shell.open(&harness.ctx.clone(), path);
    until(&mut harness, "opened", |h| {
        h.shell.session.chain().len() == 2
    });
    let amp = harness.shell.session.chain()[1].id;
    until(&mut harness, "loaded", |h| {
        h.shell.session.file_status(amp) != Some(FileStatus::Loading)
    });
    let status = harness.shell.session.file_status(amp);
    assert_eq!(status, Some(FileStatus::Changed));
}

#[test]
fn a_new_preset_knows_a_capture_that_is_not_loaded_yet() {
    let (root, mut harness) = with_presets(&[]);
    let amp = harness.shell.session.new_id();
    let nam = effects::find("nam").unwrap();
    harness.shell.session.insert(amp, nam, 0).unwrap();
    (harness.shell.session).set_file(amp, &fixture("lstm.nam"));
    harness.shell.save_new("Rig");
    until(&mut harness, "saved", |h| !h.shell.session.is_modified());
    let saved = files::read(&root.path().join("presets/Rig.toml"))
        .unwrap()
        .0;
    until(&mut harness, "loaded", |h| {
        h.shell.session.file_hash(amp).is_some()
    });
    let hash = saved.blocks[0].file.as_ref().unwrap().sha256.as_deref();
    assert_eq!(hash, harness.shell.session.file_hash(amp));
}

#[test]
fn settings_that_cannot_be_written_are_mentioned() {
    let (root, mut harness) = with_presets(&["A"]);
    fs::create_dir_all(root.path().join("settings.toml/x")).unwrap();
    harness.shell.store.settings.set_list = vec!["A.toml".to_owned()];
    harness.shell.store.save();
    until(&mut harness, "a message", |h| h.shell.notice.is_some());
    // Once is enough.
    harness.shell.notice = None;
    harness.shell.store.save();
    for _ in 0..50 {
        std::thread::sleep(Duration::from_millis(2));
        harness.frame();
    }
    assert_eq!(notice(&harness), "");
}

#[test]
fn edits_brought_back_twice_survive_a_crash() {
    let (root, mut harness) = with_presets(&["A", "B"]);
    plain(&mut harness, Key::PageDown);
    add(&mut harness, "reverb");
    plain(&mut harness, Key::PageDown);
    let ctx = harness.ctx.clone();
    let id = harness.shell.library.drafts()[0].id;
    harness.shell.bring_back(&ctx, id);
    harness.settle().unwrap();
    // Tried something, and went back to what was kept.
    add(&mut harness, "eq");
    harness.shell.bring_back(&ctx, id);
    harness.settle().unwrap();
    assert_eq!(harness.shell.session.chain().len(), 2);
    // The disk takes real time, unlike the frames.
    until(&mut harness, "copy on disk", |h| {
        let library = &h.shell.library;
        !library.guarding && library.guarded.is_some() && library.guarded == h.shell.unsaved()
    });
    drop(harness);
    let harness = start(root.path());
    let mut sizes = kept(&harness);
    sizes.push(harness.shell.session.chain().len());
    assert!(sizes.contains(&2), "{sizes:?}");
}

#[test]
fn starter_presets_come_after_a_failed_first_start() {
    let root = tempfile::tempdir().unwrap();
    let presets = root.path().join("presets");
    fs::write(&presets, "in the way").unwrap();
    assert!(super::super::starter::install(root.path()).is_err());
    fs::remove_file(&presets).unwrap();
    super::super::starter::install(root.path()).unwrap();
    assert_eq!(names_in(&presets).len(), 6);
}

#[test]
fn an_included_file_that_was_cut_short_is_put_back() {
    let root = tempfile::tempdir().unwrap();
    super::super::starter::install(root.path()).unwrap();
    let captures = root.path().join("captures");
    let [cut, own] = ["Tube Bass.nam", "Chime Crunch.nam"].map(|name| captures.join(name));
    let whole = fs::read(&cut).unwrap();
    fs::write(&cut, &whole[..whole.len() / 2]).unwrap();
    // The player's own file with the same name.
    fs::write(&own, "mine").unwrap();
    super::super::starter::install(root.path()).unwrap();
    assert!(fs::read(&cut).unwrap() == whole);
    assert_eq!(fs::read(&own).unwrap(), b"mine");
}

#[test]
fn a_renamed_preset_keeps_its_place_in_the_set_list() {
    let (root, mut harness) = with_presets(&["A", "B", "C"]);
    harness.shell.store.settings.set_list = ["C", "A", "B"].map(|n| format!("{n}.toml")).into();
    let path = root.path().join("presets/A.toml");
    harness.shell.rename_entry(path, "Lead".to_owned());
    harness.settle().unwrap();
    let expected = ["C.toml", "Lead.toml", "B.toml"];
    assert_eq!(harness.shell.store.settings.set_list, expected);
    drop(harness);
    let settings = Store::at(root.path().to_owned()).settings;
    assert_eq!(settings.set_list, expected);
}

#[test]
fn saving_during_a_save_or_a_rename_saves_the_latest_edits() {
    let (root, mut harness) = with_presets(&["A"]);
    plain(&mut harness, Key::PageDown);
    let ctx = harness.ctx.clone();
    let blocks = |name: &str| {
        let path = root.path().join("presets").join(name);
        files::read(&path).unwrap().0.blocks.len()
    };
    for effect in ["reverb", "eq"] {
        let effect = effects::find(effect).unwrap();
        harness.shell.add_after_selection(&ctx, effect);
        harness.shell.save(&ctx);
    }
    harness.settle().unwrap();
    assert_eq!(blocks("A.toml"), 3);
    assert!(!harness.shell.session.is_modified());

    let path = root.path().join("presets/A.toml");
    harness.shell.rename_entry(path, "Lead".to_owned());
    let effect = effects::find("wah").unwrap();
    harness.shell.add_after_selection(&ctx, effect);
    harness.shell.save(&ctx);
    harness.settle().unwrap();
    assert!(harness.shell.popup.is_none());
    assert!(!harness.shell.session.is_modified());
    assert_eq!(names_in(&root.path().join("presets")), ["Lead.toml"]);
    assert_eq!(blocks("Lead.toml"), 4);
}

#[test]
fn work_that_cannot_be_written_is_mentioned() {
    let (root, mut harness) = with_presets(&["A", "B"]);
    plain(&mut harness, Key::PageDown);
    add(&mut harness, "reverb");
    // Something is in the way, as a full disk would be.
    let path = root.path().join("presets/A.toml");
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    command(&mut harness, Key::S);
    let text = notice(&harness);
    assert!(text.starts_with("Not saved."), "{text}");
    assert!(harness.shell.session.is_modified());

    obstruct(&mut harness, root.path());
    let ctx = harness.ctx.clone();
    harness.shell.leave(&ctx, super::super::Leave::New);
    harness.settle().unwrap();
    let text = notice(&harness);
    assert!(text.contains("only be kept until"), "{text}");
}

#[test]
fn what_cannot_be_done_with_a_preset_is_mentioned() {
    let (root, mut harness) = with_presets(&["A"]);
    let ctx = harness.ctx.clone();
    let expect = |harness: &mut Harness, start: &str| {
        harness.settle().unwrap();
        let text = notice(harness);
        assert!(text.starts_with(start), "{text}");
    };
    let entry = harness.shell.library.listing.presets[0].clone();
    fs::remove_file(&entry.path).unwrap();
    harness.shell.delete_entry(&entry);
    expect(&mut harness, "A was not deleted.");
    let gone = root.path().join("presets/deleted/1 A.toml");
    harness.shell.follow(&ctx, NoticeAction::PutBack(gone));
    expect(&mut harness, "Not put back.");
    let broken = root.path().join("broken.tonebench");
    fs::write(&broken, "not an archive").unwrap();
    harness.shell.import(&ctx, broken);
    expect(&mut harness, "Not imported.");
    let nowhere = root.path().join("nowhere/A.tonebench");
    harness.shell.export(&ctx, nowhere, simple("A"), false);
    expect(&mut harness, "A was not exported.");
}

#[test]
fn answering_save_saves_and_then_closes() {
    let (root, mut harness) = with_presets(&["A"]);
    plain(&mut harness, Key::PageDown);
    add(&mut harness, "reverb");
    harness.close_requested = true;
    harness.frame();
    harness.settle().unwrap();
    assert!(!harness.shell.is_closing());
    click(&mut harness, "Save");
    harness.settle().unwrap();
    assert!(harness.shell.is_closing());
    let saved = files::read(&root.path().join("presets/A.toml")).unwrap().0;
    assert_eq!(saved.blocks.len(), 2);
}

#[test]
fn only_the_latest_fifty_unsaved_edits_are_kept() {
    let (root, folder) = library();
    for id in 1..=52 {
        folder.keep(id, &draft("Rig"), None).unwrap();
    }
    let kept = names_in(&root.path().join("drafts"));
    assert_eq!(kept.len(), 50);
    assert_eq!(kept[0], "0000000000003.toml");
}
