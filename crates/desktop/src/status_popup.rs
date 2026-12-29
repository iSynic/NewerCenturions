//! The condition, modifier, item and creature pop-ups, as showcondition and showcondition2 show
//! them.
use crate::{
    assets::Assets,
    inventory::InventoryAction,
    presentation::{Action, Control, Inspection, UiState},
};
use centurions_content::{InventoryRecord, word};
use centurions_core::{Command, Session};
use macroquad::prelude::*;

/// The rows shown at once.
const VISIBLE_ROWS: usize = 30;
/// The height of each row.
const ROW_HEIGHT: f32 = 18.;

/// Whether the conditions, modifiers or creature list is open.
pub fn active(ui: &UiState) -> bool {
    matches!(
        ui.inspection,
        Some(
            Inspection::Conditions
                | Inspection::Modifiers
                | Inspection::CreatureConditions(_)
                | Inspection::CreatureItems(_)
        )
    )
}

/// Whether the open list is a creature's.
fn creature(ui: &UiState) -> bool {
    matches!(
        ui.inspection,
        Some(Inspection::CreatureConditions(_) | Inspection::CreatureItems(_))
    )
}

/// How many rows a second the list scrolls while the pointer rests on its top or bottom row.
const SCROLL_RATE: f64 = 15.;

/// While the button is held on the top or bottom row of a list longer than the screen, the list
/// scrolls toward the rows hidden on that side, as a menu does.
///
/// Original: showcondition, showcondition2
pub fn scroll(state: &Session, assets: &Assets, ui: &mut UiState) {
    let Some(pointer) = ui.held_pointer else {
        return;
    };
    let rows = rows(state, assets, ui);
    let rect = frame(assets, &rows, left(ui));
    let first = ui.page.min(rows.len().saturating_sub(VISIBLE_ROWS));
    let visible = rows.len().min(VISIBLE_ROWS);
    let direction = match row_at(rect, visible, pointer) {
        Some(0) if first > 0 => -1,
        Some(row) if row + 1 == visible && first + visible < rows.len() => 1,
        _ => return,
    };
    let now = get_time();
    let step = |time: f64| (time * SCROLL_RATE) as i64;
    if step(now) != step(now - f64::from(get_frame_time())) {
        ui.page = first.saturating_add_signed(direction);
    }
}

/// The list is a pop-up menu held open by the button that opened it: releasing the button closes
/// it, whatever row it is released over, and no key closes it.
///
/// Original: showcondition, showcondition2
pub fn input() -> Option<Action> {
    is_mouse_button_released(MouseButton::Left).then_some(Action::Close)
}

/// The left edge of the open list: showcondition2 opens a creature's list ten pixels further left
/// than showcondition opens a warrior's.
fn left(ui: &UiState) -> f32 {
    if creature(ui) { 40. } else { 50. }
}

/// The visible row of a list framed by `rect` that lies under `pointer`.
fn row_at(rect: Rect, visible: usize, pointer: Vec2) -> Option<usize> {
    if !rect.contains(pointer) {
        return None;
    }
    let row = ((pointer.y - rect.y - 4.) / ROW_HEIGHT).floor();
    (row >= 0. && (row as usize) < visible).then_some(row as usize)
}

/// One line of the list: a warrior's name, a condition or an item, with its portrait, check mark
/// and timing.
pub(crate) struct Row {
    text: String,
    portrait: Option<i16>,
    icon: Option<i16>,
    checked: bool,
    timed: bool,
}

/// The lines of a creature's list: its name and icon, then one line for each
/// condition it is under or each item it carries, a carried item checked when its
/// word is negative.
///
/// Original: showcondition2
fn creature_rows(state: &Session, assets: &Assets, body: i16, items: bool) -> Vec<Row> {
    let Some(monster) = state
        .combat
        .as_ref()
        .and_then(|combat| combat.roster.records.get(usize::try_from(body - 10).ok()?))
        .map(|monster| monster.record())
    else {
        return Vec::new();
    };
    let row = |text: String, checked: bool| Row {
        text,
        portrait: None,
        icon: None,
        checked,
        timed: false,
    };
    let mut rows = vec![Row {
        icon: monster.icon().ok(),
        ..row(monster.name().unwrap_or_default(), false)
    }];
    if items {
        for slot in 0..6 {
            let item = monster.item(slot).unwrap_or(0);
            if item != 0 {
                rows.push(row(assets.name(item.wrapping_abs()), item < 0));
            }
        }
    } else {
        for index in (0..40).filter(|index| monster.condition_duration(*index) != 0) {
            rows.push(row(
                assets.conditions.get(index).cloned().unwrap_or_default(),
                false,
            ));
        }
    }
    rows
}

