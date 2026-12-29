//! What the desktop does after a command, chosen by the input that issued it.
use crate::{
    application::Application,
    audio::Audio,
    presentation::{self, UiState},
};
use centurions_content::Content;
use centurions_core::{Command, Event, Phase, Session, apply};

/// Returns whether automatic scheduling must stop after a failed action.
pub fn execute(
    command: Command,
    state: &mut Session,
    content: &Content,
    application: &mut Application,
    ui: &mut UiState,
    audio: Option<&Audio>,
    automatic_turn: bool,
) -> bool {
    let input = InputEffects::of(&command);
    let previous_round = state.combat.as_ref().map(|c| c.combat_round);
    let previous_session = state.combat.is_some().then(|| state.clone());
    let previous_view = crate::combat_controls::origin(state, ui);
    let previous_land = state.exploration.is_some().then(|| state.clone());
    let ambient = audio.filter(|_| application.audio.sound && field_button(&command));
    let step = matches!(command, Command::Move { .. });
    if let Some(audio) = ambient
        && ambient_cycle(state, content)
    {
        audio.start_ambient(macroquad::time::get_time());
    }
    match apply(application.command(command), state, content) {
        Ok(mut events) => {
            stage_backdrop(ui, previous_land, &events);
            if let Some(audio) = ambient
                && step
                && ambient_cycle(state, content)
            {
                audio.sustain_ambient(macroquad::time::get_time());
            }
            present_success(
                &input,
                state,
                application,
                ui,
                audio,
                (previous_round, previous_session, previous_view),
                &mut events,
            );
            false
        }
        Err(error) => {
            if let Some(action) = input.field_control {
                ui.field_repeat = Some((action, f64::INFINITY));
            }
            ui.failure(error);
            input.enemy || automatic_turn
        }
    }
}

/// Keeps the screen as it was before a command that begins a new stage, whose name flashes over
/// that screen before the new land is loaded.
///
/// Original: newland, Displaymissionname
fn stage_backdrop(ui: &mut UiState, previous: Option<Session>, events: &[Event]) {
    let Some(previous) = previous else {
        return;
    };
    let entered = events
        .iter()
        .position(|event| matches!(event, Event::MissionEntered { .. }));
    let flash = events[..entered.unwrap_or(0)]
        .iter()
        .rev()
        .find_map(|event| match event {
            Event::Feedback(flash @ centurions_core::feedback::GameFeedback::TextFlash { .. }) => {
                Some(flash.clone())
            }
            _ => None,
        });
    if let Some(flash) = flash {
        ui.stage_backdrop = Some((previous, flash));
    }
}

/// Whether `command` is one the field screen's button handler carries out.
///
/// Original: buttonchoice
fn field_button(command: &Command) -> bool {
    matches!(
        command,
        Command::Move { .. }
            | Command::FieldControl { .. }
            | Command::Encounter
            | Command::OpenShop
    )
}

/// Whether the ambient sound cycle runs: the party is exploring a land whose terrain set
/// passes five minutes per step.
///
/// Original: startsoundcycle, sustainsoundcycle
pub(crate) fn ambient_cycle(state: &Session, content: &Content) -> bool {
    state.phase == Phase::Exploration
        && state
            .land(content)
            .is_some_and(|land| land.minutes_per_tick == 5)
}

