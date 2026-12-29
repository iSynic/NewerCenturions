use crate::{
    assets::Assets,
    presentation::{Action, UiState},
};
use centurions_core::{Event, feedback::GameFeedback};
use macroquad::prelude::*;
use std::{cell::Cell, path::PathBuf};

/// The messages waiting to be shown, the one that stays on screen, and how long the current one
/// lasts.
#[derive(Default)]
pub struct Feedback {
    pub queue: std::collections::VecDeque<GameFeedback>,
    pub persistent: Option<GameFeedback>,
    pub started: Option<f64>,
    pub until: f64,
    /// Whether a flash with a negative wait has left its box up. The next such flash takes the
    /// box down instead of showing its own text, and a flash that waits shows no box of its own
    /// while it is set.
    pub box_up: bool,
    /// A save or load waiting for its flash box to show before it runs.
    pub pending_file: Option<PendingFile>,
    /// The encounter menu on show and when it was first drawn, for its opening delay.
    pub menu_opened: Cell<Option<MenuOpening>>,
}

impl Feedback {
    /// Whether a queued message waits for a click or for its time to pass; a sound alone or a
    /// tutorial request does not. A save or load waiting to run holds the game too.
    pub fn waiting(&self) -> bool {
        self.pending_file.is_some()
            || self.queue.iter().any(|feedback| {
                !matches!(
                    feedback,
                    GameFeedback::Sound { .. }
                        | GameFeedback::Silent
                        | GameFeedback::Tutorial { .. }
                )
            })
    }
}

/// A save or load whose file is chosen: it runs once its flash box has been shown and its hold
/// has passed.
pub struct PendingFile {
    pub action: Action,
    pub path: PathBuf,
    /// Whether the flash box went up for it, so that it comes down afterwards.
    pub box_raised: bool,
    hold: f64,
    ready_at: Option<f64>,
}

/// The encounter menu on show (by its scenario id), when it was first drawn and when it was last
/// drawn.
#[derive(Clone, Copy)]
pub struct MenuOpening {
    pub id: i16,
    pub opened: f64,
    pub drawn: f64,
}

/// "Saving Game ~ Please Wait.", put up while a game is saved.
const SAVING: u32 = 0x4017fc;
/// The empty text that takes the saving box down.
const SAVED: u32 = 0x401799;
/// "Reverting to a previously saved game, please wait.", put up before a game in play is
/// replaced by a saved one.
const REVERTING: u32 = 0x403246;
/// The empty text that takes the reverting box down.
const REVERTED: u32 = 0x403224;
/// How long the reverting box shows before the saved game is read: 60 ticks.
const REVERTING_HOLD: f64 = 1.;

/// Whether `feedback` is shown in the flash box.
fn is_flash(feedback: &GameFeedback) -> bool {
    matches!(
        feedback,
        GameFeedback::Flash { .. }
            | GameFeedback::ResourceFlash { .. }
            | GameFeedback::TextFlash { .. }
            | GameFeedback::EquipmentLevel { .. }
    )
}

/// The flash at (`x`, `y`) with a negative wait and no sound, which puts the box up with the
/// text at `address` or takes it down.
fn box_flash(address: u32, x: i16, y: i16) -> GameFeedback {
    GameFeedback::Flash {
        address,
        x,
        y,
        wait: -1,
        sound: 0,
    }
}

/// The flash that takes the box of a save or load down once it has run: the saving box at
/// (25, 150), and the reverting box of an in-play load at (10, 10).
///
/// Original: load, save
pub fn file_box_down(saving: bool) -> GameFeedback {
    if saving {
        box_flash(SAVED, 25, 150)
    } else {
        box_flash(REVERTED, 10, 10)
    }
}

impl UiState {
    /// Keeps the capture targeting prompt up while a warrior chooses a monster to
    /// capture, without repeating its entry sound or help.
    pub fn prepare_capture_prompt(&mut self, state: &centurions_core::Session) {
        let capturing = state
            .combat
            .as_ref()
            .is_some_and(|c| c.capture_actor.is_some());
        let own_prompt = matches!(
            self.feedback.persistent,
            Some(GameFeedback::Flash {
                address: 0x4024de,
                ..
            })
        );
        if capturing && self.feedback.persistent.is_none() {
            // Restored targeting redraws its prompt without repeating entry sound or help.
            self.feedback.persistent = Some(GameFeedback::Flash {
                address: 0x4024de,
                x: 30,
                y: 300,
                wait: -1,
                sound: 0,
            });
            self.feedback.box_up = true;
        } else if !capturing && own_prompt {
            self.feedback.persistent = None;
            self.feedback.box_up = false;
        }
    }

