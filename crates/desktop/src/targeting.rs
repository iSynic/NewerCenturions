//! Choosing targets on the map and in the portrait strip, as combatchoice's target loop,
//! showtargets and getchoice do.
use crate::{
    assets::Assets,
    layout,
    presentation::{Action, Control, Inspection, UiState},
};
use centurions_content::{Content, word};
use centurions_core::{
    Command, MedicalTarget, Session, combat::targeting::readout, feedback::GameFeedback,
};
use macroquad::prelude::*;

/// The target the player is weighing: the hit estimate under the pointer, whether a firearm aims at
/// the map, the medical cancel prompt, and the cell the cast rectangle's icon points at.
#[derive(Default)]
pub struct Targeting {
    pub firearm_map: bool,
    pub estimate_target: Option<i16>,
    pub estimate: std::cell::RefCell<Option<EstimateCache>>,
    pub medical_cancel: bool,
    /// The view cell under the pointer as the target loop last read it, counted from the view's
    /// top left: the target key picks it, the range readout measures to it, and the cast
    /// rectangle's facing icon and the firearm's turned icon point at it. It starts at the view's
    /// top left cell and is not moved when the view scrolls.
    pub cursor: (i16, i16),
    /// The warrior whose turn it last was: the facing icon points away from his cell.
    pub actor: i16,
    /// The colour cursor the range readout last chose, taken when the pointer is drawn.
    pub count_cursor: std::cell::Cell<Option<i16>>,
}

/// The text size of the range readout.
const READOUT_SIZE: u16 = 17;
/// The readout's baseline, and the left edges of the distance and of the maximum range.
const READOUT_BASELINE: f32 = 573.;
const DISTANCE_LEFT: f32 = 640.;
const MAXIMUM_LEFT: f32 = 765.;
/// The box erased with the window's background before the distance is drawn.
const DISTANCE_BOX: Rect = Rect::new(639., 555., 25., 20.);

/// The target loop's buttons on the targeting panel. A click on one, or its key, presses it.
const ABORT: Rect = Rect::new(578., 457., 46., 15.);
const DONE: Rect = Rect::new(631., 457., 46., 15.);
const CLEAR: Rect = Rect::new(631., 478., 46., 15.);
const NEXT: Rect = Rect::new(526., 499., 46., 15.);
const PREVIOUS: Rect = Rect::new(578., 499., 46., 15.);
const CENTER: Rect = Rect::new(631., 499., 46., 15.);
const FEWER: Rect = Rect::new(730., 525., 28., 7.);
const MORE: Rect = Rect::new(765., 525., 28., 7.);

/// Whether the player is choosing targets: for a firearm, a scan, bandaging or
/// a medical item.
pub fn active(state: &Session, ui: &UiState) -> bool {
    state.medical_continuation.is_some()
        || state.outdoor_psi.is_some()
        || state.psi_selection.is_some()
        || matches!(
            ui.inspection,
            Some(Inspection::FireTargets | Inspection::PsiTargets | Inspection::Bandage)
        )
}

/// The view cell under the pointer: the pointer's cell counted from the view's top left, with
/// negative offsets taken toward zero and the cell held inside the view, up to column 14 and row
/// 13 on the large field and to column and row 9 on the small one.
///
/// Original: combatchoice
fn view_cell(pointer: Vec2, large: bool) -> (i16, i16) {
    let large = i16::from(large);
    (
        (((pointer.x - layout::MAP.x) / 32.) as i16).clamp(0, 9 + 5 * large),
        (((pointer.y - layout::MAP.y) / 32.) as i16).clamp(0, 9 + 4 * large),
    )
}

/// The map cell a view cell stands for: the view cell added to the view's origin.
///
/// Original: combatchoice
fn map_cell(state: &Session, ui: &UiState, cell: (i16, i16)) -> (i16, i16) {
    let (x, y) = crate::combat_controls::origin(state, ui).unwrap_or((0, 0));
    (x.wrapping_add(cell.0), y.wrapping_add(cell.1))
}

