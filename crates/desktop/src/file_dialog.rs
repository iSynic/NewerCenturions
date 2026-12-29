//! The game's file dialogs: the Load and Save chooser (dialog 139) over the saved-game slots, and
//! the system's own Open and Save dialogs, which the original's StandardGetFile and
//! StandardPutFile stand for.
use crate::{
    application::{Application, Screen},
    assets::Assets,
    audio::Audio,
    frame,
    placement::Placement,
    presentation::{Action, UiState},
    save_files::SaveFiles,
    save_slots::{FIRST_SLOT, LAST_SLOT, RECORD_BYTES, SaveSlots},
};
use centurions_content::{Content, game_text::GameText};
use centurions_core::{Command, Event, Session};
use macroquad::prelude::*;
use std::path::{Path, PathBuf};

/// The Load and Save chooser's dialog.
const DIALOG: i16 = 139;
/// The default item, which Return chooses: it chooses the slot as the Load or Save button does.
const DEFAULT_ITEM: usize = 1;
/// The Cancel button.
const CANCEL: usize = 2;
/// The Load or Save button, which chooses the slot.
const CHOOSE: usize = 3;
/// The Erase button.
const ERASE: usize = 14;
/// The slot's description, which the player edits.
const DESCRIPTION: usize = 41;
/// The scenario the slot's saved game names.
const SCENARIO: usize = 43;
/// Where the Load or Save title picture stands.
const TITLE: usize = 48;
/// The Save title picture; the Load title follows it.
const SAVE_TITLE: i16 = 185;
/// The box of the chosen slot.
const CHOSEN_BOX: i16 = 147;
/// The sound of leaving a slot, played to its end.
const LEAVE_SOUND: i16 = -144;
/// The sound of choosing a slot.
const CHOOSE_SOUND: i16 = 145;
/// The sound of the chooser closing.
const CLOSE_SOUND: i16 = 214;
/// The sound every question opens with.
const QUESTION_SOUND: i16 = 20005;
/// "Are you sure you want to erase this game forever?"
const ERASE_QUESTION: usize = 12;
/// The question window: its dialog, its place, and its yes and no items.
const QUESTION_DIALOG: i16 = 137;
const QUESTION_ORIGIN: Vec2 = Vec2::new(0., 20.);
const QUESTION_YES: usize = 2;
const QUESTION_NO: usize = 1;
/// "No Game Description", shown for a slot without a description.
const NO_DESCRIPTION: u32 = 0x4038a6;
/// "No saved game here.", shown for an empty slot.
const NO_SAVED_GAME: u32 = 0x403846;
/// The Mission menu, whose items the chooser names a saved game's scenario with.
const MISSION_MENU: i16 = 130;
/// The Mission menu's items before the scenarios.
const MISSION_COMMANDS: usize = 4;

/// The Load and Save chooser: the slot chosen, its description as the player edits it, the
/// scenario its saved game names, and the erase question when it is asked.
pub struct GameChooser {
    saving: bool,
    selected: i16,
    record: [u8; RECORD_BYTES],
    description: String,
    scenario: String,
    erasing: bool,
    origin: Vec2,
}

impl GameChooser {
    /// Opens the chooser on the slot chosen last; a stored slot outside A to K becomes slot A.
    ///
    /// Original: fileprep
    fn open(
        saving: bool,
        stored: i16,
        origin: Vec2,
        slots: &SaveSlots,
        assets: &Assets,
        mission: &[String],
    ) -> Self {
        let mut chooser = Self {
            saving,
            selected: last_slot(stored),
            record: [0; RECORD_BYTES],
            description: String::new(),
            scenario: String::new(),
            erasing: false,
            origin,
        };
        chooser.show_slot(slots, assets, mission);
        chooser
    }

