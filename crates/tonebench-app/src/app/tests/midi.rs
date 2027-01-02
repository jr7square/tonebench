//! Tests for 4-snapshot presets and MIDI Learn / routing.

use tonebench_engine::{CcMode, MidiBinding, MidiMessage, Preset, PresetSnapshot, SNAPSHOT_COUNT};

use super::{harness, id, value};
use crate::app::{midi::LearnTarget, notes::Note, settings::MidiSettings};

#[test]
fn snapshots_capture_and_recall_bypasses_knobs_notes_and_tempo_gaplessly() {
    let mut harness = harness(&["gain", "delay"]);
    let gain_id = id(&harness, 0);
    let delay_id = id(&harness, 1);

    // Snapshot 1: Clean — gain bypassed at 0 dB, delay off at 120 BPM, 1/4 note.
    harness.shell.session.set_tempo(120.0);
    harness.shell.session.set_bypassed(gain_id, true);
    harness.shell.session.set_value(gain_id, 0, 0.0);
    harness.shell.session.set_bypassed(delay_id, true);
    harness
        .shell
        .session
        .set_note(delay_id, 0, Some(Note::DOTTED_EIGHTH));
    harness.shell.session.commit();
    harness.shell.session.sync_engine().unwrap();

    // Switch to Snapshot 2 (captures Snapshot 1 first, then initializes Snapshot 2).
    harness.shell.session.select_scene(1, false);
    harness.shell.session.set_bypassed(gain_id, false);
    harness.shell.session.set_value(gain_id, 0, 8.0);
    harness.shell.session.set_bypassed(delay_id, false);
    harness.shell.session.set_tempo(96.0);
    harness.shell.session.rename_scene(0, "Clean".to_owned());
    harness.shell.session.rename_scene(1, "Lead".to_owned());
    harness.shell.session.commit();

    // Syncing snapshot edits never retires/reloads effects (gapless!).
    let progress = harness.shell.session.sync_engine().unwrap();
    assert!(!progress.retired);

    // Recall Snapshot 1: restores bypass, knob value, note, and tempo without reload.
    harness.shell.session.select_scene(0, false);
    let progress = harness.shell.session.sync_engine().unwrap();
    assert!(!progress.retired);
    assert_eq!(harness.shell.session.active_scene(), 0);
    assert!(harness.shell.session.block(gain_id).unwrap().bypassed);
    assert_eq!(value(&harness, 0, 0), 0.0);
    assert!(harness.shell.session.block(delay_id).unwrap().bypassed);
    assert_eq!(harness.shell.session.tempo(), 120.0);

    // Recall Snapshot 2: restores Lead settings.
    harness.shell.session.select_scene(1, false);
    assert!(!harness.shell.session.block(gain_id).unwrap().bypassed);
    assert_eq!(value(&harness, 0, 0), 8.0);
    assert!(!harness.shell.session.block(delay_id).unwrap().bypassed);
    assert_eq!(harness.shell.session.tempo(), 96.0);

    // Live MIDI bypass override does not corrupt saved Snapshot 2.
    harness.shell.session.set_bypassed_live(gain_id, true);
    assert!(harness.shell.session.block(gain_id).unwrap().bypassed);
    assert!(harness.shell.session.recall_scene(1, false));
    assert!(!harness.shell.session.block(gain_id).unwrap().bypassed);

    // Undo goes back cleanly.
    harness.shell.session.commit();
    harness.shell.session.select_scene(0, false);
    harness.shell.session.commit();
    assert_eq!(harness.shell.session.active_scene(), 0);
    harness.shell.session.undo();
    assert_eq!(harness.shell.session.active_scene(), 1);
}

