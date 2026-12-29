//! Turns of warriors on automatic.
use super::{do_reload, end_turn, finish_player_action, neighbors};
use crate::{Event, Phase, RuleError, Session, feedback::GameFeedback};
use centurions_content::Content;
use centurions_content::records::{
    CharacterInformation, DevelopmentField, ItemDefinition, SpellInfoRecord,
};

/// Starts the active monster's turn; its movement, firearm and spell steps follow as the turn
/// resumes.
pub fn enemy_turn(state: &mut Session, content: &Content) -> Result<Vec<Event>, RuleError> {
    super::monster_return::begin(state, content)
}

/// The warrior whose turn the game plays itself, during a battle: the active, standing warrior
/// who is on automatic, under computer control, on the other faction or fleeing, or any active
/// warrior while the party is possessed.
pub fn controlled_warrior(state: &Session) -> Option<usize> {
    let body = state.combat.as_ref()?.active_body()?;
    let member = usize::try_from(body).ok()?;
    let warrior = state.warriors.get(member)?;
    (state.phase == Phase::Combat
        && warrior.record().in_battle() != 0
        && warrior.stamina().ok()? > 0
        && (state.combat.as_ref()?.do_auto[member]
            || state.globals.possessed != 0
            || warrior
                .record()
                .computer_control()
                .is_ok_and(|value| value != 0)
            || warrior.record().faction().is_ok_and(|value| value != 0)
            || warrior
                .record()
                .fleeing_duration()
                .is_ok_and(|value| value != 0)))
    .then_some(member)
}

/// Plays a warrior on automatic; each command completes a move, an attack or the turn, after the
/// tutorial pages on spent movement and action points. A warrior with a firearm in hand refits it
/// when his pack's first slot is spent, when he has too few action points left for a shot, or when
/// the load is below the rounds a shot takes; a refit that leaves him one action point shows the
/// tutorial on action points and lets him fire with it. He then fires at whatever his weapon
/// reaches. A retreating warrior with rounds, and one without a firearm, moves instead.
///
/// Original: combatchoice
pub fn controlled_turn(state: &mut Session, content: &Content) -> Result<Vec<Event>, RuleError> {
    let member = controlled_warrior(state).ok_or("no controlled warrior turn")?;
    if state
        .exploration
        .as_ref()
        .is_none_or(|p| p.presentation.is_some())
        || state
            .combat_story
            .as_ref()
            .is_some_and(|s| !s.waiting_child)
    {
        return Err(RuleError::Refused { feedback: vec![] });
    }
    let mut events = crate::combat::controls::turn_hints(state, member)?;
    state.globals.possessed = 1;
    state.warriors[member].record_mut().set_computer_control(1);
    if !choose_firearm(state, content, member)? {
        events.extend(advance(state, content, member)?);
        return Ok(events);
    }
    let warrior = state.warriors[member].record();
    let mut reload = if warrior.inventory_quantity(0)? == 0 {
        true
    } else if warrior.fleeing_duration()? != 0 {
        events.extend(advance(state, content, member)?);
        return Ok(events);
    } else {
        state.globals.reload_shot = 0;
        warrior.action_points()? < 2
    };
    // A refit is tried until the warrior can fire; one left with a single action point who
    // cannot refit keeps trying for ever.
    for _ in 0..4 {
        if reload && state.warriors[member].record().toggle() {
            state.globals.reload_shot = 1;
            events.extend(do_reload(state, content, member)?);
            if state.warriors[member].record().computer_control()? == 0 {
                events.extend(finish_player_action(state, content, member as i16)?);
                return Ok(events);
            }
        }
        let warrior = state.warriors[member].record();
        let points = warrior.action_points()?;
        if points < 1 {
            events.extend(finish_player_action(state, content, member as i16)?);
            return Ok(events);
        }
        if points < 2 {
            events.push(Event::Feedback(GameFeedback::Tutorial {
                first: 79,
                last: 80,
            }));
        }
        let stale = state
            .globals
            .loaded_items
            .item
            .as_deref()
            .map(|item| ItemDefinition(item).rounds_per_shot())
            .transpose()?
            .unwrap_or(0);
        reload = points == 1 && state.globals.reload_shot == 0
            || warrior.inventory_quantity(0)? < stale && warrior.toggle();
        if !reload {
            events.extend(automatic_fire(state, content, member)?);
            return Ok(events);
        }
    }
    Err(RuleError::Unsupported {
        action: "combat.automatic.fire",
        dependency: "refit loop the original never leaves",
    })
}