/// The offset from the acting warrior to the view cell last chosen. The warrior's position is
/// counted from the view's top left as it is now, so a scroll since the cell was chosen moves
/// the warrior and not the cell.
///
/// Original: combatchoice
pub fn aim_offset(state: &Session, ui: &UiState) -> (i16, i16) {
    let Some(actor) = state
        .combat
        .as_ref()
        .and_then(|combat| combat.squad.pos.get(ui.targeting.actor as usize))
    else {
        return (0, 0);
    };
    let (x, y) = map_cell(state, ui, ui.targeting.cursor);
    (x.wrapping_sub(actor.0), y.wrapping_sub(actor.1))
}

/// The action the abort key and the Abort button stand for while choosing targets.
fn cancellation(state: &Session, ui: &UiState) -> Action {
    if state.medical_continuation.is_some() || state.psi_selection.is_some() {
        Action::MedicalCancel
    } else if state.outdoor_psi.is_some() {
        Action::Command(Command::CancelOutdoorPsi)
    } else if ui.inspection == Some(Inspection::Bandage) {
        Action::Command(Command::StopBleeding { warrior: None })
    } else {
        Action::Close
    }
}

/// The body standing on the map cell `point`: a warrior in battle or a monster
/// with stamina left.
fn body_at(state: &Session, point: (i16, i16)) -> Option<i16> {
    let combat = state.combat.as_ref()?;
    let index = centurions_content::mission::OpeningMission::index(
        i32::from(point.0 + combat.field.map_shift.0 + 5),
        i32::from(point.1 + combat.field.map_shift.1 + 5),
    )
    .ok()?;
    let body = combat.field.tiles[index].wrapping_abs();
    ((0..state.warriors.len() as i16).contains(&body)
        && state.warriors[body as usize].record().in_battle() != 0
        || (10..10 + combat.roster.records.len() as i16).contains(&body)
            && combat.roster.records[(body - 10) as usize]
                .record()
                .stamina()
                .unwrap_or(0)
                > 0)
    .then_some(body)
}

/// The action a click on map cell `point` stands for in the current targeting.
fn map_action(
    state: &Session,
    content: &Content,
    ui: &UiState,
    point: (i16, i16),
) -> Option<Action> {
    if state.psi_selection.is_some() {
        if state.combat.as_ref()?.spell_info[1] != 0 {
            return Some(Action::Command(Command::FirePreparedPsi {
                x: point.0,
                y: point.1,
                rotation: ui.psi.rotation,
            }));
        }
        return Some(Action::Command(Command::SelectPsiTarget {
            x: point.0,
            y: point.1,
        }));
    }
    if let Some(pending) = &state.medical_continuation {
        let member = body_at(state, point)
            .filter(|body| crate::acting::is_roster_warrior(state, *body))?
            as usize;
        if pending.origin == centurions_core::MedicalOrigin::LearnedHeal
            || state.warriors[member].stamina().unwrap_or(0) <= 0
        {
            return None;
        }
        return Some(Action::Command(Command::SelectMedicalTarget {
            selection: MedicalTarget::LivingPoint {
                x: point.0,
                y: point.1,
            },
        }));
    }
    if ui.inspection == Some(Inspection::PsiTargets) {
        let (spell, power) = ui.psi.choice?;
        return Some(Action::Command(Command::CastPsi {
            rotation: ui.psi.rotation,
            spell,
            power,
            target: Some(point),
        }));
    }
    if ui.inspection == Some(Inspection::FireTargets) {
        return if centurions_core::combat::shooting::location_targeting(state, content) {
            Some(Action::Command(Command::ShootAt {
                x: point.0,
                y: point.1,
            }))
        } else {
            body_at(state, point).map(|body| Action::Command(Command::ShootEnemy { body }))
        };
    }
    None
}

/// Whether `key` was struck without Shift, so that it types its lower-case character.
fn plain(key: KeyCode) -> bool {
    is_key_pressed(key) && !is_key_down(KeyCode::LeftShift) && !is_key_down(KeyCode::RightShift)
}