#[test]
fn snapshots_and_midi_bindings_round_trip_through_preset_toml() {
    let mut harness = harness(&["gain", "eq"]);
    let gain_id = id(&harness, 0);
    let binding = MidiBinding::Cc {
        channel: Some(3),
        number: 42,
        mode: CcMode::Switch,
    };
    harness
        .shell
        .session
        .set_midi_bypass(gain_id, Some(binding));
    harness.shell.session.set_value(gain_id, 0, -3.0);
    harness.shell.session.save_scene(0);
    harness.shell.session.rename_scene(0, "Verse".to_owned());

    // Sparse slot 3 (index 2), leaving slot 2 (index 1) empty.
    harness.shell.session.select_scene(2, false);
    harness.shell.session.set_value(gain_id, 0, 9.0);
    harness.shell.session.set_bypassed(gain_id, true);
    harness.shell.session.rename_scene(2, "Solo".to_owned());

    let preset = harness.shell.session.preset("Gig Rig");
    let toml = preset.to_toml().unwrap();
    let parsed = Preset::from_toml(&toml).unwrap();
    assert_eq!(parsed.snapshots.len(), 2);
    assert_eq!(parsed.active_snapshot, Some(2));
    assert_eq!(parsed.blocks[0].midi_bypass, Some(binding));

    // Reload into a fresh session and verify sparse snapshots & MIDI binding survived.
    let mut fresh = harness_empty();
    fresh.shell.session.load(&parsed).unwrap();
    let reloaded_id = id(&fresh, 0);
    assert_eq!(fresh.shell.session.active_scene(), 2);
    assert_eq!(
        fresh.shell.session.block(reloaded_id).unwrap().midi_bypass,
        Some(binding)
    );
    assert!(fresh.shell.session.scene(0).is_some());
    assert!(fresh.shell.session.scene(1).is_none());
    assert!(fresh.shell.session.scene(2).is_some());
    assert!(fresh.shell.session.scene(3).is_none());
    assert_eq!(fresh.shell.session.scene(0).unwrap().name, "Verse");
    assert_eq!(fresh.shell.session.scene(2).unwrap().name, "Solo");

    // Recall Snapshot 1 (Verse) and verify value + bypass restored.
    assert!(fresh.shell.session.recall_scene(0, false));
    assert!(!fresh.shell.session.block(reloaded_id).unwrap().bypassed);
    assert_eq!(value(&fresh, 0, 0), -3.0);

    // Reject more than 4 snapshots.
    let mut too_many = parsed;
    too_many.snapshots = vec![PresetSnapshot::default(); SNAPSHOT_COUNT + 1];
    let bad = too_many.to_toml().unwrap();
    assert!(Preset::from_toml(&bad).is_err());
}

#[test]
fn midi_learn_and_bypass_toggle_and_switch_modes() {
    let mut harness = harness(&["gain"]);
    let gain_id = id(&harness, 0);
    let ctx = harness.ctx.clone();

    // Start MIDI Learn for the gain pedal bypass.
    harness.shell.midi.learning = Some(LearnTarget::BlockBypass(gain_id));
    harness.shell.handle_midi_message(
        &ctx,
        MidiMessage::ControlChange {
            channel: 0,
            controller: 21,
            value: 127,
        },
        1.0,
    );
    assert!(harness.shell.midi.learning.is_none());
    assert_eq!(
        harness.shell.session.block(gain_id).unwrap().midi_bypass,
        Some(MidiBinding::Cc {
            channel: None,
            number: 21,
            mode: CcMode::Toggle,
        })
    );

    // Toggle mode: CC >= 64 flips bypass; CC 0 (footswitch release) does nothing.
    assert!(!harness.shell.session.block(gain_id).unwrap().bypassed);
    harness.shell.handle_midi_message(
        &ctx,
        MidiMessage::ControlChange {
            channel: 0,
            controller: 21,
            value: 127,
        },
        1.1,
    );
    assert!(harness.shell.session.block(gain_id).unwrap().bypassed);
    harness.shell.handle_midi_message(
        &ctx,
        MidiMessage::ControlChange {
            channel: 0,
            controller: 21,
            value: 0,
        },
        1.2,
    );
    assert!(harness.shell.session.block(gain_id).unwrap().bypassed);

    // Switch mode: CC >= 64 -> on (not bypassed), CC < 64 -> bypassed.
    let switch = harness
        .shell
        .session
        .block(gain_id)
        .unwrap()
        .midi_bypass
        .unwrap()
        .with_toggled_mode();
    harness.shell.session.set_midi_bypass(gain_id, Some(switch));
    harness.shell.handle_midi_message(
        &ctx,
        MidiMessage::ControlChange {
            channel: 0,
            controller: 21,
            value: 127,
        },
        1.3,
    );
    assert!(!harness.shell.session.block(gain_id).unwrap().bypassed);
    harness.shell.handle_midi_message(
        &ctx,
        MidiMessage::ControlChange {
            channel: 0,
            controller: 21,
            value: 0,
        },
        1.4,
    );
    assert!(harness.shell.session.block(gain_id).unwrap().bypassed);
}