/// Which of showcondition's lists a warrior list shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum List {
    /// Mode 0: each condition, timed ones with their duration.
    Conditions,
    /// Mode 1: each item carried, the worn ones checked.
    Items,
    /// Mode 2: each nonzero modifier.
    Modifiers,
}

/// The lines of the creature list, or of the conditions or modifiers list for the squad.
fn rows(state: &Session, assets: &Assets, ui: &UiState) -> Vec<Row> {
    match ui.inspection {
        Some(Inspection::CreatureConditions(body)) => creature_rows(state, assets, body, false),
        Some(Inspection::CreatureItems(body)) => creature_rows(state, assets, body, true),
        Some(Inspection::Modifiers) => {
            warrior_rows(state, assets, 0..state.warriors.len(), List::Modifiers)
        }
        _ => warrior_rows(state, assets, 0..state.warriors.len(), List::Conditions),
    }
}

/// The items of a warrior's hundred slots that hold one, in slot order.
pub(crate) fn carried(warrior: &centurions_content::Warrior) -> Vec<InventoryRecord> {
    (0..100)
        .map(|slot| warrior.record().inventory_slot(slot))
        .filter(|item| item.id() != 0)
        .collect()
}

/// The lines of one of showcondition's lists for the given members: each member's name with
/// the portrait, then the member's conditions, items or modifiers.
///
/// Original: showcondition
pub(crate) fn warrior_rows(
    state: &Session,
    assets: &Assets,
    members: impl IntoIterator<Item = usize>,
    list: List,
) -> Vec<Row> {
    let mut rows = Vec::new();
    let modifiers = list == List::Modifiers;
    let labels = assets
        .character_strings
        .get(&132)
        .and_then(|bytes| centurions_content::ui::string_list(bytes).ok())
        .unwrap_or_default();
    let duration = assets
        .game_text
        .text(crate::game_strings::DURATION_LABEL, false)
        .unwrap_or_default();
    for warrior in members
        .into_iter()
        .filter_map(|member| state.warriors.get(member))
    {
        rows.push(Row {
            text: warrior.name.clone(),
            portrait: warrior.record().portrait().ok(),
            icon: None,
            checked: false,
            timed: false,
        });
        if list == List::Items {
            for item in carried(warrior) {
                rows.push(Row {
                    text: assets.name(item.id()),
                    portrait: None,
                    icon: None,
                    checked: item.equipped() != 0,
                    timed: false,
                });
            }
            continue;
        }
        let names = if modifiers {
            &labels
        } else {
            &assets.conditions
        };
        for (index, label) in names
            .iter()
            .take(if modifiers { 12 } else { 40 })
            .enumerate()
        {
            let offset = if modifiers { 0xae } else { 0x5e };
            let value = word(&warrior.bytes, offset + index * 2).unwrap_or(0);
            if value == 0 || label.is_empty() {
                continue;
            }
            let text = if modifiers {
                format!("{value:+} {label}")
            } else if value > 0 {
                format!("{label}{duration}{value}")
            } else {
                label.clone()
            };
            rows.push(Row {
                text,
                portrait: None,
                icon: None,
                checked: !modifiers && value < 0,
                timed: !modifiers && value > 0,
            });
        }
    }
    rows
}