/// The panel button a key presses in the target loop: a for Abort, Space or Enter for Done, w for
/// Clear, n for Next, p for Previous, c for Center, and minus and plus (or the keypad's) for the
/// quantity buttons.
///
/// Original: combatchoice
fn pressed_button() -> Option<Rect> {
    [
        (plain(KeyCode::A), ABORT),
        (
            is_key_pressed(KeyCode::Space) || is_key_pressed(KeyCode::KpEnter),
            DONE,
        ),
        (plain(KeyCode::W), CLEAR),
        (plain(KeyCode::N), NEXT),
        (plain(KeyCode::P), PREVIOUS),
        (plain(KeyCode::C), CENTER),
        (
            plain(KeyCode::Minus) || is_key_pressed(KeyCode::KpSubtract),
            FEWER,
        ),
        (
            plain(KeyCode::Equal) || is_key_pressed(KeyCode::KpAdd),
            MORE,
        ),
    ]
    .into_iter()
    .find_map(|(pressed, button)| pressed.then_some(button))
}

/// The step an arrow key or a number-pad key scrolls the view by in the target loop.
///
/// Original: combatchoice
fn scroll_step() -> Option<(i16, i16)> {
    [
        (KeyCode::Up, (0, -1)),
        (KeyCode::Kp8, (0, -1)),
        (KeyCode::Down, (0, 1)),
        (KeyCode::Kp2, (0, 1)),
        (KeyCode::Left, (-1, 0)),
        (KeyCode::Kp4, (-1, 0)),
        (KeyCode::Right, (1, 0)),
        (KeyCode::Kp6, (1, 0)),
        (KeyCode::Kp7, (-1, -1)),
        (KeyCode::Kp9, (1, -1)),
        (KeyCode::Kp1, (-1, 1)),
        (KeyCode::Kp3, (1, 1)),
    ]
    .into_iter()
    .find_map(|(key, step)| is_key_pressed(key).then_some(step))
}

/// Whether Return turns the shape being aimed: the attack packet's rotation byte is set.
///
/// Original: combatchoice
fn turns(state: &Session, content: &Content, ui: &UiState) -> bool {
    packet(state, content, ui).is_some_and(|(packet, _)| packet.get(7).is_some_and(|b| *b != 0))
}

/// Handles targeting. The party member pickers of an outdoor cast and of Stop Bleeding take the
/// abort key, Space to finish an outdoor cast with a spell in effect, and clicks on their
/// portraits. The battle's target loop reads the pointer's cell every pass for the target key,
/// the range readout and the hit estimate; its keys press the panel buttons, t picks the
/// pointer's cell, r reveals friends, Return turns the shape, and the arrows and number pad
/// scroll the view a cell. A click on a button presses it and a click on the map centres the
/// view on that cell. Escape does nothing.
///
/// Original: combatchoice, getchoice
pub fn input(
    state: &Session,
    content: &Content,
    ui: &mut UiState,
    controls: &[Control],
    pointer: Option<Vec2>,
) -> Option<Action> {
    if let Some(actor) = crate::acting::active_warrior(state) {
        ui.targeting.actor = actor;
    }
    let clicked = pointer.filter(|_| is_mouse_button_pressed(MouseButton::Left));
    if let Some(control) = clicked.and_then(|point| crate::presentation::topmost(controls, point)) {
        return control.enabled.then(|| control.action.clone());
    }
    if ui.targeting.medical_cancel {
        // The abort question answers to y and n.
        let answer = crate::story_dialogs::typed_answer(b'y', b'n')?;
        let (yes, no) = abort_answers(state);
        return Some(if answer { yes } else { no });
    }
    if state.outdoor_psi.is_some() || ui.inspection == Some(Inspection::Bandage) {
        if plain(KeyCode::A) {
            return Some(cancellation(state, ui));
        }
        return (is_key_pressed(KeyCode::Space) && centurions_core::outdoor_psi::can_finish(state))
            .then_some(Action::Command(Command::FinishOutdoorPsi));
    }
    state.combat.as_ref()?;
    if let Some(point) = pointer {
        ui.targeting.cursor = view_cell(point, ui.large_field());
    }
    let pointed = pointer
        .filter(|point| ui.field_window().contains(*point))
        .and_then(|point| crate::combat_controls::map_position(state, ui, point));
    if let Some(point) = pointed {
        ui.targeting.estimate_target = body_at(state, point);
    }
    if ui.inspection == Some(Inspection::PsiTargets) {
        ui.psi.preview = pointed;
    }
    if let Some(button) = pressed_button() {
        let centre = vec2(button.x + button.w / 2., button.y + button.h / 2.);
        return crate::presentation::topmost(controls, centre)
            .filter(|control| control.enabled)
            .map(|control| control.action.clone());
    }
    if plain(KeyCode::T) {
        let cell = map_cell(state, ui, ui.targeting.cursor);
        return map_action(state, content, ui, cell);
    }
    if plain(KeyCode::R) {
        return Some(Action::CombatView(
            crate::combat_controls::ViewAction::Reveal,
        ));
    }
    if is_key_pressed(KeyCode::Enter) {
        return turns(state, content, ui).then_some(Action::RotatePsi);
    }
    let centre = if ui.large_field() { 7 } else { 5 };
    if let Some((dx, dy)) = scroll_step() {
        let (x, y) = map_cell(state, ui, (centre + dx, centre + dy));
        return Some(Action::PanCombat(x, y));
    }
    clicked
        .filter(|point| ui.field_window().contains(*point))
        .and_then(|point| crate::combat_controls::map_position(state, ui, point))
        .map(|(x, y)| Action::PanCombat(x, y))
}

