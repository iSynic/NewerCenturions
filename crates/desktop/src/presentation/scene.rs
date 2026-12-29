//! Scene presentation.
use super::{
    Action, Control, Inspection, UiState, authored_text, button, draw_clinic,
    draw_combat_information, draw_outdoor_effect, draw_story_picture, draw_survivors, hud, map,
};
use crate::{
    assets::Assets,
    layout::{self, control},
};
use centurions_content::Content;
use centurions_content::records::TypedEncounterRecord;
use centurions_core::{Command, Phase, Presentation, Session};
use macroquad::prelude::*;

/// The colour of the screen behind the windows.
const BACKGROUND: Color = Color::new(41. / 255., 42. / 255., 0., 1.);
/// The spell effect whose target pattern is chosen by its area size alone.
const SPELL_AREA_EFFECT: i16 = 58;
/// The capture control's picture while the warrior whose turn it is can capture.
const CAPTURE_PICT: i16 = 161;
/// The Psi control's picture while the warrior can cast.
const PSI_PICT: i16 = 162;

/// Draws the game screen: the map, effects, story picture, squad rows, panels,
/// combat or exploration controls, and any dialog on top. Returns the controls
/// the player can click.
pub fn draw(content: &Content, state: &Session, assets: &Assets, ui: &UiState) -> Vec<Control> {
    clear_background(BACKGROUND);
    let mut controls = Vec::new();
    map(content, state, assets, ui);
    draw_outdoor_effect(state, assets, ui);
    draw_story_picture(assets, ui);
    draw_spell(content, state, assets, ui);
    hide_beyond_field(ui);
    hud::update_controls(state, ui);
    let selected = draw_frame_panels(content, state, assets, ui, &mut controls);
    if state.phase != Phase::SquadSelection {
        if state.phase == Phase::Combat {
            combat_controls_strip(state, assets, ui, selected, &mut controls);
        }
        if state.phase == Phase::Exploration {
            field_controls_strip(state, assets, ui, selected, &mut controls);
        }
        draw_story_presentation(content, state, assets, ui, &mut controls);
    }
    if draw_overlay(content, state, assets, ui, &mut controls) {
        return controls;
    }
    if let Some(progress) = &state.promotion {
        controls.clear();
        crate::editor::ScanEditor::draw_promotion(progress, content, assets, &mut controls);
    }
    if crate::targeting::active(state, ui) {
        crate::targeting::draw(content, state, assets, ui, &mut controls);
    }
    super::range_lines::draw_reveal(state, ui);
    for control in &mut controls {
        control.enabled &= crate::input::available(state, ui.selected, &control.action);
    }
    controls
}

/// The small field window shows ten cells square: anything drawn past it, where the large
/// window reaches, is covered.
fn hide_beyond_field(ui: &UiState) {
    let (map, field) = (layout::MAP, ui.field_window());
    if field == map {
        return;
    }
    let (right, below) = (map.right() - field.right(), map.bottom() - field.bottom());
    draw_rectangle(field.right(), map.y, right, map.h, BACKGROUND);
    draw_rectangle(map.x, field.bottom(), field.w, below, BACKGROUND);
}

/// Prints the story's message in the message box, over PICT 221 during combat, and leaves no
/// control standing.
///
/// Original: textbox
fn story_message(state: &Session, assets: &Assets, text: &str, controls: &mut Vec<Control>) {
    if state.phase == Phase::Combat {
        assets.panel(221, layout::MESSAGE);
    }
    controls.clear();
    assets.wrapped_color(
        &authored_text(text, state),
        layout::MESSAGE_TEXT,
        12,
        crate::assets::line_height(12),
        YELLOW,
    );
}

