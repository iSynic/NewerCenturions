use crate::{CommandPreferences, MedicalTarget, creation, field_controls};
use centurions_content::{InventoryRecord, Warrior};
use serde::{Deserialize, Serialize};

/// The list clicked while the item information dialog (DLOG 149) is open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ItemInformationList {
    #[default]
    Items,
    Owner,
    Shop,
}

/// Everything the player can ask the game to do. The desktop and replays give the game the same
/// commands.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Command {
    FieldControl {
        action: field_controls::Action,
    },
    ClinicControl {
        item: u16,
    },
    OpenShop,
    CloseShop,
    BuyItem {
        warrior: usize,
        stock: usize,
    },
    SellItem {
        warrior: usize,
        slot: usize,
    },
    SwapCombatants {
        body: i16,
    },
    AnswerOccupiedChoice {
        exchange: Option<bool>,
    },
    AttackFriend {
        body: i16,
    },
    ViewCreature {
        index: usize,
        ally: bool,
    },
    ViewNote {
        index: usize,
    },
    /// The party looks at the land from its square, as the field map is drawn.
    RevealSight,
    /// The music changes track: the game draws its random numbers for the next title from the
    /// playlist, whatever else is going on.
    ChangeMusic {
        playlist: [bool; crate::music::TITLES],
    },
    WithPreferences {
        command: Box<Command>,
        preferences: CommandPreferences,
    },
    AutomaticBandage,
    CreationDialog,
    CreationEquipment,
    CreationScans,
    GenerateWarrior {
        request: creation::Request,
    },
    SelectWarriors {
        warriors: Vec<Warrior>,
    },
    ReplaceSquad {
        warriors: Vec<Warrior>,
    },
    ReorderSquad {
        destinations: Vec<usize>,
    },
    EndMission,
    RefitParty,
    DropItem {
        warrior: usize,
        slot: usize,
    },
    TransferItem {
        from: usize,
        to: usize,
        slot: usize,
    },
    SetWarriorAppearance {
        warrior: usize,
        portrait: bool,
        resource: i16,
    },
    ViewWarrior {
        warrior: usize,
    },
    CombatClick {
        x: i16,
        y: i16,
    },
    UpgradeWarrior {
        warrior: usize,
        selector: u16,
    },
    /// Enters the upgrade screen for a warrior, on opening and on each member
    /// switch.
    EnterWarriorUpgrade {
        warrior: usize,
    },
    SetDifficulty {
        level: i16,
    },
    PoolCredits,
    ShareCredits,
    RecalculateStatistics {
        warrior: usize,
    },
    EditWarriorUpgrade {
        warrior: usize,
        selector: u16,
    },
    EditCarriedItem {
        warrior: usize,
        slot: usize,
        control: u16,
    },
    EditWarriorLevel {
        warrior: usize,
    },
    EditWarriorScans {
        warrior: usize,
        controls: Vec<u16>,
    },
    ImportStarters,
    SelectStarters {
        indices: Vec<usize>,
    },
    EnterMission {
        name: String,
    },
    Encounter,
    Move {
        dx: i8,
        dy: i8,
    },
    Continue,
    KeepCurrentSpells,
    BeginPromotion,
    PromotionControl {
        item: u16,
    },
    PromotionAnswer {
        yes: bool,
    },
    Choose {
        answer: bool,
    },
    CancelMenu,
    SelectMenuEntry {
        index: usize,
    },
    BeginEncounterActions,
    CastEncounterPsi {
        warrior: usize,
        spell: i16,
        power: i16,
    },
    EncounterActionControl {
        item: u16,
    },
    SubmitText {
        text: String,
    },
    ChooseWarrior {
        index: usize,
    },
    TakeLoot {
        slot: usize,
        warrior: usize,
    },
    StoreLoot {
        slot: usize,
    },
    TakeCrate {
        slot: usize,
        warrior: usize,
    },
    EquipItem {
        warrior: usize,
        slot: usize,
    },
    InspectInventory {
        members: [usize; 2],
        scroll: [usize; 2],
        selected: Option<(usize, usize)>,
        #[serde(default)]
        shop_family: usize,
    },
    OpenInventory {
        warrior: usize,
        #[serde(default)]
        quick_info: bool,
    },
    SwitchInventoryOwner {
        warrior: usize,
        scroll: usize,
        #[serde(default)]
        quick_info: bool,
        /// The highlighted display row, kept across owners; zero at startup.
        #[serde(default, skip_serializing_if = "is_zero_row")]
        selected_row: i16,
    },
    /// The Items window's member strip: the shown owner's pack is tidied, and a member other than
    /// the owner becomes the owner.
    SwitchStripOwner {
        warrior: usize,
        scroll: usize,
        #[serde(default)]
        quick_info: bool,
        /// The highlighted display row, kept across owners; zero at startup.
        #[serde(default, skip_serializing_if = "is_zero_row")]
        selected_row: i16,
    },
    /// A press of an Items scroll arrow, or `continued` for the rows it moves while the button
    /// stays down.
    ScrollInventory {
        warrior: usize,
        scroll: usize,
        delta: i16,
        #[serde(default)]
        quick_info: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        continued: bool,
    },
    /// Clicking an Items row highlights display row 0..10.
    HighlightInventoryRow {
        warrior: usize,
        scroll: usize,
        row: usize,
        quick_info: bool,
    },
    /// The Items info button: item information for display row plus scroll.
    ShowItemInformation {
        warrior: usize,
        scroll: usize,
        row: usize,
        quick_info: bool,
    },
    /// A list click while the item information dialog is open. `member` and
    /// `slot` are the dialog's member and slot after the click: an Items row keeps the
    /// earlier member, the second list sets it, and a shop cell keeps both.
    RetargetItemInformation {
        warrior: usize,
        member: usize,
        slot: usize,
        quick_info: bool,
        #[serde(default)]
        list: ItemInformationList,
        /// The item ID of a dialog opened with member 0xffff.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        item: Option<i16>,
    },
    /// Option-clicking a loot cell shows that item's information.
    ShowLootItemInformation {
        slot: usize,
    },
    /// The Items ammunition button and the item chosen from the ammunition
    /// popup (MENU 1000) for the row plus scroll slot; zero when the item has no
    /// caliber and the button only warns, or when the popup closes without a choice.
    ChooseAmmunition {
        warrior: usize,
        scroll: usize,
        row: usize,
        item: u16,
    },
    /// The item chosen from the ammunition popup (MENU 1000) that the combat Load
    /// control opened for the warrior's firearm in `slot`; zero when it closes
    /// without a choice.
    ChooseCombatAmmunition {
        warrior: usize,
        slot: usize,
        item: u16,
    },
    /// Option-dragging a shop window row shows its information: `stock` marks a
    /// shop cell, otherwise `slot` is the member's inventory slot.
    ShowDraggedItemInformation {
        warrior: usize,
        slot: usize,
        #[serde(default)]
        stock: bool,
        #[serde(default)]
        quick_info: bool,
    },
    /// The dialog's two buttons that list who can use the item, through
    /// showcondition mode 4 (`professions` false) or mode 3. `widened` is the
    /// shift key that walks the whole squad.
    ListItemUsers {
        warrior: usize,
        professions: bool,
        #[serde(default)]
        widened: bool,
    },
    UnequipItem {
        warrior: usize,
        slot: usize,
    },
    BeginAutomaticTurn,
    DelayTurn,
    UndoCombatMove,
    ToggleCombatAuto {
        warrior: usize,
    },
    RequestCombatEscape,
    EscapeCombat,
    SelectCombatWeapon {
        slot: usize,
    },
    /// The combat weapon menu closing with no choice.
    CloseCombatWeapons,
    ViewCombatBody {
        body: i16,
    },
    EndTurn,
    Guard,
    BeginCapture,
    SelectCaptureTarget {
        x: i16,
        y: i16,
    },
    CancelCapture,
    SelectSurvivor {
        row: usize,
    },
    RunEnemyTurn,
    ResumeCombatSelection,
    RunControlledTurn,
    AttackEnemy {
        body: i16,
    },
    ShootEnemy {
        body: i16,
    },
    ShootAt {
        x: i16,
        y: i16,
    },
    FireSelectedTargets,
    CancelFireTargets,
    /// The Psi control (the field's Scan button) pressed for the selected warrior, or in battle for
    /// the warrior whose turn it is, before the scan menu opens.
    PressPsi,
    CastPsi {
        #[serde(default)]
        rotation: u8,
        spell: i16,
        power: i16,
        target: Option<(i16, i16)>,
    },
    BeginPsiSelection {
        spell: i16,
        power: i16,
    },
    CastPsiOnWarrior {
        warrior: usize,
        spell: i16,
        power: i16,
    },
    SelectPsiTarget {
        x: i16,
        y: i16,
    },
    FirePsiSelection,
    ClearPsiTargets,
    BeginPsiTargeting {
        spell: i16,
        power: i16,
    },
    FirePreparedPsi {
        x: i16,
        y: i16,
        rotation: u8,
    },
    FirePreparedPsiOnWarrior {
        warrior: usize,
    },
    BeginFireTargets,
    AdjustTargetQuantity {
        increase: bool,
    },
    CancelPsiSelection,
    SelectOutdoorPsiTarget {
        warrior: usize,
    },
    FinishOutdoorPsi,
    CancelOutdoorPsi,
    CastPartyPsi {
        warrior: usize,
        spell: i16,
        power: i16,
    },
    /// Command with a digit key: casts the preset scan (slot 1 to 10; the 0 key is slot 10) of the
    /// selected warrior outside combat, or of the warrior whose turn it is in battle.
    FastSpell {
        slot: u8,
    },
    /// A key the main loop reads while a paid fast spell waits: the Psi control no longer casts it
    /// without asking. Sent only while one waits.
    CheckKeypad,
    Reload {
        warrior: usize,
    },
    FitAmmunition {
        warrior: usize,
        slot: usize,
        ammunition: i16,
    },
    SetFirearmMode {
        warrior: usize,
        enabled: bool,
    },
    UseAmmunitionPack {
        warrior: usize,
        slot: usize,
    },
    UseItem {
        warrior: usize,
        slot: usize,
    },
    BeginMedicalItem {
        warrior: usize,
        slot: usize,
    },
    BeginLearnedHeal {
        power: i16,
    },
    SelectMedicalTarget {
        selection: MedicalTarget,
    },
    StopBleeding {
        warrior: Option<usize>,
    },
    AddToCrate {
        item: InventoryRecord,
    },
    AddToBooty {
        item: InventoryRecord,
    },
    /// The Items window's Use button on the row at `row` below the scroll position.
    PressUse {
        warrior: usize,
        scroll: usize,
        row: usize,
    },
    /// The Items window's Done button, which tidies the owner's pack.
    CloseItems {
        warrior: usize,
    },
    /// The Items window's Drop button on the row at `row` below the scroll position, with whether
    /// the Command key is down and Drop Item Protection is on.
    DropToCrate {
        warrior: usize,
        scroll: usize,
        row: usize,
        command_key: bool,
        protected: bool,
    },
    /// The Items window's Join button on a row.
    JoinItems {
        warrior: usize,
        scroll: usize,
        row: usize,
    },
    /// The Items window's Split button on a row.
    SplitItem {
        warrior: usize,
        scroll: usize,
        row: usize,
    },
    /// The Items window's Weapon button, before its weapon menu opens.
    PressWeapon {
        warrior: usize,
    },
    /// The Items window's weapon menu closing on a slot, or on no choice.
    ChangeWeapon {
        warrior: usize,
        slot: Option<usize>,
    },
    /// The field's or the Items window's Trade button: the trade window opens on two warriors'
    /// packs, the left one's and the right one's.
    OpenTrade {
        members: [usize; 2],
    },
    /// A member strip of the shop or trade window: `member` chosen for the left (0) or right (1)
    /// list while `members` are the owners shown.
    ChooseOwner {
        members: [usize; 2],
        side: usize,
        member: usize,
    },
    /// The Items window's list of the owner's items closing on menu item `choice` (0 for none),
    /// listed for every member when the Command key was held.
    ChooseListedItem {
        warrior: usize,
        choice: usize,
        every_member: bool,
    },
    /// The shop or trade window put up again once the item information an option-drag opened
    /// over it is closed.
    RestoreItemsWindow {
        members: [usize; 2],
        shop_family: usize,
    },
    /// A category button of the shop window: the stock of item family `family` is chosen while
    /// `shown` is the family shown before and `members` are the owners shown.
    ChooseShopFamily {
        members: [usize; 2],
        shown: usize,
        family: usize,
    },
    /// An owner's portrait button of the shop or trade window, for the left (0) or right (1) list,
    /// before the warrior view opens.
    ViewOwner {
        members: [usize; 2],
        side: usize,
    },
    /// The Load and Save chooser opening: it sounds one of its two opening sounds, drawn from the
    /// game's random numbers.
    FilePrep,
}

/// Whether a row is zero, so it can be left out of a serialized command.
fn is_zero_row(row: &i16) -> bool {
    *row == 0
}
