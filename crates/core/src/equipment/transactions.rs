//! Moving items between warriors and the shop.
use super::record_rules::wear_slot;
use super::{
    collect_item, drop, item_definition, race_movement, remove_silently, unsupported, wear_silently,
};
use crate::{Event, Phase, Presentation, RuleError, Session, combat, items};
use centurions_content::mission::OpeningMission;
use centurions_content::records::ItemDefinition;
use centurions_content::{Content, InventoryRecord};

/// The scenario land the party is playing in.
pub(super) fn mission<'a>(
    state: &Session,
    content: &'a Content,
) -> Result<&'a OpeningMission, RuleError> {
    state
        .land(content)
        .ok_or_else(|| RuleError::Invalid("equipment mission missing".into()))
}

/// Checks that an item action is allowed: the warrior must be in the squad, no message may be
/// showing (the shop window leaves wearing and removing available) and, in battle, the warrior
/// must be the one acting, with an action point left when the action costs one.
pub(super) fn admission(state: &Session, warrior: usize, needs_ap: bool) -> Result<(), RuleError> {
    if warrior >= state.warriors.len() {
        return Err("inventory warrior outside squad".into());
    }
    if !matches!(state.phase, Phase::Exploration | Phase::Combat)
        || state.exploration.as_ref().is_some_and(|p| {
            p.presentation
                .as_ref()
                .is_some_and(|page| *page != Presentation::Shop)
        })
    {
        return Err(RuleError::Refused { feedback: vec![] });
    }
    if state.phase == Phase::Combat
        && state.combat.as_ref().and_then(combat::Combat::active_body) != Some(warrior as i16)
    {
        return Err(RuleError::Refused {
            feedback: vec![crate::feedback::GameFeedback::Warning { index: 10 }],
        });
    }
    if state.phase == Phase::Combat
        && needs_ap
        && state.warriors[warrior].record().action_points()? < 1
    {
        return Err(RuleError::Refused { feedback: vec![] });
    }
    Ok(())
}

/// Turns the sounds and warnings of an item action into events.
pub(super) fn events(sounds: Vec<i16>, warnings: Vec<i16>) -> Vec<Event> {
    sounds
        .into_iter()
        .map(|resource_id| Event::Sound { resource_id })
        .chain(
            warnings
                .into_iter()
                .map(|warning| Event::CollectionRejected { warning }),
        )
        .collect()
}

/// Moves an owned item: the destination collects it before the source drops it.
///
/// Original: moveicon
pub fn transfer(
    state: &mut Session,
    content: &Content,
    from: usize,
    to: usize,
    slot: usize,
) -> Result<Vec<Event>, RuleError> {
    if state.phase == Phase::Combat
        && state.combat.as_ref().and_then(combat::Combat::active_body) != Some(from as i16)
    {
        return Err(RuleError::Refused { feedback: vec![] });
    }
    admission(state, from, false)?;
    let shop = state
        .exploration
        .as_ref()
        .is_some_and(|p| p.presentation == Some(Presentation::Shop));
    // In a shop only the second owner's pack, shown in place of the stock, trades with the left.
    let second = state.globals.second_owner.map(usize::from);
    if from == to
        || to >= state.warriors.len()
        || (shop && second.is_none_or(|second| second != from && second != to))
    {
        return Err(RuleError::Refused { feedback: vec![] });
    }
    let mission = mission(state, content)?;
    let item = state.warriors[from]
        .inventory()?
        .get(slot)
        .cloned()
        .ok_or("transfer slot missing")?;
    state.globals.inventory_record = item.clone();
    state.load_item(content, item.id())?;
    if state.warriors[to].inventory()?.len() >= 30 {
        return Ok(vec![Event::Feedback(
            crate::feedback::GameFeedback::Warning { index: 19 },
        )]);
    }
    let collected = if ItemDefinition(item_definition(content, item.id())?).item_type()? == 23 {
        crate::story::collection::collect_story_item(
            &state.warriors[to],
            &item,
            content,
            race_movement(&state.warriors[to], mission)?,
        )?
    } else {
        collect_item(&state.warriors[to], &item, content, mission)?
    };
    let mut effects = events(collected.sounds, collected.warnings);
    state.warriors[to] = collected.warrior;
    if collected.collected {
        drop(&mut state.warriors[from], slot, content, mission)?;
        effects.push(Event::ItemTransferred {
            from,
            to,
            item: item.id(),
        });
    }
    Ok(effects)
}