    /// Shows the chosen slot's description, or "No Game Description" when it has none, and the
    /// Mission menu item its saved game's first number names, or "No saved game here." for an
    /// empty slot. A number that names no item leaves the scenario text as it was.
    ///
    /// Original: fileprep
    fn show_slot(&mut self, slots: &SaveSlots, assets: &Assets, mission: &[String]) {
        self.description = if slots.read_description(self.selected, &mut self.record) {
            centurions_content::ui::pascal_text(&self.record).unwrap_or_default()
        } else {
            assets
                .game_text
                .text(NO_DESCRIPTION, true)
                .unwrap_or_default()
        };
        match slots.first_number(self.selected) {
            None => {
                self.scenario = assets
                    .game_text
                    .text(NO_SAVED_GAME, false)
                    .unwrap_or_default();
            }
            Some(item) => {
                if let Some(name) = usize::try_from(item)
                    .ok()
                    .and_then(|item| item.checked_sub(1))
                    .and_then(|index| mission.get(index))
                {
                    self.scenario = name.clone();
                }
            }
        }
    }

    /// Answers a press of dialog item `item`: Cancel closes with no slot; the Load or Save
    /// button, and Return, keep the description and close on the chosen slot; a slot keeps the
    /// description of the slot left and shows the new one; Erase asks whether to erase the slot.
    /// Returns the sounds made and, once the chooser closes, the slot chosen (none for Cancel).
    ///
    /// Original: fileprep
    fn press(
        &mut self,
        item: usize,
        slots: &SaveSlots,
        assets: &Assets,
        mission: &[String],
    ) -> (Vec<Event>, Option<Option<i16>>) {
        let sound = |resource_id| Event::Sound { resource_id };
        if item == CANCEL {
            return (vec![sound(CLOSE_SOUND)], Some(None));
        }
        if (CHOOSE..ERASE).contains(&item) || item == DEFAULT_ITEM {
            self.keep_description(slots);
        }
        if item == ERASE {
            self.erasing = true;
            return (vec![sound(QUESTION_SOUND)], None);
        }
        if (FIRST_SLOT as usize..ERASE).contains(&item) {
            self.selected = item as i16;
            self.show_slot(slots, assets, mission);
            return (vec![sound(LEAVE_SOUND), sound(CHOOSE_SOUND)], None);
        }
        if item == CHOOSE || item == DEFAULT_ITEM {
            return (vec![sound(CLOSE_SOUND)], Some(Some(self.selected)));
        }
        (Vec::new(), None)
    }

    /// Writes the description as typed into the chosen slot's record.
    ///
    /// Original: fileprep
    fn keep_description(&mut self, slots: &SaveSlots) {
        let text: Vec<u8> = self
            .description
            .chars()
            .filter_map(|character| GameText::encode(&character.to_string()).ok())
            .flatten()
            .collect();
        let length = text.len().min(RECORD_BYTES - 1);
        self.record[0] = length as u8;
        self.record[1..=length].copy_from_slice(&text[..length]);
        slots.write_description(self.selected, &self.record);
    }

    /// Answers the erase question: yes erases the chosen slot. Either way the slot is shown again
    /// as its files hold it, so a description typed and not kept is lost.
    ///
    /// Original: fileprep
    fn answer(&mut self, erase: bool, slots: &SaveSlots, assets: &Assets, mission: &[String]) {
        if erase {
            slots.erase(self.selected);
        }
        self.erasing = false;
        self.show_slot(slots, assets, mission);
    }

    /// Takes the characters typed into the description, which holds at most 255 characters, and
    /// Backspace, which deletes the last one.
    fn type_description(&mut self) {
        while let Some(character) = get_char_pressed() {
            if !character.is_control()
                && self.description.chars().count() < RECORD_BYTES - 1
                && GameText::encode(&character.to_string()).is_ok()
            {
                self.description.push(character);
            }
        }
        if is_key_pressed(KeyCode::Backspace) {
            self.description.pop();
        }
    }

    /// The enabled dialog item under `point`, the first in item order; a point outside the
    /// window chooses nothing.
    fn item_at(&self, assets: &Assets, point: Vec2) -> Option<usize> {
        let size = assets.dialog_sizes[&DIALOG];
        if !Rect::new(self.origin.x, self.origin.y, size.x, size.y).contains(point) {
            return None;
        }
        assets.dialogs[&DIALOG]
            .iter()
            .enumerate()
            .find(|(index, item)| {
                item.kind & 0x80 == 0 && self.rect(assets, index + 1).contains(point)
            })
            .map(|(index, _)| index + 1)
    }

