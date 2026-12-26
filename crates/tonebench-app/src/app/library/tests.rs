mod keeping;

use std::{
    fs,
    io::Write as _,
    path::{Path, PathBuf},
};

use eframe::egui::{Event, Key, Modifiers, Pos2, ViewportCommand, pos2, vec2};
use tempfile::TempDir;
use tonebench_engine::{FileStatus, Preset, PresetBlock, PresetFile};
use zip::{ZipWriter, write::SimpleFileOptions};

use super::{
    super::{
        document::Popup,
        effects,
        files::{self, Dialog, Done, SaveError},
        offscreen::Harness,
        session::Session,
        settings::Store,
    },
    NoticeAction, bundle,
    folder::{Draft, Folder, free_name, safe_name},
};

fn block(effect: &str) -> PresetBlock {
    PresetBlock {
        effect: effect.to_owned(),
        ..PresetBlock::default()
    }
}

fn simple(name: &str) -> Preset {
    Preset::new(name, vec![block("gain")])
}

fn fixture(name: &str) -> PathBuf {
    let fixtures = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../tonebench-captures/tests/fixtures"
    );
    Path::new(fixtures).join(name).canonicalize().unwrap()
}

/// Uses everything a preset can hold, with files in the lanes of a split.
fn rich(name: &str, capture: &Path) -> Preset {
    let mut amp = block("nam");
    amp.bypassed = true;
    amp.file = Some(PresetFile {
        path: capture.to_owned(),
        sha256: None,
    });
    let mut echo = block("delay");
    echo.params.insert("time".to_owned(), 0.1 + 0.2);
    echo.notes.insert("time".to_owned(), "1/8.".to_owned());
    let mut inner = block("split");
    inner.b = vec![amp.clone()];
    let mut split = block("split");
    split.a = vec![amp, inner];
    split.b = vec![echo];
    let mut preset = Preset::new(name, vec![block("gain"), split]);
    preset.tempo = Some(93.5);
    preset
}

fn library() -> (TempDir, Folder) {
    let root = tempfile::tempdir().unwrap();
    let folder = Folder::open(root.path().to_owned());
    (root, folder)
}