/// How the automatic search for targets ends.
enum Search {
    /// The ceiling is reached or the load runs short: the shot flies at what was picked.
    Fire,
    /// Too many tries: what was picked goes through the fire key, or the warrior moves.
    Abandon,
}

/// A warrior on automatic fires at what his weapon reaches. With a load too small for a shot or
/// nothing in reach he moves instead, and once nothing was in reach he takes up his melee weapon
/// when he meets an enemy beside him. An area weapon aims at the best body for its area and fires
/// there until its shots are spent; otherwise he keeps his chosen target while it is a hostile
/// body in battle, or draws one at random. Each pick costs a shot's rounds from the first item in
/// his pack, and an emptied weapon that is thrown away when empty is dropped at once, so the next
/// pick takes its rounds from the item that moves up. After twenty draws he walks the bodies in
/// turn from a random one, and after fifty more he gives up and fires through the fire key at what
/// he has. The shot costs two action points but no movement, and he is left no action points if it
/// kills him. A weapon whose attack is no spell is never fired, and the original asks again
/// forever.
///
/// Original: combatchoice, getrange
fn automatic_fire(
    state: &mut Session,
    content: &Content,
    member: usize,
) -> Result<Vec<Event>, RuleError> {
    match crate::combat::targeting::prepare_fire(state, content) {
        Ok(()) => {}
        Err(RuleError::Refused { feedback }) if feedback.is_empty() => {
            return Err(RuleError::Unsupported {
                action: "combat.automatic.fire",
                dependency: "weapon attack outside the spells repeats the pass",
            });
        }
        Err(RuleError::Refused { .. }) => {
            state.set_in_spell(0);
            return advance(state, content, member);
        }
        Err(error) => return Err(error),
    }
    state.target_quantity = None;
    let packet = state.combat.as_ref().unwrap().spell_info.clone();
    let reach = crate::combat::player_psi::range(&packet, state.globals.attack_count)?;
    let Some(distances) = reachable(state, content, member, reach, &packet)? else {
        state.globals.nothing_in_reach = 1;
        state.set_in_spell(0);
        return advance(state, content, member);
    };
    let prepared = crate::combat::shooting::prepare(state, content)?;
    let (ceiling, rounds, weight) = (
        usize::try_from(prepared.shots).unwrap_or(0),
        prepared.rounds,
        prepared.weight,
    );
    state.globals.attack_count = prepared.shots;
    let shape = usize::from(packet[31]);
    let locations = packet[1] == 3;
    let side = state.warriors[member].record().faction()?;
    let discards = state
        .globals
        .loaded_items
        .item
        .as_deref()
        .map(|item| ItemDefinition(item).discarded_when_empty())
        .transpose()?
        .is_some_and(|flag| flag != 0);
    let shot = super::load_search_shot(state, content, prepared)?;
    let (mut best, mut sequential, mut tries, mut redraw) = (false, false, 0, false);
    let (mut picks, mut cells, mut events) = (vec![], vec![], vec![]);
    let search = 'search: loop {
        let target = state.warriors[member].record().target()?;
        if redraw || target == -1 || !best && shape != 0 {
            redraw = false;
            let next = if !best && shape != 0 {
                best = true;
                let combat = state.combat.as_ref().unwrap();
                let mission = state.land(content).ok_or("firing mission missing")?;
                crate::combat::spells::best_choice(
                    (
                        combat,
                        crate::combat::map_alias::session_map_aliases!(state, mission),
                    ),
                    &state.warriors,
                    &mission.areas,
                    shape,
                    side,
                    &distances,
                    reach,
                )?
                .map_or(-1, |body| body as i16)
            } else if !sequential {
                if best {
                    break 'search Search::Abandon;
                }
                state.random.range(0, 109)
            } else if target + 1 > 109 {
                0
            } else {
                target + 1
            };
            state.warriors[member].record_mut().set_target(next);
            continue;
        }
        if target < 0 && best && shape != 0 {
            to_weapon(state, content, member)?;
            return advance(state, content, member);
        }
        if !eligible(state, side, target)? || crate::rules::inclusive_range(target, 6, 9) {
            redraw = true;
            continue;
        }
        let earlier = tries;
        tries += 1;
        if earlier > 50 && sequential {
            break Search::Abandon;
        }
        if tries > 20 && !sequential {
            tries = 0;
            sequential = true;
            let next = state.random.range(0, 100);
            state.warriors[member].record_mut().set_target(next);
            redraw = true;
            continue;
        }
        loop {
            if reach < distances[target as usize] {
                redraw = true;
                continue 'search;
            }
            if locations {
                cells.push(body_position(state, target)?);
            } else {
                picks.push(target);
            }
            let warrior = &mut state.warriors[member];
            let quantity = warrior.record().inventory_quantity(0)?.wrapping_sub(rounds);
            warrior.record_mut().set_inventory_quantity(0, quantity);
            let load = warrior
                .record()
                .load()?
                .wrapping_sub(weight.wrapping_mul(rounds));
            warrior.record_mut().set_load(load);
            // The emptied weapon is thrown away, with its sound, as soon as its last pick is
            // charged.
            if quantity < rounds && discards {
                events.push(Event::Sound { resource_id: 655 });
                crate::combat::shooting::drop_empty_weapon(state, content, member, &mut events)?;
            }
            if picks.len() + cells.len() >= ceiling {
                break 'search Search::Fire;
            }
            if !best {
                break;
            }
        }
        if state.warriors[member].record().inventory_quantity(0)? < rounds {
            break Search::Fire;
        }
        state.warriors[member].record_mut().set_target(-1);
    };
    state.set_in_spell(0);
    let picked = picks.len() + cells.len();
    match search {
        Search::Abandon => {
            state.globals.nothing_in_reach = 1;
            if picked == 0 {
                events.extend(advance(state, content, member)?);
                return Ok(events);
            }
            events.extend(super::fire_search_shot(
                state, content, shot, &picks, &cells, true,
            )?);
        }
        Search::Fire => {
            let info = crate::event::SpellInfo::new(
                &packet,
                state.combat.as_ref().unwrap().cast_identity,
                state.globals.attack_count,
                Some(state.globals.attack_count),
                (
                    state.globals.loaded_items.weapon.as_deref(),
                    state.globals.loaded_items.item.as_deref(),
                ),
            );
            // Showing the weapon's information leaves no item in use.
            state.globals.item_used = 0;
            let start = events.len();
            events.extend(super::fire_search_shot(
                state, content, shot, &picks, &cells, false,
            )?);
            crate::event::SpellInfo::attach(&mut events, start, info);
        }
    }
    let warrior = &mut state.warriors[member];
    if warrior.stamina()? <= 0 {
        warrior.record_mut().set_action_points(0);
    }
    events.extend(finish_player_action(state, content, member as i16)?);
    Ok(events)
}

