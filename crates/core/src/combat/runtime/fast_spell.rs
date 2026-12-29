//! The fast spell: Command with a digit casts the scan kept in a preset slot.
use super::party_psi::{begin_cast, require_field_turn};
use crate::combat::player_psi::{
    PartyCastRequest, charge_party, cost, mode_allowed, packet, require_outdoor_effect,
    require_outdoor_spell,
};
use crate::combat::spells::spell_descriptor;
use crate::feedback::GameFeedback;
use crate::{Event, RuleError, Session};
use centurions_content::{
    Content,
    records::{CharacterStatisticsMut, ItemDefinition, PsiSelectionMemory, Statistic},
};

/// The text shown when the selected warrior lacks the psi points for the preset scan.
const NOT_ENOUGH_SPELL_POINTS: u32 = 0x403ede;

/// Every key the main loop reads first ends a paid fast spell's wait, so a later press of the Psi
/// control asks again whether the warrior may cast.
///
/// Original: checkkeypad
pub fn check_keypad(state: &mut Session) -> Vec<Event> {
    state.globals.fast_spell = 0;
    vec![]
}

/// The selected warrior casts the scan kept in preset `slot` (1 to 10) outside combat. The scan is
/// loaded first. A cost above the warrior's psi points shows the not-enough-spell-points text with
/// its sound and changes nothing more. A scan that cannot be cast in camp, or a preset with no
/// power, only sounds the refusal. Otherwise the psi points are spent, the warrior is marked as
/// having acted and the cast goes on as if Scan had been chosen with those settings, without the
/// Psi control asking again whether he may cast. The spell is marked as coming from psi memory, and
/// the paid fast spell stays marked until the cast is resolved.
///
/// Original: checkkeypad
pub fn fast_spell(
    state: &mut Session,
    content: &Content,
    slot: u8,
) -> Result<Vec<Event>, RuleError> {
    if state.combat.is_some() {
        return combat_fast_spell(state, content, slot);
    }
    require_field_turn(state)?;
    let warrior = state.char_select_new;
    if !(1..=10).contains(&slot) || warrior >= state.warriors.len() {
        return Err(RuleError::Invalid("fast spell slot or warrior".into()));
    }
    let [school, level, index, power] =
        PsiSelectionMemory(&state.globals.define_spells).preset(warrior, usize::from(slot))?;
    let identity = [school, level, index];
    let mission = state
        .land(content)
        .ok_or_else(|| RuleError::Invalid("mission missing".into()))?;
    let spell = spell_descriptor(identity);
    let loaded =
        if (0..=30).contains(&school) && (0..=8).contains(&level) && (0..=98).contains(&index) {
            packet(mission, spell)
        } else {
            Err(RuleError::Invalid("fast spell preset".into()))
        };
    let packet = match loaded {
        Ok(packet) => Some(packet),
        Err(_) if power == 0 => None,
        Err(error) => return Err(error),
    };
    state.globals.fast_spell = 0;
    state.globals.memory_spell = 1;
    if let Some(packet) = &packet {
        state.globals.spell_info = packet.clone();
        state.globals.cast_identity = identity;
    }
    state.globals.attack_count = power;
    let charge = match &packet {
        Some(packet) => cost(packet, power)?,
        None => 0,
    };
    if charge > state.warriors[warrior].psi_points()? {
        return Ok(vec![Event::Feedback(GameFeedback::Flash {
            address: NOT_ENOUGH_SPELL_POINTS,
            x: 30,
            y: 350,
            wait: 0,
            sound: -143,
        })]);
    }
    let Some(packet) =
        packet.filter(|packet| power != 0 && matches!(mode_allowed(packet, false), Ok(true)))
    else {
        return Ok(vec![Event::Sound { resource_id: 143 }]);
    };
    let request = PartyCastRequest {
        warrior,
        spell,
        power,
    };
    require_outdoor_spell(request)?;
    require_outdoor_effect(&packet)?;
    let result = charge_party(
        &state.warriors,
        &state.globals.define_spells,
        &state.party_condition,
        packet,
        request,
    )?;
    state.globals.health_context.affected[warrior] = 1;
    state.globals.fast_spell = 1;
    begin_cast(state, content, warrior, spell, power, result)
}

