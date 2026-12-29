//! The Items screen: the two item lists, their categories and controls.
use super::{Inventory, InventoryAction, STOCK_ROWS, portraits::STOCKPILE};
use crate::{
    assets::Assets,
    presentation::{Action, Control},
};
use centurions_content::{Content, InventoryRecord, Warrior};
use centurions_core::Session;
use macroquad::prelude::*;
impl Inventory {
    /// Draws the Items window, or the trade or shop window: both warriors' lists with their
    /// portraits and scroll bars and the controls, each where the window's controls and pictures
    /// put it. `class_label` is the Append M.O.S. To Portrait preference.
    ///
    /// Original: Showitems, change, Display
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        content: &Content,
        state: &Session,
        assets: &Assets,
        class_label: bool,
        held_pointer: Option<Vec2>,
        controls: &mut Vec<Control>,
    ) {
        if self.items_window(state) {
            self.draw_items_window(content, state, assets, class_label, controls);
            return;
        }
        controls.clear();
        draw_rectangle(0., 20., 800., 580., WHITE);
        assets.panel(170, Rect::new(343., 20., 114., 387.));
        assets.panel(148, Rect::new(80., 407., 640., 73.));
        assets.panel(227, Rect::new(0., 407., 80., 73.));
        assets.panel(227, Rect::new(720., 407., 80., 73.));
        assets.panel(226, Rect::new(0., 480., 800., 120.));
        let stock = self.stock_shown(state);
        let mut counts = [0; 2];
        for (side, count) in counts.iter_mut().enumerate() {
            erase(assets, NAME_STRIPS[side]);
            let Some(warrior) = self
                .owner(state, side)
                .and_then(|owner| state.warriors.get(owner))
            else {
                *count = STOCK_ROWS;
                for (row, slot, item) in self.stock_rows(state, content) {
                    self.draw_item_row(content, assets, side, row, slot, &item, controls);
                }
                draw_shop_keeper(assets);
                continue;
            };
            let records = self.items(state, content, side).unwrap_or_default();
            *count = records.len();
            for (row, (slot, item)) in records.iter().skip(self.scroll[side]).take(9).enumerate() {
                self.draw_item_row(content, assets, side, row, *slot, item, controls);
            }
            draw_owner_footer(assets, warrior, side, records.len(), class_label);
        }
        for (side, layout) in SIDE_LAYOUT.iter().enumerate() {
            use crate::presentation::scroll_bar::{self, Part};
            let bar = layout.scroll;
            let (value, maximum) = (
                self.scroll[side] as i32,
                counts[side].saturating_sub(9) as i32,
            );
            scroll_bar::draw(bar, value, maximum);
            for (part, rect) in scroll_bar::parts(bar, value, maximum) {
                let delta = match part {
                    Part::Up => -1,
                    Part::Down => 1,
                    Part::PageUp => -9,
                    Part::PageDown => 9,
                    Part::Thumb => {
                        // One target for each row of the thumb, so the drag keeps the point it
                        // was gripped at.
                        for grip in 0..rect.h as u8 {
                            controls.push(Control {
                                rect: Rect::new(rect.x, rect.y + f32::from(grip), rect.w, 1.),
                                enabled: true,
                                action: Action::Inventory(InventoryAction::Thumb { side, grip }),
                            });
                        }
                        continue;
                    }
                };
                controls.push(Control {
                    rect,
                    enabled: true,
                    action: Action::Inventory(InventoryAction::Scroll { side, delta }),
                });
            }
        }
        if !Self::shop(state) {
            Self::draw_column(state, assets, class_label);
        }
        self.draw_credits(state, assets);
        if Self::shop(state) {
            if stock
                && let Some((side, slot)) = self.selected
                && let Ok(item) = self.record(state, content, side, slot)
                && let Ok(price) =
                    centurions_core::shop::price(state, content, item.id(), side == 0)
            {
                assets.text(
                    &price.to_string(),
                    SIDE_LAYOUT[side].price,
                    447.,
                    12,
                    YELLOW,
                );
            }
            // CNTL 131, 130, 132, 134, 135 over the authored PICT 170 categories.
            for (family, (y, height)) in [
                (20., 50.),
                (69., 50.),
                (120., 137.),
                (257., 49.),
                (307., 49.),
            ]
            .into_iter()
            .enumerate()
            {
                controls.push(Control {
                    rect: Rect::new(375., y, 50., height),
                    enabled: true,
                    action: Action::Inventory(InventoryAction::Category(family)),
                });
            }
            // Beside a second owner's pack PICT 202 covers CNTL 144, which then answers as the
            // first category.
            if !stock {
                crate::presentation::push_panel_control(
                    assets,
                    controls,
                    202,
                    ENTER_SHOP,
                    true,
                    Action::Inventory(InventoryAction::Category(0)),
                );
            }
        } else {
            crate::presentation::push_panel_control(
                assets,
                controls,
                202,
                ENTER_SHOP,
                state
                    .shop_access
                    .as_ref()
                    .is_some_and(|a| a.level == state.scenario_level),
                Action::Inventory(InventoryAction::Shop),
            );
        }
        self.draw_strips(state, assets, controls);
        let stockpile = (!Self::shop(state)).then_some((STOCKPILE, InventoryAction::Stockpile));
        let portraits = (0..2)
            .filter(|side| self.owner(state, *side).is_some())
            .map(|side| (PORTRAITS[side], InventoryAction::Portrait(side)));
        for (rect, action) in [
            (DONE, InventoryAction::Done),
            (REFIT[0], InventoryAction::Refit(0)),
            (REFIT[1], InventoryAction::Refit(1)),
            (ITEMS_WINDOW, InventoryAction::ItemsWindow),
        ]
        .into_iter()
        .chain(stockpile)
        .chain(portraits)
        {
            controls.push(Control {
                rect,
                enabled: if stock && matches!(action, InventoryAction::Refit(1)) {
                    false
                } else {
                    self.selected.is_some()
                        || matches!(
                            action,
                            InventoryAction::Done
                                | InventoryAction::Refit(_)
                                | InventoryAction::ItemsWindow
                                | InventoryAction::Portrait(_)
                        )
                },
                action: Action::Inventory(action),
            });
        }
        if let Some((side, slot)) = self.selected
            && let Ok(item) = self.record(state, content, side, slot)
            && let Some(map) = state.land(content)
        {
            self.detail(content, map, &item, side == 1 && stock, assets);
        }
        // While dragging a shop or trade row, follow the pointer with its icon.
        if let (Some((side, slot)), Some(point)) = (self.drag, held_pointer)
            && let Ok(item) = self.record(state, content, side, slot)
            && let Some(definition) = content.items.get(item.id().unsigned_abs() as usize)
            && let Ok(id) = centurions_content::records::ItemDefinition(definition).icon()
            && let Some(icon) = assets.icons.get(&id)
        {
            crate::assets::texture_in(icon, Rect::new(point.x - 16., point.y - 16., 32., 32.));
        }
        self.draw_information(content, state, assets, controls);
    }

    /// The stock rows shown from the scroll position, each with its slot of the family: a slot
    /// holding nothing shows as a blank row, and a stock item with a negative number ends the
    /// list there.
    ///
    /// Original: Display
    fn stock_rows(
        &self,
        state: &Session,
        content: &Content,
    ) -> Vec<(usize, usize, InventoryRecord)> {
        let Ok(stock) = centurions_core::shop::stock(state) else {
            return vec![];
        };
        let mut rows = vec![];
        for row in 0..9 {
            let slot = self.category * 200 + self.scroll[1] + row;
            let Some((_, id, _)) = stock.iter().find(|(index, ..)| *index == slot) else {
                continue;
            };
            if *id < 0 {
                break;
            }
            if let Ok(item) = centurions_core::shop::preview(content, *id) {
                rows.push((row, slot, item));
            }
        }
        rows
    }

    /// One item row: its icon, name, quantity with loaded ammunition, and stats.
    #[allow(clippy::too_many_arguments)]
    fn draw_item_row(
        &self,
        content: &Content,
        assets: &Assets,
        side: usize,
        row: usize,
        slot: usize,
        item: &InventoryRecord,
        controls: &mut Vec<Control>,
    ) {
        let rect = Rect::new(SIDE_LAYOUT[side].list, 36. + row as f32 * 40., 325., 39.);
        if self.selected == Some((side, slot)) {
            draw_rectangle(
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                Color::from_rgba(220, 230, 225, 255),
            );
        }
        if let Some(definition) = content.items.get(item.id().unsigned_abs() as usize)
            && let Ok(id) = centurions_content::records::ItemDefinition(definition).icon()
            && let Some(icon) = assets.icons.get(&id)
        {
            crate::assets::icon_in(icon, vec2(rect.x, rect.y));
        }
        let name = assets.names.get(&item.id()).map_or("", String::as_str);
        assets.text(name, rect.x + 42., rect.y + 17., 12, BLACK);
        if let Ok(amount) = item.charge()
            && amount > 0
        {
            // The loaded ammunition's icon sits 4 right of the pen and 2 below the row's top; the
            // pen then moves on 20.
            let mut x = rect.x + 42. + measure_text(name, Some(&assets.font), 12, 1.).width;
            if let Ok(ammo) = item.ammunition_id()
                && ammo != 0
                && let Some(definition) = content.items.get(ammo.unsigned_abs() as usize)
                && let Ok(icon) = centurions_content::records::ItemDefinition(definition).icon()
                && let Some(image) = assets.icons.get(&icon)
            {
                crate::assets::texture_in(image, Rect::new(x + 4., rect.y + 2., 16., 16.));
                x += 20.;
            }
            if let Ok(prefix) = assets
                .game_text
                .text(crate::game_strings::QUANTITY_PREFIX, true)
            {
                assets.text(
                    &format!("{prefix}{amount}"),
                    x,
                    rect.y + 17.,
                    12,
                    super::BLUE_COLOR,
                );
            }
        }
        self.row_stats(content, item, assets, rect.x + 42., rect.y + 30.);
        controls.push(Control {
            rect,
            enabled: true,
            action: Action::Inventory(InventoryAction::Item { side, slot }),
        });
    }
}

