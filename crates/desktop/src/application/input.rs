//! Routes each frame's input to the open dialog, the menu bar or the screen.
use super::{Application, ApplicationAction, Screen, command_modifier};
use crate::{
    assets::Assets,
    presentation::{Action, Control, HitOrder, clicked, topmost},
};
use centurions_core::Session;
use macroquad::prelude::*;

/// `Some` when a modal handler consumed the frame, carrying its action if any.
type Handled = Option<Option<Action>>;

/// A left click on the topmost enabled control, as most modal dialogs accept it.
fn enabled_click(controls: &[Control], pointer: Option<Vec2>) -> Option<Action> {
    if is_mouse_button_pressed(MouseButton::Left)
        && let Some(p) = pointer
    {
        return clicked(controls, p, HitOrder::Topmost, |c| c.enabled);
    }
    None
}

/// The key that answers a question3 caption: its first character, folded to lower case.
///
/// Original: question3
fn caption_key(assets: &Assets, address: u32) -> Option<char> {
    assets
        .game_text
        .text(address, true)
        .ok()?
        .chars()
        .next()
        .map(|character| character.to_ascii_lowercase())
}

impl Application {
    /// Routes this frame's input through the modal handlers in priority order,
    /// then the menu bar.
    pub fn input(
        &mut self,
        state: &Session,
        assets: &Assets,
        controls: &[Control],
        pointer: Option<Vec2>,
    ) -> Option<Action> {
        if let Some(action) = self.about_input(controls, pointer) {
            return action;
        }
        if let Some(action) = self.exchange_input(state, assets, controls, pointer) {
            return action;
        }
        if let Some(action) = self.note_input() {
            return action;
        }
        if let Some(action) = self.creature_input(controls, pointer) {
            return action;
        }
        self.scroll_menu(state, assets);
        if let Some(action) = self.preferences_input(controls, pointer) {
            return action;
        }
        if let Some(action) = self.squad_input() {
            return action;
        }
        if let Some(action) = self.help_input(controls, pointer) {
            return action;
        }
        if let Some(action) = self.creation_input(assets, controls, pointer) {
            return action;
        }
        if let Some(action) = self.appearance_input(controls, pointer) {
            return action;
        }
        if let Some(action) = self.order_input(controls, pointer) {
            return action;
        }
        if let Some(action) = self.information_input(controls, pointer) {
            return action;
        }
        if let Some(action) = self.editor_input(controls, pointer) {
            return action;
        }
        if let Some(action) = self.question_input(assets, controls, pointer) {
            return action;
        }
        if let Some(action) = self.logo_input() {
            return action;
        }
        if let Some(action) = self.intro_input(pointer) {
            return action;
        }
        self.menu_bar_input(state, assets, controls, pointer)
    }

    /// The About box closes only on a click on its button; Return is swallowed and no other key
    /// closes it.
    ///
    /// Original: aboutNC
    fn about_input(&self, controls: &[Control], pointer: Option<Vec2>) -> Handled {
        if !self.about {
            return None;
        }
        Some(
            pointer
                .and_then(|point| clicked(controls, point, HitOrder::First, |c| c.enabled))
                .filter(|_| is_mouse_button_pressed(MouseButton::Left)),
        )
    }

    /// The occupied-cell question: Escape leaves the occupant alone, and each caption's first
    /// letter in lower case answers as a click on it does. With swapping offered the left caption
    /// swaps places and the right one attacks; otherwise the left one attacks and the right one
    /// leaves the occupant alone. The right caption's letter is tested first. A click answers.
    ///
    /// Original: question3, combatchoice
    fn exchange_input(
        &self,
        state: &Session,
        assets: &Assets,
        controls: &[Control],
        pointer: Option<Vec2>,
    ) -> Handled {
        let swap = match &state.out_of_combat_walk_choice {
            Some(choice) => choice.exchange,
            None => {
                self.questions.exchange_offer.as_ref()?;
                self.questions.exchange_swap
            }
        };
        let answer = |choice| {
            Some(Some(Action::Application(
                ApplicationAction::ExchangeChoice(choice),
            )))
        };
        if is_key_pressed(KeyCode::Escape) {
            return answer(None);
        }
        let (left, right) = if swap {
            (
                (crate::game_strings::SWAP_POSITIONS, Some(true)),
                (crate::game_strings::ATTACK_FRIEND, Some(false)),
            )
        } else {
            (
                (crate::game_strings::ATTACK_YOUR_FRIEND, Some(false)),
                (crate::game_strings::DO_NOT_ATTACK, None),
            )
        };
        for (caption, choice) in [right, left] {
            if caption_key(assets, caption).is_some_and(crate::input::typed_letter) {
                return answer(choice);
            }
        }
        Some(enabled_click(controls, pointer))
    }