/// The attack packet being aimed and its spell identity: the power's own packet while a Psi power
/// chosen from the scan menu is aimed, otherwise the battle's loaded packet.
fn packet(state: &Session, content: &Content, ui: &UiState) -> Option<(Vec<u8>, [i16; 3])> {
    let combat = state.combat.as_ref()?;
    match ui.psi.choice {
        Some((spell, _)) if ui.inspection == Some(Inspection::PsiTargets) => {
            let attacks = &state
                .exploration
                .as_ref()
                .and_then(|position| content.map(position.map))?
                .combat
                .as_ref()?
                .attacks;
            Some((
                centurions_core::combat::spells::load_packet(attacks, spell).ok()?,
                [spell / 1000 - 1, spell % 1000 / 100 - 1, spell % 100 - 1],
            ))
        }
        _ => Some((combat.spell_info.clone(), combat.cast_identity)),
    }
}

/// combatchoice's showspellinfo for the chosen spell, item or firearm, shown
/// again after each quantity step. `power` is the power level, or for a
/// category-9 spell the number of targets.
fn spell_info(
    state: &Session,
    content: &Content,
    ui: &UiState,
    power: i16,
) -> Option<centurions_core::SpellInfo> {
    let (packet, identity) = packet(state, content, ui)?;
    let loaded = &state.globals.loaded_items;
    Some(centurions_core::SpellInfo::new(
        &packet,
        identity,
        if state.target_quantity.is_some() {
            state.globals.attack_count
        } else {
            power
        },
        Some(power),
        (loaded.weapon.as_deref(), loaded.item.as_deref()),
    ))
}

/// The cicn the cast rectangle shows while targets are chosen. Its cycling frame advances every
/// eight ticks, and a weapon's facing icon takes its look from the loaded weapon.
///
/// Original: combatchoice
fn aim_icon(state: &Session, ui: &UiState, info: &centurions_core::SpellInfo) -> Option<i16> {
    let combat = state.combat.as_ref()?;
    let facing_look = state
        .globals
        .loaded_items
        .weapon
        .as_deref()
        .and_then(|weapon| word(weapon, 0x36).ok())
        .unwrap_or(0);
    let frame = (get_time() * crate::TICKS_PER_SECOND / 8.) as i64 % 8;
    centurions_core::combat::targeting::aim::aim_icon(
        info,
        combat.in_spell,
        frame as i16,
        facing_look,
        aim_offset(state, ui),
    )
}

/// Draws the distance to the cell under the pointer over a box erased with the window's
/// background, red beyond the power's reach and yellow within it, and the power's reach in green;
/// the cursor counts the targets still to pick.
///
/// Original: updatespell
fn draw_readout(state: &Session, content: &Content, assets: &Assets, ui: &UiState) {
    let choice = ui
        .psi
        .choice
        .filter(|_| ui.inspection == Some(Inspection::PsiTargets));
    let Some(readout) = readout::range_readout(
        state,
        content,
        choice,
        map_cell(state, ui, ui.targeting.cursor),
    ) else {
        return;
    };
    crate::assets::fill_pattern(
        &assets.movie_background,
        DISTANCE_BOX,
        vec2(0., layout::MENU_BAR),
    );
    let distance = if readout.beyond_maximum() {
        layout::RED_COLOR
    } else {
        layout::YELLOW_COLOR
    };
    assets.text(
        &readout.distance.to_string(),
        DISTANCE_LEFT,
        READOUT_BASELINE,
        READOUT_SIZE,
        distance,
    );
    assets.text(
        &readout.maximum.to_string(),
        MAXIMUM_LEFT,
        READOUT_BASELINE,
        READOUT_SIZE,
        layout::TOOLBOX_GREEN,
    );
    ui.targeting.count_cursor.set(Some(readout.cursor));
}