impl Inventory {
    /// Draws the party's credits in the PICT 148 strip, in yellow at 12 points over an 88 by 12
    /// box erased to the window's background: the pooled total, which the shop and the trade
    /// window both pool as they open.
    ///
    /// Original: Display, FUN_00139faa
    fn draw_credits(&self, state: &Session, assets: &Assets) {
        erase(assets, Rect::new(503., 436., 88., 12.));
        assets.text(&state.party_currency.to_string(), 505., 447., 12, YELLOW);
    }
}

/// The scroll bar of a list: CNTL 128 on the left, 129 on the right.
pub(super) fn scroll_rect(side: usize) -> Rect {
    SIDE_LAYOUT[side.min(1)].scroll
}

/// Erases `rect` to the window's background, 'ppat' 131 lined up on the window's origin.
pub(super) fn erase(assets: &Assets, rect: Rect) {
    crate::assets::fill_pattern(&assets.movie_background, rect, WINDOW_ORIGIN);
}

/// Where the shop and trade window's port starts on the screen.
const WINDOW_ORIGIN: Vec2 = vec2(0., 20.);
/// CNTL 144, Enter Shop, covered by PICT 202 away from a shop and beside a second owner.
const ENTER_SHOP: Rect = Rect::new(183., 411., 102., 40.);
/// CNTL 141, Done.
const DONE: Rect = Rect::new(663., 412., 50., 39.);
/// CNTL 133, the item button in the PICT 148 strip, which leaves for the Items window.
const ITEMS_WINDOW: Rect = Rect::new(600., 412., 59., 39.);
/// CNTL 138 and 139, the two Refit buttons in PICT 170.
const REFIT: [Rect; 2] = [
    Rect::new(375., 357., 50., 25.),
    Rect::new(375., 382., 50., 25.),
];
/// CNTL 137 and 153, the owners' portrait buttons, each framed by PICT 0.
const PORTRAITS: [Rect; 2] = [
    Rect::new(88., 413., 50., 50.),
    Rect::new(445., 413., 50., 50.),
];
/// The strips each owner's name is drawn in, erased before it.
const NAME_STRIPS: [Rect; 2] = [
    Rect::new(147., 457., 188., 17.),
    Rect::new(502., 457., 206., 17.),
];
/// Where each owner's item count is drawn across.
const COUNT_X: [f32; 2] = [50., 768.];
/// The picture framing an owner's portrait button.
const PORTRAIT_FRAME: i16 = 0;
/// The cicn that stands for the shop keeper in place of a second owner's portrait.
const SHOP_KEEPER_ICON: i16 = 2005;
/// Pascal "Shop Keeper", the right header's name while the stock shows.
const SHOP_KEEPER: u32 = 0x403ef8;