/// Moves an item from the crate to a warrior's pack. The crate closes up over the gap.
pub fn take_crate(
    state: &mut Session,
    content: &Content,
    slot: usize,
    warrior: usize,
) -> Result<Vec<Event>, RuleError> {
    admission(state, warrior, true)?;
    if state.phase != Phase::Exploration {
        return Err(unsupported("crate access in combat"));
    }
    let item = state
        .crate_items
        .get(slot)
        .ok_or_else(|| RuleError::Invalid("crate slot missing".into()))?;
    let item_id = item.id();
    let inventory_record = item.clone();
    let prior_count = state.warriors[warrior].inventory()?.len();
    let result = collect_item(
        &state.warriors[warrior],
        item,
        content,
        mission(state, content)?,
    )?;
    state.warriors[warrior] = result.warrior;
    if result.collected {
        if state.warriors[warrior].inventory()?.len() > prior_count {
            state.globals.inventory_record = inventory_record;
        }
        state.crate_items[slot] = result.item;
    }
    let mut occupied: Vec<_> = state
        .crate_items
        .iter()
        .filter(|record| record.id() != 0)
        .cloned()
        .collect();
    occupied.resize(state.crate_items.len(), InventoryRecord([0; 22]));
    state.crate_items = occupied;
    state.load_item(content, item_id)?;
    Ok(events(result.sounds, result.warnings))
}

/// Wears the item in one of the warrior's slots. In the shop window the warrior's load is weighed
/// again afterwards.
///
/// Original: choice, wear
pub fn equip(
    state: &mut Session,
    content: &Content,
    warrior: usize,
    slot: usize,
) -> Result<Vec<Event>, RuleError> {
    admission(state, warrior, true)?;
    let item = state.warriors[warrior]
        .inventory()?
        .get(slot)
        .cloned()
        .ok_or_else(|| RuleError::Invalid("equipment slot missing".into()))?;
    let item_id = item.id();
    state.globals.inventory_record = item.clone();
    let mut result = wear_silently(
        &state.warriors[warrior],
        content,
        mission(state, content)?,
        slot,
        state.phase == Phase::Combat,
        Some(&state.globals.inventory_record),
        true,
    )?;
    state.apply_equipment_globals(&result.global_writes)?;
    if let Some(record) = result.record.take() {
        state.globals.inventory_record = record;
    }
    let mut effects = events(
        result.sounds_before_level_message().to_vec(),
        result.warnings.clone(),
    );
    effects.extend(result.level_message());
    if !result.changed {
        state.warriors[warrior] = result.warrior;
        state.load_item(content, item_id)?;
        return Ok(effects);
    }
    items::compact(&mut result.warrior)?;
    state.warriors[warrior] = result.warrior;
    state.load_item(content, item_id)?;
    reweigh_in_shop(state, content, warrior)?;
    let selected = state.globals.health_context.char_select_new;
    let mut health =
        crate::story::health::reselected_context(selected, &state.globals.health_context);
    health.affected[warrior] = 1;
    state.globals.health_context = health;
    Ok(effects)
}