    /// Dialog item `item` on the screen.
    fn rect(&self, assets: &Assets, item: usize) -> Rect {
        assets.dialog_rect_at(DIALOG, item, self.origin)
    }

    /// Draws the chooser: its items, the Load or Save title, the chosen slot's box, the
    /// description in its frame and the scenario; over it, the erase question with the Erase
    /// button held down.
    ///
    /// Original: fileprep
    pub fn draw(&self, assets: &Assets) {
        assets.draw_dialog_at(DIALOG, self.origin);
        assets.panel(
            SAVE_TITLE + i16::from(!self.saving),
            self.rect(assets, TITLE),
        );
        let chosen = self.rect(assets, self.selected as usize);
        assets.panel(
            CHOSEN_BOX,
            Rect::new(chosen.x + 2., chosen.y + 2., chosen.w - 4., chosen.h - 4.),
        );
        let description = self.rect(assets, DESCRIPTION);
        draw_rectangle_lines(
            description.x - 3.,
            description.y - 3.,
            description.w + 6.,
            description.h + 6.,
            1.,
            YELLOW,
        );
        assets.dialog_text(&self.description, description);
        assets.dialog_text(&self.scenario, self.rect(assets, SCENARIO));
        if self.erasing {
            crate::presentation::bevel::press_square(assets, self.rect(assets, ERASE), true);
            let mut controls = Vec::new();
            crate::story_dialogs::question_window(
                assets,
                &assets.questions[ERASE_QUESTION - 1],
                Action::Close,
                Action::Close,
                &mut controls,
            );
        }
    }
}

/// The slot the chooser opens on: the one chosen last, or slot A when that is outside A to K.
///
/// Original: fileprep
fn last_slot(stored: i16) -> i16 {
    if (FIRST_SLOT..=LAST_SLOT).contains(&stored) {
        stored
    } else {
        FIRST_SLOT
    }
}

/// The Mission menu's items in order: its commands, then the installed scenarios.
fn mission_items(assets: &Assets, content: &Content) -> Vec<String> {
    assets.menus[&MISSION_MENU]
        .items
        .iter()
        .take(MISSION_COMMANDS)
        .map(|item| item.text.clone())
        .chain(content.scenario_names())
        .collect()
}

/// The saved-game slots and the chooser open over them.
pub(crate) struct Games {
    slots: SaveSlots,
    chooser: Option<GameChooser>,
}

impl Games {
    /// The slots in the folder of the default saved game.
    pub fn new(saves: &SaveFiles) -> Self {
        let folder = saves
            .default
            .parent()
            .unwrap_or(Path::new("."))
            .to_path_buf();
        Self {
            slots: SaveSlots::new(folder, &saves.protected),
            chooser: None,
        }
    }

    /// Whether the chooser is open; it takes all input while it is.
    pub fn is_open(&self) -> bool {
        self.chooser.is_some()
    }

    /// Draws the open chooser.
    pub fn draw(&self, assets: &Assets) {
        if let Some(chooser) = &self.chooser {
            chooser.draw(assets);
        }
    }

    /// Starts a save, fast save or load. Save first tests the scenario's owner resources, then
    /// opens the chooser, as Load does, with one of its two opening sounds drawn from the game's
    /// random numbers. Fast save writes the slot chosen last without asking. A saved game named
    /// on the command line is written and read without the chooser. Returns true when a session
    /// was loaded.
    ///
    /// Original: save, load, fileprep
    #[allow(clippy::too_many_arguments)]
    pub fn begin(
        &mut self,
        action: Action,
        state: &mut Session,
        content: &Content,
        assets: &Assets,
        saves: &mut SaveFiles,
        application: &mut Application,
        ui: &mut UiState,
        audio: Option<&Audio>,
    ) -> bool {
        let saving = match action {
            _ if saves.explicit.is_some() => None,
            Action::FastSave => {
                saves.current = Some(self.slots.game(last_slot(stored_slot(application))));
                None
            }
            Action::Save => Some(true),
            _ => Some(false),
        };
        let Some(saving) = saving else {
            return frame::perform_file_action(
                action,
                state,
                content,
                saves,
                application,
                ui,
                audio,
                None,
            );
        };
        if saving && let Err(refusal) = application.check_scenario_owner(content) {
            ui.failure(refusal);
            application.quit_after_save = false;
            application.end_after_save = false;
            return false;
        }
        match centurions_core::apply(Command::FilePrep, state, content) {
            Ok(events) => {
                if let Some(audio) = audio {
                    audio.play(&events);
                }
            }
            Err(error) => ui.failure(error),
        }
        let origin = if application.screen == Screen::Game {
            let placement = Placement::new(
                application
                    .preferences
                    .enabled(crate::preferences::pref::SCREEN_800_X_600),
            );
            vec2(
                (placement.global_left + placement.origin_left / 2) as f32,
                (placement.global_top + placement.origin_top / 2) as f32,
            )
        } else {
            assets.dialog_origin(DIALOG)
        };
        self.chooser = Some(GameChooser::open(
            saving,
            stored_slot(application),
            origin,
            &self.slots,
            assets,
            &mission_items(assets, content),
        ));
        false
    }

