//! Choosing amps and cabs, and adding more of them.

use std::collections::HashSet;
use std::sync::Arc;

use tonebench_engine::{Preset, PresetBlock, PresetFile};

use super::*;
use crate::app::{
    document::Popup,
    library::{
        folder::presets_folder,
        models::{Model, Shelf, captures_folder, stomp_folder},
        starter,
    },
    settings::Store,
};

const AMPS: [&str; 14] = [
    "American Clean",
    "Bass Rig",
    "Boutique Clean Stack",
    "Boutique Edge",
    "British Crunch",
    "British Stack",
    "Chime Combo",
    "Chime Crunch",
    "German Stack",
    "Lead Stack",
    "Modern High Gain",
    "Seventies Stack",
    "Solid-State Clean",
    "Tube Bass",
];
/// Those of them that have their speakers in them.
const RIGS: [&str; 8] = [
    "Bass Rig",
    "Boutique Clean Stack",
    "British Stack",
    "Chime Combo",
    "German Stack",
    "Lead Stack",
    "Seventies Stack",
    "Solid-State Clean",
];
const CABS: [&str; 10] = [
    "1x12 Open Back",
    "2x12 Open Back",
    "4x12 Brutal Rockdriver",
    "4x12 Brutal V30",
    "4x12 Closed Back",
    "4x12 Oversized",
    "8x10 Bass",
    "American Speaker",
    "British Speaker",
    "Vintage Bass",
];

/// The interface with everything that comes with the application.
pub(super) fn start(root: &Path, effects: &[&str]) -> Harness {
    start_at(root, effects, [2560, 2400])
}

pub(super) fn start_at(root: &Path, effects: &[&str], size: [u32; 2]) -> Harness {
    starter::install(root).unwrap();
    let mut harness = Harness::with_store(size, SCALE, Store::at(root.to_owned()));
    harness.settle().unwrap();
    for id in effects {
        let effect = crate::app::effects::find(id).unwrap();
        let ctx = harness.ctx.clone();
        harness.shell.add_after_selection(&ctx, effect);
    }
    harness.settle().unwrap();
    harness
}

fn models(harness: &Harness) -> Arc<[Arc<Model>]> {
    harness.shell.library.models.clone().unwrap()
}

fn names(harness: &Harness, effect: &str) -> Vec<String> {
    let models = models(harness);
    let models = models.iter().filter(|model| model.effect.id == effect);
    models.map(|model| model.name.clone()).collect()
}

fn is_shown(harness: &Harness, label: &str) -> bool {
    let mut nodes = harness.nodes.iter();
    nodes.any(|(_, node)| node.label() == Some(label) || node.value() == Some(label))
}

/// Presses "Add model" and answers the dialog.
pub(super) fn add(harness: &mut Harness, button: &str, files: &[PathBuf]) {
    if !is_shown(harness, button) {
        let mut stomps = Stomp::ALL.into_iter();
        let kind = match stomps.find(|stomp| button.contains(stomp.name())) {
            Some(stomp) => stomp.kind(),
            None if button.contains("amp") => Kind::Amp,
            None => Kind::Cab,
        };
        click_section(harness, kind);
    }
    click(harness, button);
    let Some(Dialog::Models { purpose, stomp, .. }) = harness.shell.take_dialog() else {
        panic!("did not ask for files");
    };
    let chosen = Done::Chosen(files.to_vec(), stomp, purpose);
    harness.shell.files.answer(chosen);
    harness.frame();
    harness.settle().unwrap();
}

/// A capture that is unlike all others, by a different name.
pub(super) fn capture_called(folder: &Path, name: &str) -> PathBuf {
    let path = folder.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut text = fs::read_to_string(capture()).unwrap();
    text.push_str(&" ".repeat(1 + name.len()));
    text.push_str(&"\n".repeat(name.bytes().map(usize::from).sum::<usize>() % 97));
    fs::write(&path, text).unwrap();
    path
}

fn file(harness: &Harness, index: usize) -> PathBuf {
    let block = &harness.shell.session.chain()[index];
    block.file.as_ref().unwrap().path.clone()
}

fn is_ready(harness: &mut Harness, index: usize) {
    let id = id(harness, index);
    wait_until(harness, "model", |h| {
        h.shell.session.file_status(id) == Some(FileStatus::Ready)
    });
    harness.settle().unwrap();
}

fn notice(harness: &Harness) -> &str {
    &harness.shell.notice.as_ref().unwrap().text
}