/// In a battle, Command with a digit casts the preset scan of the warrior whose turn it is. The
/// scan is loaded, counted among his scans cast and marked as coming from psi memory first. A scan
/// that cannot be cast in battle, or a preset with no power, only sounds the refusal. Otherwise the
/// psi points are spent, his menu choice is remembered, he is marked as having acted and the Psi
/// control is pressed with the cast already paid, so that once he may cast its targets are chosen
/// without the scan menu. A scan of the weapon category, or one aimed at as many bodies as its
/// power, takes the attack count of the item last loaded as its power.
///
/// Original: combat, combatchoice
fn combat_fast_spell(
    state: &mut Session,
    content: &Content,
    slot: u8,
) -> Result<Vec<Event>, RuleError> {
    let member = crate::combat::controls::actor(state)?;
    if !(1..=10).contains(&slot) {
        return Err(RuleError::Invalid("fast spell slot".into()));
    }
    let [school, level, index, power] =
        PsiSelectionMemory(&state.globals.define_spells).preset(member, usize::from(slot))?;
    let identity = [school, level, index];
    let spell = spell_descriptor(identity);
    let mission = state
        .land(content)
        .ok_or_else(|| RuleError::Invalid("mission missing".into()))?;
    if !((0..=30).contains(&school) && (0..=8).contains(&level) && (0..=98).contains(&index)) {
        return Err(RuleError::Unsupported {
            action: "combat.fast_spell",
            dependency: "preset outside the scan table",
        });
    }
    let packet = packet(mission, spell)?;
    state.globals.spell_info = packet.clone();
    state.globals.cast_identity = identity;
    state.globals.attack_count = power;
    if let Some(combat) = state.combat.as_mut() {
        combat.spell_info = packet.clone();
        combat.cast_identity = identity;
    }
    CharacterStatisticsMut(&mut state.warriors[member].bytes).add(Statistic::ScansCast, 1);
    state.globals.memory_spell = 1;
    let charge = cost(&packet, power)?;
    if charge > state.warriors[member].psi_points()? {
        return Err(RuleError::Unsupported {
            action: "combat.fast_spell",
            dependency: "fast spell short of psi, which opens the scan menu",
        });
    }
    if !mode_allowed(&packet, true)? || power == 0 {
        return Ok(vec![Event::Sound { resource_id: 143 }]);
    }
    let points = state.warriors[member].psi_points()?.wrapping_sub(charge);
    state.warriors[member].record_mut().set_psi_points(points);
    state.psi_menu_choices[member] = Some(crate::PsiMenuChoice {
        row: level as u8,
        column: index as u8,
        power,
    });
    let mode = packet[1] as i8;
    if packet[19] as i8 > 7 || mode < 1 {
        state.globals.attack_count = state
            .globals
            .loaded_items
            .item
            .as_deref()
            .map(|item| ItemDefinition(item).attack_count())
            .transpose()?
            .ok_or(RuleError::Unsupported {
                action: "combat.fast_spell",
                dependency: "fast spell before any retained item work",
            })?;
    }
    state.globals.fast_spell = 1;
    state.globals.health_context.affected[member] = 1;
    let mut events = crate::combat::controls::turn_hints(state, member)?;
    events.extend(crate::combat::player_psi::press(state)?);
    let power = state.globals.attack_count;
    let reach = crate::combat::player_psi::range(&packet, power)?;
    if reach == 0 && mode < 8 || !(0..=6).contains(&mode) || mode == 5 {
        return Err(RuleError::Unsupported {
            action: "combat.fast_spell",
            dependency: "fast spell that casts without a choice of targets",
        });
    }
    crate::combat::player_psi::select_combat_caster(state);
    // Showing the spell leaves no item in use; the target list starts empty.
    state.globals.item_used = 0;
    state.target_quantity = None;
    state.target_picks_mut().count = 0;
    state.psi_selection = Some(crate::combat::player_psi::selection::Selection {
        actor: member,
        spell,
        power,
        targets: vec![],
        item: None,
    });
    Ok(events)
}