/// While a spell, scan or firearm is being aimed: the line from the acting warrior's cell centre
/// to the centre of the cell under the pointer, and over the seven cells around that cell the
/// pattern of the cells the spell affects, both inverting what lies under them. A spell whose
/// mode chooses its own cells, or one with no reach, shows neither.
///
/// Original: drawspell, showspellinfo
fn draw_spell(content: &Content, state: &Session, assets: &Assets, ui: &UiState) {
    let Some(combat) = state.combat.as_ref().filter(|combat| combat.in_spell != 0) else {
        return;
    };
    if !crate::targeting::active(state, ui) || combat.spell_info.len() < 58 {
        return;
    }
    let packet = &combat.spell_info;
    let record = centurions_content::records::SpellInfoRecord(packet);
    let mode = record.target_type();
    let choice = ui
        .psi
        .choice
        .filter(|_| ui.inspection == Some(Inspection::PsiTargets));
    let reach =
        centurions_core::combat::targeting::readout::range_readout(state, content, choice, (0, 0))
            .map_or(0, |readout| readout.maximum);
    let (Some(actor), Some((vx, vy))) = (
        crate::acting::active_warrior(state),
        crate::combat_controls::origin(state, ui),
    ) else {
        return;
    };
    if mode == 5 || reach == 0 {
        return;
    }
    let Some(&(x, y)) = combat.squad.pos.get(actor as usize) else {
        return;
    };
    let cell = ui.targeting.cursor;
    let area = i16::from(record.area_size());
    let pattern = if record.can_rotate() && ui.psi.rotation != 0 {
        area + i16::from(ui.psi.rotation)
    } else if record.effect().ok() == Some(SPELL_AREA_EFFECT) {
        area + 14
    } else {
        match mode {
            3 => area,
            4 => state.globals.attack_count,
            6 => 214,
            7 => 215,
            9 => 212,
            10 => 211,
            11 => 213,
            _ => 1,
        }
    };
    assets.target_pattern(
        pattern,
        vec2(
            layout::MAP.x + f32::from(cell.0) * 32. - 98.,
            layout::MAP.y + f32::from(cell.1) * 32. - 98.,
        ),
        ui.field_window(),
    );
    // The window's pen is mainscreeninit's two-pixel square, which hangs below and right of
    // the drawn point.
    let centre = |(column, row): (i16, i16)| {
        vec2(
            layout::MAP.x + f32::from(column) * 32. + 17.,
            layout::MAP.y + f32::from(row) * 32. + 17.,
        )
    };
    let (from, to) = (centre((x - vx, y - vy)), centre(cell));
    assets.inverted(|| draw_line(from.x, from.y, to.x, to.y, 2., WHITE));
}

/// The panels around the map, the roster, clock and information panes, and
/// the Items and Conditions controls. Returns the warrior the roster shows.
fn draw_frame_panels(
    content: &Content,
    state: &Session,
    assets: &Assets,
    ui: &UiState,
    controls: &mut Vec<Control>,
) -> usize {
    if state.phase == Phase::Exploration {
        assets.panel(199, Rect::new(480., 428., 320., 21.));
    } else {
        assets.panel(197, Rect::new(480., 429., 320., 19.));
    }
    let outdoor_idle = state.phase == Phase::Exploration
        && state
            .exploration
            .as_ref()
            .is_some_and(|p| p.presentation.is_none());
    assets.panel(if outdoor_idle { 222 } else { 220 }, layout::MESSAGE);
    if outdoor_idle && let Some(warrior) = state.warriors.get(ui.selected) {
        let points = warrior.record().upgrade_points();
        assets.text(&points.to_string(), 215., 528., 14, layout::RED_COLOR);
    }
    if state.phase == Phase::Combat {
        assets.panel(153, Rect::new(468., 449., 332., 89.));
        assets.panel(156, Rect::new(568., 538., 232., 50.));
    } else {
        assets.panel(176, Rect::new(468., 449., 332., 139.));
    }
    assets.panel(224, layout::INFORMATION_PICTURE);
    if state.phase != Phase::Combat && ui.large_field() {
        draw_strips(assets);
    }
    let selected = hud::roster(state, assets, ui, controls);
    hud::clock(state, assets);
    if state.phase == Phase::Exploration {
        hud::party_effects(state, assets);
    }
    let mission_ready = state.phase != Phase::SquadSelection;
    let (items_rect, conditions_rect) = if state.phase == Phase::Combat {
        (layout::COMBAT_ITEMS, layout::COMBAT_CONDITIONS)
    } else {
        (
            assets.main_controls[&control::SHOW_ITEMS],
            assets.main_controls[&control::SHOW_CONDITIONS],
        )
    };
    let shown = (state.phase == Phase::Combat)
        .then(|| ui.combat_view.shown(state).unwrap_or(selected as i16));
    if let Some(body) = shown {
        draw_combat_information(content, state, assets, ui, body);
    }
    // Items and Conditions open the pop-up of the creature in the panel.
    let creature = shown.filter(|body| *body >= 10);
    for (rect, inspection) in [
        (
            items_rect,
            creature.map_or(Inspection::Items, Inspection::CreatureItems),
        ),
        (
            conditions_rect,
            creature.map_or(Inspection::Conditions, Inspection::CreatureConditions),
        ),
    ] {
        let action = Action::Open(inspection);
        controls.push(Control {
            rect,
            enabled: mission_ready && crate::input::available(state, selected, &action),
            action,
        });
    }
    selected
}