/// Draws the list in a pop-up, a page at a time, the row under the held button highlighted.
///
/// Original: showcondition, showcondition2
pub fn draw(state: &Session, assets: &Assets, ui: &UiState, controls: &mut Vec<Control>) {
    let rows = rows(state, assets, ui);
    // PopUpMenuSelect opens at left 50, top 400, or at left 40 for a creature.
    let rect = draw_rows(assets, &rows, ui.page, left(ui), ui.held_pointer);
    controls.push(Control {
        rect,
        enabled: true,
        action: Action::Close,
    });
}

/// Where a list with its left edge at `left` lies, kept inside the game port.
fn frame(assets: &Assets, rows: &[Row], left: f32) -> Rect {
    let visible = rows.len().min(VISIBLE_ROWS);
    let width = (rows
        .iter()
        .map(|row| measure_text(&row.text, Some(&assets.menu_font), 12, 1.).width)
        .fold(160., f32::max)
        + 52.)
        .min(744.);
    let height = visible as f32 * ROW_HEIGHT + 8.;
    Rect::new(left, 420_f32.min(598. - height), width, height)
}

/// Draws a list a page at a time from row `page`, its left edge at `left`, keeping it inside the
/// game port, with the row under `pointer` highlighted, and returns where it lies.
fn draw_rows(assets: &Assets, rows: &[Row], page: usize, left: f32, pointer: Option<Vec2>) -> Rect {
    let first = page.min(rows.len().saturating_sub(VISIBLE_ROWS));
    let visible = rows.len().min(VISIBLE_ROWS);
    let rect = frame(assets, rows, left);
    let highlighted = pointer.and_then(|pointer| row_at(rect, visible, pointer));
    draw_rectangle(rect.x + 3., rect.y + 3., rect.w, rect.h, BLACK);
    draw_rectangle(
        rect.x,
        rect.y,
        rect.w,
        rect.h,
        Color::from_rgba(238, 238, 238, 255),
    );
    draw_rectangle_lines(rect.x, rect.y, rect.w, rect.h, 1., BLACK);
    for (index, row) in rows.iter().skip(first).take(visible).enumerate() {
        let y = rect.y + 4. + index as f32 * ROW_HEIGHT;
        // The row under the pointer is drawn inverted, as the Menu Manager hilites an item.
        let ink = if highlighted == Some(index) {
            draw_rectangle(rect.x + 1., y, rect.w - 2., ROW_HEIGHT, BLACK);
            WHITE
        } else {
            BLACK
        };
        if let Some(image) = row.portrait.and_then(|id| assets.portraits.get(&id)) {
            crate::assets::texture_in(image, Rect::new(rect.x + 17., y, 16., 16.));
        }
        if let Some(image) = row.icon.and_then(|id| assets.icons.get(&id)) {
            crate::assets::texture_in(image, Rect::new(rect.x + 17., y, 16., 16.));
        }
        if row.checked {
            assets.menu_text("✓", rect.x + 5., y + 13., 12, ink);
        } else if row.timed {
            // SetItemMark(-41), MacRoman 215.
            assets.menu_text("◊", rect.x + 5., y + 13., 12, ink);
        }
        assets.menu_text(&row.text, rect.x + 38., y + 13., 12, ink);
    }
    let center = rect.x + rect.w / 2.;
    if first > 0 {
        draw_triangle(
            vec2(center, rect.y + 1.),
            vec2(center - 3., rect.y + 4.),
            vec2(center + 3., rect.y + 4.),
            BLACK,
        );
    }
    if first + visible < rows.len() {
        draw_triangle(
            vec2(center, rect.bottom() - 1.),
            vec2(center - 3., rect.bottom() - 4.),
            vec2(center + 3., rect.bottom() - 4.),
            BLACK,
        );
    }
    rect
}

/// DLOG 143's user items over the Items window: 19 opens the conditions list and 25 the items
/// list.
const LIST_ITEMS: [(usize, List); 2] = [(19, List::Conditions), (25, List::Items)];
/// The sound of the conditions list closing.
const CLOSE_SOUND: i16 = 607;

/// showcondition's list opened over the Items window from DLOG 143.
pub(crate) struct ListMenu {
    member: usize,
    list: List,
    /// The Command key was held: every member is listed and a choice does nothing.
    every_member: bool,
    page: usize,
    /// The rows the list last drew.
    rows: std::cell::Cell<usize>,
}