    /// Answers a flash with a negative wait: with no box up it puts `flash` up and leaves it
    /// there; with a box up it takes that box down and shows nothing of its own.
    ///
    /// Original: flashmessage
    pub fn toggle_flash_box(&mut self, flash: GameFeedback) {
        if self.feedback.box_up {
            self.feedback.box_up = false;
            self.feedback.persistent = None;
        } else {
            self.feedback.box_up = true;
            self.feedback.persistent = Some(flash);
        }
    }

    /// Holds a save or load of `path` until its flash box has shown: a save puts up "Saving
    /// Game ~ Please Wait." and runs on the frame after it, and a load over a game in play puts
    /// up the reverting box and runs 60 ticks after it. A load with no game in play puts no box
    /// up.
    ///
    /// Original: load, save
    pub fn hold_file(&mut self, action: Action, path: PathBuf, in_play: bool) {
        let saving = !matches!(action, Action::Load);
        let (box_raised, hold) = if saving {
            self.feedback.queue.push_back(box_flash(SAVING, 25, 150));
            (true, 0.)
        } else if in_play {
            self.feedback.queue.push_back(box_flash(REVERTING, 25, 150));
            (true, REVERTING_HOLD)
        } else {
            (false, 0.)
        };
        self.feedback.pending_file = Some(PendingFile {
            action,
            path,
            box_raised,
            hold,
            ready_at: None,
        });
    }

    /// The save or load held for its flash box, once the box has been shown on an earlier frame
    /// and its hold has passed.
    pub fn take_due_file(&mut self, now: f64) -> Option<PendingFile> {
        if !self.feedback.queue.is_empty() {
            return None;
        }
        let pending = self.feedback.pending_file.as_mut()?;
        match pending.ready_at {
            None => {
                pending.ready_at = Some(now + pending.hold);
                None
            }
            Some(ready_at) if now > ready_at => self.feedback.pending_file.take(),
            Some(_) => None,
        }
    }

    /// Notes that the encounter menu `id` is drawn at `now` and returns whether its choices are
    /// taken yet: the menu ignores every click for 15 ticks after it opens.
    ///
    /// Original: encounter
    pub fn menu_ready(&self, id: i16, now: f64) -> bool {
        let opening = match self.feedback.menu_opened.get() {
            Some(opening) if opening.id == id && now - opening.drawn < MENU_GAP => MenuOpening {
                drawn: now,
                ..opening
            },
            _ => MenuOpening {
                id,
                opened: now,
                drawn: now,
            },
        };
        self.feedback.menu_opened.set(Some(opening));
        now - opening.opened >= MENU_DELAY
    }

    /// Reconstruct a saved script's owned modal; other queued feedback keeps its order.
    pub fn prepare_script_pause(&mut self, state: &centurions_core::Session) -> bool {
        if !state.exploration.as_ref().is_some_and(|p| {
            matches!(
                p.presentation,
                Some(centurions_core::Presentation::ScriptPause)
            )
        }) {
            return false;
        }
        let pause = centurions_core::feedback::script_pause();
        if self.feedback.queue.is_empty() {
            self.feedback.queue.push_back(pause.clone());
            self.feedback.started = None;
        }
        self.feedback.queue.front() == Some(&pause)
    }

    /// Starts the message at the head of the queue and returns the sound that goes
    /// with it, if any.
    pub fn feedback_sound(&mut self, now: f64) -> Option<Event> {
        let feedback = self.feedback.queue.front()?;
        if self.feedback.started.is_some() {
            return None;
        }
        self.feedback.started = Some(now);
        let resource_id = match feedback {
            GameFeedback::Flash { sound, .. }
            | GameFeedback::ResourceFlash { sound, .. }
            | GameFeedback::TextFlash { sound, .. } => *sound,
            GameFeedback::Combat { .. } => -143,
            GameFeedback::CombatResult { code, audible, .. } => {
                centurions_core::feedback::combat_result(*code)
                    .filter(|_| *audible)
                    .map_or(0, |(_, sound)| sound)
            }
            GameFeedback::Sound { resource_id } => *resource_id,
            GameFeedback::Warning { .. } | GameFeedback::EquipmentLevel { .. } => 6000,
            GameFeedback::Silent
            | GameFeedback::CombatResourceResult { .. }
            | GameFeedback::Tutorial { .. }
            | GameFeedback::DialogText { .. }
            | GameFeedback::OutdoorBodyStatus { .. } => 0,
        };
        (resource_id != 0).then_some(Event::Sound { resource_id })
    }