/// Marks `body`'s cell as the `rank`-th target, unless the body has no stamina left. A monster's
/// marker follows its size.
///
/// Original: showtargets
fn marker(state: &Session, assets: &Assets, ui: &UiState, body: i16, rank: usize) {
    let Some(combat) = &state.combat else { return };
    let (point, size) = if crate::acting::is_warrior_body(body) {
        let alive = state
            .warriors
            .get(body as usize)
            .is_some_and(|warrior| warrior.stamina().unwrap_or(0) >= 1);
        (combat.squad.pos.get(body as usize).filter(|_| alive), 0)
    } else {
        let monster = combat.roster.records.get((body - 10) as usize);
        (
            combat
                .roster
                .mon_pos
                .get((body - 10) as usize)
                .filter(|_| monster.is_some_and(|monster| monster.stamina().unwrap_or(0) >= 1)),
            monster.map_or(0, |monster| monster.record().size().unwrap_or(0)),
        )
    };
    if let Some(point) = point {
        cell_marker(state, assets, ui, *point, size, rank);
    }
}

/// The size a location target's marker takes: the monster template's size, which nothing resets
/// between battles.
///
/// Original: showtargets
fn location_size(state: &Session) -> i16 {
    state
        .globals
        .monster_pick
        .known()
        .and_then(|template| word(&template, 0x10).ok())
        .unwrap_or(0)
}

/// The target key plots cicn 14999 + n over the n-th target's 32-pixel cell, moved up 16 pixels
/// for a size of 1 or 3 and left 16 above 1; a location triple uses the cursor cell.
///
/// Original: showtargets
fn cell_marker(
    state: &Session,
    assets: &Assets,
    ui: &UiState,
    point: (i16, i16),
    size: i16,
    rank: usize,
) {
    if let Some((vx, vy)) = crate::combat_controls::origin(state, ui) {
        let mut rect = Rect::new(
            (point.0 - vx) as f32 * 32.,
            20. + (point.1 - vy) as f32 * 32.,
            32.,
            32.,
        );
        let size = size.wrapping_abs();
        if size == 1 || size == 3 {
            rect.y -= 16.;
        }
        if size > 1 {
            rect.x -= 16.;
        }
        if let Some(image) = assets.icons.get(&(15000 + rank as i16)) {
            crate::presentation::plot_clipped(image, rect, ui.field_window());
        }
    }
}

/// The answers of the abort question asked when the player gives up choosing a target for a
/// medical item or a Psi power with a charge: yes gives the charge up and no keeps choosing.
///
/// Original: combatchoice
fn abort_answers(state: &Session) -> (Action, Action) {
    let abort = if state.psi_selection.is_some() {
        Command::CancelPsiSelection
    } else {
        Command::SelectMedicalTarget {
            selection: MedicalTarget::ConfirmedCancel,
        }
    };
    (Action::Command(abort), Action::KeepMedicalTarget)
}