/// Whether a drawn body may be fired at or moved toward: a warrior of the party in battle on the
/// other side, or any of the hundred monsters on the other side with stamina, whether or not it
/// stands in this battle.
///
/// Original: combatchoice
fn eligible(state: &Session, side: i16, body: i16) -> Result<bool, RuleError> {
    let combat = state.combat.as_ref().unwrap();
    Ok(match usize::try_from(body) {
        Ok(member @ 0..=5) => state.warriors.get(member).is_some_and(|warrior| {
            warrior.record().in_battle() != 0 && warrior.record().faction().ok() != Some(side)
        }),
        Ok(index @ 10..=109) => {
            let monster = combat.story_record(index - 10)?;
            monster.record().faction()? != side && monster.record().stamina()? >= 1
        }
        _ => false,
    })
}

/// Where a body stands: a warrior's place in the squad, or the place of any of the hundred
/// monsters.
///
/// Original: combatchoice
fn body_position(state: &Session, body: i16) -> Result<(i16, i16), RuleError> {
    let combat = state.combat.as_ref().unwrap();
    if body < 10 {
        return usize::try_from(body)
            .ok()
            .and_then(|member| combat.squad.pos.get(member).copied())
            .ok_or(RuleError::Unsupported {
                action: "combat.automatic.fire",
                dependency: "body past the squad's places",
            });
    }
    combat.story_position((body - 10) as usize)
}