#[test]
fn midi_tap_tempo_and_snapshot_recall_work_through_shell() {
    let mut harness = harness(&["gain"]);
    let gain_id = id(&harness, 0);
    let ctx = harness.ctx.clone();

    harness.shell.session.set_value(gain_id, 0, 1.0);
    harness.shell.session.save_scene(0);
    harness.shell.session.select_scene(1, false);
    harness.shell.session.set_value(gain_id, 0, 7.0);
    harness.shell.session.select_scene(0, false);

    harness.shell.store.settings.midi = MidiSettings {
        tap_tempo: Some(MidiBinding::Cc {
            channel: None,
            number: 64,
            mode: CcMode::Toggle,
        }),
        snapshot_1: Some(MidiBinding::Cc {
            channel: None,
            number: 70,
            mode: CcMode::Toggle,
        }),
        snapshot_2: Some(MidiBinding::Cc {
            channel: None,
            number: 71,
            mode: CcMode::Toggle,
        }),
        next_snapshot: Some(MidiBinding::Note {
            channel: None,
            number: 60,
        }),
        ..MidiSettings::default()
    };

    // MIDI Snapshot 2 recall via CC 71.
    harness.shell.handle_midi_message(
        &ctx,
        MidiMessage::ControlChange {
            channel: 0,
            controller: 71,
            value: 127,
        },
        1.0,
    );
    assert_eq!(harness.shell.session.active_scene(), 1);
    assert_eq!(value(&harness, 0, 0), 7.0);

    // Next snapshot wraps back to Snapshot 1 via Note 60.
    harness.shell.handle_midi_message(
        &ctx,
        MidiMessage::NoteOn {
            channel: 0,
            note: 60,
            velocity: 100,
        },
        1.2,
    );
    assert_eq!(harness.shell.session.active_scene(), 0);
    assert_eq!(value(&harness, 0, 0), 1.0);

    // Tap tempo via CC 64: 86 frames at 144 Hz is ~0.597 s -> 100 BPM.
    harness.frame();
    harness.shell.handle_midi_message(
        &ctx,
        MidiMessage::ControlChange {
            channel: 0,
            controller: 64,
            value: 127,
        },
        0.0,
    );
    for _ in 0..86 {
        harness.frame();
    }
    harness.shell.handle_midi_message(
        &ctx,
        MidiMessage::ControlChange {
            channel: 0,
            controller: 64,
            value: 127,
        },
        0.0,
    );
    assert_eq!(harness.shell.session.tempo(), 100.0);
}

#[test]
fn midi_panel_and_snapshot_bar_render_cleanly() {
    let mut harness = harness(&["gain", "delay"]);
    let ctx = harness.ctx.clone();
    harness.shell.open_midi_panel(&ctx);
    harness.frame();
    harness.frame();
    // Press Escape to close MIDI panel and render snapshot bar on board.
    harness.press(eframe::egui::Modifiers::NONE, eframe::egui::Key::Escape);
    harness.frame();
    harness.frame();
}

fn harness_empty() -> crate::app::offscreen::Harness {
    let mut h = crate::app::offscreen::Harness::new([2560, 2400], super::SCALE);
    h.settle().unwrap();
    h
}