    /// Takes the player's input to the open chooser: typing edits the description, Return
    /// presses the default item and a click presses the enabled item under it; while the erase
    /// question is asked, y or n or a click on its answers. A chosen slot is kept as the
    /// preference and saved to or loaded from; a cancelled chooser saves and loads nothing.
    /// Returns true when a session was loaded.
    ///
    /// Original: fileprep
    #[allow(clippy::too_many_arguments)]
    pub fn input(
        &mut self,
        pointer: Option<Vec2>,
        state: &mut Session,
        content: &Content,
        assets: &Assets,
        saves: &mut SaveFiles,
        application: &mut Application,
        ui: &mut UiState,
        audio: Option<&Audio>,
    ) -> bool {
        let Some(chooser) = &mut self.chooser else {
            return false;
        };
        let mission = mission_items(assets, content);
        let clicked = pointer.filter(|_| is_mouse_button_pressed(MouseButton::Left));
        if chooser.erasing {
            let answer = crate::story_dialogs::typed_answer(b'y', b'n').or_else(|| {
                let point = clicked?;
                [(QUESTION_YES, true), (QUESTION_NO, false)]
                    .into_iter()
                    .find(|(item, _)| {
                        assets
                            .dialog_rect_at(QUESTION_DIALOG, *item, QUESTION_ORIGIN)
                            .contains(point)
                    })
                    .map(|(_, answer)| answer)
            });
            if let Some(answer) = answer {
                chooser.answer(answer, &self.slots, assets, &mission);
            }
            return false;
        }
        chooser.type_description();
        let item = if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
            Some(DEFAULT_ITEM)
        } else {
            clicked.and_then(|point| chooser.item_at(assets, point))
        };
        let Some(item) = item else {
            return false;
        };
        let (events, closed) = chooser.press(item, &self.slots, assets, &mission);
        let saving = chooser.saving;
        let Some(slot) = closed else {
            if let Some(audio) = audio {
                audio.play(&events);
            }
            return false;
        };
        self.chooser = None;
        if let Some(slot) = slot {
            application.help.settings["save_slot"] = slot.into();
            if let Err(error) = application.help.save() {
                ui.error(error);
            }
        }
        if let Some(audio) = audio {
            audio.play(&events);
        }
        let chosen = slot.map(|slot| {
            if saving {
                self.slots.game(slot)
            } else {
                self.slots.saved_game(slot)
            }
        });
        let action = if saving { Action::Save } else { Action::Load };
        frame::perform_file_action(
            action,
            state,
            content,
            saves,
            application,
            ui,
            audio,
            chosen,
        )
    }
}

/// The slot chosen last, kept with the preferences.
fn stored_slot(application: &Application) -> i16 {
    application.help.settings["save_slot"]
        .as_i64()
        .and_then(|slot| i16::try_from(slot).ok())
        .unwrap_or(0)
}

