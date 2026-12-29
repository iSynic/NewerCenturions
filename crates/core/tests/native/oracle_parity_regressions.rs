use crate::{prelude::*, support};

/// Consolidated regressions for live 1.3.2 parity fixes verified against the
/// Systemless 68K oracle: negative/zero dialogue steps, shop-close movement
/// continuation, party automatic-search buff aliasing, large-field enemy
/// placement offset, and location-targeted Psi loaded-weapon round deduction.
#[test]
fn live_oracle_parity_fixes_hold_across_exploration_and_combat() {
    let content = support::content();

    // 1. Party buff slot 5 aliases automatic search mode during movement.
    let mut base_move = support::mission_session(&content);
    base_move.random = RandomState::new(12);
    apply(Command::Move { dx: 1, dy: 0 }, &mut base_move, &content).unwrap();

    let mut buffed_move = support::mission_session(&content);
    buffed_move.random = RandomState::new(12);
    buffed_move.party_condition[10..12].copy_from_slice(&1_i16.to_be_bytes());
    apply(Command::Move { dx: 1, dy: 0 }, &mut buffed_move, &content).unwrap();
    assert!(
        buffed_move.random.draws > base_move.random.draws,
        "party buff slot 5 should trigger automatic search rolls on movement"
    );

    // 2. Closing a scripted shop resumes pending movement without deadlocking.
    let mut shop_state = support::mission_session(&content);
    shop_state.shop_access = Some(centurions_core::shop::Access {
        level: 0,
        id: 0,
        enhancement: 0,
        remaining: 0,
    });
    apply(Command::OpenShop, &mut shop_state, &content).unwrap();
    shop_state.movement_continuation =
        Some(centurions_core::MovementContinuation::RegionalReturn { header: false });
    apply(Command::CloseShop, &mut shop_state, &content).unwrap();
    assert_eq!(shop_state.exploration.as_ref().unwrap().presentation, None);
    assert!(shop_state.movement_continuation.is_none());

    // 3. Large-field (800x600) enemy placement shifts base coordinates by +2 vs 640x480.
    let mut small = support::mission_session(&content);
    small.random = RandomState::new(12);
    small.set_command_preferences(centurions_core::CommandPreferences {
        small_combat_field: true,
        ..Default::default()
    });
    centurions_core::combat::begin_battle(&mut small, &content, 50, 0).unwrap();

    let mut large = support::mission_session(&content);
    large.random = RandomState::new(12);
    large.set_command_preferences(centurions_core::CommandPreferences {
        small_combat_field: false,
        ..Default::default()
    });
    centurions_core::combat::begin_battle(&mut large, &content, 50, 0).unwrap();
    let small_pos = &small.combat.as_ref().unwrap().roster.mon_pos;
    let large_pos = &large.combat.as_ref().unwrap().roster.mon_pos;
    assert_eq!(small_pos.len(), large_pos.len());
    assert!(
        small_pos
            .iter()
            .zip(large_pos.iter())
            .any(|(s, l)| l.0 == s.0 + 2 && l.1 == s.1 + 2),
        "800x600 large field should apply the +2 base placement offset"
    );

    // 4. Location-targeted combat Psi cast deducts loaded weapon rounds from slot 0
    // when in firearm mode, and deducts nothing when switched to unarmed melee mode.
    let mut psi_state = large;
    let actor = loop {
        let active = psi_state.combat.as_ref().unwrap().active_body().unwrap();
        if active == 1 {
            break 1usize;
        }
        let cmd = if active >= 10 {
            Command::RunEnemyTurn
        } else {
            Command::Guard
        };
        apply(cmd, &mut psi_state, &content).unwrap();
    };
    let mut unarmed_state = psi_state.clone();
    let target = psi_state.combat.as_ref().unwrap().squad.pos[actor];
    let before_rounds = psi_state.warriors[actor]
        .record()
        .inventory_quantity(0)
        .unwrap();
    assert!(psi_state.warriors[actor].record().toggle());
    apply(
        Command::CastPsi {
            spell: 2101,
            power: 1,
            rotation: 0,
            target: Some(target),
        },
        &mut psi_state,
        &content,
    )
    .unwrap();
    assert_eq!(
        psi_state.warriors[actor]
            .record()
            .inventory_quantity(0)
            .unwrap(),
        before_rounds - 1
    );
    apply(
        Command::SetFirearmMode {
            warrior: actor,
            enabled: false,
        },
        &mut unarmed_state,
        &content,
    )
    .unwrap();
    apply(
        Command::CastPsi {
            spell: 2101,
            power: 1,
            rotation: 0,
            target: Some(target),
        },
        &mut unarmed_state,
        &content,
    )
    .unwrap();
    assert_eq!(
        unarmed_state.warriors[actor]
            .record()
            .inventory_quantity(0)
            .unwrap(),
        before_rounds
    );
}