/// The Items window's showcondition lists: the one open, and the user items already pressed,
/// whose raised edge stays.
#[derive(Default)]
pub(crate) struct Lists {
    pub(crate) open: Option<ListMenu>,
    raised: [bool; 2],
}

impl Lists {
    /// Opens the conditions or items list for the owner, or for every member while the Command
    /// key is held.
    ///
    /// Original: items, showcondition
    pub(crate) fn open(&mut self, member: usize, items: bool, every_member: bool) {
        self.open = Some(ListMenu {
            member,
            list: if items { List::Items } else { List::Conditions },
            every_member,
            page: 0,
            rows: std::cell::Cell::new(0),
        });
    }

    /// Moves the open list by `delta` rows.
    pub(crate) fn scroll(&mut self, delta: i32) {
        if let Some(menu) = self.open.as_mut() {
            let last = menu.rows.get().saturating_sub(VISIBLE_ROWS);
            menu.page = menu.page.saturating_add_signed(delta as isize).min(last);
        }
    }

    /// Closes the open list on menu item `choice` (0 when none was chosen). The items list goes
    /// to the rules, which wear or take off the item chosen and redraw the Items window's rows;
    /// the conditions list only plays the closing sound, which is returned instead.
    ///
    /// Original: items, showcondition
    pub(crate) fn close(&mut self, choice: usize) -> Result<Command, i16> {
        let Some(menu) = self.open.take() else {
            return Err(CLOSE_SOUND);
        };
        let pressed = LIST_ITEMS
            .iter()
            .position(|(_, list)| *list == menu.list)
            .unwrap_or(0);
        self.raised[pressed] = true;
        if menu.list != List::Items {
            return Err(CLOSE_SOUND);
        }
        Ok(Command::ChooseListedItem {
            warrior: menu.member,
            choice,
            every_member: menu.every_member,
        })
    }

    /// DLOG 143's user items 19 and 25 at the panel's `origin`: each opens its list, is drawn
    /// sunken while that list is open and raised once it has closed.
    ///
    /// Original: items, downbutton, upbutton
    pub(crate) fn draw_buttons(&self, assets: &Assets, origin: Vec2, controls: &mut Vec<Control>) {
        for (index, (item, list)) in LIST_ITEMS.into_iter().enumerate() {
            let rect = assets.dialog_rect_at(143, item, origin);
            let open = self.open.as_ref().is_some_and(|menu| menu.list == list);
            if open || self.raised[index] {
                crate::presentation::bevel::draw_edge(assets, rect, !open);
            }
            controls.push(Control {
                rect,
                enabled: true,
                action: Action::Inventory(InventoryAction::ConditionList(list == List::Items)),
            });
        }
    }

    /// Draws the open list at PopUpMenuSelect's place, each row a menu item numbered from 1; a
    /// click anywhere else closes it with no choice.
    ///
    /// Original: showcondition
    pub(crate) fn draw_menu(&self, state: &Session, assets: &Assets, controls: &mut Vec<Control>) {
        let Some(menu) = &self.open else {
            return;
        };
        let members = if menu.every_member {
            0..state.warriors.len()
        } else {
            menu.member..menu.member + 1
        };
        let rows = warrior_rows(state, assets, members, menu.list);
        menu.rows.set(rows.len());
        controls.push(Control {
            rect: Rect::new(0., 0., 800., 600.),
            enabled: true,
            action: Action::Inventory(InventoryAction::CloseConditionList),
        });
        let rect = draw_rows(assets, &rows, menu.page, 50., None);
        let first = menu.page.min(rows.len().saturating_sub(VISIBLE_ROWS));
        for index in 0..rows.len().min(VISIBLE_ROWS) {
            controls.push(Control {
                rect: Rect::new(
                    rect.x,
                    rect.y + 4. + index as f32 * ROW_HEIGHT,
                    rect.w,
                    ROW_HEIGHT,
                ),
                enabled: true,
                action: Action::Inventory(InventoryAction::ConditionRow(first + index + 1)),
            });
        }
    }
}