    /// Answers a click or key on the message showing: an error clears, and a message
    /// waiting to be dismissed moves on to the next. Returns whether the input was
    /// taken.
    pub fn feedback_input(&mut self, now: f64, pressed: bool) -> bool {
        if self.technical_error.is_some() {
            if pressed {
                self.technical_error = None;
            }
            return true;
        }
        let Some(feedback) = self.feedback.queue.front() else {
            return self.feedback.pending_file.is_some();
        };
        if matches!(feedback, GameFeedback::Flash { wait, .. } | GameFeedback::ResourceFlash { wait, .. } | GameFeedback::TextFlash { wait, .. } if *wait < 0)
        {
            if matches!(feedback, GameFeedback::Flash { sound, .. } | GameFeedback::ResourceFlash { sound, .. } | GameFeedback::TextFlash { sound, .. } if *sound < 0)
                && now < self.feedback.until
            {
                return true;
            }
            if let Some(flash) = self.feedback.queue.pop_front() {
                self.toggle_flash_box(flash);
            }
            self.feedback.started = None;
            return !self.feedback.queue.is_empty() || self.feedback.pending_file.is_some();
        }
        if let GameFeedback::Tutorial { first, last } = feedback {
            self.help_request = Some((*first, *last));
            self.feedback.queue.pop_front();
            self.feedback.started = None;
            return true;
        }
        if matches!(feedback, GameFeedback::Combat { .. }) {
            if now < self.feedback.until {
                return true;
            }
            if let Some(GameFeedback::Combat { kind }) = self.feedback.queue.pop_front() {
                use centurions_core::feedback::CombatRefusal::*;
                let page = match kind {
                    NeedTarget => 90,
                    OutOfRange => 86,
                    Blocked => 91,
                    InvalidTarget => 88,
                    TooManyTargets => 87,
                    NotEnoughAmmo => 89,
                };
                self.help_request = Some((page, page));
            }
            self.feedback.started = None;
            return false;
        }
        let started = self.feedback.started.unwrap_or(now);
        let done = match feedback {
            GameFeedback::CombatResult { .. } | GameFeedback::CombatResourceResult { .. } => {
                now - started >= 20. / 60.
            }
            GameFeedback::OutdoorBodyStatus { wait, .. } => now - started > f64::from(*wait) / 60.,
            GameFeedback::DialogText { wait, .. } => now - started >= f64::from(*wait) / 60.,
            GameFeedback::Flash { wait, .. }
            | GameFeedback::ResourceFlash { wait, .. }
            | GameFeedback::TextFlash { wait, .. }
                if *wait > 0 =>
            {
                now - started >= f64::from(*wait) / 60.
            }
            GameFeedback::Flash { .. }
            | GameFeedback::ResourceFlash { .. }
            | GameFeedback::TextFlash { .. }
            | GameFeedback::EquipmentLevel { .. } => pressed && now - started >= 15. / 60.,
            GameFeedback::Sound { .. } => now >= self.feedback.until,
            GameFeedback::Silent => true,
            GameFeedback::Tutorial { .. } => unreachable!(),
            GameFeedback::Warning { .. } => pressed && now - started >= 10. / 60.,
            GameFeedback::Combat { .. } => unreachable!(),
        };
        if done {
            // A flash that waits closes the box that is up, whichever text it holds.
            if self
                .feedback
                .queue
                .pop_front()
                .as_ref()
                .is_some_and(is_flash)
            {
                self.feedback.persistent = None;
            }
            self.feedback.started = None;
        }
        true
    }

    /// Draws the technical error, or else the message at the head of the queue (or
    /// the one that stays up); a warning steps left while the items screen is open. A flash
    /// that comes while a box is up shows that box, not its own.
    ///
    /// Original: warn, flashmessage
    pub fn draw_feedback(&self, assets: &Assets, in_items: bool) {
        if let Some(error) = &self.technical_error {
            draw_rectangle(40., 180., 720., 240., Color::from_rgba(25, 25, 25, 255));
            draw_rectangle_lines(40., 180., 720., 240., 2., RED);
            assets.wrapped(error, Rect::new(56., 200., 686., 196.), 14, 18.);
            return;
        }
        let Some(feedback) = self
            .feedback
            .queue
            .front()
            .filter(|f| !matches!(f, GameFeedback::Sound { .. } | GameFeedback::Silent))
            .filter(|f| !(self.feedback.box_up && is_flash(f)))
            .or(self.feedback.persistent.as_ref())
        else {
            return;
        };
        draw_message(assets, in_items, feedback);
    }
}

