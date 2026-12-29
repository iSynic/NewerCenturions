use crate::{Command, Event, RuleError, Session};
use centurions_content::Content;

mod admission;
mod characters;
mod combat;
mod inventory;
mod transaction;
mod world;
pub use transaction::apply;

/// Checks that the state admits a command, then hands it to the subsystem that owns it.
fn apply_inner(
    command: Command,
    state: &mut Session,
    content: &Content,
) -> Result<Vec<Event>, RuleError> {
    admission::check(&command, state)?;
    match command {
        command @ (Command::FieldControl { .. }
        | Command::ClinicControl { .. }
        | Command::ViewCreature { .. }
        | Command::ViewNote { .. }
        | Command::RevealSight
        | Command::ChangeMusic { .. }
        | Command::EndMission
        | Command::SetDifficulty { .. }
        | Command::EnterMission { .. }
        | Command::Move { .. }
        | Command::Continue
        | Command::KeepCurrentSpells
        | Command::BeginPromotion
        | Command::PromotionControl { .. }
        | Command::PromotionAnswer { .. }
        | Command::Choose { .. }
        | Command::CancelMenu
        | Command::SelectMenuEntry { .. }
        | Command::SubmitText { .. }
        | Command::BeginEncounterActions
        | Command::CastEncounterPsi { .. }
        | Command::EncounterActionControl { .. }
        | Command::ChooseWarrior { .. }
        | Command::Encounter) => world::execute(command, state, content),
        command @ (Command::OpenShop
        | Command::CloseShop
        | Command::BuyItem { .. }
        | Command::SellItem { .. }
        | Command::TransferItem { .. }
        | Command::RefitParty
        | Command::DropItem { .. }
        | Command::PoolCredits
        | Command::ShareCredits
        | Command::TakeLoot { .. }
        | Command::StoreLoot { .. }
        | Command::TakeCrate { .. }
        | Command::EquipItem { .. }
        | Command::InspectInventory { .. }
        | Command::OpenInventory { .. }
        | Command::SwitchInventoryOwner { .. }
        | Command::SwitchStripOwner { .. }
        | Command::ScrollInventory { .. }
        | Command::HighlightInventoryRow { .. }
        | Command::ShowItemInformation { .. }
        | Command::RetargetItemInformation { .. }
        | Command::ListItemUsers { .. }
        | Command::ShowLootItemInformation { .. }
        | Command::ShowDraggedItemInformation { .. }
        | Command::ChooseAmmunition { .. }
        | Command::ChooseCombatAmmunition { .. }
        | Command::UnequipItem { .. }
        | Command::Reload { .. }
        | Command::FitAmmunition { .. }
        | Command::UseAmmunitionPack { .. }
        | Command::UseItem { .. }
        | Command::AddToCrate { .. }
        | Command::AddToBooty { .. }
        | Command::PressUse { .. }
        | Command::CloseItems { .. }
        | Command::DropToCrate { .. }
        | Command::JoinItems { .. }
        | Command::SplitItem { .. }
        | Command::PressWeapon { .. }
        | Command::ChangeWeapon { .. }
        | Command::OpenTrade { .. }
        | Command::ChooseOwner { .. }
        | Command::ChooseListedItem { .. }
        | Command::RestoreItemsWindow { .. }
        | Command::ChooseShopFamily { .. }
        | Command::ViewOwner { .. }) => inventory::execute(command, state, content),
        command @ (Command::SwapCombatants { .. }
        | Command::AnswerOccupiedChoice { .. }
        | Command::AutomaticBandage
        | Command::BeginAutomaticTurn
        | Command::DelayTurn
        | Command::UndoCombatMove
        | Command::ToggleCombatAuto { .. }
        | Command::RequestCombatEscape
        | Command::EscapeCombat
        | Command::SelectCombatWeapon { .. }
        | Command::CloseCombatWeapons
        | Command::ViewCombatBody { .. }
        | Command::Guard
        | Command::SelectSurvivor { .. }
        | Command::EndTurn
        | Command::RunEnemyTurn
        | Command::ResumeCombatSelection
        | Command::RunControlledTurn
        | Command::BeginCapture
        | Command::SelectCaptureTarget { .. }
        | Command::CancelCapture
        | Command::AttackEnemy { .. }
        | Command::AttackFriend { .. }
        | Command::ShootEnemy { .. }
        | Command::ShootAt { .. }
        | Command::FireSelectedTargets
        | Command::CancelFireTargets
        | Command::CastPsi { .. }
        | Command::PressPsi
        | Command::CastPartyPsi { .. }
        | Command::FastSpell { .. }
        | Command::CheckKeypad
        | Command::CastPsiOnWarrior { .. }
        | Command::BeginMedicalItem { .. }
        | Command::BeginLearnedHeal { .. }
        | Command::BeginPsiSelection { .. }
        | Command::SelectPsiTarget { .. }
        | Command::FirePsiSelection
        | Command::BeginPsiTargeting { .. }
        | Command::FirePreparedPsi { .. }
        | Command::FirePreparedPsiOnWarrior { .. }
        | Command::BeginFireTargets
        | Command::AdjustTargetQuantity { .. }
        | Command::ClearPsiTargets
        | Command::CancelPsiSelection
        | Command::SelectOutdoorPsiTarget { .. }
        | Command::FinishOutdoorPsi
        | Command::CancelOutdoorPsi
        | Command::SelectMedicalTarget { .. }
        | Command::StopBleeding { .. }
        | Command::SetFirearmMode { .. }) => combat::execute(command, state, content),
        command @ (Command::CreationDialog
        | Command::CreationEquipment
        | Command::CreationScans
        | Command::GenerateWarrior { .. }
        | Command::SelectWarriors { .. }
        | Command::ReplaceSquad { .. }
        | Command::ReorderSquad { .. }
        | Command::ImportStarters
        | Command::SelectStarters { .. }) => characters::squad::execute(command, state, content),
        command @ (Command::EditWarriorScans { .. }
        | Command::EditWarriorLevel { .. }
        | Command::EditCarriedItem { .. }
        | Command::SetWarriorAppearance { .. }
        | Command::EditWarriorUpgrade { .. }
        | Command::UpgradeWarrior { .. }
        | Command::EnterWarriorUpgrade { .. }) => {
            characters::editor::execute(command, state, content)
        }
        command @ (Command::ViewWarrior { .. } | Command::RecalculateStatistics { .. }) => {
            characters::view::execute(command, state)
        }
        Command::FilePrep => Ok(vec![Event::Sound {
            resource_id: state.random.bound(2).wrapping_add(200),
        }]),
        // transaction::apply unwraps preferences and resolves combat clicks before
        // admission, so neither reaches dispatch.
        Command::WithPreferences { .. } | Command::CombatClick { .. } => {
            unreachable!("preferences and combat clicks unwrap at the command boundary")
        }
    }
}

pub(crate) use inventory::insert;
