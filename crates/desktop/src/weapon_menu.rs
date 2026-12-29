//! changeweapon's menu, shared by the Items window's Weapon button and the combat change-weapon
//! control: its rows and their drawing.
use crate::{
    assets::Assets,
    presentation::{Action, Control},
};
use centurions_content::{InventoryRecord, Warrior, records::InventorySlots};
use centurions_core::RuleError;
use macroquad::prelude::*;

/// The height of a row in the weapon menu.
pub(crate) const ROW: f32 = 18.;

/// A row of the weapon menu: a heading has no slot.
pub(crate) struct Row {
    pub label: String,
    pub slot: Option<usize>,
    pub marked: bool,
}

/// The menu's heading over the firearms or the melee weapons.
///
/// Original: changeweapon
fn heading(assets: &Assets, firearms: bool) -> Row {
    let address = if firearms { 0x403d28 } else { 0x403cfc };
    Row {
        label: assets.game_text.text(address, true).unwrap_or_default(),
        slot: None,
        marked: false,
    }
}

/// A weapon's label: its name, then for a firearm its rounds and for a melee weapon with uses left
/// its uses.
///
/// Original: changeweapon
fn label(assets: &Assets, item: &InventoryRecord) -> String {
    let firearm = (item.category_code() as i8).unsigned_abs() == 15;
    let amount = i16::from_be_bytes([item.0[2], item.0[3]]);
    let mut label = assets.name(item.id());
    if firearm || amount > 0 {
        let text = |address| assets.game_text.text(address, false).unwrap_or_default();
        let (prefix, suffix) = if firearm {
            (text(0x403d22), text(0x403d1c))
        } else {
            (text(0x403cfa), text(0x403cf4))
        };
        label.push_str(&format!("{prefix}{amount}{suffix}"));
    }
    label
}

/// The menu's rows: the firearms heading and each firearm, then the melee heading and each melee
/// weapon, both headings always shown; every row holding the worn firearm or melee weapon, worn,
/// is checked.
///
/// Original: changeweapon
pub(crate) fn rows(warrior: &Warrior, assets: &Assets) -> Result<Vec<Row>, RuleError> {
    let slots = centurions_core::equipment::weapon_menu(warrior)?;
    let mut rows = vec![heading(assets, true)];
    let mut melee = false;
    for slot in slots {
        let item = InventorySlots(&warrior.bytes).slot(slot)?;
        if !melee && (item.category_code() as i8).unsigned_abs() != 15 {
            rows.push(heading(assets, false));
            melee = true;
        }
        rows.push(Row {
            label: label(assets, &item),
            slot: Some(slot),
            marked: centurions_core::equipment::weapon_marked(warrior, slot)?,
        });
    }
    if !melee {
        rows.push(heading(assets, false));
    }
    Ok(rows)
}

/// The size of the menu drawn with these rows.
pub(crate) fn size(assets: &Assets, rows: &[Row]) -> Vec2 {
    let width = rows
        .iter()
        .map(|row| measure_text(&row.label, Some(&assets.menu_font), 12, 1.).width + 40.)
        .fold(160., f32::max)
        .min(600.);
    vec2(width, rows.len() as f32 * ROW + 4.)
}

/// Draws the menu with its top left at `at`; a weapon's row takes the action `choose` gives its
/// slot, and a heading is grey.
pub(crate) fn draw(
    assets: &Assets,
    rows: &[Row],
    at: Vec2,
    controls: &mut Vec<Control>,
    choose: impl Fn(usize) -> Action,
) {
    let size = size(assets, rows);
    draw_rectangle(at.x + 3., at.y + 3., size.x, size.y, BLACK);
    draw_rectangle(
        at.x,
        at.y,
        size.x,
        size.y,
        Color::from_rgba(238, 238, 238, 255),
    );
    draw_rectangle_lines(at.x, at.y, size.x, size.y, 1., BLACK);
    for (index, row) in rows.iter().enumerate() {
        let rect = Rect::new(at.x + 1., at.y + 2. + index as f32 * ROW, size.x - 2., ROW);
        let color = if row.slot.is_some() { BLACK } else { GRAY };
        if row.marked {
            assets.menu_text("✓", rect.x + 4., rect.y + 13., 12, color);
        }
        assets.menu_text(&row.label, rect.x + 20., rect.y + 13., 12, color);
        if let Some(slot) = row.slot {
            controls.push(Control {
                rect,
                enabled: true,
                action: choose(slot),
            });
        }
    }
}
