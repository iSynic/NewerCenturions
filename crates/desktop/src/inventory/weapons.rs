//! changeweapon's MENU 1000 popup, from the Items window's Weapon button (CNTL 143).
use super::{Inventory, InventoryAction};
use crate::{
    assets::Assets,
    presentation::{Action, Control},
};
use centurions_core::{Command, Event, Session, feedback::GameFeedback};
use macroquad::prelude::*;

/// How far above the click the menu's marked firearm sits.
const RISE: f32 = 150.;

/// The weapon menu open for a warrior, rising from the point the Weapon button was pressed.
pub(super) struct Menu {
    warrior: usize,
    at: Vec2,
}

impl Inventory {
    /// Opens the weapon menu once the Weapon button's press has sounded, at the point it was
    /// pressed.
    ///
    /// Original: items, changeweapon
    pub(super) fn observe_weapon_press(&mut self, events: &[Event]) {
        let Some((warrior, at)) = self.weapon_press.take() else {
            return;
        };
        let help = Event::Feedback(GameFeedback::Tutorial {
            first: 60,
            last: 60,
        });
        if events.contains(&help) && events.contains(&Event::Sound { resource_id: 141 }) {
            self.weapons = Some(Menu { warrior, at });
        }
    }

    /// Carries out a choice in the weapon menu: a weapon's row, or anything else, which closes the
    /// menu with no choice.
    ///
    /// Original: changeweapon
    pub(super) fn handle_weapons(&mut self, action: InventoryAction) -> Option<Action> {
        let menu = self.weapons.take()?;
        let slot = match action {
            InventoryAction::WeaponItem(slot) => Some(slot),
            _ => None,
        };
        Some(Action::Command(Command::ChangeWeapon {
            warrior: menu.warrior,
            slot,
        }))
    }

    /// Draws the weapon menu: the firearms heading, each firearm with its rounds, the melee
    /// heading and each melee weapon with its uses when it has any; each row holding the worn
    /// firearm or melee weapon, worn, is checked. The row numbered by the worn firearm's slot plus one (the first row
    /// when none is worn) sits 150 pixels above the press.
    ///
    /// Original: changeweapon
    pub(super) fn draw_weapons(
        &self,
        state: &Session,
        assets: &Assets,
        controls: &mut Vec<Control>,
    ) {
        let Some(menu) = &self.weapons else {
            return;
        };
        let Some(warrior) = state.warriors.get(menu.warrior) else {
            return;
        };
        let (Ok(rows), Ok((firearm, _))) = (
            crate::weapon_menu::rows(warrior, assets),
            centurions_core::equipment::worn_weapons(warrior),
        ) else {
            return;
        };
        controls.push(Control {
            rect: Rect::new(0., 0., 800., 600.),
            enabled: true,
            action: Action::Inventory(InventoryAction::CloseWeapons),
        });
        let size = crate::weapon_menu::size(assets, &rows);
        // The menu takes the worn firearm's slot, counted from one, as the item to place.
        let marked = firearm.unwrap_or(0);
        let at = vec2(
            menu.at.x.min(800. - size.x).max(0.),
            (menu.at.y - RISE - marked as f32 * crate::weapon_menu::ROW)
                .min(600. - size.y)
                .max(crate::layout::MENU_BAR),
        );
        crate::weapon_menu::draw(assets, &rows, at, controls, |slot| {
            Action::Inventory(InventoryAction::WeaponItem(slot))
        });
    }
}
