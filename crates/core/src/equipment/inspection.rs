//! The lists of the shop and trade window: their owners, weighing and the rows shown.
use crate::{Event, RuleError, Session};
use centurions_content::records::{InventorySlots, SHOP_SLOTS};
use centurions_content::{Content, InventoryRecord};

/// Cargo Pod `snd ` 141 "Out of Targets", which the window plays when a list changes owner.
const OWNER_SOUND: i16 = 141;
/// The sound of a member strip click that changes no owner.
const SAME_OWNER_SOUND: i16 = 143;

/// What one list of the window shows: a warrior's pack, or the shop's stock of an item family.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WindowList {
    Pack(usize),
    Stock(usize),
}

/// The window's headers are drawn again: the left owner's load is weighed, then the right
/// owner's when a warrior's pack is shown there, the change sounding when the player made it, and
/// the list on the changed side is shown again from its top.
///
/// Original: change
fn change(
    state: &mut Session,
    content: &Content,
    lists: [WindowList; 2],
    side: usize,
    sound: bool,
) -> Result<Vec<Event>, RuleError> {
    for list in lists {
        if let WindowList::Pack(member) = list {
            super::weigh(state, content, member)?;
        }
    }
    display(state, content, lists[side], 0)?;
    Ok(if sound {
        vec![Event::Sound {
            resource_id: OWNER_SOUND,
        }]
    } else {
        vec![]
    })
}

/// Shows the window's two lists as the window is put up: the left list's headers and rows, then
/// the right list's, each list from its top.
///
/// Original: Showitems, change
pub(crate) fn show_lists(
    state: &mut Session,
    content: &Content,
    lists: [WindowList; 2],
) -> Result<(), RuleError> {
    change(state, content, lists, 0, false)?;
    change(state, content, lists, 1, false)?;
    Ok(())
}

/// A member strip of the shop or trade window. The second owner cannot change while a limited
/// stock is being taken (warning 158). A click on a member already shown on either side only
/// sounds; otherwise the warrior shown before on that side, if any, has the movement worked out
/// again and the pack tidied, and the member chosen takes that side, the window weighing both
/// owners and sounding the change. In a shop the right strip puts the member's pack in place of
/// the stock. The selected warrior and the Items window's scroll position stay.
///
/// Original: choice, change
pub(crate) fn choose_owner(
    state: &mut Session,
    content: &Content,
    members: [usize; 2],
    side: usize,
    member: usize,
) -> Result<Vec<Event>, RuleError> {
    let shop = window(state, members)?;
    if side > 1 {
        return Err(RuleError::Refused { feedback: vec![] });
    }
    if side == 1 && state.globals.limited_stock != 0 {
        return Err(RuleError::Refused {
            feedback: vec![crate::feedback::GameFeedback::Warning { index: 158 }],
        });
    }
    let right = right_owner(state, shop, members);
    if member >= state.warriors.len() || member == members[0] || Some(member) == right {
        return Ok(vec![Event::Sound {
            resource_id: SAME_OWNER_SOUND,
        }]);
    }
    if let Some(previous) = if side == 0 { Some(members[0]) } else { right } {
        let mission = super::transactions::mission(state, content)?;
        let previous = &mut state.warriors[previous];
        crate::combat::calculate_movement(previous, super::race_movement(previous, mission)?)?;
        crate::items::compact(previous)?;
    }
    if shop && side == 1 {
        state.globals.second_owner = Some(member as u8);
    }
    let lists = if side == 0 {
        [
            WindowList::Pack(member),
            right.map_or(WindowList::Stock(0), WindowList::Pack),
        ]
    } else {
        [WindowList::Pack(members[0]), WindowList::Pack(member)]
    };
    change(state, content, lists, side, true)
}

/// Whether the shop window, rather than the trade window, is up; refused unless one of them can be
/// showing these owners.
fn window(state: &Session, members: [usize; 2]) -> Result<bool, RuleError> {
    let shop = state
        .exploration
        .as_ref()
        .is_some_and(|position| position.presentation == Some(crate::Presentation::Shop));
    if state.phase != crate::Phase::Exploration
        || state
            .exploration
            .as_ref()
            .is_none_or(|position| position.presentation.is_some() && !shop)
        || members.iter().any(|shown| *shown >= state.warriors.len())
    {
        return Err(RuleError::Refused { feedback: vec![] });
    }
    Ok(shop)
}

