//! Steps of one desktop frame. `main` calls them in frame order.
use crate::{
    application::{self, Application},
    assets::Assets,
    audio::Audio,
    preferences::pref,
    presentation::{Action, UiState},
    save_files, window,
};
use centurions_content::Content;
use centurions_core::{Command, Phase, Session};
use macroquad::prelude::*;
use std::{
    io::Write,
    path::{Path, PathBuf},
};

/// The scenario and level whose content the renderer last selected.
pub(crate) type RenderContext = Option<((Option<String>, u8), Content)>;

/// The smallest window the screen-size preference allows.
pub(crate) fn minimum_window(application: &Application) -> Vec2 {
    if application.preferences.enabled(pref::SCREEN_800_X_600) {
        vec2(800., 600.)
    } else {
        vec2(640., 480.)
    }
}

/// Appends this frame's pressed keys to the optional input log.
pub(crate) fn log_pressed_keys(input_log: &Option<String>) {
    if let Some(path) = input_log {
        let keys = get_keys_pressed();
        if !keys.is_empty()
            && let Ok(mut file) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
        {
            let _ = writeln!(file, "pressed: {keys:?}");
        }
    }
}

/// The party looks at the land again whenever its square, its Wizard Eye or the screen size
/// changes, before the field map is drawn, with the sweep of the view the screen size chooses.
///
/// Original: centerpict
pub(crate) fn look_at_land(
    state: &mut Session,
    content: &Content,
    application: &Application,
    ui: &mut UiState,
) {
    let Some(position) = state.exploration.as_ref() else {
        return;
    };
    let eye = state
        .party_condition
        .get(8..10)
        .map_or([0; 2], |bytes| [bytes[0], bytes[1]]);
    let key = (
        position.map,
        position.x,
        position.y,
        eye,
        application.preferences.enabled(pref::SCREEN_800_X_600),
    );
    if state.phase != centurions_core::Phase::Exploration || ui.sight == Some(key) {
        return;
    }
    ui.sight = Some(key);
    if let Err(error) = centurions_core::apply(
        application.command(centurions_core::Command::RevealSight),
        state,
        content,
    ) {
        ui.failure(error);
    }
}

/// Draws the next music title from the game's random numbers: the command advances the rule
/// generator, and a copy of the generator before it names the title drawn. The search through the
/// playlist may give up; a refused command leaves the music as it is.
///
/// Original: submitmusic
pub(crate) fn change_music(
    state: &mut Session,
    content: &Content,
    playlist: [bool; centurions_core::music::TITLES],
    ui: &mut UiState,
) -> crate::audio::MusicDraw {
    use crate::audio::MusicDraw;
    let mut drawn = state.random.clone();
    let title = centurions_core::music::choose_title(&mut drawn, &playlist);
    match centurions_core::apply(
        centurions_core::Command::ChangeMusic { playlist },
        state,
        content,
    ) {
        Ok(_) => title.map_or(MusicDraw::GaveUp, MusicDraw::Drawn),
        Err(error) => {
            ui.failure(error);
            MusicDraw::Refused
        }
    }
}

/// Switches drawing assets when the session's scenario or level changes.
pub(crate) fn select_render_context(
    content: &Content,
    state: &Session,
    render_context: &mut RenderContext,
    assets: &mut Assets,
    resource_root: &Path,
    ui: &mut UiState,
) {
    let key = (state.mission.clone(), state.scenario_level);
    if render_context
        .as_ref()
        .is_none_or(|(selected, _)| *selected != key)
    {
        match content.context(key.0.as_deref(), key.1) {
            Ok(std::borrow::Cow::Owned(selected)) => {
                if let Err(error) = assets.select_content(&selected, resource_root) {
                    ui.error(error.to_string());
                }
                *render_context = Some((key, selected));
            }
            Ok(std::borrow::Cow::Borrowed(_)) => {
                if render_context.take().is_some()
                    && let Err(error) = assets.select_content(content, resource_root)
                {
                    ui.error(error.to_string());
                }
            }
            Err(error) => ui.error(error.to_string()),
        }
    }
}