/// Draws one message in its box: the flash, warning or combat notice it is, with its picture and
/// border. A warning sits 31 pixels right of the game window and 41 below it, 18 pixels further
/// left while the items screen is open.
///
/// Original: warn
pub fn draw_message(assets: &Assets, in_items: bool, feedback: &GameFeedback) {
    let (text, window) = match feedback {
        GameFeedback::OutdoorBodyStatus { permanent, .. } => {
            let address = if *permanent { 0x403294 } else { 0x403286 };
            if let Ok(text) = assets.game_text.text(address, true) {
                assets.text(&text, 400., 30., 12, BLACK);
            }
            return;
        }
        GameFeedback::DialogText {
            dialog,
            item,
            address,
            ..
        } => {
            if let Ok(text) = assets.game_text.text(*address, true) {
                assets.dialog_text(&text, assets.dialog_rect(*dialog, usize::from(*item)));
            }
            return;
        }
        GameFeedback::ResourceFlash {
            resource_id,
            index,
            x,
            y,
            ..
        } => (
            assets
                .reference_strings
                .get(resource_id)
                // GetIndString leaves index 0 and indexes past the list empty.
                .map(|list| {
                    index
                        .checked_sub(1)
                        .and_then(|index| list.get(index))
                        .cloned()
                        .unwrap_or_default()
                })
                .ok_or_else(|| {
                    centurions_content::ContentError::Invalid(
                        "original flash resource missing".into(),
                    )
                }),
            MessageWindow::Flash(flash_origin(*x, *y)),
        ),
        GameFeedback::Flash { address, x, y, .. } => (
            assets.game_text.text(*address, false),
            MessageWindow::Flash(flash_origin(*x, *y)),
        ),
        GameFeedback::TextFlash { text, x, y, .. } => {
            (Ok(text.clone()), MessageWindow::Flash(flash_origin(*x, *y)))
        }
        GameFeedback::EquipmentLevel { level } => (
            assets
                .game_text
                .text(crate::game_strings::MINIMUM_SKILL_LEVEL, false)
                .map(|prefix| format!("{prefix}{level}")),
            MessageWindow::Flash(flash_origin(50, 50)),
        ),
        GameFeedback::Combat { kind } => (
            assets.game_text.text(kind.address(), true),
            MessageWindow::CombatLine {
                y: COMBAT_REFUSAL_BASELINE,
                size: 18,
                color: QUICKDRAW_YELLOW,
            },
        ),
        GameFeedback::CombatResourceResult { resource_id, index } => (
            assets
                .reference_strings
                .get(resource_id)
                // GetIndString leaves index 0 and indexes past the list empty.
                .map(|list| {
                    index
                        .checked_sub(1)
                        .and_then(|index| list.get(index))
                        .cloned()
                        .unwrap_or_default()
                })
                .ok_or_else(|| {
                    centurions_content::ContentError::Invalid(
                        "original combat result resource missing".into(),
                    )
                }),
            MessageWindow::CombatLine {
                y: COMBAT_RESULT_BASELINE,
                size: 20,
                color: QUICKDRAW_RED,
            },
        ),
        GameFeedback::CombatResult { code, amount, .. } => {
            // showresults prints string(abs(damage)) in red, then the plural
            // label above one or the singular for one in yellowColor; -1
            // draws the miss label.
            let hit = match code {
                0 => Some(if *amount > 1 { 0x400ec2 } else { 0x400eb4 }),
                -1 => Some(0x400c4c),
                _ => None,
            };
            let Some((address, _)) = hit
                .map(|address| (address, 0))
                .or_else(|| centurions_core::feedback::combat_result(*code))
            else {
                return;
            };
            let Ok(label) = assets.game_text.text(address, true) else {
                return;
            };
            // showresults prints in bold at size 20 over PICT 156 in the combat message
            // rectangle: the amount in red, the amount codes' label after it in yellow, any
            // other label in red.
            assets.panel(156, COMBAT_MESSAGE);
            let (x, y) = (COMBAT_TEXT_LEFT, COMBAT_RESULT_BASELINE);
            if matches!(code, -23..=-19 | -16 | -15 | 0) {
                let amount = amount.wrapping_abs().to_string();
                assets.bold_text(&amount, x, y, 20, QUICKDRAW_RED);
                let width = assets.bold_width(&amount, 20);
                assets.bold_text(&label, x + width, y, 20, QUICKDRAW_YELLOW);
            } else {
                assets.bold_text(&label, x, y, 20, QUICKDRAW_RED);
            }
            return;
        }
        GameFeedback::Warning { index } => (
            assets
                .warnings
                .get(index.saturating_sub(1) as usize)
                .cloned()
                .ok_or_else(|| {
                    centurions_content::ContentError::Invalid("warning text missing".into())
                }),
            MessageWindow::Warning(warning_origin(in_items)),
        ),
        GameFeedback::Sound { .. } | GameFeedback::Silent | GameFeedback::Tutorial { .. } => {
            return;
        }
    };
    let text = text.unwrap_or_default();
    match window {
        MessageWindow::Warning(origin) => {
            assets.draw_dialog_with_parameters(WARNING_DIALOG, origin, &[&text]);
            plain_box_frame(assets.dialog_rect_at(WARNING_DIALOG, 2, origin));
        }
        MessageWindow::Flash(origin) => {
            // ParamText gives the flash its text as the second parameter.
            assets.draw_dialog_with_parameters(FLASH_DIALOG, origin, &["", &text]);
            plain_box_frame(assets.dialog_rect_at(FLASH_DIALOG, 1, origin));
        }
        MessageWindow::CombatLine { y, size, color } => {
            assets.panel(156, COMBAT_MESSAGE);
            assets.bold_text(&text, COMBAT_TEXT_LEFT, y, size, color);
        }
    }
}