/// The warrior whose pack the right list shows: the trade window's second member, or in a shop
/// the second owner, none while the stock shows.
fn right_owner(state: &Session, shop: bool, members: [usize; 2]) -> Option<usize> {
    if shop {
        state.globals.second_owner.map(usize::from)
    } else {
        Some(members[1])
    }
}

/// What the right list shows: the right owner's pack, or the stock of `family`.
fn right_list(state: &Session, shop: bool, members: [usize; 2], family: usize) -> WindowList {
    right_owner(state, shop, members).map_or(WindowList::Stock(family), WindowList::Pack)
}

/// The family whose category button takes its family without being pressed down.
const UNPRESSED_FAMILY: usize = 2;

/// A category button of the shop window. Every button but the middle one puts the stock back in
/// place of a second owner's pack, the window weighing the left owner and sounding the change,
/// and shows its family's stock from the top. The middle button only takes its family, showing it
/// from the top when the stock shows and the family changes.
///
/// Original: choice, change, Display
pub(crate) fn choose_family(
    state: &mut Session,
    content: &Content,
    members: [usize; 2],
    shown: usize,
    family: usize,
) -> Result<Vec<Event>, RuleError> {
    if !window(state, members)? || family >= 5 || shown >= 5 {
        return Err(RuleError::Refused { feedback: vec![] });
    }
    let pressed = family != UNPRESSED_FAMILY;
    let mut events = vec![];
    if pressed && state.globals.second_owner.take().is_some() {
        let lists = [WindowList::Pack(members[0]), WindowList::Stock(family)];
        events = change(state, content, lists, 1, true)?;
    }
    if pressed || (shown != family && state.globals.second_owner.is_none()) {
        display(state, content, WindowList::Stock(family), 0)?;
    }
    Ok(events)
}

/// An owner's portrait button of the shop or trade window: the owner on that side has the
/// movement worked out again before the warrior view opens, and the left owner is the selected
/// warrior afterwards. The right portrait answers only while a warrior's pack shows there.
///
/// Original: choice, movecalc
pub(crate) fn view_owner(
    state: &mut Session,
    content: &Content,
    members: [usize; 2],
    side: usize,
) -> Result<Vec<Event>, RuleError> {
    let shop = window(state, members)?;
    let owner = match side {
        0 => Some(members[0]),
        1 => right_owner(state, shop, members),
        _ => None,
    }
    .ok_or(RuleError::Refused { feedback: vec![] })?;
    let mission = super::transactions::mission(state, content)?;
    let warrior = &mut state.warriors[owner];
    crate::combat::calculate_movement(warrior, super::race_movement(warrior, mission)?)?;
    state.set_warrior_selector(members[0]);
    Ok(vec![])
}

/// Cargo Pod `snd ` 30005 "Bamboo", which sounds as the window is put up again.
const WINDOW_SOUND: i16 = 30005;

/// The shop or trade window put up again once the item information an option-drag opened over
/// it, or the warrior view an owner's portrait opened, is closed: the window sounds, both owners
/// are weighed again and both lists shown from their tops, the stock in the family it showed.
///
/// Original: moveicon, choice, Showitems, change, Display
pub(crate) fn restore_window(
    state: &mut Session,
    content: &Content,
    members: [usize; 2],
    shop_family: usize,
) -> Result<Vec<Event>, RuleError> {
    let shop = window(state, members)?;
    let lists = [
        WindowList::Pack(members[0]),
        right_list(state, shop, members, shop_family),
    ];
    show_lists(state, content, lists)?;
    Ok(vec![Event::Sound {
        resource_id: WINDOW_SOUND,
    }])
}

