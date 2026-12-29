//! One-time installation, session and screen initialization.
use super::{option, preferences_path, user_directory};
use crate::{
    application,
    assets::Assets,
    audio::Audio,
    presentation::{Action, Inspection, UiState},
    save_files, window,
};
use centurions_content::{Content, ContentError, installation::Installation};
use centurions_core::{Command, Event, Session, apply, load};
use std::path::{Path, PathBuf};

/// Everything the game needs to start playing: the loaded content, assets,
/// sound, session, screens and the save paths.
pub(crate) struct Ready {
    pub capture: Option<String>,
    pub audit_log: Option<String>,
    pub input_log: Option<String>,
    pub saves: save_files::SaveFiles,
    pub resource_root: PathBuf,
    pub loaded: Result<Content, ContentError>,
    pub assets: Option<Result<Assets, ContentError>>,
    pub audio: Result<Audio, String>,
    pub state: Option<Session>,
    pub ui: UiState,
    pub application: application::Application,
    pub window_mode: window::WindowMode,
}

/// Finds the installation, loads the content, assets and sound, and opens the
/// first screen.
pub(crate) async fn prepare() -> Ready {
    let root = std::env::args()
        .nth(1)
        .filter(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("CENTURIONS_ASSET_ROOT")
                .map(PathBuf::from)
                .unwrap_or_else(Installation::default_root)
        });
    let capture = option("--capture");
    let session_file = option("--session");
    let audit_log = option("--audit-log");
    let input_log = option("--input-log");
    let mut saves = save_files::SaveFiles {
        current: None,
        default: user_directory().join("saves/session.json"),
        explicit: option("--save-path").map(PathBuf::from),
        protected: [
            "NewCenturions",
            "Data Files",
            "Scenarios",
            "Warriors",
            "Save",
        ]
        .map(|folder| root.join(folder))
        .into(),
    };
    let installation = Installation::open(&root);
    let resource_root = installation
        .as_ref()
        .map(|i| i.resource_root.clone())
        .unwrap_or_else(|_| root.clone());
    let loaded = installation.map(|i| i.content);
    let assets = loaded
        .as_ref()
        .ok()
        .map(|content| Assets::load(content, &resource_root));
    let audio = if let Ok(content) = &loaded {
        Audio::load(content, &resource_root).await
    } else {
        Err("content unavailable".into())
    };
    let mut state = loaded.as_ref().ok().map(Session::new);
    let mut ui = UiState {
        diagnostic_path: Some(user_directory().join("logs/desktop.log")),
        ..Default::default()
    };
    let screen = match option("--screen").as_deref() {
        Some("logo") => application::Screen::Logo,
        Some("title") => application::Screen::Title,
        Some("squad") => application::Screen::Squad,
        Some("intro") => application::Screen::Intro,
        _ if capture.is_some() || session_file.is_some() => application::Screen::Game,
        _ => application::Screen::Logo,
    };
    let mut application = application::Application::new(screen);
    application.trace = audit_log.is_some();
    match centurions_content::read_warrior_index(&root) {
        Ok(index) => application.supplied_index = index,
        Err(error) => ui.error(error.to_string()),
    }
    if let Ok(content) = &loaded
        && let Err(error) = application.load_roster(
            &option("--roster-path")
                .map(PathBuf::from)
                .unwrap_or_else(|| user_directory().join("warriors.json")),
            content,
        )
    {
        ui.failure(error);
    }
    if let Ok(content) = &loaded {
        application.scenario_availability(content);
    }
    if let Err(error) = application.preferences(preferences_path()) {
        ui.error(error.to_string());
    }
    let window_mode = window::WindowMode::default();
    application.window_mode(false);
    if let Ok(audio) = &audio {
        audio.set_volumes(application.audio.volume, application.audio.music_volume);
    }
    if screen == application::Screen::Squad
        && loaded.is_ok()
        && assets.as_ref().is_some_and(|assets| assets.is_ok())
        && let Err(error) = application.help.open(121, 124)
    {
        ui.error(error.to_string());
    }
    application.show_hover = capture.is_none();
    if capture.is_some()
        && screen == application::Screen::Squad
        && std::env::args().any(|arg| arg == "--selected-starters")
        && let Ok(content) = &loaded
    {
        // The capture chooses the supplied warriors on an unsaved roster, so the player's own
        // roster keeps its rows.
        let mut roster =
            centurions_core::roster::Roster::supplied(content, &application.supplied_index);
        for warrior in &content.warriors {
            if let Err(error) = roster.minus(&warrior.name, false) {
                ui.error(error.to_string());
            }
        }
        application.roster = Some(roster);
        application.squad = content.warriors.clone();
    }
    if let Some(menu) = option("--menu").and_then(|id| id.parse().ok()) {
        application.menu_bar.menu = Some(menu);
    }
    if screen == application::Screen::Logo
        && application.audio.sound
        && let Ok(audio) = &audio
    {
        audio.play(&[Event::Sound { resource_id: 20003 }]);
    }
    if let (Some(path), Ok(content)) = (&session_file, &loaded) {
        match load(Path::new(path), content) {
            Ok(s) => {
                crate::frame::finish_load(&s, content, &mut application, &mut ui);
                state = Some(s);
                saves.current = Some(PathBuf::from(path));
            }
            Err(e) => crate::frame::refuse_load(
                e.into(),
                content,
                &mut application,
                &mut ui,
                audio.as_ref().ok(),
            ),
        }
    }
    let commands = option("--commands");
    if capture.is_some()
        && screen == application::Screen::Game
        && session_file.is_none()
        && commands.is_none()
        && let (Ok(content), Some(state)) = (&loaded, &mut state)
        && let Err(e) = apply(Command::ImportStarters, state, content).and_then(|_| {
            apply(
                Command::EnterMission {
                    name: "The Thunder of Guns".into(),
                },
                state,
                content,
            )
        })
    {
        ui.error(e.to_string());
    }
    // A command list plays only into a capture, never over a player's own game.
    if commands.is_some() && capture.is_none() {
        eprintln!("--commands needs --capture");
        ui.error("--commands needs --capture; the command list was not played".into());
    } else if let (Some(path), Ok(content), Some(state)) = (&commands, &loaded, &mut state) {
        let hold_last = std::env::args().any(|arg| arg == "--hold-last");
        play_commands(
            Path::new(path),
            hold_last,
            state,
            content,
            &mut application,
            &mut ui,
        );
    }
    // A capture of a question or window a menu opens chooses its menu item first: the quit and
    // Warrior Edit questions, the end-of-mission question, the creature pages of the Archives
    // and Allies menus, or any item named by `--menu-item MENU:ITEM`.
    let menu_item = match option("--screen").as_deref() {
        Some("quit") => Some((129, 6)),
        Some("warrior-edit") => Some((136, 8)),
        Some("end-mission") => Some((130, 3)),
        Some("archives") => Some((132, 1)),
        Some("allies") => Some((146, 1)),
        _ => option("--menu-item").and_then(|choice| {
            let (menu, item) = choice.split_once(':')?;
            Some((menu.parse().ok()?, item.parse().ok()?))
        }),
    };
    if capture.is_some()
        && let Some((menu, item)) = menu_item
        && let (Ok(content), Some(state)) = (&loaded, &mut state)
    {
        open(
            Action::Application(application::ApplicationAction::Menu(menu, item)),
            state,
            content,
            &mut application,
            &mut ui,
        );
    }
    // A capture of the Items window opens it on the first warrior; a capture of the trade window
    // opens that on the first warrior and the next.
    if capture.is_some()
        && matches!(option("--screen").as_deref(), Some("items" | "trade"))
        && let (Ok(content), Some(state)) = (&loaded, &mut state)
    {
        if option("--screen").as_deref() == Some("trade") {
            let _ = ui.inventory.handle(
                crate::inventory::InventoryAction::OpenTrade,
                state,
                content,
                0.,
            );
        }
        crate::view_actions::handle(
            crate::presentation::Action::Open(crate::presentation::Inspection::Items),
            state,
            content,
            &mut application,
            &mut ui,
            None,
        );
    }
    // A capture of the condition or modifier pop-up, the crate or the combat creature page
    // opens it as its button does.
    let opened = match option("--screen").as_deref() {
        Some("conditions") => Some(Action::Open(Inspection::Conditions)),
        Some("modifiers") => Some(Action::Open(Inspection::Modifiers)),
        Some("crate") => Some(Action::Open(Inspection::Crate)),
        Some("creature") => Some(Action::Application(
            application::ApplicationAction::CombatInformation(10),
        )),
        Some("information") => Some(Action::Application(
            application::ApplicationAction::OpenInformation(0),
        )),
        _ => None,
    };
    if capture.is_some()
        && let Some(action) = opened
        && let (Ok(content), Some(state)) = (&loaded, &mut state)
    {
        open(action, state, content, &mut application, &mut ui);
    }
    if let Err(e) = &audio {
        ui.error(e.clone());
    }
    if capture.is_some()
        && matches!(
            option("--screen").as_deref(),
            Some("editor" | "item-editor" | "editor-level" | "editor-scans")
        )
        && let (Ok(content), Some(state)) = (&loaded, &mut state)
    {
        application.editing = true;
        let action = if option("--screen").as_deref() == Some("item-editor") {
            application::ApplicationAction::OpenItemEditor(0, 0)
        } else {
            application::ApplicationAction::OpenEditor(usize::from(
                option("--screen").as_deref() == Some("editor-scans"),
            ))
        };
        if let Err(error) = application.handle(action, state, content) {
            ui.error(error.to_string());
        }
        if option("--screen").as_deref() == Some("editor-level") {
            for _ in 0..3 {
                if let Err(error) = application.handle(
                    application::ApplicationAction::EditorItem(81),
                    state,
                    content,
                ) {
                    ui.error(error.to_string());
                    break;
                }
            }
        }
        if option("--screen").as_deref() == Some("editor-scans") {
            for item in [39, 2, 11] {
                if let Err(error) = application.handle(
                    application::ApplicationAction::EditorItem(item),
                    state,
                    content,
                ) {
                    ui.error(error.to_string());
                    break;
                }
            }
        }
    }
    Ready {
        capture,
        audit_log,
        input_log,
        saves,
        resource_root,
        loaded,
        assets,
        audio,
        state,
        ui,
        application,
        window_mode,
    }
}