/// The 800 by 600 window's strips outside combat: one under the field and two along the bottom
/// of the screen, the second cut off at the screen's right edge.
///
/// Original: updatemain
fn draw_strips(assets: &Assets) {
    for (x, y) in [(0., 436.), (0., 589.)] {
        assets.panel(layout::STRIP, Rect::new(x, y, 480., 11.));
    }
    assets.panel_part(
        layout::STRIP,
        Rect::new(0., 0., 320., 11.),
        Rect::new(480., 589., 320., 11.),
    );
}

/// The combat control strip: capture and Psi availability, the turn buttons,
/// automatic-mode controls and the playing spell's panel.
fn combat_controls_strip(
    state: &Session,
    assets: &Assets,
    ui: &UiState,
    selected: usize,
    controls: &mut Vec<Control>,
) {
    let strip = ui.strip.get();
    assets.panel(
        if strip.capture.is_some() {
            CAPTURE_PICT
        } else {
            layout::DISABLED_CONTROL_PICT
        },
        assets.main_controls[&control::REPAIR],
    );
    if let Some(member) = strip.capture {
        hud::capture_skills(state, assets, member);
    }
    psi_control(assets, strip);
    let mut buttons = crate::combat_controls::buttons(state, selected);
    for button in &mut buttons {
        match button.action {
            Action::Open(Inspection::Weapons) => {
                button.rect = assets.main_controls[&control::CHANGE_WEAPON]
            }
            Action::Application(crate::application::ApplicationAction::CombatInformation(_)) => {
                button.rect = assets.main_controls[&control::MONSTER_INFO]
            }
            _ => {}
        }
    }
    if let Some(body) = ui.combat_view.selected(state) {
        for button in &mut buttons {
            if let Action::Application(crate::application::ApplicationAction::CombatInformation(
                selected,
            )) = &mut button.action
            {
                *selected = body;
            }
        }
    }
    // combat and combatchoice call downbutton(1) over the clicked button's hit
    // rectangle and upbutton(1) once its action ends.
    if let Some(point) = ui.held_pointer
        && let Some(button) = buttons
            .iter()
            .find(|button| button.enabled && button.rect.contains(point))
    {
        super::bevel::draw_pressed(assets, button.rect);
    }
    controls.extend(buttons);
    crate::combat_controls::draw_automatic(state, assets, controls);
    ui.inventory.draw_load_popup(assets, controls);
    if let Some(playback) = &ui.playback {
        super::spell_panel::draw(assets, playback);
    }
}

/// The Psi control: its own picture, or the greyed control while the warrior cannot cast or a
/// spell is being aimed.
///
/// Original: updatecontrols
fn psi_control(assets: &Assets, strip: super::ControlStrip) {
    assets.panel(
        if strip.psi_greyed {
            layout::DISABLED_CONTROL_PICT
        } else {
            PSI_PICT
        },
        assets.main_controls[&control::SCAN],
    );
}

/// The outdoor control strip: the context button (clinic, shop or crate)
/// and the field buttons, greyed when unavailable.
fn field_controls_strip(
    state: &Session,
    assets: &Assets,
    ui: &UiState,
    selected: usize,
    controls: &mut Vec<Control>,
) {
    let context = assets.main_controls[&control::REPAIR];
    if state
        .field_controls
        .as_ref()
        .and_then(|c| c.clinic)
        .is_some()
    {
        assets.panel(200, context);
    } else if state.shop_access.is_some() {
        assets.panel(225, context);
    } else {
        assets.panel(208, context);
    }
    for (id, action) in crate::input::field_buttons(state) {
        let rect = assets.main_controls[&id];
        let enabled = crate::input::available(state, selected, &action);
        if id == control::SCAN {
            psi_control(assets, ui.strip.get());
        } else if !enabled {
            assets.panel(layout::DISABLED_CONTROL_PICT, rect);
        }
        controls.push(Control {
            rect,
            enabled,
            action,
        });
    }
    if state.warriors.len() < 2 {
        assets.panel(
            layout::DISABLED_CONTROL_PICT,
            assets.main_controls[&control::TRADE],
        );
    }
}