/// Where a message is shown: the warning dialog or the flash dialog with its top left at the
/// point given, or one bold line over the combat message picture with its baseline at `y`.
enum MessageWindow {
    Warning(Vec2),
    Flash(Vec2),
    CombatLine { y: f32, size: u16, color: Color },
}

/// How long the encounter menu ignores clicks after it opens: 15 ticks.
const MENU_DELAY: f64 = 15. / 60.;
/// A gap in the encounter menu's drawing long enough to mean it closed and opened again.
const MENU_GAP: f64 = 0.1;
/// The warning dialog.
const WARNING_DIALOG: i16 = 140;
/// The flash dialog.
const FLASH_DIALOG: i16 = 156;
/// How far the warning dialog sits from the game window's top left.
const WARNING_OFFSET: Vec2 = Vec2::new(31., 41.);
/// How far the warning dialog steps left while the items screen is open.
const ITEMS_WARNING_STEP: f32 = 18.;
/// The combat message rectangle that PICT 156 fills.
const COMBAT_MESSAGE: Rect = Rect::new(568., 538., 232., 50.);
/// Where combat refusals and results start their line.
const COMBAT_TEXT_LEFT: f32 = 580.;
/// The baseline of a combat refusal.
const COMBAT_REFUSAL_BASELINE: f32 = 568.;
/// The baseline of a combat result.
const COMBAT_RESULT_BASELINE: f32 = 571.;
/// QuickDraw's redColor.
const QUICKDRAW_RED: Color = Color::new(221. / 255., 8. / 255., 6. / 255., 1.);
/// QuickDraw's yellowColor.
const QUICKDRAW_YELLOW: Color = Color::new(252. / 255., 243. / 255., 5. / 255., 1.);

/// The warning dialog's top left: off the game window under the menu bar, stepped left while the
/// items screen is open.
///
/// Original: warn
fn warning_origin(in_items: bool) -> Vec2 {
    let step = if in_items { ITEMS_WARNING_STEP } else { 0. };
    vec2(0., 20.) + WARNING_OFFSET - vec2(step, 0.)
}

/// The flash dialog's top left for a flash at `(x, y)` of the game window, under the menu bar.
fn flash_origin(x: i16, y: i16) -> Vec2 {
    vec2(f32::from(x), f32::from(y) + 20.)
}

/// Draws the one-pixel frame of a plain dialog box round `window`, in the yellow frame colour
/// of the warning and flash dialogs.
fn plain_box_frame(window: Rect) {
    draw_rectangle_lines(
        window.x - 1.,
        window.y - 1.,
        window.w + 2.,
        window.h + 2.,
        1.,
        YELLOW,
    );
}