/// Starts the next step of a playing combat command once feedback and popup help are idle.
pub(crate) fn advance_playback(ui: &mut UiState, help_open: bool, audio: Option<&Audio>) {
    if let Some(playback) = ui.playback.as_mut() {
        let idle = !help_open && ui.feedback.queue.is_empty() && get_time() >= ui.delay_until;
        match playback.advance(get_time(), idle) {
            crate::combat_playback::Advance::Waiting => {}
            crate::combat_playback::Advance::Step(events) => {
                ui.events(&events);
                if let Some(audio) = audio {
                    audio.play(events.iter());
                }
            }
            crate::combat_playback::Advance::Finished => ui.playback = None,
        }
    }
}

/// Plays the next feedback sound. A sound with a negative id plays to its end
/// before feedback continues (a short pause when sound is off); a positive id
/// starts the sound and feedback continues at once.
///
/// Original: sound
pub(crate) fn play_feedback_sound(
    application: &Application,
    ui: &mut UiState,
    audio: Option<&Audio>,
) {
    if ui.technical_error.is_none()
        && application.help.page.is_none()
        && let Some(event) = ui.feedback_sound(get_time())
        && let Some(audio) = audio
        && let Some(resource_id) = event.sound()
    {
        ui.feedback.until = get_time()
            + if resource_id >= 0 {
                0.
            } else if application.audio.sound && application.audio.volume != 0 {
                audio.duration(resource_id)
            } else {
                20. / 60.
            };
        if application.audio.sound {
            audio.play(&[event]);
        }
    }
}

/// Runs an application menu command and applies any window preference it changed.
pub(crate) fn run_application_command(
    command: application::ApplicationAction,
    state: &mut Session,
    content: &Content,
    application: &mut Application,
    ui: &mut UiState,
    audio: Option<&Audio>,
    window_mode: &mut window::WindowMode,
) -> Option<Action> {
    let mut action = None;
    let previous_preferences = application.preferences.clone();
    match application.handle(command, state, content) {
        Ok((next, events)) => {
            action = next;
            ui.events(&events);
            if application.audio.sound
                && let Some(audio) = audio
            {
                audio.set_volumes(application.audio.volume, application.audio.music_volume);
                audio.play(&events);
            }
            if let Some(audio) = audio {
                audio.set_volumes(application.audio.volume, application.audio.music_volume);
            }
        }
        Err(e) => ui.failure(e),
    }
    if application.preferences_open() {
        return action;
    }
    let size = (previous_preferences.enabled(pref::SCREEN_800_X_600)
        != application.preferences.enabled(pref::SCREEN_800_X_600))
    .then(|| {
        if application.preferences.enabled(pref::SCREEN_800_X_600) {
            (800, 600)
        } else {
            (640, 480)
        }
    });
    window::apply(window_mode.change(
        application.preferences.enabled(pref::HIDE_THE_DESKTOP),
        size,
    ));
    if application.preferences.enabled(pref::HIDE_THE_DESKTOP) != window_mode.fullscreen {
        application.window_mode(window_mode.fullscreen);
    }
    action
}

/// The command the game issues by itself for the acting combat body, if any.
pub(crate) fn automatic_combat_action(
    state: &Session,
    application: &Application,
) -> Option<Action> {
    let arena = state.combat.as_ref()?;
    if arena.selection_pending {
        return Some(Action::Command(Command::ResumeCombatSelection));
    }
    let body = arena.active_body()?;
    if !crate::acting::is_warrior_body(body) {
        return Some(Action::Command(Command::RunEnemyTurn));
    }
    let warrior = state.warriors.get(body as usize)?;
    if !application
        .preferences
        .enabled(pref::MANUAL_BANDAGE_ONLY_IN_COMBAT)
        && warrior.record().computer_control().unwrap_or(0) > 0
        && warrior.record().faction().unwrap_or(0) == 0
        && warrior.record().fleeing_duration().unwrap_or(0) == 0
        && state.warriors.iter().any(|w| w.record().bleeding() != 0)
    {
        Some(Action::Command(Command::AutomaticBandage))
    } else if centurions_core::combat::runtime::controlled_warrior(state).is_some() {
        Some(Action::Command(Command::RunControlledTurn))
    } else if warrior.record().action_points().unwrap_or(0) < 2 {
        Some(Action::Command(Command::EndTurn))
    } else {
        None
    }
}