/// Draws the targeting screen: the target markers, the hit estimate, the
/// portrait strip and the controls.
pub fn draw(
    content: &Content,
    state: &Session,
    assets: &Assets,
    ui: &UiState,
    controls: &mut Vec<Control>,
) {
    controls.clear();
    if ui.targeting.medical_cancel {
        crate::feedback::draw_message(
            assets,
            false,
            &GameFeedback::Flash {
                address: crate::game_strings::ABORT_CHARGE_QUESTION,
                x: 30,
                y: 50,
                wait: -1,
                sound: 0,
            },
        );
        let (yes, no) = abort_answers(state);
        crate::story_dialogs::plain_question_strip(
            assets,
            crate::placement::Placement::new(ui.large_field()),
            yes,
            no,
            controls,
        );
        return;
    }
    if state.outdoor_psi.is_some() {
        let prompt = if state
            .outdoor_psi
            .as_ref()
            .is_some_and(|pending| pending.item.is_some())
        {
            assets
                .game_text
                .text(crate::game_strings::SELECT_TARGETS, false)
                .unwrap_or_default()
        } else {
            assets.warnings.get(46).cloned().unwrap_or_default()
        };
        assets.wrapped_color(
            &prompt,
            layout::MESSAGE_TEXT,
            12,
            crate::assets::line_height(12),
            YELLOW,
        );
        crate::story_dialogs::portraits(state, assets, controls, |warrior| {
            Some(Action::Command(Command::SelectOutdoorPsiTarget { warrior }))
        });
        for (member, rank) in state
            .globals
            .party_track
            .iter()
            .take(state.warriors.len())
            .enumerate()
            .filter(|(_, rank)| **rank != 0)
        {
            if let Some(image) = assets.icons.get(&(2200 + *rank)) {
                draw_texture(image, 499., 29. + member as f32 * 50., WHITE);
            }
        }
        return;
    }
    if ui.inspection == Some(Inspection::Bandage) {
        crate::story_dialogs::portraits(state, assets, controls, |warrior| {
            (state.warriors[warrior].record().bleeding() != 0).then_some(Action::Command(
                Command::StopBleeding {
                    warrior: Some(warrior),
                },
            ))
        });
        return;
    }
    assets.panel(145, Rect::new(468., 449., 332., 89.));
    draw_estimate(state, content, assets, ui);
    for (rect, increase) in [(FEWER, false), (MORE, true)] {
        controls.push(Control {
            rect,
            enabled: true,
            action: Action::TargetQuantity(increase),
        });
    }
    let power = state
        .psi_selection
        .as_ref()
        .map(|p| p.power)
        .or_else(|| state.medical_continuation.as_ref().map(|p| p.power))
        .or_else(|| ui.psi.choice.map(|p| p.1))
        .or_else(|| centurions_core::combat::targeting::firearm_ceiling(state, content).ok());
    if let Some(power) = power
        && let Some(info) = spell_info(state, content, ui, power)
    {
        crate::presentation::draw_info(assets, &info);
        crate::presentation::draw_aim(assets, aim_icon(state, ui, &info));
        draw_readout(state, content, assets, ui);
    }
    let finish = if state.psi_selection.is_some() {
        Command::FirePsiSelection
    } else {
        Command::FireSelectedTargets
    };
    let finish_enabled = state
        .psi_selection
        .as_ref()
        .is_some_and(|p| !p.targets.is_empty())
        || state
            .combat
            .as_ref()
            .is_some_and(|c| c.firearm_selection.is_some());
    for (rect, enabled, action) in [
        (DONE, finish_enabled, Action::Command(finish)),
        (ABORT, true, cancellation(state, ui)),
        (
            NEXT,
            true,
            Action::CombatView(crate::combat_controls::ViewAction::Next),
        ),
        (
            PREVIOUS,
            true,
            Action::CombatView(crate::combat_controls::ViewAction::Previous),
        ),
        (
            CENTER,
            true,
            Action::CombatView(crate::combat_controls::ViewAction::Center),
        ),
    ] {
        controls.push(Control {
            rect,
            enabled,
            action,
        });
    }
    if state
        .combat
        .as_ref()
        .is_some_and(|c| c.firearm_selection.is_some())
    {
        controls.push(Control {
            rect: CLEAR,
            enabled: true,
            action: Action::Command(Command::CancelFireTargets),
        });
    }
    if state.psi_selection.is_some() {
        controls.push(Control {
            rect: CLEAR,
            enabled: finish_enabled,
            action: Action::Command(Command::ClearPsiTargets),
        });
    }
    if let Some(body) = ui.combat_view.selected(state) {
        controls.push(Control {
            rect: Rect::new(735., 449., 53., 50.),
            enabled: true,
            action: Action::Application(crate::application::ApplicationAction::CombatInformation(
                body,
            )),
        });
    }
    let portrait_spell = state
        .psi_selection
        .as_ref()
        .map(|p| (p.spell, p.power))
        .and_then(|(spell, power)| {
            let attacks = &content
                .map(state.exploration.as_ref()?.map)?
                .combat
                .as_ref()?
                .attacks;
            let packet = centurions_core::combat::spells::load_packet(attacks, spell).ok()?;
            (packet[1] == 1).then_some((spell, power))
        });
    if state.medical_continuation.is_some() || portrait_spell.is_some() {
        crate::story_dialogs::portraits(state, assets, controls, |warrior| {
            Some(Action::Command(if portrait_spell.is_some() {
                Command::FirePreparedPsiOnWarrior { warrior }
            } else {
                Command::SelectMedicalTarget {
                    selection: MedicalTarget::Portrait { warrior },
                }
            }))
        });
    }
    let targets = state
        .psi_selection
        .as_ref()
        .map(|p| &p.targets)
        .or_else(|| {
            state
                .combat
                .as_ref()?
                .firearm_selection
                .as_ref()
                .map(|p| &p.targets)
        });
    if let Some(targets) = targets {
        for (rank, body) in targets.iter().enumerate() {
            marker(state, assets, ui, *body, rank);
        }
    }
    if let Some(selection) = state
        .combat
        .as_ref()
        .and_then(|c| c.firearm_selection.as_ref())
    {
        for (rank, location) in selection.locations.iter().enumerate() {
            cell_marker(state, assets, ui, *location, location_size(state), rank);
        }
    }
}