/// Consolidated regressions for oracle-depth parity fixes (Bugs #11, #14):
/// `CopyMapEvent` chance re-test and shop-to-melee `character_bare_hand_bonus` propagation.
#[test]
fn oracle_depth_parity_fixes_hold() {
    let content = support::content();

    // 1. Opening a shop records the shopper's bare-hand bonus, and an in-combat bare-handed
    // melee attack adds `character_bare_hand_bonus` to the attack packet's physical maximum.
    let mut state = support::mission_session(&content);
    state.globals.character_bare_hand_bonus = 0;
    state.shop_access = Some(centurions_core::shop::Access {
        level: 0,
        id: 0,
        enhancement: 0,
        remaining: 0,
    });
    apply(Command::OpenShop, &mut state, &content).unwrap();
    let expected_bonus = state.warriors[0].record().bare_hand_bonus().unwrap();
    assert!(expected_bonus > 0);
    assert_eq!(state.globals.character_bare_hand_bonus, expected_bonus);
    apply(Command::CloseShop, &mut state, &content).unwrap();

    state.random = RandomState::new(12);
    centurions_core::combat::begin_battle(&mut state, &content, 50, 0).unwrap();
    let actor = loop {
        let active = state.combat.as_ref().unwrap().active_body().unwrap();
        if active < 6 {
            break active as usize;
        }
        apply(Command::RunEnemyTurn, &mut state, &content).unwrap();
    };
    let enemy_pos = state.combat.as_ref().unwrap().roster.mon_pos[0];
    state.combat.as_mut().unwrap().squad.pos[actor] = (enemy_pos.0 - 1, enemy_pos.1);
    let mut boosted = state.clone();
    boosted.globals.character_bare_hand_bonus = 20;
    state.globals.character_bare_hand_bonus = 0;
    apply(Command::AttackEnemy { body: 10 }, &mut state, &content).unwrap();
    apply(Command::AttackEnemy { body: 10 }, &mut boosted, &content).unwrap();
    let base_max = i16::from_be_bytes([
        state.combat.as_ref().unwrap().spell_info[34],
        state.combat.as_ref().unwrap().spell_info[35],
    ]);
    let boosted_max = i16::from_be_bytes([
        boosted.combat.as_ref().unwrap().spell_info[34],
        boosted.combat.as_ref().unwrap().spell_info[35],
    ]);
    assert_eq!(boosted_max, base_max + 20);

    // 2. CopyMapEvent (opcode 8) re-tests the running event's chance byte and abandons when
    // chance < 1, without executing the following instruction.
    let mut op8 = support::mission_session(&content);
    let mut record = vec![0u8; 42];
    record[7] = 0;
    record[8..10].copy_from_slice(&8_i16.to_be_bytes());
    record[10..12].copy_from_slice(&47_i16.to_be_bytes());
    record[26..28].copy_from_slice(&5_i16.to_be_bytes());
    op8.exploration.as_mut().unwrap().script =
        Some(centurions_core::ScriptState::scheduled(record, 0));
    let _ = apply(Command::Continue, &mut op8, &content);
    assert_eq!(op8.flags[5], 0);
}