/// Asks the player, with the Windows Open or Save dialog, for a file starting at
/// `initial`; `None` if the player cancels.
#[cfg(windows)]
#[allow(dead_code)]
pub fn choose(saving: bool, initial: &Path, title: &str) -> std::io::Result<Option<PathBuf>> {
    use std::{
        ffi::c_void,
        os::windows::ffi::{OsStrExt, OsStringExt},
    };
    // OPENFILENAMEW from the Windows SDK commdlg.h; no additional runtime dependency.
    /// The Windows OPENFILENAMEW options for the file dialog.
    #[repr(C)]
    struct OpenFileName {
        size: u32,
        owner: *mut c_void,
        instance: *mut c_void,
        filter: *const u16,
        custom_filter: *mut u16,
        custom_filter_size: u32,
        filter_index: u32,
        file: *mut u16,
        file_size: u32,
        file_title: *mut u16,
        file_title_size: u32,
        initial_directory: *const u16,
        title: *const u16,
        flags: u32,
        file_offset: u16,
        extension_offset: u16,
        default_extension: *const u16,
        data: isize,
        hook: *mut c_void,
        template: *const u16,
        reserved: *mut c_void,
        reserved_flags: u32,
        flags_ex: u32,
    }
    #[link(name = "comdlg32")]
    unsafe extern "system" {
        /// Shows the Windows Open dialog; nonzero when a file was chosen.
        fn GetOpenFileNameW(options: *mut OpenFileName) -> i32;
        /// Shows the Windows Save dialog; nonzero when a file was chosen.
        fn GetSaveFileNameW(options: *mut OpenFileName) -> i32;
        /// The reason a Windows file dialog failed.
        fn CommDlgExtendedError() -> u32;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        /// The window that owns the file dialog.
        fn GetActiveWindow() -> *mut c_void;
    }
    let directory = initial.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(directory)?;
    let directory = directory
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect::<Vec<_>>();
    let pattern = if saving { "*.json" } else { "*.json;Data I1" };
    let filter = format!("{title} ({pattern})\0{pattern}\0\0")
        .encode_utf16()
        .collect::<Vec<_>>();
    let title = title.encode_utf16().chain([0]).collect::<Vec<_>>();
    let extension = "json\0".encode_utf16().collect::<Vec<_>>();
    let mut file = vec![0_u16; 32768];
    let name = initial
        .file_name()
        .unwrap_or_default()
        .encode_wide()
        .collect::<Vec<_>>();
    if name.len() >= file.len() {
        return Err(std::io::Error::other(
            "Save filename exceeds the dialog limit.",
        ));
    }
    file[..name.len()].copy_from_slice(&name);
    let mut options: OpenFileName = unsafe { std::mem::zeroed() };
    options.size = std::mem::size_of::<OpenFileName>() as _;
    options.owner = unsafe { GetActiveWindow() };
    options.filter = filter.as_ptr();
    options.filter_index = 1;
    options.file = file.as_mut_ptr();
    options.file_size = file.len() as _;
    options.initial_directory = directory.as_ptr();
    options.title = title.as_ptr();
    options.default_extension = if saving {
        extension.as_ptr()
    } else {
        std::ptr::null()
    };
    // Explorer, sizing, unchanged working directory, existing directory, hidden readonly control.
    options.flags =
        0x0008_0000 | 0x0080_0000 | 0x8 | 0x800 | 0x4 | if saving { 0x2 } else { 0x1000 };
    let accepted = unsafe {
        if saving {
            GetSaveFileNameW(&mut options)
        } else {
            GetOpenFileNameW(&mut options)
        }
    };
    if accepted == 0 {
        let error = unsafe { CommDlgExtendedError() };
        return if error == 0 {
            Ok(None)
        } else {
            Err(std::io::Error::other(format!(
                "Windows file dialog failed: {error:#x}"
            )))
        };
    }
    let end = file.iter().position(|c| *c == 0).unwrap_or(file.len());
    Ok(Some(std::ffi::OsString::from_wide(&file[..end]).into()))
}

/// Asks the player, with the system file chooser, for a file starting at
/// `initial`; `None` if the player cancels.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[allow(dead_code)]
pub fn choose(saving: bool, initial: &Path, title: &str) -> std::io::Result<Option<PathBuf>> {
    let directory = initial.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(directory)?;
    let initial = directory
        .canonicalize()?
        .join(initial.file_name().unwrap_or_default());
    platform_choose(saving, &initial, title)
}