fn names_in(folder: &Path) -> Vec<String> {
    let files = fs::read_dir(folder).into_iter().flatten();
    let mut names: Vec<_> = files
        .map(|file| file.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn everything_in_a_preset_survives_every_operation() {
    let (root, mut folder) = library();
    let preset = rich("Rig", &fixture("lstm.nam"));
    let (path, _) = folder.add(&preset).unwrap();
    assert_eq!(files::read(&path).unwrap().0, preset);

    let (path, _) = folder.rename(&path, "Big Rig").unwrap();
    let mut renamed = preset.clone();
    renamed.name = "Big Rig".to_owned();
    assert_eq!(files::read(&path).unwrap().0, renamed);
    assert_eq!(names_in(&root.path().join("presets")), ["Big Rig.toml"]);

    let mut copy = files::read(&folder.duplicate(&path).unwrap().path)
        .unwrap()
        .0;
    assert_eq!(copy.name, "Big Rig 2");
    copy.name = "Big Rig".to_owned();
    assert_eq!(copy, renamed);

    let deleted = folder.delete(&path).unwrap();
    assert_eq!(folder.put_back(&deleted).unwrap(), path);
    assert_eq!(files::read(&path).unwrap().0, renamed);

    let draft = Draft {
        source: Some(path),
        text: Some("x = 'y'\n".to_owned()),
        preset,
    };
    folder.keep(7, &draft, None).unwrap();
    let listing = folder.look().unwrap();
    assert_eq!(**listing.drafts[0].draft.as_ref().unwrap(), draft);
}

#[test]
fn presets_never_replace_each_other() {
    let (root, folder) = library();
    let presets = root.path().join("presets");
    for name in ["Lead", "Lead", "lead", "a/b", "a:b"] {
        folder.add(&simple(name)).unwrap();
    }
    let expected = [
        "Lead 2.toml",
        "Lead.toml",
        "a-b 2.toml",
        "a-b.toml",
        "lead 3.toml",
    ];
    assert_eq!(names_in(&presets), expected);

    // Neither does renaming, not even to a name that differs only in case.
    let (path, _) = folder.rename(&presets.join("a-b.toml"), "Lead").unwrap();
    assert_eq!(path, presets.join("Lead 4.toml"));
    let (path, _) = folder.rename(&path, "LEAD 4").unwrap();
    assert_eq!(files::read(&path).unwrap().0.name, "LEAD 4");
    assert_eq!(names_in(&presets).len(), 5);

    let deleted = folder.delete(&presets.join("Lead.toml")).unwrap();
    folder.add(&simple("Lead")).unwrap();
    let back = folder.put_back(&deleted).unwrap();
    assert_eq!(back.parent(), Some(presets.as_path()));
    assert_eq!(
        names_in(&presets).len(),
        7,
        "with the folder of deleted ones"
    );
}

#[test]
fn file_names_are_safe_everywhere() {
    let long = "\u{1f3b8}".repeat(200);
    for (name, safe) in [
        ("Lead", "Lead"),
        ("../../etc/passwd", "-..-etc-passwd"),
        ("..", "Preset"),
        ("", "Preset"),
        (" \n ", "-"),
        ("C:\\amp?", "C--amp-"),
        (".hidden", "hidden"),
        ("dots...", "dots"),
        ("nul", "_nul"),
        ("Com1.x", "_Com1.x"),
        ("COMpressor", "COMpressor"),
        ("\u{dc}bung \u{1f3b8}", "\u{dc}bung \u{1f3b8}"),
        (&long, &"\u{1f3b8}".repeat(30)),
    ] {
        assert_eq!(safe_name(name), safe, "{name:?}");
    }
}

#[test]
fn free_names_count_up() {
    let taken = ["Lead", "Lead 2", "Route 66"].map(str::to_owned);
    assert_eq!(free_name("Solo", &taken), "Solo");
    assert_eq!(free_name("lead", &taken), "lead 3");
    assert_eq!(free_name("Lead 2", &taken), "Lead 3");
    assert_eq!(free_name("Route 66", &taken), "Route 66 2");
}

#[test]
fn an_interrupted_or_failed_write_leaves_the_old_preset() {
    let (root, mut folder) = library();
    let (path, text) = folder.add(&simple("Lead")).unwrap();
    let presets = root.path().join("presets");
    // What a crash halfway leaves behind.
    fs::write(presets.join(".save-1-0.tmp"), "version = 1\nna").unwrap();
    fs::write(presets.join("..save-1-0.tmp.1.tmp"), "").unwrap();
    assert_eq!(folder.look().unwrap().presets.len(), 1);

    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        // This cannot be written as text.
        let odd = std::ffi::OsString::from_vec(b"/x/\xff.nam".to_vec());
        let before = names_in(&presets);
        let result = files::save(
            &path,
            &rich("Lead", Path::new(&odd)),
            &files::Overwrite::Always,
        );
        assert!(matches!(result, Err(SaveError::Preset(_))));
        assert_eq!(names_in(&presets), before);
    }
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
}

#[test]
fn a_replaced_preset_is_kept_among_the_deleted() {
    let (root, folder) = library();
    let (path, _) = folder.add(&simple("Lead")).unwrap();
    folder.keep_replaced(&path).unwrap();
    assert!(path.exists());
    assert_eq!(names_in(&root.path().join("presets/deleted")).len(), 1);
}

#[test]
fn changes_by_others_and_broken_files_are_noticed() {
    let (root, mut folder) = library();
    let (path, _) = folder.add(&simple("Lead")).unwrap();
    assert_eq!(folder.look().unwrap().presets.len(), 1);
    assert!(folder.look().is_none(), "nothing has changed");

    let presets = root.path().join("presets");
    fs::write(presets.join("cut off.toml"), "version = 1\nname = \"L").unwrap();
    fs::write(presets.join("binary.toml"), [0xff, 0, 1]).unwrap();
    fs::write(presets.join("empty.toml"), "").unwrap();
    fs::write(presets.join("future.toml"), "version = 9\nname = \"X\"").unwrap();
    let huge = fs::File::create(presets.join("huge.toml")).unwrap();
    // Windows sets the space aside.
    huge.set_len(64 << 20).unwrap();
    fs::write(presets.join("notes.txt"), "").unwrap();
    let listing = folder.look().unwrap();
    let broken = |listing: &super::Listing| {
        let presets = listing.presets.iter();
        let broken = presets.filter(|entry| entry.contents.is_err());
        broken.map(|entry| entry.name.clone()).collect::<Vec<_>>()
    };
    let expected = ["binary", "cut off", "empty", "future", "huge"];
    assert_eq!(broken(&listing), expected);
    for entry in &listing.presets {
        if let Err(error) = &entry.contents {
            assert!(!error.is_empty() && !error.contains('\n'), "{error:?}");
        }
    }

    fs::write(
        presets.join("empty.toml"),
        simple("Fixed").to_toml().unwrap(),
    )
    .unwrap();
    fs::remove_file(path).unwrap();
    let listing = folder.look().unwrap();
    assert_eq!(broken(&listing).len(), 4);
    assert!(listing.presets.iter().any(|entry| entry.name == "Fixed"));
    assert!(listing.presets.iter().all(|entry| entry.name != "Lead"));
}

fn draft(name: &str) -> Draft {
    Draft {
        source: None,
        text: None,
        preset: simple(name),
    }
}

#[test]
fn only_sessions_that_are_over_are_recovered() {
    let (root, mut first) = library();
    assert_eq!(first.recover(), None);
    first.guard(Some(&draft("one"))).unwrap();
    // Another one starts while the first still runs.
    let mut second = Folder::open(root.path().to_owned());
    assert_eq!(second.recover(), None);
    second.guard(Some(&draft("two"))).unwrap();

    drop(first);
    let mut third = Folder::open(root.path().to_owned());
    let id = third.recover().unwrap();
    let listing = third.look().unwrap();
    assert_eq!(listing.drafts.len(), 1, "the second is still running");
    assert_eq!(listing.drafts[0].id, id);
    let found = listing.drafts[0].draft.as_ref().unwrap();
    assert_eq!(found.preset.name, "one");

    second.guard(None).unwrap();
    drop((second, third));
    let mut fourth = Folder::open(root.path().to_owned());
    assert_eq!(fourth.recover(), None, "nothing is recovered twice");
}

#[test]
fn a_copy_cut_short_does_not_hide_that_there_was_one() {
    let (root, mut folder) = library();
    fs::create_dir(root.path().join("drafts")).unwrap();
    fs::write(root.path().join("drafts/live-0.toml"), "[preset]\nver").unwrap();
    assert_eq!(folder.recover(), None);
    let listing = folder.look().unwrap();
    assert!(listing.drafts[0].draft.is_err());
}

#[test]
fn packed_presets_bring_their_files_to_another_computer() {
    let (here, _) = library();
    let (there, _) = library();
    let amp = here.path().join("My Amp.nam");
    fs::copy(fixture("lstm.nam"), &amp).unwrap();
    let mut preset = rich("Rig", &amp);
    let mut gone = block("cab");
    gone.file = Some(PresetFile {
        path: here.path().join("lost.wav"),
        sha256: None,
    });
    preset.blocks.push(gone);
    let packed = here.path().join("Rig.tonebench");
    assert_eq!(bundle::export(&packed, &preset, false).unwrap(), ["lost"]);
    let again = bundle::export(&packed, &preset, false);
    assert!(matches!(again, Err(SaveError::WouldOverwrite)));

    // Something else has the name of the capture there.
    let captures = there.path().join("captures");
    fs::create_dir_all(&captures).unwrap();
    fs::write(captures.join("My Amp.nam"), "another").unwrap();
    let added = bundle::import(&packed, there.path(), &["Rig".to_owned()]).unwrap();
    assert_eq!(added.preset.name, "Rig 2");
    fs::remove_file(&amp).unwrap();
    let read = files::read(&added.path).unwrap().0;
    let file = read.blocks[1].a[1].b[0].file.clone().unwrap();
    let copy = captures.join("My Amp 2.nam").canonicalize();
    assert_eq!(file.path.canonicalize().unwrap(), copy.unwrap());
    assert!(file.sha256.is_some());
    assert_eq!(
        fs::read(&file.path).unwrap(),
        fs::read(fixture("lstm.nam")).unwrap()
    );
    assert_eq!(read.tempo, preset.tempo);
    assert_eq!(read.blocks[1].b, preset.blocks[1].b);

    // The same capture is not stored twice.
    bundle::import(&packed, there.path(), &[]).unwrap();
    assert_eq!(names_in(&captures), ["My Amp 2.nam", "My Amp.nam"]);
}

/// Packs a preset that uses `file`, next to other entries.
fn archive(folder: &Path, file: &str, sha256: Option<&str>, entries: &[(&str, &[u8])]) -> PathBuf {
    let mut amp = block("nam");
    amp.file = Some(PresetFile {
        path: file.into(),
        sha256: sha256.map(str::to_owned),
    });
    let preset = Preset::new("Trap", vec![amp]).to_toml().unwrap();
    let path = folder.join("trap.tonebench");
    let mut archive = ZipWriter::new(fs::File::create(&path).unwrap());
    let given = entries.iter().any(|(name, _)| *name == "preset.toml");
    let preset = (!given).then_some(("preset.toml", preset.as_bytes()));
    for (name, contents) in entries.iter().copied().chain(preset) {
        let options = SimpleFileOptions::default();
        archive.start_file(name, options).unwrap();
        archive.write_all(contents).unwrap();
    }
    archive.finish().unwrap();
    path
}

#[test]
fn hostile_packages_are_refused_and_leave_nothing_behind() {
    let outer = tempfile::tempdir().unwrap();
    let root = outer.path().join("app/tonebench");
    fs::create_dir_all(&root).unwrap();
    let zeros = vec![0; (64 << 20) + 1];
    let long = vec![b' '; 2 << 20];
    let amp: &[u8] = b"{}";
    let refuse = |what: &str, path: &Path| {
        let result = bundle::import(path, &root, &[]);
        assert!(result.is_err(), "{what}: {result:?}");
        assert!(names_in(&root.join("presets")).is_empty(), "{what}");
        assert!(names_in(&root.join("captures")).is_empty(), "{what}");
        assert_eq!(names_in(outer.path()), ["app", "trap.tonebench"], "{what}");
        assert_eq!(names_in(&outer.path().join("app")), ["tonebench"], "{what}");
    };
    for name in [
        "files/../../../evil.nam",
        "../evil.nam",
        "/etc/evil.nam",
        "files/a/b.nam",
        "files\\..\\evil.nam",
        "files/..\\evil.nam",
        "files/evil.sh",
        "files/.nam",
        "files/",
    ] {
        refuse(name, &archive(outer.path(), name, None, &[(name, amp)]));
    }
    let file = "files/a.nam";
    let wrong = "0".repeat(64);
    let damaged = archive(outer.path(), file, Some(&wrong), &[(file, amp)]);
    refuse("wrong hash", &damaged);
    refuse(
        "too large",
        &archive(outer.path(), file, None, &[(file, &zeros)]),
    );
    let long = archive(outer.path(), file, None, &[("preset.toml", &long)]);
    refuse("long preset", &long);

    let good = archive(outer.path(), file, None, &[(file, amp)]);
    let bytes = fs::read(&good).unwrap();
    fs::write(&good, &bytes[..bytes.len() - 30]).unwrap();
    refuse("cut short", &good);
    fs::write(&good, "not an archive").unwrap();
    refuse("not an archive", &good);
    fs::write(&good, &bytes).unwrap();
    bundle::import(&good, &root, &[]).unwrap();
    assert_eq!(names_in(&root.join("captures")), ["a.nam"]);
}

// The whole interface.

fn start(root: &Path) -> Harness {
    let store = Store::at(root.to_owned());
    let mut harness = Harness::with_store([1920, 1200], 1.6, store);
    harness.settle().unwrap();
    harness
}

fn with_presets(names: &[&str]) -> (TempDir, Harness) {
    let (root, folder) = library();
    for name in names {
        folder.add(&simple(name)).unwrap();
    }
    let harness = start(root.path());
    (root, harness)
}

fn key(harness: &mut Harness, modifiers: Modifiers, key: Key) {
    harness.press(modifiers, key);
    harness.settle().unwrap();
}

fn plain(harness: &mut Harness, wanted: Key) {
    key(harness, Modifiers::NONE, wanted);
}

fn command(harness: &mut Harness, wanted: Key) {
    key(harness, Modifiers::COMMAND, wanted);
}

fn write(harness: &mut Harness, text: &str) {
    harness.event(Event::Text(text.to_owned()));
    harness.settle().unwrap();
}

fn name(harness: &Harness) -> &str {
    &harness.shell.document.name
}

fn add(harness: &mut Harness, effect: &str) {
    let ctx = harness.ctx.clone();
    let effect = effects::find(effect).unwrap();
    harness.shell.add_after_selection(&ctx, effect);
    harness.settle().unwrap();
}

/// Lets a second pass, by when the chain has been copied.
fn wait(harness: &mut Harness) {
    for _ in 0..160 {
        harness.frame();
    }
    harness.settle().unwrap();
}

fn place(harness: &Harness, label: &str) -> Option<Pos2> {
    let mut nodes = harness.nodes.iter();
    let (_, node) = nodes.find(|(_, node)| node.label() == Some(label))?;
    let bounds = node.bounds()?;
    let min = pos2(bounds.x0 as f32, bounds.y0 as f32);
    Some(min.lerp(pos2(bounds.x1 as f32, bounds.y1 as f32), 0.5))
}

fn click(harness: &mut Harness, label: &str) {
    let at = place(harness, label).unwrap_or_else(|| panic!("no {label}"));
    harness.move_to(at);
    harness.frame();
    harness.button(at, true);
    harness.frame();
    harness.button(at, false);
    harness.settle().unwrap();
}

#[test]
fn a_new_chain_is_saved_with_only_a_name() {
    let (root, mut harness) = with_presets(&["Lead"]);
    add(&mut harness, "gain");
    command(&mut harness, Key::S);
    assert!(harness.shell.take_dialog().is_none());
    write(&mut harness, "lead");
    plain(&mut harness, Key::Enter);
    // That is taken, so another name is suggested and nothing is saved yet.
    assert!(harness.shell.session.is_modified());
    plain(&mut harness, Key::Enter);
    assert!(!harness.shell.session.is_modified());
    assert_eq!(name(&harness), "lead 2");
    let presets = root.path().join("presets");
    assert_eq!(names_in(&presets), ["Lead.toml", "lead 2.toml"]);

    // From now on it is saved without a question.
    add(&mut harness, "eq");
    command(&mut harness, Key::S);
    assert!(harness.shell.popup.is_none());
    let saved = files::read(&presets.join("lead 2.toml")).unwrap().0;
    assert_eq!(saved.blocks.len(), 2);
    // Escape saves nothing.
    key(&mut harness, Modifiers::COMMAND | Modifiers::SHIFT, Key::S);
    plain(&mut harness, Key::Escape);
    assert!(harness.shell.popup.is_none());
    assert_eq!(names_in(&presets).len(), 2);
}

#[test]
fn stepping_follows_the_set_list_and_passes_over_broken_presets() {
    let (root, mut harness) = with_presets(&["A", "B", "C", "D"]);
    fs::write(root.path().join("presets/B.toml"), "broken").unwrap();
    harness.shell.files.with_library(|_| Done::Nothing);
    harness.settle().unwrap();
    let walk = |harness: &mut Harness, wanted, names: &[&str]| {
        for expected in names {
            plain(harness, wanted);
            assert_eq!(name(harness), *expected);
        }
    };
    walk(&mut harness, Key::PageDown, &["A", "C", "D", "A"]);
    walk(&mut harness, Key::PageUp, &["D", "C"]);
    harness.shell.store.settings.set_list = ["D", "gone", "A"].map(|n| format!("{n}.toml")).into();
    walk(&mut harness, Key::PageDown, &["D", "A", "D"]);
}

#[test]
fn switching_keeps_edits_without_a_question() {
    let (root, mut harness) = with_presets(&["A", "B"]);
    plain(&mut harness, Key::PageDown);
    add(&mut harness, "reverb");
    plain(&mut harness, Key::PageDown);
    assert_eq!(name(&harness), "B");
    assert!(harness.shell.popup.is_none());
    // A sounds as it was saved.
    plain(&mut harness, Key::PageUp);
    assert_eq!(harness.shell.session.chain().len(), 1);
    assert!(!harness.shell.session.is_modified());

    click(&mut harness, "Bring back");
    assert_eq!(harness.shell.session.chain().len(), 2);
    assert!(harness.shell.session.is_modified());
    assert_eq!(name(&harness), "A");
    // Saving goes to the preset the edits were made to, and settles the matter.
    command(&mut harness, Key::S);
    let saved = files::read(&root.path().join("presets/A.toml")).unwrap().0;
    assert_eq!(saved.blocks.len(), 2);
    assert!(harness.shell.library.drafts().is_empty());
    let drafts = names_in(&root.path().join("drafts"));
    assert!(
        drafts.iter().all(|name| !name.ends_with(".toml")),
        "{drafts:?}"
    );
}

#[test]
fn edits_are_kept_across_launches_and_replace_their_older_state() {
    let (root, mut harness) = with_presets(&["A", "B"]);
    add(&mut harness, "reverb");
    plain(&mut harness, Key::PageDown);
    click(&mut harness, "Bring back");
    add(&mut harness, "eq");
    plain(&mut harness, Key::PageDown);
    drop(harness);
    let harness = start(root.path());
    let drafts = harness.shell.library.drafts();
    assert_eq!(drafts.len(), 1);
    let draft = drafts[0].draft.as_ref().unwrap();
    assert_eq!(draft.preset.blocks.len(), 2);
}

#[test]
fn a_crash_costs_nothing() {
    let (root, mut harness) = with_presets(&["A"]);
    plain(&mut harness, Key::PageDown);
    add(&mut harness, "reverb");
    wait(&mut harness);
    add(&mut harness, "eq");
    wait(&mut harness);
    // Going away without closing the window is what a crash looks like.
    drop(harness);

    let mut harness = start(root.path());
    assert_eq!(harness.shell.session.chain().len(), 3);
    assert_eq!(name(&harness), "A");
    assert!(harness.shell.session.is_modified());
    wait(&mut harness);
    drop(harness);
    // If that chain is what crashes it, the next start must work.
    let mut harness = start(root.path());
    assert!(harness.shell.session.chain().is_empty());
    assert_eq!(harness.shell.library.drafts().len(), 1);

    // An ordinary end is not mistaken for a crash.
    plain(&mut harness, Key::PageDown);
    add(&mut harness, "wah");
    wait(&mut harness);
    harness.close_requested = true;
    harness.frame();
    assert!(harness.commands.contains(&ViewportCommand::CancelClose));
    harness.settle().unwrap();
    click(&mut harness, "Don't save");
    drop(harness);
    let harness = start(root.path());
    assert!(harness.shell.session.chain().is_empty());
    assert_eq!(harness.shell.library.drafts().len(), 2, "kept all the same");
}

/// A library with a delay whose time already is a dotted eighth at 120 beats
/// per minute, and another preset.
fn with_delay() -> (TempDir, Harness) {
    let (root, folder) = library();
    let mut echo = block("delay");
    echo.params.insert("time".to_owned(), 375.0);
    folder.add(&Preset::new("A", vec![echo])).unwrap();
    folder.add(&simple("B")).unwrap();
    let harness = start(root.path());
    (root, harness)
}

#[test]
fn tempo_and_notes_alone_are_edits_worth_keeping() {
    let tempo: fn(&mut Session) = |session| session.set_tempo(93.5);
    let note: fn(&mut Session) = |session| {
        let delay = session.chain()[0].id;
        session.set_note(delay, 0, "1/8.".parse().ok());
        assert_eq!(session.chain()[0].values[0], 375.0, "only the note differs");
    };
    for edit in [tempo, note] {
        let (_root, mut harness) = with_delay();
        plain(&mut harness, Key::PageDown);
        assert!(!harness.shell.session.is_modified());
        edit(&mut harness.shell.session);
        harness.shell.session.commit();
        let edited = harness.shell.session.preset("");
        assert!(harness.shell.session.is_modified());
        plain(&mut harness, Key::PageDown);
        assert_ne!(harness.shell.session.preset(""), edited);
        click(&mut harness, "Bring back");
        assert_eq!(harness.shell.session.preset(""), edited);
        assert!(harness.shell.session.is_modified());

        // The same after a crash, right after making the edit.
        let (root, mut harness) = with_delay();
        plain(&mut harness, Key::PageDown);
        edit(&mut harness.shell.session);
        harness.shell.session.commit();
        wait(&mut harness);
        drop(harness);
        let mut harness = start(root.path());
        assert_eq!(harness.shell.session.preset(""), edited);
        assert!(harness.shell.session.is_modified());
        command(&mut harness, Key::S);
        assert!(!harness.shell.session.is_modified());
        let saved = files::read(&root.path().join("presets/A.toml")).unwrap().0;
        assert_eq!(saved.tempo, edited.tempo);
        assert_eq!(saved.blocks[0].notes, edited.blocks[0].notes);
    }
}

#[test]
fn a_tapped_tempo_stays_with_its_preset() {
    let (_root, mut harness) = with_delay();
    plain(&mut harness, Key::PageDown);
    // Not settled for yet when the preset is switched with the pointer.
    for _ in 0..4 {
        harness.press(Modifiers::NONE, Key::B);
        for _ in 0..86 {
            harness.frame();
        }
    }
    click(&mut harness, "Next preset");
    wait(&mut harness);
    wait(&mut harness);
    assert_eq!(name(&harness), "B");
    assert_eq!(harness.shell.session.tempo(), 120.0);
    assert!(!harness.shell.session.is_modified());
    click(&mut harness, "Bring back");
    let tempo = harness.shell.session.tempo();
    assert!((98.0..=100.0).contains(&tempo), "{tempo}");
}

#[test]
fn lanes_notes_and_tempo_survive_the_library() {
    let (_root, mut harness) = with_presets(&["Zero"]);
    // Frames only: an engine without splits never comes to rest.
    let frames = |harness: &mut Harness, done: &dyn Fn(&Harness) -> bool| {
        for _ in 0..1000 {
            if done(harness) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
            harness.frame();
        }
        panic!("nothing happened");
    };
    let session = &mut harness.shell.session;
    session
        .load(&rich("", &fixture("lstm.nam")))
        .expect("a valid preset");
    session.set_tempo(87.0);
    session.commit();
    // Their hashes are part of the preset once they are loaded.
    frames(&mut harness, &|h| {
        let mut chain = h.shell.session.chain().iter();
        !chain.any(|block| h.shell.session.file_status(block.id) == Some(FileStatus::Loading))
    });
    let made = harness.shell.session.preset("Rig");
    assert_eq!(made.blocks[1].a[1].b[0].effect, "nam");
    assert_eq!(made.blocks[1].b[0].notes["time"], "1/8.");

    harness.press(Modifiers::COMMAND, Key::S);
    harness.event(Event::Text("Rig".to_owned()));
    harness.frame();
    harness.press(Modifiers::NONE, Key::Enter);
    frames(&mut harness, &|h| !h.shell.session.is_modified());
    harness.press(Modifiers::COMMAND, Key::N);
    assert!(harness.shell.session.chain().is_empty());
    assert_eq!(harness.shell.session.tempo(), 120.0);

    frames(&mut harness, &|h| {
        h.shell.library.listing.presets.len() == 2
    });
    harness.press(Modifiers::NONE, Key::PageDown);
    assert_eq!(name(&harness), "Rig");
    let session = &harness.shell.session;
    assert_eq!(session.preset("Rig"), made);
    assert!(!session.is_modified());
}

#[test]
fn a_preset_changed_elsewhere_is_not_overwritten_unasked() {
    let (root, mut harness) = with_presets(&["A"]);
    plain(&mut harness, Key::PageDown);
    add(&mut harness, "reverb");
    let path = root.path().join("presets/A.toml");
    let theirs = simple("Theirs").to_toml().unwrap();
    fs::write(&path, &theirs).unwrap();
    command(&mut harness, Key::S);
    assert!(matches!(harness.shell.popup, Some(Popup::Overwrite(_))));
    assert_eq!(fs::read_to_string(&path).unwrap(), theirs);
    click(&mut harness, "Replace");
    assert_eq!(files::read(&path).unwrap().0.blocks.len(), 2);
    let deleted = root.path().join("presets/deleted");
    let kept = names_in(&deleted).remove(0);
    assert_eq!(fs::read_to_string(deleted.join(kept)).unwrap(), theirs);
}

#[test]
fn the_panel_works_from_the_keyboard() {
    let (root, mut harness) = with_presets(&["Clean", "Crunch", "Lead"]);
    let presets = root.path().join("presets");
    plain(&mut harness, Key::P);
    write(&mut harness, "cr");
    plain(&mut harness, Key::Enter);
    assert_eq!(name(&harness), "Crunch");
    assert!(harness.shell.popup.is_none());

    // Renaming the current preset keeps it current.
    plain(&mut harness, Key::P);
    plain(&mut harness, Key::F2);
    write(&mut harness, "Dirty/Loud");
    plain(&mut harness, Key::Enter);
    assert_eq!(name(&harness), "Dirty/Loud");
    assert!(presets.join("Dirty-Loud.toml").exists());

    command(&mut harness, Key::L);
    let set_list = |harness: &Harness| harness.shell.store.settings.set_list.clone();
    assert_eq!(set_list(&harness), ["Dirty-Loud.toml"]);
    command(&mut harness, Key::D);
    assert!(presets.join("Dirty-Loud 2.toml").exists());
    command(&mut harness, Key::L);
    key(&mut harness, Modifiers::ALT, Key::ArrowUp);
    assert_eq!(set_list(&harness), ["Dirty-Loud 2.toml", "Dirty-Loud.toml"]);

    command(&mut harness, Key::Delete);
    assert!(!presets.join("Dirty-Loud 2.toml").exists());
    command(&mut harness, Key::Z);
    assert!(presets.join("Dirty-Loud 2.toml").exists());
    // It also has its place in the set list again.
    let list = set_list(&harness);
    assert_eq!(harness.shell.library.set_list(&list).len(), 2);
    plain(&mut harness, Key::Escape);
    assert!(harness.shell.popup.is_none());
}

#[test]
fn the_panel_works_with_the_pointer() {
    let (root, mut harness) = with_presets(&["Clean", "Lead"]);
    let presets = root.path().join("presets");
    click(&mut harness, "Untitled");
    let row = place(&harness, "Lead").unwrap();
    harness.move_to(row);
    harness.settle().unwrap();
    click(&mut harness, "Delete");
    assert!(!presets.join("Lead.toml").exists());
    // The message is in front of the panel and can be used.
    click(&mut harness, "Put back");
    assert!(presets.join("Lead.toml").exists());
    click(&mut harness, "Rename");
    write(&mut harness, "Loud");
    plain(&mut harness, Key::Enter);
    click(&mut harness, "Loud");
    assert_eq!(name(&harness), "Loud");
    assert!(harness.shell.popup.is_none());
    click(&mut harness, "Next preset");
    assert_eq!(name(&harness), "Clean");
}

#[test]
#[ignore = "prints how long frames take with a large library"]
fn frames_with_a_large_library() {
    let names: Vec<_> = (0..1000).map(|i| format!("Preset {i}")).collect();
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let (_root, mut harness) = with_presets(&names);
    harness.shell.store.settings.set_list = names[..50]
        .iter()
        .map(|name| format!("{name}.toml"))
        .collect();
    for state in ["closed", "open"] {
        let mut times: Vec<_> = (0..200).map(|_| harness.frame()).collect();
        times.sort();
        println!("{state}: median {:?}, 99% {:?}", times[100], times[198]);
        harness.press(Modifiers::NONE, Key::P);
    }
}

#[test]
fn the_set_list_is_ordered_by_dragging() {
    let (root, mut harness) = with_presets(&["A", "B", "C"]);
    harness.shell.store.settings.set_list = ["A", "B", "C"].map(|n| format!("{n}.toml")).into();
    plain(&mut harness, Key::P);
    let from = place(&harness, "A").unwrap();
    let to = place(&harness, "C").unwrap() + vec2(0.0, 5.0);
    harness.move_to(from);
    harness.frame();
    harness.button(from, true);
    harness.frame();
    for step in 1..=20 {
        harness.move_to(from.lerp(to, step as f32 / 20.0));
        harness.frame();
    }
    harness.button(to, false);
    harness.settle().unwrap();
    let expected = ["B.toml", "C.toml", "A.toml"];
    assert_eq!(harness.shell.store.settings.set_list, expected);
    assert!(matches!(harness.shell.popup, Some(Popup::Library(_))));
    drop(harness);
    assert_eq!(start(root.path()).shell.store.settings.set_list, expected);
}

#[test]
fn deleting_the_current_preset_leaves_its_sound_and_saving_restores_it() {
    let (root, mut harness) = with_presets(&["A"]);
    plain(&mut harness, Key::PageDown);
    plain(&mut harness, Key::P);
    command(&mut harness, Key::Delete);
    plain(&mut harness, Key::Escape);
    let path = root.path().join("presets/A.toml");
    assert!(!path.exists());
    assert_eq!(harness.shell.session.chain().len(), 1);
    command(&mut harness, Key::S);
    assert!(path.exists());
}

#[test]
fn exported_presets_can_be_imported_again() {
    let (root, mut harness) = with_presets(&["A"]);
    plain(&mut harness, Key::PageDown);
    add(&mut harness, "reverb");
    plain(&mut harness, Key::P);
    command(&mut harness, Key::E);
    let dialog = harness.shell.take_dialog();
    assert!(matches!(dialog, Some(Dialog::Export { name }) if name == "A"));
    let packed = root.path().join("A.tonebench");
    harness.shell.files.answer(Done::ExportTo(packed.clone()));
    harness.settle().unwrap();
    harness.frame();
    harness.settle().unwrap();
    assert!(packed.exists());
    plain(&mut harness, Key::Escape);

    let ctx = harness.ctx.clone();
    let dropped = [packed];
    let paths = dropped.iter().map(PathBuf::as_path);
    harness.shell.take_files(&ctx, paths);
    harness.settle().unwrap();
    assert_eq!(name(&harness), "A 2");
    // What was heard was exported, with the edits.
    assert_eq!(harness.shell.session.chain().len(), 2);
}

#[test]
fn an_open_library_is_at_rest() {
    let (_root, mut harness) = with_presets(&["A", "B"]);
    plain(&mut harness, Key::PageDown);
    add(&mut harness, "reverb");
    wait(&mut harness);
    // Only the text cursor blinks.
    plain(&mut harness, Key::P);
    wait(&mut harness);
    // The next blink may be due any moment, but the one after it is not.
    let blinks = (0..20).any(|_| {
        harness.frame();
        harness.repaint.as_secs_f32() > 0.1
    });
    assert!(blinks);
    plain(&mut harness, Key::Escape);
    wait(&mut harness);
    // At most one more look at the chain is due, and then nothing.
    let rests = (0..160).any(|_| {
        harness.frame();
        harness.repaint == std::time::Duration::MAX
    });
    assert!(rests);
}
