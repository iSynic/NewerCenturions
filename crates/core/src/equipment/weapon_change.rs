//! The weapon menu: choosing which firearm or melee weapon a warrior wears.
use super::record_rules::{remove_silently, wear_slot};
use super::transactions::{events, mission};
use crate::{Event, RuleError, Session, items};
use centurions_content::Warrior;
use centurions_content::records::InventorySlots;

/// The class of a firearm.
const FIREARM: u8 = 15;
/// The class of a melee weapon.
const MELEE: u8 = 2;
/// The sound of a choice from the weapon menu.
const CHOICE_SOUND: i16 = 405;

/// The weapon menu's choices: the slots holding firearms, then those holding melee weapons, each
/// in pack order through the slot just past the last item. A class read with either sign counts.
///
/// Original: changeweapon
pub fn weapon_menu(warrior: &Warrior) -> Result<Vec<usize>, RuleError> {
    let count = InventorySlots(&warrior.bytes).count()?;
    let mut slots = vec![];
    if count < 0 {
        return Ok(slots);
    }
    for class in [FIREARM, MELEE] {
        for slot in 0..=count as usize {
            let kind = InventorySlots(&warrior.bytes).slot(slot)?.category_code() as i8;
            if kind.unsigned_abs() == class {
                slots.push(slot);
            }
        }
    }
    Ok(slots)
}

/// Whether the menu marks a listed slot: it is worn and holds the warrior's worn firearm (for a
/// firearm row) or worn melee weapon (for a melee row).
///
/// Original: changeweapon
pub fn weapon_marked(warrior: &Warrior, slot: usize) -> Result<bool, RuleError> {
    let item = InventorySlots(&warrior.bytes).slot(slot)?;
    let worn = if (item.category_code() as i8).unsigned_abs() == FIREARM {
        warrior.record().equipped_weapon()?
    } else {
        warrior.record().melee_weapon()?
    };
    Ok(item.equipped() != 0 && item.id() == worn)
}

/// The last marked slot of each class: the firearm's, then the melee weapon's.
///
/// Original: changeweapon
pub fn worn_weapons(warrior: &Warrior) -> Result<(Option<usize>, Option<usize>), RuleError> {
    let mut worn = (None, None);
    for slot in weapon_menu(warrior)? {
        if !weapon_marked(warrior, slot)? {
            continue;
        }
        let kind = InventorySlots(&warrior.bytes).slot(slot)?.category_code() as i8;
        if kind.unsigned_abs() == FIREARM {
            worn.0 = Some(slot);
        } else {
            worn.1 = Some(slot);
        }
    }
    Ok(worn)
}

/// The refusal for a worn firearm or melee weapon with no worn slot of its id, which a wear
/// refused for want of charge or shield energy leaves; the original would take off the slot
/// before the first.
fn unworn_weapon() -> RuleError {
    RuleError::Unsupported {
        action: "equipment.weapon",
        dependency: "a worn weapon word with no worn slot, left by a charge or shield-energy refusal",
    }
}

/// Changes the warrior's weapon from the menu. Building the menu loads each weapon listed, so
/// with no choice the last one listed stays loaded. A choice sounds; the worn firearm or melee
/// weapon of the chosen class comes off without a sound, then the choice is worn, coming off
/// and going on again when it is still worn. In a battle
/// the wear is told nothing and costs its own action point when it succeeds, and the change
/// costs one more and tidies the pack. Returns whether the caller should tidy the pack again:
/// always after a choice in a battle, otherwise when the wear took the item's place.
///
/// Original: changeweapon
pub(crate) fn change_weapon(
    state: &mut Session,
    content: &centurions_content::Content,
    member: usize,
    choice: Option<usize>,
) -> Result<(Vec<Event>, bool), RuleError> {
    let warrior = state
        .warriors
        .get(member)
        .ok_or("weapon warrior outside squad")?;
    let listed = weapon_menu(warrior)?;
    let removal = match choice {
        None => None,
        Some(slot) if !listed.contains(&slot) => return Err("weapon menu slot invalid".into()),
        Some(slot) => {
            let (firearm, melee) = worn_weapons(warrior)?;
            match InventorySlots(&warrior.bytes).slot(slot)?.category_code() {
                MELEE if warrior.record().melee_weapon()? != 0 => {
                    Some(melee.ok_or_else(unworn_weapon)?)
                }
                FIREARM if warrior.record().equipped_weapon()? != 0 => {
                    Some(firearm.ok_or_else(unworn_weapon)?)
                }
                _ => None,
            }
        }
    };
    let land = mission(state, content)?;
    for &slot in &listed {
        let id = InventorySlots(&state.warriors[member].bytes)
            .slot(slot)?
            .id();
        state.load_item(content, id)?;
    }
    let Some(slot) = choice else {
        return Ok((vec![], false));
    };
    let mut effects = vec![Event::Sound {
        resource_id: CHOICE_SOUND,
    }];
    let in_combat = state.combat.is_some();
    if let Some(old) = removal {
        let mut removed = remove_silently(
            &state.warriors[member],
            content,
            land,
            old,
            Some(&state.globals.inventory_record),
        )?;
        state.apply_equipment_globals(&removed.global_writes)?;
        if let Some(record) = removed.record.take() {
            state.globals.inventory_record = record;
        }
        if removed.changed {
            state.globals.health_context.affected[member] = 1;
        }
        effects.extend(events(vec![], removed.warnings));
        state.warriors[member] = removed.warrior;
    }
    let before = state.warriors[member].clone();
    let id = InventorySlots(&before.bytes).slot(slot)?.id();
    let mut worn = wear_slot(
        &state.warriors[member],
        content,
        land,
        slot,
        in_combat,
        Some(&state.globals.inventory_record),
        !in_combat,
    )?;
    state.apply_equipment_globals(&worn.global_writes)?;
    if let Some(record) = worn.record.take() {
        state.globals.inventory_record = record;
    }
    effects.extend(events(
        worn.sounds_before_level_message().to_vec(),
        worn.warnings.clone(),
    ));
    effects.extend(worn.level_message());
    // A worn item the wear's own search took off is marked as removeitem marks it, whatever the
    // wear then does.
    let count = InventorySlots(&before.bytes).count()?.max(0) as usize;
    let mut removed = false;
    for index in 0..=count {
        removed |= InventorySlots(&before.bytes).slot(index)?.equipped() != 0
            && InventorySlots(&worn.warrior.bytes).slot(index)?.equipped() == 0;
    }
    if removed || InventorySlots(&worn.warrior.bytes).slot(slot)?.equipped() != 0 {
        state.globals.health_context.affected[member] = 1;
    }
    state.warriors[member] = worn.warrior;
    state.load_item(content, id)?;
    if !in_combat {
        return Ok((effects, worn.claimed));
    }
    let warrior = &mut state.warriors[member];
    let points = warrior.record().action_points()?.wrapping_sub(1);
    warrior.record_mut().set_action_points(points);
    items::compact(warrior)?;
    Ok((effects, true))
}