/// Turns a drop into a command unless drop protection holds it back.
pub(crate) fn protect_drop(action: Option<Action>, application: &Application) -> Option<Action> {
    if let Some(Action::Drop(warrior, slot)) = action {
        (!application.preferences.enabled(pref::DROP_ITEM_PROTECTION)
            || application::command_modifier())
        .then_some(Action::Command(Command::DropItem { warrior, slot }))
    } else {
        action
    }
}

/// The audit-log label for a dispatched action.
pub(crate) fn action_label(action: &Action) -> String {
    match action {
        Action::Application(_) => unreachable!(),
        Action::Inventory(_) | Action::Collection(_) => unreachable!(),
        Action::Command(command) => format!("{command:?}"),
        Action::Save => "Save".into(),
        Action::FastSave => "Fast save".into(),
        Action::Load => "Reload session".into(),
        Action::Select(i) => format!("Select warrior {i}"),
        Action::Open(_) => "Open inspection".into(),
        Action::InformationInspection(member, _) => {
            format!("Information child {member}")
        }
        Action::Close => "Close inspection".into(),
        Action::CombatView(view) => format!("Combat view {view:?}"),
        Action::PanCombat(x, y) => format!("Combat view {x},{y}"),
        Action::Page(n) => format!("Inspection page {n}"),
        Action::ChoosePsi(spell) => format!("Choose psi {spell}"),
        Action::PsiPower(power) => format!("Psi power {power}"),
        Action::RotatePsi => "Rotate psi target".into(),
        Action::TargetQuantity(increase) => {
            format!("Target quantity increase {increase}")
        }
        Action::MedicalCancel => "Confirm medical cancellation".into(),
        Action::TextEntry(open) => format!("Text entry {open}"),
        Action::PreviewPsi(spell) => format!("Preview Psi {spell}"),
        Action::KeepMedicalTarget => "Keep choosing medical target".into(),
        Action::Drop(_, _) => unreachable!(),
    }
}

/// Saves, fast-saves or loads; returns true when a session was loaded. The saved game is the
/// one named on the command line, the one the last save chose for a fast save, or else the slot
/// `chosen` in the chooser, none when it was cancelled, which does nothing. Once the file is
/// chosen, a save, and a load over a game in play, wait for their flash box to show before they
/// run (`resume_file_action`); a load of a file that holds no saved game is refused at once.
///
/// Original: load, save
#[allow(clippy::too_many_arguments)]
pub(crate) fn perform_file_action(
    action: Action,
    state: &mut Session,
    content: &Content,
    saves: &mut save_files::SaveFiles,
    application: &mut Application,
    ui: &mut UiState,
    audio: Option<&Audio>,
    mut chosen: Option<PathBuf>,
) -> bool {
    let saving = !matches!(action, Action::Load);
    if saving && let Err(refusal) = application.check_scenario_owner(content) {
        ui.failure(refusal);
        application.quit_after_save = false;
        application.end_after_save = false;
        return false;
    }
    let path = if let Some(path) = &saves.explicit {
        path.clone()
    } else if matches!(action, Action::FastSave) && saves.current.is_some() {
        saves.current.clone().unwrap_or_default()
    } else if let Some(path) = chosen.take() {
        path
    } else {
        application.quit_after_save = false;
        application.end_after_save = false;
        return false;
    };
    let information = if path.is_dir() {
        path.join("Data I1")
    } else {
        path.clone()
    };
    let in_play = matches!(state.phase, Phase::Exploration | Phase::Combat);
    if saving || (in_play && information.is_file()) {
        ui.hold_file(action, path, in_play);
        return false;
    }
    run_file_action(
        action,
        path,
        false,
        state,
        content,
        saves,
        application,
        ui,
        audio,
    )
}