/// Shows the macOS file chooser through a script.
#[cfg(target_os = "macos")]
fn platform_choose(saving: bool, initial: &Path, title: &str) -> std::io::Result<Option<PathBuf>> {
    // Arguments remain separate from the script, including filenames containing quotes.
    /// The script that shows the macOS Open or Save chooser.
    const SCRIPT: &str = r#"function run(args) {
        var app = Application.currentApplication();
        app.includeStandardAdditions = true;
        try {
            var options = {withPrompt: args[3], defaultLocation: Path(args[1])};
            var file;
            if (args[0] === 'save') {
                options.defaultName = args[2];
                file = app.chooseFileName(options);
            } else {
                file = app.chooseFile(options);
            }
            return JSON.stringify(file.toString());
        } catch (error) {
            if (error.errorNumber === -128) return 'null';
            throw error;
        }
    }"#;
    let output = std::process::Command::new("/usr/bin/osascript")
        .args(["-l", "JavaScript", "-e", SCRIPT, "--"])
        .arg(if saving { "save" } else { "open" })
        .arg(initial.parent().unwrap())
        .arg(initial.file_name().unwrap_or_default())
        .arg(title)
        .output()?;
    if !output.status.success() {
        return Err(std::io::Error::other(format!(
            "macOS file dialog failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    serde_json::from_slice::<Option<String>>(&output.stdout)
        .map(|path| path.map(PathBuf::from))
        .map_err(std::io::Error::other)
}

/// Shows the zenity file chooser.
#[cfg(target_os = "linux")]
fn platform_choose(saving: bool, initial: &Path, title: &str) -> std::io::Result<Option<PathBuf>> {
    let mut zenity = std::process::Command::new("zenity");
    zenity
        .args(["--file-selection", "--title", title, "--filename"])
        .arg(initial);
    if saving {
        zenity.args(["--save", "--confirm-overwrite"]);
    }
    let output = match zenity.output() {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let mut kdialog = std::process::Command::new("kdialog");
            kdialog
                .arg(if saving {
                    "--getsavefilename"
                } else {
                    "--getopenfilename"
                })
                .arg(initial)
                .args(["--title", title]);
            kdialog.output().map_err(|error| {
                if error.kind() == std::io::ErrorKind::NotFound {
                    std::io::Error::other("Save/Open requires zenity or kdialog. Install one with your system package manager, or use --save-path.")
                } else { error }
            })?
        }
        result => result?,
    };
    linux_selection(output.status.code(), &output.stdout, &output.stderr)
}

/// The chosen file from zenity's result: none if the player cancelled, an error
/// if the chooser failed.
#[cfg(any(target_os = "linux", test))]
fn linux_selection(
    code: Option<i32>,
    stdout: &[u8],
    stderr: &[u8],
) -> std::io::Result<Option<PathBuf>> {
    match code {
        Some(1) => Ok(None),
        Some(0) => {
            let bytes = stdout.strip_suffix(b"\n").unwrap_or(stdout);
            if bytes.is_empty() {
                return Err(std::io::Error::other(
                    "File dialog returned an empty filename.",
                ));
            }
            #[cfg(unix)]
            let path = {
                use std::os::unix::ffi::OsStringExt;
                PathBuf::from(std::ffi::OsString::from_vec(bytes.to_vec()))
            };
            #[cfg(not(unix))]
            let path =
                PathBuf::from(String::from_utf8(bytes.to_vec()).map_err(std::io::Error::other)?);
            if !path.is_absolute() {
                return Err(std::io::Error::other(
                    "File dialog returned a relative filename.",
                ));
            }
            Ok(Some(path))
        }
        _ => Err(std::io::Error::other(format!(
            "File dialog failed: {}",
            String::from_utf8_lossy(stderr).trim()
        ))),
    }
}

/// Reports that file dialogs are unavailable on this platform.
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
#[allow(dead_code)]
pub fn choose(_saving: bool, _initial: &Path, _title: &str) -> std::io::Result<Option<PathBuf>> {
    Err(std::io::Error::other(
        "Native file dialogs are unavailable on this platform; use --save-path.",
    ))
}

#[cfg(test)]
#[path = "../tests/unit/file_dialog.rs"]
mod tests;