fn files_in(folder: &Path) -> Vec<String> {
    let files = fs::read_dir(folder).unwrap();
    let mut names: Vec<_> = files
        .map(|file| file.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn what_comes_with_the_application_is_listed_and_plays_after_one_click() {
    let root = tempfile::tempdir().unwrap();
    let mut harness = start(root.path(), &[]);
    assert_eq!(names(&harness, "nam"), AMPS);
    assert_eq!(names(&harness, "cab"), CABS);
    assert!(models(&harness).iter().all(|model| model.included));
    // Every amp has a picture of its own. Cabs of the same type share one.
    let models = models(&harness);
    let looks = |effect: &str| -> HashSet<_> {
        let models = models.iter().filter(|model| model.effect.id == effect);
        models.filter_map(|model| model.look).collect()
    };
    assert_eq!(looks("nam").len(), AMPS.len());
    assert_eq!(looks("cab").len(), 5);

    click_section(&mut harness, Kind::Amp);
    for amp in AMPS {
        // Those that have their speakers in them are elsewhere.
        assert_eq!(is_shown(&harness, amp), !RIGS.contains(&amp), "{amp}");
    }
    // No block that has yet to be given a file.
    assert!(!is_shown(&harness, "NAM Capture"));
    click(&mut harness, "British Crunch");
    assert!(harness.shell.take_dialog().is_none());
    assert_eq!(chain(&harness), ["nam"]);
    is_ready(&mut harness, 0);
    let looks_like = harness.shell.stage.block_size(id(&harness, 0)).unwrap();
    let nam = harness.shell.session.chain()[0].effect;
    assert_eq!(
        looks_like,
        gear::captured_face(nam, Look::Head(Amp::Plexi)).size
    );

    click_gear(&mut harness, "4x12 Closed Back");
    assert_eq!(chain(&harness), ["nam", "cab"]);
    is_ready(&mut harness, 1);
    command(&mut harness, Key::Z);
    command(&mut harness, Key::Z);
    assert!(chain(&harness).is_empty(), "each was one step");
}

#[test]
fn an_amp_is_dragged_onto_the_board_with_its_own_look() {
    let root = tempfile::tempdir().unwrap();
    let mut harness = start(root.path(), &["gain", "eq"]);
    let row = gear(&mut harness, "Solid-State Clean");
    let first = harness.shell.stage.block_rect(id(&harness, 0)).unwrap();
    let left_of_first = pos2(first.left() - 60.0, first.center().y);
    press(&mut harness, row);
    drag(&mut harness, row, left_of_first);
    let (carried, on_board) = harness.shell.stage.carried().unwrap();
    assert_eq!((carried.look, on_board), (Some(Look::Rig(Amp::Jazz)), true));
    release(&mut harness, left_of_first);
    // Where exactly depends on how the rows wrap, but it is not just added last.
    let place = chain(&harness).iter().position(|id| *id == "nam").unwrap();
    assert!(chain(&harness).len() == 3 && place < 2, "{place}");
    is_ready(&mut harness, place);
    assert!(file(&harness, place).ends_with("Solid-State Clean.nam"));
}

#[test]
fn added_models_are_copied_listed_and_still_there_after_a_restart() {
    let (root, elsewhere) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let mut harness = start(root.path(), &[]);
    let long = format!("{}.nam", "Very long name ".repeat(12).trim());
    let files = [
        "JCM800_2203  bright.nam",
        "Orange/clean 2.nam",
        long.as_str(),
    ];
    let files = files.map(|name| capture_called(elsewhere.path(), name));
    add(&mut harness, "Add amp model", &files);
    assert_eq!(notice(&harness), "Added 3 models");
    assert!(chain(&harness).is_empty(), "only the list was asked for");
    assert!(is_shown(&harness, "JCM800 2203 bright"));
    let look = |harness: &Harness, name: &str| {
        let models = models(harness);
        let model = models.iter().find(|model| model.name == name);
        model.expect(name).look
    };
    assert_eq!(
        look(&harness, "JCM800 2203 bright"),
        Some(Look::Head(Amp::Plexi))
    );
    // The folder said what it was.
    assert_eq!(
        look(&harness, "Orange clean 2"),
        Some(Look::Head(Amp::Orange))
    );

    let cab = elsewhere.path().join("My Cab.WAV");
    let source = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = source.join("../tonebench-captures/tests/fixtures/lstm.wav");
    fs::copy(source, &cab).unwrap();
    add(&mut harness, "Add cab model", std::slice::from_ref(&cab));
    assert_eq!(notice(&harness), "Added My Cab");
    drop(harness);

    // The originals are not needed any more.
    drop(elsewhere);
    let mut harness = start(root.path(), &[]);
    assert_eq!(names(&harness, "nam").len(), AMPS.len() + 3);
    assert_eq!(names(&harness, "cab").len(), CABS.len() + 1);
    click_gear(&mut harness, "JCM800 2203 bright");
    is_ready(&mut harness, 0);
    let copy = captures_folder(root.path()).join("JCM800_2203  bright.nam");
    assert_eq!(file(&harness, 0), copy);
}

#[test]
fn what_cannot_be_played_is_refused_and_leaves_nothing_behind() {
    let (root, elsewhere) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let mut harness = start(root.path(), &[]);
    let before = files_in(&captures_folder(root.path()));
    let write = |name: &str, contents: &str| {
        let path = elsewhere.path().join(name);
        fs::write(&path, contents).unwrap();
        path
    };
    for (path, reason) in [
        (write("broken.nam", "{\"weights\": "), "not a NAM capture"),
        (write("empty.nam", "{}"), "not a NAM capture"),
        (write("song.wav", "ID3"), "not a WAV file"),
        (write("notes.txt", "x"), "not a capture"),
        (elsewhere.path().join("gone.nam"), "os error"),
    ] {
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        add(&mut harness, "Add amp model", &[path]);
        let notice = notice(&harness);
        assert!(
            notice.starts_with(&format!("{name} was not added. ")) && notice.contains(reason),
            "{notice}"
        );
        assert_eq!(files_in(&captures_folder(root.path())), before);
    }
    // Good ones are added all the same.
    let good = capture_called(elsewhere.path(), "good.nam");
    let bad = elsewhere.path().join("broken.nam");
    add(&mut harness, "Add amp model", &[bad, good]);
    assert_eq!(
        notice(&harness),
        "Added 1 model. broken.nam cannot be played"
    );
    assert!(names(&harness, "nam").contains(&"good".to_owned()));
}

#[test]
fn the_same_file_is_added_once_and_a_namesake_replaces_nothing() {
    let (root, elsewhere) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let mut harness = start(root.path(), &[]);
    let one = capture_called(elsewhere.path(), "Amp.nam");
    add(&mut harness, "Add amp model", std::slice::from_ref(&one));
    let again = elsewhere.path().join("Another name.nam");
    fs::copy(&one, &again).unwrap();
    for path in [one, again] {
        add(&mut harness, "Add amp model", &[path]);
        assert_eq!(notice(&harness), "Amp is already there");
    }
    // So is one that came with the application.
    let own = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/starter/files/Tube Bass.nam");
    add(&mut harness, "Add amp model", &[own]);
    assert_eq!(notice(&harness), "Tube Bass is already there");
    assert_eq!(names(&harness, "nam").len(), AMPS.len() + 1);

    let captures = captures_folder(root.path());
    let first = fs::read(captures.join("Amp.nam")).unwrap();
    let mut other = fs::read(elsewhere.path().join("Amp.nam")).unwrap();
    other.push(b'\n');
    let namesake = elsewhere.path().join("other/Amp.nam");
    fs::create_dir(namesake.parent().unwrap()).unwrap();
    fs::write(&namesake, &other).unwrap();
    add(&mut harness, "Add amp model", &[namesake]);
    assert_eq!(notice(&harness), "Added Amp 2");
    assert_eq!(fs::read(captures.join("Amp.nam")).unwrap(), first);
    assert_eq!(fs::read(captures.join("Amp 2.nam")).unwrap(), other);
}

#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_written_to_is_reported() {
    use std::os::unix::fs::PermissionsExt;
    let (root, elsewhere) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let mut harness = start(root.path(), &[]);
    let captures = captures_folder(root.path());
    let allow = |mode| fs::set_permissions(&captures, fs::Permissions::from_mode(mode)).unwrap();
    allow(0o500);
    let all_powerful = tempfile::tempfile_in(&captures).is_ok();
    let one = capture_called(elsewhere.path(), "Amp.nam");
    add(&mut harness, "Add amp model", &[one]);
    allow(0o700);
    if !all_powerful {
        let notice = notice(&harness);
        assert!(
            notice.contains("nothing can be written") || notice.contains("Nothing can be written"),
            "{notice}"
        );
        assert_eq!(names(&harness, "nam"), AMPS);
    }
}

#[test]
fn a_block_on_the_board_changes_to_another_model_and_back() {
    let (root, elsewhere) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let mut harness = start(root.path(), &["gain"]);
    click_gear(&mut harness, "British Crunch");
    is_ready(&mut harness, 1);
    let amp = id(&harness, 1);
    harness.shell.session.set_value(amp, 1, 3.0);
    key(&mut harness, Key::G);
    assert!(harness.shell.drawer.is_none());

    // From the tape, and from the keyboard.
    click(&mut harness, "British Crunch");
    find(&harness, "Replaces British Crunch");
    key(&mut harness, Key::Escape);
    harness.shell.selected = Some(amp);
    key(&mut harness, Key::F);
    click(&mut harness, "Chime Crunch");
    assert_eq!(chain(&harness), ["gain", "nam"]);
    assert_eq!(id(&harness, 1), amp);
    assert_eq!(value(&harness, 1, 1), 3.0, "the knobs stay");
    is_ready(&mut harness, 1);
    // It stays open to compare them.
    find(&harness, "Replaces Chime Crunch");
    let undone = harness.shell.session.snapshot().clone();
    let at = find(&harness, "Tube Bass");
    press(&mut harness, at);
    release(&mut harness, at);
    assert!(file(&harness, 1).ends_with("Tube Bass.nam"));
    command(&mut harness, Key::Z);
    assert_eq!(*harness.shell.session.snapshot(), undone);

    // A new one goes right into the block.
    let new = capture_called(elsewhere.path(), "Mesa DualRec.nam");
    add(&mut harness, "Add amp model", &[new]);
    assert!(file(&harness, 1).ends_with("captures/Mesa DualRec.nam"));
    is_ready(&mut harness, 1);

    // It can become a cab, which is not what the list was opened for.
    click_gear(&mut harness, "8x10 Bass");
    assert_eq!(chain(&harness), ["gain", "cab"]);
    is_ready(&mut harness, 1);
}

#[test]
fn search_finds_models_by_name_and_by_what_they_say() {
    let root = tempfile::tempdir().unwrap();
    let mut harness = start(root.path(), &[]);
    let search = |harness: &mut Harness, text: &str| {
        let drawer = harness.shell.drawer.as_mut().unwrap();
        drawer.set_search(text);
        harness.settle().unwrap();
    };
    for (text, found, missing) in [
        ("crunch brit", "British Crunch", "Tube Bass"),
        ("high GAIN", "Modern High Gain", "British Crunch"),
        // What the file calls itself.
        ("ampeg", "Tube Bass", "British Crunch"),
        // What is said about it.
        ("glassy", "Solid-State Clean", "Tube Bass"),
        ("4x12", "4x12 Closed Back", "1x12 Open Back"),
        ("cab", "1x12 Open Back", "British Crunch"),
        ("nam", "Chime Crunch", "1x12 Open Back"),
        ("add model", "Add amp model", "Chime Crunch"),
        ("add cab", "Add cab model", "Add amp model"),
        ("add fuzz", "Add fuzz model", "Add amp model"),
        ("add boost", "Add boost model", "Add amp model"),
    ] {
        search(&mut harness, text);
        assert!(is_shown(&harness, found), "{text}: no {found}");
        assert!(!is_shown(&harness, missing), "{text}: {missing}");
    }
    // Enter takes the first, and never opens a dialog instead of an amp.
    search(&mut harness, "amps");
    click(&mut harness, "Search gear");
    key(&mut harness, Key::Enter);
    assert_eq!(chain(&harness), ["nam"]);
    assert!(harness.shell.take_dialog().is_none());
}

#[test]
fn dropped_files_go_on_the_board_and_into_the_list() {
    let (root, elsewhere) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let mut harness = start(root.path(), &["gain", "nam"]);
    let ctx = harness.ctx.clone();
    let one = capture_called(elsewhere.path(), "One.nam");
    let two = capture_called(elsewhere.path(), "Two.nam");
    let song = elsewhere.path().join("song.mp3");
    let files = [one, song];
    harness
        .shell
        .take_files(&ctx, files.iter().map(PathBuf::as_path));
    harness.settle().unwrap();
    assert_eq!(chain(&harness), ["gain", "nam", "nam"]);
    assert!(file(&harness, 2).ends_with("captures/One.nam"));
    assert_eq!(notice(&harness), "Added 1 model. song.mp3 cannot be played");

    let amp = harness.shell.stage.block_rect(id(&harness, 1)).unwrap();
    harness.move_to(amp.center());
    harness.frame();
    harness.shell.take_files(&ctx, [two.as_path()].into_iter());
    harness.settle().unwrap();
    assert_eq!(chain(&harness), ["gain", "nam", "nam"]);
    assert!(file(&harness, 1).ends_with("captures/Two.nam"));
    assert_eq!(names(&harness, "nam").len(), AMPS.len() + 2);
}

#[test]
fn only_added_models_can_be_removed_and_presets_are_not_broken_silently() {
    let (root, elsewhere) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let original = capture_called(elsewhere.path(), "Mine.nam");
    let mut harness = start(root.path(), &[]);
    add(
        &mut harness,
        "Add amp model",
        std::slice::from_ref(&original),
    );
    assert!(!is_shown(&harness, "Remove British Crunch"));
    let copy = captures_folder(root.path()).join("Mine.nam");

    click(&mut harness, "Remove Mine");
    assert!(!copy.exists() && original.exists());
    assert!(!names(&harness, "nam").contains(&"Mine".to_owned()));
    click(&mut harness, "Put back");
    assert!(copy.exists() && is_shown(&harness, "Mine"));

    // A preset plays it, so that has to be agreed to.
    let block = PresetBlock {
        effect: "nam".to_owned(),
        file: Some(PresetFile {
            path: copy.clone(),
            sha256: None,
        }),
        ..PresetBlock::default()
    };
    let presets = presets_folder(root.path());
    let preset = Preset::new("Solo", vec![block]);
    preset.write(&presets.join("Solo.toml")).unwrap();
    wait_until(&mut harness, "preset", |h| {
        let names = |h: &Harness| h.shell.library.preset_names();
        names(h).contains(&"Solo".to_owned())
    });
    click(&mut harness, "Remove Mine");
    let Some(Popup::RemoveModel(_, users)) = &harness.shell.popup else {
        panic!("did not ask");
    };
    assert_eq!(users, &["Solo"]);
    click(&mut harness, "Cancel");
    assert!(copy.exists());
    click(&mut harness, "Remove Mine");
    click(&mut harness, "Remove anyway");
    assert!(!copy.exists() && original.exists());
    assert_eq!(files_in(&copy.with_file_name("deleted")).len(), 1);

    // Not even by asking the folder directly.
    let shelf = Shelf::open(root.path().to_owned());
    assert!(shelf.remove(&models(&harness)[0]).is_err());
}

#[test]
fn old_presets_open_as_before_also_without_their_files() {
    let (root, elsewhere) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let outside = capture_called(elsewhere.path(), "Outside.nam");
    let presets = presets_folder(root.path());
    fs::create_dir_all(&presets).unwrap();
    let path = presets.join("Old.toml");
    let text = format!(
        "version = 2\nname = \"Old\"\n\n[[blocks]]\neffect = \"nam\"\n\
         file = {{ path = {:?} }}\n\n[[blocks]]\neffect = \"cab\"\n\
         file = {{ path = \"../captures/lost.wav\", sha256 = \"{}\" }}\n\n\
         [[blocks]]\neffect = \"nam\"\n",
        outside.to_str().unwrap(),
        "0".repeat(64),
    );
    fs::write(&path, &text).unwrap();
    let mut harness = start(root.path(), &[]);
    let ctx = harness.ctx.clone();
    harness.shell.open(&ctx, path.clone());
    harness.settle().unwrap();
    assert_eq!(chain(&harness), ["nam", "cab", "nam"]);
    is_ready(&mut harness, 0);
    assert_eq!(file(&harness, 0), outside);
    let cab = id(&harness, 1);
    let status = harness.shell.session.file_status(cab);
    assert_eq!(status, Some(FileStatus::Missing));
    assert!(!harness.shell.session.is_modified());
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
    let kept = harness.shell.session.preset("Old").blocks[1].file.clone();
    assert_eq!(kept.unwrap().sha256, Some("0".repeat(64)));

    // One without a file, and one whose file is gone, lead to the list.
    click(&mut harness, "Choose an amp\u{2026}");
    click(&mut harness, "Boutique Edge");
    is_ready(&mut harness, 2);
    click(&mut harness, "Not found: lost");
    click(&mut harness, "2x12 Open Back");
    is_ready(&mut harness, 1);
}

#[test]
fn included_files_come_back_and_changes_in_the_folder_show() {
    let root = tempfile::tempdir().unwrap();
    let mut harness = start(root.path(), &[]);
    let captures = captures_folder(root.path());
    fs::remove_file(captures.join("Tube Bass.nam")).unwrap();
    fs::write(captures.join("junk.nam"), "junk").unwrap();
    capture_called(&captures, "By hand.nam");
    wait_until(&mut harness, "change", |h| {
        names(h, "nam").contains(&"By hand".to_owned())
    });
    let found = names(&harness, "nam");
    assert!(!found.contains(&"Tube Bass".to_owned()) && !found.contains(&"junk".to_owned()));
    harness.shell.add_included();
    harness.settle().unwrap();
    assert!(names(&harness, "nam").contains(&"Tube Bass".to_owned()));
}

#[test]
#[ignore = "prints how long frames take with many models"]
fn frames_with_many_models() {
    let root = tempfile::tempdir().unwrap();
    starter::install(root.path()).unwrap();
    for index in 0..1000 {
        capture_called(&captures_folder(root.path()), &format!("Amp {index}.nam"));
    }
    let start = Instant::now();
    let mut harness = self::start(root.path(), &[]);
    println!("listed after {:?}", start.elapsed());
    for state in ["closed", "open"] {
        let mut times: Vec<_> = (0..200).map(|_| harness.frame()).collect();
        times.sort();
        println!("{state}: median {:?}, 99% {:?}", times[100], times[198]);
        if state == "closed" {
            click_section(&mut harness, Kind::Amp);
        }
    }
}

/// Draws choosing amps and cabs into PNG files, to be looked at.
#[test]
#[ignore = "needs a graphics device, and a folder in TONEBENCH_PICTURES"]
fn pictures() {
    use crate::app::offscreen::{Gpu, save};
    let out = PathBuf::from(std::env::var_os("TONEBENCH_PICTURES").unwrap());
    let (root, elsewhere) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let size = [1920, 1200];
    let mut harness = start_at(root.path(), &["compressor"], size);
    let gpu = Gpu::new(size, SCALE).unwrap();
    let draw = |gpu: &Gpu, harness: &mut Harness, name: &str| {
        save(gpu, harness, &out.join(format!("{name}.png"))).unwrap();
    };
    let shown = |harness: &mut Harness, at: Pos2| {
        harness.move_to(at);
        harness.settle().unwrap();
    };
    draw(&gpu, &mut harness, "0-closed");
    click_gear(&mut harness, "British Crunch");
    is_ready(&mut harness, 1);
    draw(&gpu, &mut harness, "1-amps");
    click_gear(&mut harness, "4x12 Closed Back");
    is_ready(&mut harness, 2);
    draw(&gpu, &mut harness, "2-cabs");
    let files = [
        "Mesa DualRec Red Ch3.nam",
        "JCM800_2203 bright.nam",
        "AC-30 top boost.nam",
        "my tone 3.nam",
        "A capture with an extraordinarily long name that somebody wrote down in full, mic positions and all.nam",
    ];
    let files = files.map(|name| capture_called(elsewhere.path(), name));
    add(&mut harness, "Add amp model", &files);
    draw(&gpu, &mut harness, "3-added");
    let row = find(&harness, "JCM800 2203 bright");
    shown(&mut harness, row);
    draw(&gpu, &mut harness, "4-hover");
    let row = find(&harness, "AC-30 top boost");
    press(&mut harness, row);
    drag(&mut harness, row, pos2(700.0, 400.0));
    draw(&gpu, &mut harness, "5-dragging");
    key(&mut harness, Key::Escape);
    release(&mut harness, pos2(900.0, 700.0));
    key(&mut harness, Key::G);
    click(&mut harness, "British Crunch");
    draw(&gpu, &mut harness, "6-switching");
    let own = harness.shell.selected.unwrap();
    click(&mut harness, "JCM800 2203 bright");
    let index = harness.shell.session.index(own).unwrap();
    is_ready(&mut harness, index);
    click(&mut harness, "Remove JCM800 2203 bright");
    draw(&gpu, &mut harness, "7-removing");
    click(&mut harness, "Remove anyway");
    draw(&gpu, &mut harness, "8-removed");
    drop(harness);

    let root = tempfile::tempdir().unwrap();
    let size = [1216, 768];
    let gpu = Gpu::new(size, SCALE).unwrap();
    let mut harness = start_at(root.path(), &[], size);
    click_section(&mut harness, Kind::Amp);
    draw(&gpu, &mut harness, "9-narrow-empty");
    click(&mut harness, "British Crunch");
    is_ready(&mut harness, 0);
    click(&mut harness, "Close");
    click(&mut harness, "British Crunch");
    draw(&gpu, &mut harness, "10-narrow-switching");
}

#[test]
fn amp_and_cab_captures_are_grouped_separately() {
    let root = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let mut harness = start(root.path(), &[]);
    let path = elsewhere.path().join("5150 Full Rig.nam");
    let text = fs::read_to_string(capture()).unwrap();
    let text = text.replacen("\"metadata\"", "\"_metadata\"", 1);
    let text = text.replacen(
        '{',
        r#"{"metadata": {"name": "5150 Full Rig", "gear_type": "amp_cab"},"#,
        1,
    );
    fs::write(&path, text).unwrap();
    // Some of the amps that come with the application are miked, whatever they say.
    let kind = |harness: &Harness, name: &str| {
        let models = models(harness);
        models.iter().find(|m| m.name == name).unwrap().kind
    };
    for amp in AMPS {
        let expected = if RIGS.contains(&amp) {
            Kind::AmpCab
        } else {
            Kind::Amp
        };
        assert_eq!(kind(&harness, amp), expected, "{amp}");
    }
    click_section(&mut harness, Kind::AmpCab);
    assert!(is_shown(&harness, "Solid-State Clean"));
    assert!(is_shown(&harness, "Add amp + cab model"));
    add(&mut harness, "Add amp model", &[path]);
    let list = models(&harness);
    let added = list.iter().find(|m| m.name == "5150 Full Rig").unwrap();
    assert!(added.about.contains("no cab needed"), "{}", added.about);
    assert_eq!(added.look, Some(Look::Rig(Amp::Block)));
    // The drawer goes to its section.
    assert_eq!(harness.shell.open_section, Some(Kind::AmpCab));
    assert!(is_shown(&harness, "5150 Full Rig"));
    assert!(!is_shown(&harness, "British Crunch"));
    // The other amps are where they were, without it.
    click_section(&mut harness, Kind::Amp);
    assert!(is_shown(&harness, "British Crunch"));
    assert!(!is_shown(&harness, "5150 Full Rig"));
    // Replacing it starts at others like it.
    click_section(&mut harness, Kind::AmpCab);
    click(&mut harness, "5150 Full Rig");
    assert_eq!(chain(&harness), ["nam"]);
    is_ready(&mut harness, 0);
    click(&mut harness, "Close");
    click(&mut harness, "5150 Full Rig");
    assert_eq!(harness.shell.open_section, Some(Kind::AmpCab));
}

#[test]
fn a_head_is_drawn_without_speakers_and_a_full_rig_with_them() {
    let effect = crate::app::effects::find("nam").unwrap();
    let looks: Vec<_> = Look::all().collect();
    let mut count = 0;
    for look in &looks {
        if let Look::Head(amp) = look {
            let size = |look| gear::captured_face(effect, look).size;
            let (head, rig) = (size(Look::Head(*amp)), size(Look::Rig(*amp)));
            assert!(head.x > 1.7 * head.y, "{amp:?} is low and wide");
            assert!(rig.y > 1.5 * head.y, "{amp:?} has room for speakers");
            count += 1;
        }
    }
    assert_eq!(count, 16);
}

#[test]
fn every_section_for_what_can_be_captured_takes_captures() {
    let (root, elsewhere) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let mut harness = start(root.path(), &[]);
    let captures = captures_folder(root.path());
    for stomp in Stomp::ALL {
        let name = format!("My {}", stomp.name());
        // Whatever the file says: it calls itself an amp.
        let file = capture_called(elsewhere.path(), &format!("{name}.nam"));
        add(
            &mut harness,
            &format!("Add {} model", stomp.name()),
            &[file],
        );
        assert_eq!(notice(&harness), format!("Added {name}"));
        assert_eq!(harness.shell.open_section, Some(stomp.kind()));
        assert!(is_shown(&harness, &name));
        let folder = captures.join(stomp_folder(stomp));
        assert_eq!(files_in(&folder), [format!("{name}.nam")]);
    }
    // Nothing can be captured of these.
    for kind in [Kind::Delay, Kind::Reverb, Kind::Chorus, Kind::Gate] {
        click_section(&mut harness, kind);
        let mut nodes = harness.nodes.iter();
        let adds = |label: &str| label.starts_with("Add ") && label.ends_with(" model");
        assert!(!nodes.any(|(_, node)| node.label().is_some_and(adds)));
    }
    drop(harness);

    // They are where they were after a restart, and look like pedals.
    let mut harness = start(root.path(), &[]);
    let list = models(&harness);
    for stomp in Stomp::ALL {
        let name = format!("My {}", stomp.name());
        let model = list.iter().find(|model| model.name == name).unwrap();
        assert_eq!(model.kind, stomp.kind());
        assert!(matches!(model.look, Some(Look::Pedal(it)) if it.stomp() == stomp));
        assert!(!model.included);
    }
    click_gear(&mut harness, "My fuzz");
    assert_eq!(chain(&harness), ["nam"]);
    is_ready(&mut harness, 0);
    let on_board = harness.shell.stage.block_size(id(&harness, 0)).unwrap();
    let effect = harness.shell.session.chain()[0].effect;
    let look = Look::Pedal(Stomp::Fuzz.painted(None));
    assert_eq!(on_board, gear::captured_face(effect, look).size);
    // Another one like it is one click away.
    click(&mut harness, "Close");
    click(&mut harness, "My fuzz");
    assert_eq!(harness.shell.open_section, Some(Kind::Fuzz));

    // A pedal is as loud as it was captured, and an amp as loud as other amps.
    let normalize = effect.params.iter().position(|p| p.id == "normalize");
    let normalize = normalize.unwrap();
    assert_eq!(value(&harness, 0, normalize), 0.0);
    click_gear(&mut harness, "British Crunch");
    assert_eq!(value(&harness, 0, normalize), 1.0);
    click_gear(&mut harness, "My overdrive");
    assert_eq!(value(&harness, 0, normalize), 0.0);
    // What the player chose stays from one pedal to the next.
    let pedal = id(&harness, 0);
    harness.shell.session.set_value(pedal, normalize, 1.0);
    click_gear(&mut harness, "My fuzz");
    assert_eq!(value(&harness, 0, normalize), 1.0);
}

#[test]
fn a_capture_can_be_in_two_sections_and_comes_back_to_its_own() {
    let (root, elsewhere) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let mut harness = start(root.path(), &[]);
    let file = capture_called(elsewhere.path(), "Mine.nam");
    let count = |harness: &Harness| {
        let models = models(harness);
        models.iter().filter(|model| model.name == "Mine").count()
    };
    for (button, notices) in [
        ("Add amp model", ["Added Mine", "Mine is already there"]),
        (
            "Add overdrive model",
            ["Added Mine", "Mine is already there"],
        ),
    ] {
        for expected in notices {
            add(&mut harness, button, std::slice::from_ref(&file));
            assert_eq!(notice(&harness), expected, "{button}");
        }
    }
    assert_eq!(count(&harness), 2);
    let copy = captures_folder(root.path()).join("overdrives/Mine.nam");
    click(&mut harness, "Remove Mine");
    assert!(!copy.exists());
    assert_eq!(count(&harness), 1);
    click(&mut harness, "Put back");
    assert!(copy.exists());

    // Only captures belong there.
    let source = Path::new(env!("CARGO_MANIFEST_DIR"));
    let cab = source.join("assets/starter/files/8x10 Bass.wav");
    add(&mut harness, "Add overdrive model", &[cab]);
    assert!(notice(&harness).contains("not a NAM capture"));
}

#[test]
fn captures_that_say_they_are_pedals_find_their_section() {
    let (root, elsewhere) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let mut harness = start(root.path(), &[]);
    let path = elsewhere.path().join("Drive at noon.nam");
    let text = fs::read_to_string(capture()).unwrap();
    let text = text.replacen("\"metadata\"", "\"_metadata\"", 1);
    let says = r#"{"metadata": {"gear_make": "ProCo", "gear_model": "RAT", "gear_type": "pedal"},"#;
    fs::write(&path, text.replacen('{', says, 1)).unwrap();
    // Dropped on the board, so nobody chose a section.
    let ctx = harness.ctx.clone();
    harness.shell.take_files(&ctx, [path.as_path()].into_iter());
    harness.settle().unwrap();
    let list = models(&harness);
    let model = list.iter().find(|m| m.name == "Drive at noon").unwrap();
    assert_eq!(model.kind, Kind::Distortion);
    let expected = Look::Pedal(Stomp::Distortion.painted(Some(Paint::Black)));
    assert_eq!(model.look, Some(expected));
}

#[test]
fn a_shared_preset_brings_its_pedals_to_their_sections() {
    use crate::app::library::bundle;
    let (here, there) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let elsewhere = tempfile::tempdir().unwrap();
    let mut shelf = Shelf::open(here.path().to_owned());
    let file = capture_called(elsewhere.path(), "Mine.nam");
    let shelved = shelf.add(&file, Some(Stomp::Compressor)).unwrap();
    let block = PresetBlock {
        effect: "nam".to_owned(),
        file: Some(PresetFile {
            path: shelved.model.path.clone(),
            sha256: None,
        }),
        ..PresetBlock::default()
    };
    let packed = elsewhere.path().join("Shared.tonebench");
    let preset = Preset::new("Shared", vec![block]);
    bundle::export(&packed, &preset, false).unwrap();
    let added = bundle::import(&packed, there.path(), &[]).unwrap();
    let place = captures_folder(there.path()).join("compressors/Mine.nam");
    let path = &added.preset.blocks[0].file.as_ref().unwrap().path;
    assert_eq!(*path, place);
    assert!(place.exists());
}

/// Draws adding captured pedals into PNG files, to be looked at.
#[test]
#[ignore = "needs a graphics device, and a folder in TONEBENCH_PICTURES"]
fn pedal_pictures() {
    use crate::app::offscreen::{Gpu, save};
    let out = PathBuf::from(std::env::var_os("TONEBENCH_PICTURES").unwrap());
    let (root, elsewhere) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let size = [1920, 1200];
    let mut harness = start_at(root.path(), &[], size);
    let gpu = Gpu::new(size, SCALE).unwrap();
    for (section, files) in [
        ("overdrive", ["TS9 noon.nam", "Klon low gain.nam"]),
        ("fuzz", ["Big Muff.nam", "Fuzz Face.nam"]),
        ("compressor", ["Dyna Comp.nam", "CS-3.nam"]),
    ] {
        let files = files.map(|name| capture_called(elsewhere.path(), name));
        add(&mut harness, &format!("Add {section} model"), &files);
        let name = files[0].file_stem().unwrap().to_str().unwrap();
        click_gear(&mut harness, name);
        let last = chain(&harness).len() - 1;
        is_ready(&mut harness, last);
        save(
            &gpu,
            &mut harness,
            &out.join(format!("pedal-{section}.png")),
        )
        .unwrap();
    }
}