/// Runs the save or load held for its flash box; returns true when a session was loaded.
///
/// Original: load, save
pub(crate) fn resume_file_action(
    pending: crate::feedback::PendingFile,
    state: &mut Session,
    content: &Content,
    saves: &mut save_files::SaveFiles,
    application: &mut Application,
    ui: &mut UiState,
    audio: Option<&Audio>,
) -> bool {
    let crate::feedback::PendingFile {
        action,
        path,
        box_raised,
        ..
    } = pending;
    run_file_action(
        action,
        path,
        box_raised,
        state,
        content,
        saves,
        application,
        ui,
        audio,
    )
}

/// Saves or loads the chosen `path`, then takes the flash box down when one was raised
/// (always after a save, and after a load that replaced a game in play). Returns true when
/// a session was loaded.
///
/// Original: load, save
#[allow(clippy::too_many_arguments)]
fn run_file_action(
    action: Action,
    path: std::path::PathBuf,
    box_raised: bool,
    state: &mut Session,
    content: &Content,
    saves: &mut save_files::SaveFiles,
    application: &mut Application,
    ui: &mut UiState,
    audio: Option<&Audio>,
) -> bool {
    let mut loaded = false;
    let saving = !matches!(action, Action::Load);
    let result = saves.perform(&action, state, content, |_, _| Ok(Some(path.clone())));
    if saving || box_raised {
        ui.toggle_flash_box(crate::feedback::file_box_down(saving));
    }
    match result {
        Ok(true) if saving => {
            if application.end_after_save
                && let Err(error) =
                    application.handle(application::ApplicationAction::EndSaved, state, content)
            {
                ui.failure(error);
            }
            if application.quit_after_save
                && let Err(error) = application.quit_game(state, content)
            {
                ui.failure(error);
            }
        }
        Ok(true) => {
            application.screen = application::Screen::Game;
            reset_after_load(ui, audio);
            loaded = true;
            finish_load(state, content, application, ui);
        }
        Ok(false) => {}
        Err(refusal) => refuse_load(refusal, content, application, ui, audio),
    }
    application.quit_after_save = false;
    application.end_after_save = false;
    loaded
}

/// The steps after a load: the loaded scenario becomes the chosen one and is tested for its owner
/// resources, then a party holding a warrior of the old format shows the two old-format messages
/// and the program ends once they are read.
///
/// Original: load, bandaid
pub(crate) fn finish_load(
    state: &Session,
    content: &Content,
    application: &mut Application,
    ui: &mut UiState,
) {
    match application
        .loaded_scenario(state, content)
        .and_then(|()| centurions_core::original_save::old_format_messages(state))
    {
        Ok(messages) if !messages.is_empty() => {
            ui.feedback.queue.extend(messages);
            application.fatal_exit = true;
        }
        Ok(_) => {}
        Err(refusal) => ui.failure(refusal),
    }
}

/// Shows why a save or load did not happen. A load refused with warning 69 makes the first
/// scenario the chosen one; when it lost the party in play, the lost game's presentation is
/// cleared as after a load.
///
/// Original: load
pub(crate) fn refuse_load(
    refusal: save_files::Refusal,
    content: &Content,
    application: &mut Application,
    ui: &mut UiState,
    audio: Option<&Audio>,
) {
    let save_files::Refusal { error, failure } = refusal;
    if let centurions_core::RuleError::RefusedAfterEffects { .. } = error {
        reset_after_load(ui, audio);
    }
    if centurions_core::original_save::scenario_missing(&error) {
        application.scenario_missing(content);
    }
    ui.failure(error);
    if let Some(failure) = failure {
        ui.failure(failure);
    }
}

/// Clears transient presentation after a session is loaded.
pub(crate) fn reset_after_load(ui: &mut UiState, audio: Option<&Audio>) {
    ui.selected = 0;
    ui.combat_view.reset();
    ui.feedback.queue.clear();
    ui.feedback.persistent = None;
    ui.feedback.box_up = false;
    if let Some(audio) = audio {
        audio.clear_pending();
    }
    ui.feedback.started = None;
    ui.feedback.until = 0.;
    ui.help_request = None;
    ui.effects.clear();
    ui.playback = None;
    ui.delay_until = 0.;
    ui.movement = Default::default();
    ui.inspection = None;
    ui.psi.pending = None;
    ui.psi.choice = None;
    ui.targeting.medical_cancel = false;
    ui.page = 0;
}
