use crate::{Event, InventoryRecord, RuleError, Session, equipment, feedback::GameFeedback};
use centurions_content::records::{InventorySlots, InventorySlotsMut};
use centurions_content::{Content, Warrior};
use serde::{Deserialize, Serialize};

/// The party's equipment taken away by a scenario script, held until it is given back.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConfiscatedEquipment {
    /// Whether equipment is currently held.
    pub active: bool,
    /// The money held: the party's pooled money plus every member's carried credits.
    pub money: i32,
    /// The held item records, 100 slots for each of six members.
    pub items: Vec<InventoryRecord>,
}
impl ConfiscatedEquipment {
    /// Checks that the stored equipment has its 600 item records and that none has an item id of
    /// 1000 or more in magnitude.
    pub(crate) fn validate(&self) -> Result<(), RuleError> {
        if self.items.len() != 600
            || self
                .items
                .iter()
                .any(|item| item.id().unsigned_abs() >= 1000)
        {
            return Err("invalid confiscated equipment records".into());
        }
        Ok(())
    }
}

/// The flash feedback shown when equipment is taken or returned.
fn flash(address: u32) -> Event {
    Event::Feedback(GameFeedback::Flash {
        address,
        x: 50,
        y: 50,
        wait: 0,
        sound: 6000,
    })
}

/// The refusal given to Squad Order while the party's equipment is held: the squad keeps its
/// places.
///
/// Original: HandleMenuChoice
pub fn squad_order_refusal() -> GameFeedback {
    GameFeedback::Flash {
        address: 0x4036b2,
        x: 50,
        y: 50,
        wait: 0,
        sound: 5000,
    }
}

/// Confiscate takes items from the party. The forward force-drop loop is
/// deliberate.
///
/// Original: newland
pub(crate) fn apply(
    state: &mut Session,
    content: &Content,
    parameter: i16,
) -> Result<Vec<Event>, RuleError> {
    let active = state.confiscated.as_ref().is_some_and(|s| s.active);
    if parameter != 0 && active || parameter == 0 && !active {
        return Ok(vec![]);
    }
    let mission = content.map(0).ok_or("confiscation scenario unavailable")?;
    if parameter != 0 {
        let mut saved = state.confiscated.take().unwrap_or(ConfiscatedEquipment {
            active: false,
            money: 0,
            items: vec![InventoryRecord([0; 22]); 600],
        });
        saved.active = true;
        saved.money = state.party_currency;
        state.party_currency = 0;
        let mut globals = vec![];
        let retained_record = state.globals.inventory_record.clone();
        for (member, warrior) in state.warriors.iter_mut().enumerate() {
            saved.money = saved
                .money
                .wrapping_add(i32::from(warrior.record().carried_credits()? as u16));
            warrior.record_mut().set_carried_credits(0);
            let records = warrior.inventory()?;
            saved.items[member * 100..member * 100 + records.len()].clone_from_slice(&records);
            for slot in 0..100 {
                globals.extend(equipment::force_drop(
                    warrior,
                    slot,
                    content,
                    mission,
                    &retained_record,
                )?);
            }
            InventorySlotsMut(&mut warrior.bytes).set_count(0);
        }
        state.apply_equipment_globals(&globals)?;
        state.load_item(content, 0)?;
        state.globals.storage.wealth_store = saved.money;
        state.confiscated = Some(saved);
        return Ok(vec![flash(0x401c02)]);
    }
    let mut saved = state.confiscated.take().unwrap();
    let mut displaced = Vec::new();
    let mut globals = vec![];
    let retained_record = state.globals.inventory_record.clone();
    // Weighing each pack loads its items in turn, so the last item weighed stays loaded.
    let mut weighed = None;
    for (member, warrior) in state.warriors.iter_mut().enumerate() {
        InventorySlotsMut(&mut warrior.bytes).set_count(0);
        for slot in 0..100 {
            let record = &saved.items[member * 100 + slot];
            if record.id() == 0 {
                continue;
            }
            let id = InventorySlots(&warrior.bytes).item_id(slot)?;
            state.globals.storage.storage_items[displaced.len()] = id;
            displaced.push(id);
            let count = InventorySlots(&warrior.bytes).count()?.wrapping_add(1);
            InventorySlotsMut(&mut warrior.bytes).set_count(count);
            warrior.record_mut().set_inventory_slot(slot, record);
            if record.equipped() != 0 {
                let restored = crate::editor_items::silent_fit(
                    warrior,
                    content,
                    slot,
                    crate::editor_items::Fit::Wear,
                    crate::editor_items::Force::Forced,
                    &retained_record,
                )?;
                *warrior = restored.warrior;
                globals.extend(restored.global_writes);
            }
            saved.items[member * 100 + slot] = InventoryRecord([0; 22]);
        }
        equipment::calculate_weight(warrior, content)?;
        weighed = warrior
            .inventory()?
            .last()
            .map(|item| item.id())
            .or(weighed);
        Warrior::read(&warrior.bytes)?;
    }
    if let Some(id) = weighed {
        state.load_item(content, id)?;
    }
    state.apply_equipment_globals(&globals)?;
    saved.active = false;
    state.globals.storage.wealth_store = saved.money;
    state.confiscated = Some(saved);
    let mut events = vec![flash(0x401bdc)];
    if !displaced.is_empty() {
        events.push(flash(0x401bac));
        let caller = crate::loot_recovery::RecoveryReturn::Confiscation {
            in_combat: state.combat.is_some(),
        };
        events.extend(crate::loot_recovery::begin(state, content, caller)?);
    }
    Ok(events)
}