/// Settles the screen after a command succeeds: clears the entry and selection
/// state the command finished, queues the round notices, builds the playback of
/// the combat steps and plays the sounds.
fn present_success(
    input: &InputEffects,
    state: &Session,
    application: &mut Application,
    ui: &mut UiState,
    audio: Option<&Audio>,
    (previous_round, previous_session, previous_view): (
        Option<i16>,
        Option<Session>,
        Option<(i16, i16)>,
    ),
    events: &mut Vec<Event>,
) {
    if input.text_entry {
        ui.typed_entry = false;
        ui.typed_text.clear();
    }
    if input.collection {
        ui.collection.slot = None;
        ui.collection.drag = false;
    }
    if input.shot
        && events
            .iter()
            .any(|event| matches!(event, Event::AttackResolved { .. }))
    {
        ui.targeting.firearm_map = false;
    }
    application.prepare_combat_round(previous_round, state, events);
    if input.movement
        && !events
            .iter()
            .any(|event| matches!(event, Event::TacticalMoved { .. } | Event::Moved { .. }))
    {
        ui.movement.refuse();
    }
    if input.medical {
        ui.medical_result(state, events);
    }
    if input.capture {
        ui.combat_view.stage(state);
    }
    if input.psi {
        ui.inspection = None;
        ui.psi.pending = None;
        ui.psi.choice = None;
        ui.targeting.medical_cancel = false;
        if state.psi_selection.is_some() {
            ui.page = 0;
        }
    }
    if state
        .combat
        .as_ref()
        .is_some_and(|c| c.firearm_selection.is_some())
    {
        ui.inspection = Some(presentation::Inspection::FireTargets);
    } else if input.shot && ui.inspection == Some(presentation::Inspection::FireTargets) {
        ui.inspection = None;
    }
    if input.weapon {
        ui.inspection = None;
    }
    let ended = events
        .iter()
        .any(|event| matches!(event, Event::MissionEnded { .. }));
    // The field shown is the one before the command until its steps have played.
    let aim_offset = crate::targeting::aim_offset(previous_session.as_ref().unwrap_or(state), ui);
    let playback = previous_session
        .filter(|_| !ended && state.combat.is_some())
        .and_then(|session| {
            crate::combat_playback::Playback::build(
                session,
                events,
                &crate::combat_playback::Settings {
                    speed: application.speed as i16,
                    effect: state.globals.health_context.effect,
                    targeting: state
                        .combat
                        .as_ref()
                        .and_then(|combat| combat.spell_info.get(1).copied())
                        .unwrap_or(0),
                    short_walks: ui
                        .preferences
                        .enabled(crate::preferences::pref::FASTER_SCAN_CASTING),
                    batched_effects: ui
                        .preferences
                        .enabled(crate::preferences::pref::FASTER_SCAN_RESOLUTION),
                    aim_offset,
                    item_value: state
                        .globals
                        .loaded_items
                        .item
                        .as_deref()
                        .and_then(|item| item.get(0x30..0x32))
                        .map_or(0, |word| i16::from_be_bytes([word[0], word[1]])),
                    large_field: ui.large_field(),
                },
            )
        });
    let presented: &[Event] = playback
        .as_ref()
        .map_or(events.as_slice(), |(_, immediate)| immediate);
    ui.events(presented);
    application.observe(events);
    if ended {
        ui.selected = 0;
        ui.inspection = None;
        ui.effects.clear();
        ui.movement.reset();
        ui.psi.pending = None;
        ui.psi.choice = None;
    }
    if let Some(audio) = audio {
        if input.field_control.is_some() && ui.field_repeating {
            // buttonchoice plays the loop's entry sound once per held gesture.
            audio.play(presented.iter().filter(|event| {
                !matches!(
                    event,
                    Event::Sound {
                        resource_id: 6001 | 10105
                    }
                )
            }));
        } else {
            audio.play(presented.iter());
        }
    }
    if let Some((mut playback, _)) = playback {
        playback.view = previous_view;
        ui.playback = Some(playback);
    }
    if events
        .iter()
        .any(|event| matches!(event, Event::CombatStarted { .. }))
    {
        ui.combat_view.reset();
    }
    crate::combat_controls::follow(state, ui);
    crate::collection::sync(state, ui);
}

/// What the kind of command that was issued does to the screen's input state
/// when it succeeds or fails.
struct InputEffects {
    text_entry: bool,
    collection: bool,
    weapon: bool,
    enemy: bool,
    psi: bool,
    shot: bool,
    medical: bool,
    movement: bool,
    capture: bool,
    field_control: Option<centurions_core::field_controls::Action>,
}
impl InputEffects {
    /// Classifies `command` into the input effects it has.
    fn of(command: &Command) -> Self {
        let text_entry = matches!(command, Command::SubmitText { .. } | Command::CancelMenu);
        let collection = matches!(
            command,
            Command::TakeLoot { .. } | Command::StoreLoot { .. } | Command::TakeCrate { .. }
        );
        let weapon = matches!(
            command,
            Command::SelectCombatWeapon { .. } | Command::CloseCombatWeapons
        );
        let enemy = matches!(command, Command::RunEnemyTurn);
        let psi = matches!(
            command,
            Command::CastPsi { .. }
                | Command::CastPsiOnWarrior { .. }
                | Command::CastEncounterPsi { .. }
                | Command::CastPartyPsi { .. }
                | Command::FastSpell { .. }
                | Command::BeginPsiSelection { .. }
                | Command::FirePreparedPsi { .. }
                | Command::FirePreparedPsiOnWarrior { .. }
                | Command::FirePsiSelection
                | Command::CancelPsiSelection
                | Command::SelectOutdoorPsiTarget { .. }
                | Command::FinishOutdoorPsi
                | Command::CancelOutdoorPsi
        );
        let shot = matches!(
            command,
            Command::ShootEnemy { .. } | Command::ShootAt { .. } | Command::FireSelectedTargets
        );
        let medical = matches!(
            command,
            Command::BeginMedicalItem { .. }
                | Command::UseItem { .. }
                | Command::BeginLearnedHeal { .. }
                | Command::SelectMedicalTarget { .. }
                | Command::StopBleeding { .. }
        );
        let movement = matches!(command, Command::Move { .. } | Command::CombatClick { .. });
        let capture = matches!(command, Command::BeginCapture);
        let field_control = if let Command::FieldControl { action } = command {
            Some(*action)
        } else {
            None
        };

        Self {
            text_entry,
            collection,
            weapon,
            enemy,
            psi,
            shot,
            medical,
            movement,
            capture,
            field_control,
        }
    }
}