/// Plays a capture's commands, read as a JSON list from `path`, through the same command
/// boundary as play, starting from the session already prepared. After each command the screen
/// settles as a player waiting and clicking would leave it, except the last when `hold_last` asks
/// for its messages and combat steps to stay on screen. The first command the rules refuse stops
/// the list; its refusal is shown and written to the standard error.
fn play_commands(
    path: &Path,
    hold_last: bool,
    state: &mut Session,
    content: &Content,
    application: &mut application::Application,
    ui: &mut UiState,
) {
    let commands: Vec<Command> = match std::fs::read(path)
        .map_err(|e| e.to_string())
        .and_then(|bytes| serde_json::from_slice(&bytes).map_err(|e| e.to_string()))
    {
        Ok(commands) => commands,
        Err(error) => {
            eprintln!("capture commands {}: {error}", path.display());
            ui.error(error);
            return;
        }
    };
    let last = commands.len().saturating_sub(1);
    for (index, command) in commands.into_iter().enumerate() {
        if let Err(error) = apply(
            application.command(command.clone()),
            &mut state.clone(),
            content,
        ) {
            eprintln!("capture command {index} {command:?}: {error}");
            ui.failure(error);
            return;
        }
        crate::command_result::execute(command, state, content, application, ui, None, false);
        if !(hold_last && index == last) {
            settle(ui);
        }
    }
}