/// How far each hostile body in battle stands from the warrior, for those his weapon reaches and,
/// when its range counts, he can see; none when no body is in reach.
///
/// Original: getrange
fn reachable(
    state: &Session,
    content: &Content,
    member: usize,
    reach: i16,
    packet: &[u8],
) -> Result<Option<[i16; 112]>, RuleError> {
    let combat = state.combat.as_ref().unwrap();
    let mission = state.land(content).ok_or("firing mission missing")?;
    let side = state.warriors[member].record().faction()?;
    let origin = combat.squad.pos[member];
    let record = SpellInfoRecord(packet);
    let sighted = record.range_per_power() + record.range_base() > 0;
    let delay = state.command_preferences.animation_delay;
    let distance = |to: (i16, i16)| {
        let dx = f64::from(f32::from(to.0.wrapping_sub(origin.0)));
        let dy = f64::from(f32::from(to.1.wrapping_sub(origin.1)));
        (dx * dx + dy * dy).sqrt()
    };
    let mut distances = [127_i16; 112];
    let mut matched = false;
    for (body, warrior) in state.warriors.iter().enumerate() {
        if warrior.record().in_battle() == 0
            || warrior.stamina()? <= 0
            || warrior.record().faction()? == side
        {
            continue;
        }
        let to = combat.squad.pos[body];
        let reached = distance(to).trunc() as i16;
        if reached <= reach
            && (!sighted || crate::combat::lifecycle::can_see(combat, mission, origin, to, delay)?)
        {
            distances[body] = reached;
            matched = true;
        }
    }
    for (index, monster) in combat.roster.records.iter().enumerate() {
        if monster.record().stamina()? <= 0
            || monster.record().faction()? == side
            || monster.record().mechanical_state() == 0xff
        {
            continue;
        }
        let to = combat.roster.mon_pos[index];
        let reached = distance(to);
        if reached <= f64::from(reach)
            && (!sighted || crate::combat::lifecycle::can_see(combat, mission, origin, to, delay)?)
        {
            distances[index + 10] = reached.trunc() as i16;
            matched = true;
        }
    }
    Ok(matched.then_some(distances))
}

/// A warrior on automatic puts his firearm away for his melee weapon, whose impact sound, or his
/// bare hands' by gender, becomes his attack.
///
/// Original: toweap
fn to_weapon(state: &mut Session, content: &Content, member: usize) -> Result<(), RuleError> {
    state.warriors[member].record_mut().set_toggle(false);
    let melee = state.warriors[member].record().melee_weapon()?;
    let attack = if melee == 0 {
        CharacterInformation(&state.warriors[member].bytes)
            .gender()?
            .wrapping_mul(8)
            .wrapping_add(30)
    } else {
        state.load_item(content, melee)?;
        ItemDefinition(
            state
                .globals
                .loaded_items
                .item
                .as_deref()
                .ok_or("melee item work missing")?,
        )
        .impact_sound()?
    };
    DevelopmentField::MeleeSound.write(&mut state.warriors[member].bytes, attack);
    Ok(())
}