/// The right header while the shop's stock shows: the portrait button's frame, the shop keeper's
/// icon in the portrait's place and his title as the name.
///
/// Original: change
fn draw_shop_keeper(assets: &Assets) {
    assets.panel(PORTRAIT_FRAME, PORTRAITS[1]);
    if let Some(icon) = assets.icons.get(&SHOP_KEEPER_ICON) {
        crate::assets::texture_in(icon, Rect::new(SIDE_LAYOUT[1].portrait, 422., 32., 32.));
    }
    if let Ok(title) = assets.game_text.text(SHOP_KEEPER, true) {
        assets.text(&title, SIDE_LAYOUT[1].name, 471., 12, YELLOW);
    }
}

/// An owner's header under a list: the portrait button's frame, the name, the portrait with its
/// condition marks, cicn 2019 over the button below 1 stamina and cicn 2015 over the portrait
/// below -9; then the carried weight, capacity and item count beside it.
///
/// Original: change, updateshopwings
fn draw_owner_footer(
    assets: &Assets,
    warrior: &Warrior,
    side: usize,
    item_count: usize,
    class_label: bool,
) {
    let layout = &SIDE_LAYOUT[side];
    assets.panel(PORTRAIT_FRAME, PORTRAITS[side]);
    assets.text(&warrior.name, layout.name, 471., 12, YELLOW);
    let at = vec2(layout.portrait, 422.);
    crate::portrait::plot(
        assets,
        warrior,
        at,
        &crate::portrait::Marks {
            class_label,
            conditions: Some((at.x + 240., 40.)),
            automatic: false,
            in_combat: false,
        },
    );
    let stamina = warrior.record().stamina().unwrap_or(0);
    for (id, rect, shown) in [
        (2019, PORTRAITS[side], stamina < 1),
        (2015, Rect::new(at.x, at.y, 32., 32.), stamina < -9),
    ] {
        if shown && let Some(icon) = assets.icons.get(&id) {
            crate::assets::texture_in(icon, rect);
        }
    }
    let edge = layout.edge;
    assets.text(
        &warrior.record().load().unwrap_or(0).to_string(),
        edge + 4.,
        444.,
        12,
        YELLOW,
    );
    assets.text(
        &warrior.record().load_max().unwrap_or(0).to_string(),
        edge + 42.,
        444.,
        12,
        YELLOW,
    );
    assets.text(&item_count.to_string(), COUNT_X[side], 475., 12, YELLOW);
}

/// Horizontal positions that differ between the left (0) and right (1) lists.
struct SideLayout {
    list: f32,
    portrait: f32,
    name: f32,
    /// Left edge of the weight and count panel.
    edge: f32,
    /// The list's scroll bar: CNTL 128 on the left, 129 on the right.
    scroll: Rect,
    price: f32,
}

/// Where each side of the Items screen puts its list, portrait, name, weight
/// and count panel, scroll bar and price column.
const SIDE_LAYOUT: [SideLayout; 2] = [
    SideLayout {
        list: 10.,
        portrait: 97.,
        name: 151.,
        edge: 0.,
        scroll: Rect::new(352., 28., 16., 371.),
        price: 241.,
    },
    SideLayout {
        list: 470.,
        portrait: 455.,
        name: 503.,
        edge: 720.,
        scroll: Rect::new(434., 28., 16., 371.),
        price: 188.,
    },
];