/// Shows the nine visible rows of a list from its scroll position. A stock row shows the slot at
/// its place in the family, blank when the slot holds nothing, and a stock item with a negative
/// number ends the stock list there. A pack row whose place on the screen is at or past the
/// warrior's item count shows as blank.
///
/// Original: Display
pub(crate) fn display(
    state: &mut Session,
    content: &Content,
    list: WindowList,
    scroll: usize,
) -> Result<(), RuleError> {
    match list {
        WindowList::Stock(family) => {
            if family >= 5 || scroll >= 1000 {
                return Err("shop inventory view outside native rows".into());
            }
            for row in 0..9 {
                let slot = family * 200 + scroll + row;
                if slot >= SHOP_SLOTS {
                    return Err("shop inventory view outside native rows".into());
                }
                let stock = &state.globals.the_shop;
                let id = if stock.quantity(slot)? != 0 {
                    stock.item(slot)?
                } else {
                    0
                };
                if id < 0 {
                    break;
                }
                crate::shop::display_record(state, content, id)?;
            }
        }
        WindowList::Pack(member) => {
            let warrior = state
                .warriors
                .get(member)
                .ok_or("inventory member missing")?;
            let row = scroll
                .checked_add(8)
                .filter(|row| *row < 100)
                .ok_or("inventory scroll outside native rows")?;
            let record = InventorySlots(&warrior.bytes).slot(row)?;
            let id = if warrior.inventory()?.len() > 8 {
                record.id()
            } else {
                0
            };
            display_owned_row(state, content, record, id)?;
        }
    }
    Ok(())
}

/// Shows all nine visible rows of each list, then the selected row.
///
/// Original: updateshop, Display
pub(crate) fn inspect(
    state: &mut Session,
    content: &Content,
    members: [usize; 2],
    scroll: [usize; 2],
    selected: Option<(usize, usize)>,
    shop_family: usize,
) -> Result<Vec<Event>, RuleError> {
    if state.exploration.as_ref().is_some_and(|position| {
        position.presentation.as_ref().is_some_and(|presentation| {
            !matches!(
                presentation,
                crate::Presentation::Shop | crate::Presentation::Typed { .. }
            )
        })
    }) {
        return Err(RuleError::Refused { feedback: vec![] });
    }
    let shop = state
        .exploration
        .as_ref()
        .is_some_and(|position| position.presentation == Some(crate::Presentation::Shop));
    display(state, content, WindowList::Pack(members[0]), scroll[0])?;
    let right = right_list(state, shop, members, shop_family);
    display(state, content, right, scroll[1])?;
    let owners = [
        members[0],
        right_owner(state, shop, members).unwrap_or(members[1]),
    ];
    let stock = matches!(right, WindowList::Stock(_));
    if let Some((side, slot)) = selected {
        if side > 1 || slot >= if stock && side == 1 { 1000 } else { 100 } {
            return Err("inventory selection outside native rows".into());
        }
        if stock && side == 1 {
            let id = crate::shop::stock_family(state, shop_family)?
                .into_iter()
                .find(|(index, _, _)| *index == slot)
                .ok_or("selected shop stock missing")?
                .1;
            if usize::from(id.unsigned_abs()) / 200 != shop_family {
                return Err("selected shop stock outside displayed family".into());
            }
            crate::shop::display_record(state, content, id)?;
        } else {
            let record = state
                .warriors
                .get(owners[side])
                .ok_or("inventory member missing")?
                .inventory()?
                .get(slot)
                .cloned()
                .ok_or("inventory selection missing")?;
            let id = record.id();
            display_owned_row(state, content, record, id)?;
        }
    }
    Ok(vec![])
}

/// Copies an owned row into the work record and loads item `id`'s definition as stored, clearing
/// the icon of a blank row.
///
/// Original: Display, ploticon
fn display_owned_row(
    state: &mut Session,
    content: &Content,
    record: InventoryRecord,
    id: i16,
) -> Result<(), RuleError> {
    let mut definition = content
        .items
        .get(usize::from(id.unsigned_abs()))
        .ok_or("inventory display definition missing")?
        .clone();
    if id == 0 {
        definition[10..12].fill(0);
    }
    state.globals.loaded_item_field32 = centurions_content::word(&definition, 32)?;
    state.globals.loaded_items.item = Some(definition);
    state.globals.inventory_record = record;
    Ok(())
}