/// A warrior on automatic who has not fired leaves the field from its edge, or moves on his
/// target, away from it while retreating, attacking whatever stands in the way. An enemy beside
/// him becomes his target, and once his firearm found nothing in reach he takes up his melee
/// weapon for it. Without an enemy beside him he keeps his target, whatever became of it, and
/// draws a hostile body at random only when he has none. Without the movement or action points to
/// act he then waits on guard.
///
/// Original: combatchoice, toweap
fn advance(state: &mut Session, content: &Content, member: usize) -> Result<Vec<Event>, RuleError> {
    let combat = state.combat.as_ref().unwrap();
    let edge_point = combat.squad.pos[member];
    let absolute = (
        edge_point.0 + combat.field.map_shift.0 + 5,
        edge_point.1 + combat.field.map_shift.1 + 5,
    );
    if !(1..=88).contains(&absolute.0) || !(1..=88).contains(&absolute.1) {
        return crate::combat::retreat::leave_edge(state, content, member);
    }
    let neighbors = neighbors(combat, &state.warriors, member as i16)?;
    let side = state.warriors[member].record().faction()?;
    let target = if let Some(&enemy) = neighbors.first() {
        if state.globals.nothing_in_reach != 0 {
            to_weapon(state, content, member)?;
        }
        enemy
    } else {
        let target = state.warriors[member].record().target()?;
        if target >= 0 {
            target
        } else {
            // The draw goes on until it finds a hostile body; with none left it would never end.
            let mut any = false;
            for body in 0..110 {
                any |= eligible(state, side, body)?;
            }
            if !any {
                return Err(RuleError::Unsupported {
                    action: "combat.automatic.move",
                    dependency: "target draw with no hostile body",
                });
            }
            loop {
                let candidate = state.random.range(0, 109);
                if eligible(state, side, candidate)? {
                    break candidate;
                }
            }
        }
    };
    state.warriors[member].record_mut().set_target(target);
    let to = body_position(state, target)?;
    let from = state.combat.as_ref().unwrap().squad.pos[member];
    let mut direction = (
        (to.0 - from.0).signum() as i8,
        (to.1 - from.1).signum() as i8,
    );
    if state.warriors[member].record().fleeing_duration()? != 0 {
        direction = (-direction.0, -direction.1);
    }
    if state.warriors[member].record().movement()? < 1
        || state.warriors[member].record().action_points()? < 2
    {
        state.warriors[member].record_mut().set_guarding(1);
        return end_turn(state, content);
    }
    for _ in 0..21 {
        if direction != (0, 0) {
            let before = state.combat.as_ref().unwrap().squad.pos[member];
            let events = crate::combat::move_controlled(state, content, direction.0, direction.1)?;
            if state.combat.as_ref().is_none_or(|c| {
                c.active_body() != Some(member as i16) || c.squad.pos[member] != before
            }) || events
                .iter()
                .any(|e| matches!(e, Event::AttackResolved { .. }))
            {
                return Ok(events);
            }
        }
        direction = (
            state.random.bound(3) as i8 - 2,
            state.random.bound(3) as i8 - 2,
        );
    }
    state.warriors[member].record_mut().set_guarding(1);
    end_turn(state, content)
}

/// A warrior under computer control who carries a firearm takes it up when the first item in his
/// pack holds rounds and he is not retreating. Looking at the firearm loads it and its spell as
/// the item and spell being worked on. Returns whether he carries one.
///
/// Original: tomissle, combatchoice
fn choose_firearm(
    state: &mut Session,
    content: &Content,
    member: usize,
) -> Result<bool, RuleError> {
    let firearm = state.warriors[member].record().equipped_weapon()?;
    if firearm == 0 {
        return Ok(false);
    }
    state.load_item(content, firearm)?;
    let spell = ItemDefinition(
        state
            .globals
            .loaded_items
            .item
            .as_ref()
            .ok_or("firearm item work missing")?,
    )
    .spell()?;
    crate::items::load_spell(state, content, spell)?;
    let warrior = state.warriors[member].record();
    if warrior.inventory_quantity(0)? != 0 && warrior.fleeing_duration()? == 0 {
        state.warriors[member].record_mut().set_toggle(true);
    }
    Ok(true)
}