/// Lets what a command left on screen finish as it would for a player who waits and clicks:
/// each message is shown for its time and clicked away, no help page is opened, and the combat
/// steps play to their end.
fn settle(ui: &mut UiState) {
    let mut now = macroquad::time::get_time();
    for _ in 0..10_000 {
        now += 1_000.;
        ui.feedback_sound(now);
        ui.feedback_input(now + 500., true);
        ui.help_request = None;
        let idle = ui.feedback.queue.is_empty();
        match ui
            .playback
            .as_mut()
            .map(|playback| playback.advance(now, idle))
        {
            Some(crate::combat_playback::Advance::Step(events)) => ui.events(&events),
            Some(crate::combat_playback::Advance::Finished) => ui.playback = None,
            Some(crate::combat_playback::Advance::Waiting) => {}
            None if idle && ui.technical_error.is_none() => return,
            None => {}
        }
    }
}

/// Carries out a capture's opening choice as the frame loop would: a screen choice through its
/// handler with its events shown, a list or window through the view, and the rule command a
/// choice leads to through the command boundary.
fn open(
    action: Action,
    state: &mut Session,
    content: &Content,
    application: &mut application::Application,
    ui: &mut UiState,
) {
    let next = match action {
        Action::Application(action) => match application.handle(action, state, content) {
            Ok((next, events)) => {
                ui.events(&events);
                next
            }
            Err(error) => {
                eprintln!("capture choice refused: {error}");
                ui.failure(error);
                None
            }
        },
        action => {
            crate::view_actions::handle(action, state, content, application, ui, None);
            None
        }
    };
    if let Some(Action::Command(command)) = next {
        crate::command_result::execute(command, state, content, application, ui, None, false);
    }
}