/// The open scenario presentation in the message area, followed by a
/// Continue button for the presentations that wait on one.
fn draw_story_presentation(
    content: &Content,
    state: &Session,
    assets: &Assets,
    ui: &UiState,
    controls: &mut Vec<Control>,
) {
    let Some(p) = state
        .exploration
        .as_ref()
        .and_then(|p| p.presentation.as_ref())
    else {
        return;
    };
    let placement = crate::placement::Placement::new(ui.large_field());
    let needs_continue = match p {
        Presentation::Messages { pages, .. } => {
            if state.phase == Phase::Combat {
                assets.panel(221, layout::MESSAGE);
            }
            controls.clear();
            if let Some((_, text)) = pages.first() {
                assets.wrapped_color(
                    &authored_text(text, state),
                    layout::MESSAGE_TEXT,
                    12,
                    crate::assets::line_height(12),
                    YELLOW,
                );
            }
            false
        }
        Presentation::Dialogue { text, .. } => {
            story_message(state, assets, text, controls);
            false
        }
        Presentation::Question { text, .. } => {
            story_message(state, assets, text, controls);
            crate::story_dialogs::question_strip(content, state, assets, placement, controls);
            false
        }
        Presentation::Avoidance { text, .. } => {
            story_message(state, assets, text, controls);
            crate::story_dialogs::plain_question_strip(
                assets,
                placement,
                Action::Command(Command::Choose { answer: true }),
                Action::Command(Command::Choose { answer: false }),
                controls,
            );
            false
        }
        Presentation::BoatQuestion { boarding } => {
            crate::story_dialogs::question(
                assets,
                &assets.questions[if *boarding { 14 } else { 13 }],
                Action::Command(Command::Choose { answer: true }),
                Action::Command(Command::Choose { answer: false }),
                controls,
            );
            false
        }
        Presentation::Menu { id, text, labels } => {
            crate::story_dialogs::menu(
                state,
                assets,
                ui,
                placement,
                *id,
                &authored_text(text, state),
                labels,
                controls,
            );
            false
        }
        Presentation::WarriorChoice { .. } => {
            controls.clear();
            crate::story_dialogs::portraits(state, assets, controls, |index| {
                (state.warriors[index].stamina().unwrap_or(0) > 0)
                    .then_some(Action::Command(Command::ChooseWarrior { index }))
            });
            false
        }
        Presentation::PartyPick { unconscious, .. } => {
            controls.clear();
            crate::story_dialogs::portraits(state, assets, controls, |index| {
                (*unconscious || state.warriors[index].stamina().unwrap_or(0) > 0)
                    .then_some(Action::Command(Command::ChooseWarrior { index }))
            });
            // getchoice draws each pick's countdown number, cicn 2200 + n.
            for (member, pick) in state.globals.party_track.iter().enumerate() {
                if let Some(icon) = (*pick > 0)
                    .then(|| assets.icons.get(&(2200 + pick)))
                    .flatten()
                {
                    draw_texture(icon, 499., 29. + member as f32 * 50., WHITE);
                }
            }
            false
        }
        Presentation::StageChange { .. } => {
            crate::story_dialogs::question(
                assets,
                assets.questions.get(7).map_or("", String::as_str),
                Action::Command(Command::Choose { answer: true }),
                Action::Command(Command::Choose { answer: false }),
                controls,
            );
            false
        }
        Presentation::Prologue { .. } => true,
        Presentation::Typed { text, .. } => {
            crate::story_dialogs::typed(
                content,
                state,
                assets,
                ui,
                &authored_text(text, state),
                controls,
            );
            false
        }
        Presentation::Loot | Presentation::Shop => true,
        Presentation::Clinic { .. } => false,
        Presentation::Survivors | Presentation::ScriptPause | Presentation::Note { .. } => false,
        Presentation::ClinicEntry { .. } => true,
    };
    if needs_continue {
        let keep_spells =
            matches!(p, Presentation::Loot) && centurions_core::needs_spell_confirmation(state);
        button(
            assets,
            controls,
            "Continue",
            layout::CONTINUE,
            !state.booty_list.iter().any(|i| i.id() != 0),
            Action::Command(if keep_spells {
                Command::BeginPromotion
            } else {
                Command::Continue
            }),
        );
    }
}