/// The hit estimate panel already built for the actor and body.
pub type EstimateCache = (
    Vec<u8>,
    Result<centurions_core::item_display::output::PanelPlan, String>,
);

/// Draws the hit estimate of the acting warrior against the body in view.
fn draw_estimate(state: &Session, content: &Content, assets: &Assets, ui: &UiState) {
    let Some(combat) = &state.combat else { return };
    let Some(actor) = crate::acting::active_warrior(state) else {
        return;
    };
    let body = ui
        .targeting
        .estimate_target
        .or_else(|| ui.combat_view.selected(state))
        .unwrap_or(actor);
    let mut key = vec![];
    key.extend(actor.to_be_bytes());
    key.extend(body.to_be_bytes());
    key.extend(combat.difficulty.to_be_bytes());
    let warrior = &state.warriors[actor as usize];
    key.extend(&warrior.bytes);
    if !crate::acting::is_warrior_body(body)
        && let Some(monster) = combat.roster.records.get((body - 10) as usize)
    {
        key.extend(&monster.bytes);
    }
    for loaded in [
        &state.globals.loaded_items.item,
        &state.globals.loaded_items.ammo,
        &state.globals.loaded_items.weapon,
    ]
    .into_iter()
    .flatten()
    {
        key.extend(loaded);
    }
    for at in [0xca, 0xe4, 0x126, 0x12c, 0x12e] {
        if let Ok(id) = word(&warrior.bytes, at)
            && let Some(bytes) = content.items.get(id.unsigned_abs() as usize)
        {
            key.extend(bytes);
        }
    }
    let mut cached = ui.targeting.estimate.borrow_mut();
    if cached.as_ref().is_none_or(|(previous, _)| *previous != key) {
        let plan = centurions_core::item_display::attack_estimate(
            state,
            content,
            body,
            &assets.game_text,
            &assets.character_strings,
        )
        .map_err(|error| {
            eprintln!("attack estimate: {error}");
            error.to_string()
        });
        *cached = Some((key, plan));
    }
    if let Some((_, Ok(plan))) = cached.as_ref() {
        crate::inventory::draw_detail_plan(plan, assets);
    }
}

/// Raises or lowers the quantity set for the targets being chosen, keeping the
/// scan picker's power in step.
pub fn adjust(
    state: &mut Session,
    content: &Content,
    ui: &mut UiState,
    increase: bool,
) -> Result<Vec<centurions_core::Event>, centurions_core::RuleError> {
    let events =
        centurions_core::apply(Command::AdjustTargetQuantity { increase }, state, content)?;
    if let Some(pending) = &state.psi_selection {
        ui.psi.power = pending.power;
        ui.psi.choice = Some((pending.spell, pending.power));
        ui.psi.pending = ui.psi.choice;
    }
    Ok(events)
}