    /// A viewed note closes on Escape, Return or a click.
    fn note_input(&mut self) -> Handled {
        self.notes.open.as_ref()?;
        if is_key_pressed(KeyCode::Escape)
            || is_key_pressed(KeyCode::Enter)
            || is_mouse_button_pressed(MouseButton::Left)
        {
            return Some(Some(Action::Application(ApplicationAction::CloseNote)));
        }
        Some(None)
    }

    /// The creature page: Escape and Return close it, the arrow keys step between
    /// creatures, and a click goes to its buttons.
    fn creature_input(&self, controls: &[Control], pointer: Option<Vec2>) -> Handled {
        self.creature.as_ref()?;
        if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::Enter) {
            return Some(Some(Action::Application(ApplicationAction::CreatureItem(
                4,
            ))));
        }
        if is_key_pressed(KeyCode::Left) || is_key_pressed(KeyCode::Right) {
            return Some(Some(Action::Application(ApplicationAction::CreatureItem(
                if is_key_pressed(KeyCode::Left) { 2 } else { 3 },
            ))));
        }
        Some(enabled_click(controls, pointer))
    }

    /// Scrolls an open menu by wheel or page keys; a closed menu resets its scroll.
    fn scroll_menu(&mut self, state: &Session, assets: &Assets) {
        if let Some(menu) = self.menu_bar.menu {
            let count = self.menu_items(menu, state, assets).items.len();
            let wheel = mouse_wheel().1;
            if wheel > 0. || is_key_pressed(KeyCode::PageUp) {
                self.menu_bar.scroll =
                    self.menu_bar
                        .scroll
                        .saturating_sub(if wheel > 0. { 3 } else { 20 });
            } else if wheel < 0. || is_key_pressed(KeyCode::PageDown) {
                self.menu_bar.scroll = (self.menu_bar.scroll + if wheel < 0. { 3 } else { 20 })
                    .min(count.saturating_sub(20));
            }
        } else {
            self.menu_bar.scroll = 0;
        }
    }

    /// The preferences dialog has no cancel: Return accepts, and clicks go to its choices.
    ///
    /// Original: preference
    fn preferences_input(&self, controls: &[Control], pointer: Option<Vec2>) -> Handled {
        self.preferences_dialog.as_ref()?;
        if is_key_pressed(KeyCode::Enter) {
            return Some(Some(Action::Application(
                ApplicationAction::PreferenceItem(2),
            )));
        }
        Some(enabled_click(controls, pointer))
    }

    /// The squad screen's roster wheel, which waits while the Erase Warrior question or the
    /// restrictions dialog is open; the squad dialog has no cancel. Any key closes the restrictions
    /// dialog, as Return presses its default item and any other key goes to an edit text item,
    /// either of which ends the dialog. Anything else falls through.
    ///
    /// Original: partyselect, viewrestrictions
    fn squad_input(&self) -> Handled {
        if self.screen == Screen::Squad
            && self.selection.restrictions
            && get_keys_pressed()
                .iter()
                .any(|key| !crate::input::is_modifier(*key))
        {
            return Some(Some(Action::Application(
                ApplicationAction::CloseRestrictions,
            )));
        }
        if self.screen == Screen::Squad
            && self.help.page.is_none()
            && !self.selection.restrictions
            && !self.selection.erase_question
            && self.selection.remove_question.is_none()
        {
            let wheel = mouse_wheel().1;
            if wheel != 0. {
                return Some(Some(Action::Application(ApplicationAction::RosterScroll(
                    wheel < 0.,
                ))));
            }
        }
        None
    }

    /// The popup help answers only clicks on its buttons: its dialog has no text to edit, so a key
    /// selects nothing in it.
    ///
    /// Original: firstt
    fn help_input(&self, controls: &[Control], pointer: Option<Vec2>) -> Handled {
        self.help.page.as_ref()?;
        if is_mouse_button_pressed(MouseButton::Left)
            && let Some(p) = pointer
        {
            return Some(clicked(controls, p, HitOrder::Topmost, |control| {
                matches!(
                    control.action,
                    Action::Application(ApplicationAction::Help(_))
                )
            }));
        }
        Some(None)
    }

    /// The new warrior screens: typing fills in the name, Return presses the stage's Done, and
    /// clicks answer the current stage; the dialogs have no cancel key. A name is a Pascal string of at most 255
    /// characters; the name dialog measures it in its 15-point text.
    fn creation_input(
        &mut self,
        assets: &Assets,
        controls: &[Control],
        pointer: Option<Vec2>,
    ) -> Handled {
        let editing = self.characters.editor.is_some();
        let creation = self.characters.creation.as_mut()?;
        if creation.question().is_some() {
            while get_char_pressed().is_some() {}
            return None;
        }
        if editing {
            return None;
        }
        if creation.stage == crate::creation::Stage::Name {
            while let Some(character) = get_char_pressed() {
                if !character.is_control() && creation.request.name.chars().count() < 255 {
                    creation.request.name.push(character);
                }
            }
            if is_key_pressed(KeyCode::Backspace) {
                creation.request.name.pop();
            }
            creation.name_width = assets.text_width(&creation.request.name, 15);
        }
        if is_key_pressed(KeyCode::Enter) {
            let item = match creation.stage {
                crate::creation::Stage::Race | crate::creation::Stage::Mos => {
                    crate::creation::RACE_DONE
                }
                crate::creation::Stage::Gender => crate::creation::GENDER_DONE,
                crate::creation::Stage::Level => crate::creation::LEVEL_DONE,
                crate::creation::Stage::Name => crate::creation::NAME_DONE,
                crate::creation::Stage::Portrait | crate::creation::Stage::Icon => {
                    crate::creation::APPEARANCE_DONE
                }
                _ => crate::creation::REVIEW_DONE,
            };
            return Some(Some(Action::Application(ApplicationAction::CreationItem(
                item,
            ))));
        }
        // The race and M.O.S. lists open where the player clicks.
        if is_mouse_button_pressed(MouseButton::Left)
            && let Some(point) = pointer
        {
            creation.click = point;
        }
        Some(enabled_click(controls, pointer))
    }

    /// The appearance picker closes on Return or Enter, which press its default item, and
    /// otherwise takes clicks; Escape does nothing.
    ///
    /// Original: iconpicture
    fn appearance_input(&self, controls: &[Control], pointer: Option<Vec2>) -> Handled {
        self.characters.appearance.as_ref()?;
        if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
            return Some(Some(Action::Application(
                ApplicationAction::AppearanceItem(2),
            )));
        }
        Some(enabled_click(controls, pointer))
    }

    /// The marching order: a lower-case a abandons it and a click picks a member; Escape does
    /// nothing.
    ///
    /// Original: order, getchoice
    fn order_input(&self, controls: &[Control], pointer: Option<Vec2>) -> Handled {
        self.selection.order.as_ref()?;
        if crate::input::typed_letter('a') {
            return Some(Some(Action::Application(ApplicationAction::OrderCancel)));
        }
        Some(enabled_click(controls, pointer))
    }

    /// The warrior information screen: Escape or Return closes it, or from the detailed
    /// statistics returns to the summary; clicks go to its buttons.
    fn information_input(&self, controls: &[Control], pointer: Option<Vec2>) -> Handled {
        if self.characters.editor.is_some() || self.characters.item_editor.is_some() {
            return None;
        }
        let information = self.characters.information.as_ref()?;
        if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::Enter) {
            if controls
                .iter()
                .any(|control| matches!(control.action, Action::Close))
            {
                return Some(Some(Action::Close));
            }
            return Some(Some(Action::Application(
                ApplicationAction::InformationItem(if information.detailed {
                    crate::information::DETAILED_SUMMARY
                } else {
                    crate::information::SUMMARY_CLOSE
                }),
            )));
        }
        Some(enabled_click(controls, pointer))
    }

    /// The warrior and item editors take clicks, and Return or Enter presses the open dialog's
    /// default item 1; Escape does nothing. The scan selection's Done question answers only to y
    /// and n.
    ///
    /// Original: upgradewarrior, edititems, levelup, scanselect, question
    fn editor_input(&self, controls: &[Control], pointer: Option<Vec2>) -> Handled {
        if self.characters.editor.is_none() && self.characters.item_editor.is_none() {
            return None;
        }
        if self
            .characters
            .editor
            .as_ref()
            .and_then(|editor| editor.scans.as_ref())
            .is_some_and(|scan| scan.question)
        {
            if let Some((_, yes)) = [('y', true), ('n', false)]
                .into_iter()
                .find(|(letter, _)| crate::input::typed_letter(*letter))
            {
                return Some(Some(Action::Application(ApplicationAction::ScanAnswer(
                    yes,
                ))));
            }
        } else if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
            return Some(Some(Action::Application(
                if self.characters.item_editor.is_some() {
                    ApplicationAction::ItemEditorItem(1)
                } else {
                    ApplicationAction::EditorItem(1)
                },
            )));
        }
        Some(enabled_click(controls, pointer))
    }

    /// The yes/no questions: keeping a created warrior, cancelling or replacing one, erasing one,
    /// quit, help reset, editor, end of game and escape. The yes/no questions answer only to a
    /// lower-case y and n. The escape question answers to its captions' first letters in lower
    /// case, the right one (staying) tested first, and Escape stays.
    ///
    /// Original: question, question3
    fn question_input(
        &self,
        assets: &Assets,
        controls: &[Control],
        pointer: Option<Vec2>,
    ) -> Handled {
        let keeping = self
            .characters
            .creation
            .as_ref()
            .is_some_and(|c| c.question().is_some());
        if !(keeping
            || self.questions.quit
            || self.questions.help_reset
            || self.characters.editor_question
            || self.selection.end_question
            || self.selection.erase_question
            || self.selection.remove_question.is_some()
            || self.questions.escape)
        {
            return None;
        }
        let answer = |answer| {
            Action::Application(if keeping {
                ApplicationAction::CreationAnswer(answer)
            } else if self.questions.escape {
                ApplicationAction::EscapeAnswer(answer)
            } else if self.selection.erase_question {
                ApplicationAction::EraseAnswer(answer)
            } else if self.selection.remove_question.is_some() {
                ApplicationAction::RemoveAnswer(answer)
            } else if self.selection.end_question {
                ApplicationAction::EndAnswer(answer)
            } else if self.characters.editor_question {
                ApplicationAction::EditorAnswer(answer)
            } else if self.questions.help_reset {
                ApplicationAction::HelpResetAnswer(answer)
            } else {
                ApplicationAction::QuitAnswer(answer)
            })
        };
        let keys = if self.questions.escape {
            if is_key_pressed(KeyCode::Escape) {
                return Some(Some(answer(false)));
            }
            [
                (
                    caption_key(assets, crate::game_strings::STAY_AND_FIGHT),
                    false,
                ),
                (
                    caption_key(assets, crate::game_strings::EMBRACE_COWARDICE),
                    true,
                ),
            ]
        } else {
            [(Some('n'), false), (Some('y'), true)]
        };
        if let Some((_, yes)) = keys
            .into_iter()
            .find(|(key, _)| key.is_some_and(crate::input::typed_letter))
        {
            return Some(Some(answer(yes)));
        }
        if is_mouse_button_pressed(MouseButton::Left)
            && let Some(p) = pointer
        {
            return Some(clicked(controls, p, HitOrder::Topmost, |control| {
                matches!(
                    control.action,
                    Action::Application(
                        ApplicationAction::QuitAnswer(_)
                            | ApplicationAction::HelpResetAnswer(_)
                            | ApplicationAction::EditorAnswer(_)
                            | ApplicationAction::EndAnswer(_)
                            | ApplicationAction::EraseAnswer(_)
                            | ApplicationAction::RemoveAnswer(_)
                            | ApplicationAction::EscapeAnswer(_)
                            | ApplicationAction::CreationAnswer(_)
                    )
                )
            }));
        }
        Some(None)
    }

    /// Any mouse button skips the logo.
    ///
    /// Original: delay2
    fn logo_input(&self) -> Handled {
        if self.screen != Screen::Logo {
            return None;
        }
        Some(
            (is_mouse_button_pressed(MouseButton::Left)
                || is_mouse_button_pressed(MouseButton::Right)
                || is_mouse_button_pressed(MouseButton::Middle))
            .then_some(Action::Application(ApplicationAction::SkipLogo)),
        )
    }

    /// Dragging scrolls the introduction; a quick second click closes it.
    fn intro_input(&mut self, pointer: Option<Vec2>) -> Handled {
        if self.screen != Screen::Intro {
            return None;
        }
        if is_mouse_button_pressed(MouseButton::Left)
            && let Some(p) = pointer
        {
            if get_time() - self.intro.intro_click < 0.5 {
                return Some(Some(Action::Application(ApplicationAction::CloseIntro)));
            }
            self.intro.drag = Some(p);
        }
        if is_mouse_button_down(MouseButton::Left)
            && let (Some(last), Some(p)) = (self.intro.drag, pointer)
        {
            if p.y != last.y {
                self.intro.intro_y += (p.y - last.y).signum() * 25.;
            }
            self.intro.drag = Some(p);
        }
        if is_mouse_button_released(MouseButton::Left) {
            self.intro.intro_click = get_time();
            self.intro.drag = None;
        }
        Some(None)
    }

    /// Menu shortcuts, menu-bar headings, open menu items and screen controls. A Command key
    /// answers with the first menu item carrying its letter, and with nothing when that item is
    /// disabled.
    ///
    /// Original: MenuKey, HandleEvent
    fn menu_bar_input(
        &mut self,
        state: &Session,
        assets: &Assets,
        controls: &[Control],
        pointer: Option<Vec2>,
    ) -> Option<Action> {
        if command_modifier() {
            for key in get_keys_pressed() {
                let letter = key as u32;
                if !(65..=90).contains(&letter) {
                    continue;
                }
                let letter = letter as u8;
                if is_key_pressed(key) {
                    // The first item carrying the key answers it; a disabled one answers
                    // with nothing.
                    let found = assets.menu_bar.iter().find_map(|id| {
                        assets.menus[id]
                            .items
                            .iter()
                            .position(|item| item.key.to_ascii_uppercase() == letter)
                            .map(|index| (*id, index + 1))
                    });
                    if let Some((id, item)) = found {
                        return self
                            .supported(id, item, state)
                            .then_some(Action::Application(ApplicationAction::Menu(id, item)));
                    }
                }
            }
        }
        if is_key_pressed(KeyCode::Escape) {
            self.menu_bar.menu = None;
            self.menu_bar.submenu = None;
        }
        if let Some(p) = pointer {
            if p.y < 20. {
                let selected = self
                    .headings(assets)
                    .iter()
                    .find(|(_, r)| r.contains(p))
                    .map(|(id, _)| *id);
                if is_mouse_button_pressed(MouseButton::Left) {
                    self.menu_bar.menu = if selected == self.menu_bar.menu {
                        None
                    } else {
                        selected
                    };
                    self.menu_bar.submenu = None;
                    return None;
                }
                if self.menu_bar.menu.is_some()
                    && selected.is_some()
                    && selected != self.menu_bar.menu
                {
                    self.menu_bar.menu = selected;
                    self.menu_bar.submenu = None;
                    return None;
                }
            }
            if self.menu_bar.menu.is_some()
                && let Some(control) = topmost(controls, p)
                && let Action::Application(ApplicationAction::Menu(id, item)) = control.action
            {
                if let Some(sub) = assets.menus[&id].items[item - 1].submenu_id() {
                    self.menu_bar.submenu = Some(sub);
                    return None;
                }
                if is_mouse_button_pressed(MouseButton::Left) {
                    if control.enabled
                        && id == 145
                        && item >= 10
                        && (is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift))
                    {
                        return Some(Action::Application(ApplicationAction::Playlist(item - 10)));
                    }
                    return control.enabled.then(|| control.action.clone());
                }
            }
            if is_mouse_button_pressed(MouseButton::Left) {
                if self.menu_bar.menu.is_some() {
                    self.menu_bar.menu = None;
                    self.menu_bar.submenu = None;
                    return None;
                }
                if self.screen != Screen::Game {
                    return clicked(controls, p, HitOrder::Topmost, |c| c.enabled);
                }
            }
        }
        None
    }
}