/// A screen that replaces the game's controls: shop, collection, clinic,
/// survivors, encounter actions or an inspection page. Returns true when the
/// frame's controls are complete.
fn draw_overlay(
    content: &Content,
    state: &Session,
    assets: &Assets,
    ui: &UiState,
    controls: &mut Vec<Control>,
) -> bool {
    if state.encounter_actions.is_none() {
        ui.ticked_actions.set([false; 8]);
    }
    if state
        .exploration
        .as_ref()
        .is_some_and(|p| p.presentation == Some(Presentation::Shop))
    {
        ui.inventory.draw(
            content,
            state,
            assets,
            ui.preferences.enabled(crate::preferences::pref::APPEND_MOS),
            ui.held_pointer,
            controls,
        );
        return true;
    }
    if crate::collection::active(state, ui) && state.promotion.is_none() {
        crate::collection::draw(content, state, assets, ui, controls);
        if ui.inventory.loot_information_open() {
            ui.inventory
                .draw_loot_information(content, state, assets, controls);
        }
        return true;
    }
    if let Some(Presentation::Clinic { member, percent }) = state
        .exploration
        .as_ref()
        .and_then(|p| p.presentation.as_ref())
    {
        controls.clear();
        draw_clinic(
            state,
            assets,
            crate::placement::Placement::new(ui.large_field()),
            *member,
            *percent,
            ui.preferences.enabled(crate::preferences::pref::APPEND_MOS),
            controls,
        );
        if ui.inspection.is_none() {
            return true;
        }
    }
    if state
        .exploration
        .as_ref()
        .is_some_and(|position| position.presentation == Some(Presentation::Survivors))
    {
        controls.clear();
        draw_survivors(state, assets, controls);
        return true;
    }
    if let Some(selected) = state.encounter_actions {
        draw_encounter_actions(content, state, assets, ui, selected, controls);
        return true;
    }
    if let Some(inspection) = ui.inspection {
        if crate::status_popup::active(ui) {
            controls.clear();
            crate::status_popup::draw(state, assets, ui, controls);
            return true;
        }
        if inspection == Inspection::Specials {
            return true;
        }
        if inspection == Inspection::Items {
            ui.inventory.draw(
                content,
                state,
                assets,
                ui.preferences.enabled(crate::preferences::pref::APPEND_MOS),
                ui.held_pointer,
                controls,
            );
            return true;
        }
        if inspection == Inspection::Weapons {
            controls.clear();
            crate::combat_controls::draw_weapons(state, assets, ui, controls);
            return true;
        }
        if inspection == Inspection::Psi {
            let inspected = crate::acting::acting_warrior(state, ui.selected);
            crate::scan_picker::draw(content, state, assets, ui, inspected, controls);
            return true;
        }
    }
    false
}

/// Dialog 148, the physical-action selection with its checkboxes, at the right beside the squad
/// rows. Each box first shows the box picture; a ticked box shows the tick inside it, and a box
/// ticked and then cleared shows the empty box picture inside it.
///
/// Original: actionpicker
fn draw_encounter_actions(
    content: &Content,
    state: &Session,
    assets: &Assets,
    ui: &UiState,
    selected: [bool; 8],
    controls: &mut Vec<Control>,
) {
    controls.clear();
    let origin = crate::placement::Placement::new(ui.large_field()).action_picker();
    let item = |number: usize| assets.dialog_rect_at(148, number, origin);
    assets.draw_dialog_at(148, origin);
    let mut ticked = ui.ticked_actions.get();
    if let Ok(record) = centurions_core::typed_record(state, content) {
        for (index, chosen) in selected.into_iter().enumerate() {
            assets.panel(156, item(index + 9));
            let checkbox = item(index + 1);
            assets.panel(179, checkbox);
            ticked[index] |= chosen;
            let inside = Rect::new(
                checkbox.x + 2.,
                checkbox.y + 2.,
                checkbox.w - 4.,
                checkbox.h - 4.,
            );
            if chosen {
                assets.panel(layout::TICKED_BOX, inside);
            } else if ticked[index] {
                assets.panel(layout::EMPTY_BOX, inside);
            }
            let label = TypedEncounterRecord(&record).action_label(index);
            let text =
                centurions_content::ui::c_string(&label[1..1 + usize::from(label[0]).min(39)]);
            assets.dialog_text(&text, item(index + 19));
        }
    }
    ui.ticked_actions.set(ticked);
    for number in 9..=18 {
        controls.push(Control {
            rect: item(number),
            enabled: true,
            action: Action::Command(Command::EncounterActionControl {
                item: number as u16,
            }),
        });
    }
}