/// Weighs a warrior's load again when the shop window is showing, as the window does after the
/// warrior's equipment changes; the last item in the pack stays loaded.
///
/// Original: change
fn reweigh_in_shop(
    state: &mut Session,
    content: &Content,
    warrior: usize,
) -> Result<(), RuleError> {
    if state
        .exploration
        .as_ref()
        .is_some_and(|p| p.presentation == Some(Presentation::Shop))
    {
        super::weigh(state, content, warrior)?;
    }
    Ok(())
}

/// Takes the item in one of the warrior's slots off. In the shop window the warrior's load is
/// weighed again afterwards.
///
/// Original: choice, removeitem
pub fn unequip(
    state: &mut Session,
    content: &Content,
    warrior: usize,
    slot: usize,
) -> Result<Vec<Event>, RuleError> {
    admission(state, warrior, false)?;
    let item = state.warriors[warrior]
        .inventory()?
        .get(slot)
        .cloned()
        .ok_or_else(|| RuleError::Invalid("equipment slot missing".into()))?;
    let item_id = item.id();
    state.globals.inventory_record = item.clone();
    let mut result = remove_silently(
        &state.warriors[warrior],
        content,
        mission(state, content)?,
        slot,
        Some(&state.globals.inventory_record),
    )?;
    state.apply_equipment_globals(&result.global_writes)?;
    if let Some(record) = result.record.take() {
        state.globals.inventory_record = record;
    }
    if !result.changed {
        state.warriors[warrior] = result.warrior;
        state.load_item(content, item_id)?;
        return Ok(events(result.sounds, result.warnings));
    }
    items::compact(&mut result.warrior)?;
    state.warriors[warrior] = result.warrior;
    state.load_item(content, item_id)?;
    reweigh_in_shop(state, content, warrior)?;
    let health = &mut state.globals.health_context;
    health.affected[warrior] = 1;
    Ok(events(result.sounds, result.warnings))
}

/// A choice from the Items window's list of the owner's items, the slot numbered by the menu
/// item: an unchecked row is worn, and once wear has taken the item's place the slot is marked
/// worn; a checked row is taken off. In a battle only the warrior whose turn it is may do either
/// (warning 10). The pack is left as it lies, and wear and removeitem start from the retained item
/// record. Returns the events and whether the item stays on after a checked row was chosen.
///
/// Original: showcondition, wear, removeitem
pub(crate) fn wear_or_remove_listed(
    state: &mut Session,
    content: &Content,
    owner: usize,
    slot: usize,
    checked: bool,
) -> Result<(Vec<Event>, bool), RuleError> {
    if state.phase == Phase::Combat
        && state.combat.as_ref().and_then(combat::Combat::active_body) != Some(owner as i16)
    {
        let warning = crate::feedback::GameFeedback::Warning { index: 10 };
        return Ok((vec![Event::Feedback(warning)], checked));
    }
    let land = mission(state, content)?;
    let id = state.warriors[owner].record().inventory_slot(slot).id();
    let in_combat = state.phase == Phase::Combat;
    let mut result = if checked {
        remove_silently(
            &state.warriors[owner],
            content,
            land,
            slot,
            Some(&state.globals.inventory_record),
        )?
    } else {
        wear_slot(
            &state.warriors[owner],
            content,
            land,
            slot,
            in_combat,
            Some(&state.globals.inventory_record),
            true,
        )?
    };
    state.apply_equipment_globals(&result.global_writes)?;
    if let Some(record) = result.record.take() {
        state.globals.inventory_record = record;
    }
    let mut effects = events(
        result.sounds_before_level_message().to_vec(),
        result.warnings.clone(),
    );
    effects.extend(result.level_message());
    if result.changed {
        state.globals.health_context.affected[owner] = 1;
    }
    let stays = checked && !result.changed;
    if !checked && result.claimed {
        let mut item = result.warrior.record().inventory_slot(slot);
        item.0[9] = 1;
        result.warrior.record_mut().set_inventory_slot(slot, &item);
    }
    state.warriors[owner] = result.warrior;
    state.load_item(content, id)?;
    Ok((effects, stays))
}
