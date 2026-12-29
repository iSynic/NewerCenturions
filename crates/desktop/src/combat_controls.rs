//! The combat control panel (PICT 153), its buttons' hit rectangles and the
//! tactical view the combat screen looks through.
use crate::{
    input,
    presentation::{Action, Control, Inspection, UiState},
};
use centurions_core::{Command, Session};
use macroquad::prelude::*;

/// The Load control's place on the combat panel.
pub(crate) const LOAD: Rect = Rect::new(78., 546., 45., 16.);

/// The combat panel's buttons that change the tactical view.
#[derive(Clone, Copy, Debug)]
pub enum ViewAction {
    Center,
    Next,
    Previous,
    Move,
    Reveal,
    /// Escape while a cell to move the view to is being chosen: the view returns to
    /// the body whose turn it is.
    Return,
}

/// The body the combat panel shows for the current turn and the field origin the
/// tactical view keeps between turns.
#[derive(Default)]
pub struct View {
    pub body: Option<i16>,
    turn: Option<(i16, usize)>,
    /// The battle-order slot Next and Previous step from; each turn begins on the
    /// slot of the body whose turn it is.
    aim: Option<usize>,
    /// Reveal Friends: showrange(0)'s frames and lines stay until its
    /// WaitNextEvent loop takes a mouseDown or keyDown.
    pub reveal: bool,
    pub move_target: bool,
    /// Set while the panel shows the body the player centred or stepped to: the
    /// information repaint, which reads out the range to the body.
    information: bool,
    /// The command-click hold sweeping bodies, while the button is down.
    peek: Option<Peek>,
    /// The body a released peek left in the panel, with the turn it belongs to.
    shown: Option<(i16, (i16, usize))>,
    /// The body centerstage stepped the cursor to and framed, until the field is next redrawn.
    stepped: Option<i16>,
    /// The field the view shows, brought up to date once a frame by `follow`.
    field: Field,
}

/// The view origin as the screen last showed it and what it was last brought up to
/// date with.
#[derive(Clone, Copy, Default)]
struct Field {
    origin: Option<(i16, i16)>,
    /// A point a view control asked to centre the field on.
    centre: Option<(i16, i16)>,
    /// The turn the origin was last brought up to date for.
    turn: Option<(i16, usize)>,
    /// The acting warrior's position and action points then.
    actor: Option<((i16, i16), i16)>,
}

/// A held command-click: the body the sweep is on and whether it has moved off the
/// acting body.
struct Peek {
    current: i16,
    swept: bool,
}

impl View {
    /// The body the view is on: the player's pick for this turn, else the body whose
    /// turn it is.
    pub fn selected(&self, state: &Session) -> Option<i16> {
        let c = state.combat.as_ref()?;
        if self.turn == Some((c.combat_round, c.battle_order_index)) {
            self.body.or(c.active_body())
        } else {
            c.active_body()
        }
    }

    /// Whether the panel is repainting for a body the player centred or stepped to
    /// this turn.
    ///
    /// Original: combatupdate2
    pub fn information(&self, state: &Session) -> bool {
        self.peek.is_some()
            || self.held_body(state).is_some()
            || state.combat.as_ref().is_some_and(|c| {
                self.information && self.turn == Some((c.combat_round, c.battle_order_index))
            })
    }

    /// The body a released peek left in the panel for this turn.
    fn held_body(&self, state: &Session) -> Option<i16> {
        let c = state.combat.as_ref()?;
        self.shown
            .filter(|(_, turn)| *turn == (c.combat_round, c.battle_order_index))
            .map(|(body, _)| body)
    }

    /// The body the combat information panel shows: the one a peek is on or has left
    /// in the panel, else the one the view is on. The Items and Conditions buttons
    /// open the pop-up of this body.
    ///
    /// Original: combatinfo
    pub fn shown(&self, state: &Session) -> Option<i16> {
        if let Some(peek) = self.peek.as_ref().filter(|peek| peek.swept) {
            return Some(peek.current);
        }
        self.held_body(state).or_else(|| self.selected(state))
    }

    /// The body the cursor last stepped to this turn, which stays framed until the field is
    /// redrawn.
    ///
    /// Original: centerstage
    pub fn stepped(&self, state: &Session) -> Option<i16> {
        let c = state.combat.as_ref()?;
        self.stepped
            .filter(|_| self.turn == Some((c.combat_round, c.battle_order_index)))
    }

    /// The body a held peek frames on the battlefield in place of the acting body.
    pub fn peeked(&self) -> Option<i16> {
        self.peek.as_ref().map(|peek| peek.current)
    }

    /// Whether the peek is on a body whose guarding byte is set, which shows the
    /// shield cursor.
    ///
    /// Original: combatinfo
    pub fn shield(&self, state: &Session) -> bool {
        let Some(peek) = self.peek.as_ref().filter(|peek| peek.swept) else {
            return false;
        };
        let Some(combat) = state.combat.as_ref() else {
            return false;
        };
        if (0..9).contains(&peek.current) {
            return state
                .warriors
                .get(peek.current as usize)
                .is_some_and(|warrior| warrior.record().guarding().unwrap_or(0) != 0);
        }
        combat
            .roster
            .records
            .get((peek.current - 10) as usize)
            .is_some_and(|monster| monster.record().guarding() != 0)
    }

    /// Clears what belongs to the last turn when a new one has begun; the field the
    /// view shows stays.
    fn begin_turn(&mut self, c: &centurions_core::combat::Combat) {
        let turn = (c.combat_round, c.battle_order_index);
        if self.turn != Some(turn) {
            *self = Self {
                turn: Some(turn),
                field: self.field,
                ..Self::default()
            };
        }
    }

    /// Asks the field to centre on `point` when the view next follows the session.
    fn centre_on(&mut self, point: Option<(i16, i16)>) {
        if let Some(point) = point {
            self.field.centre = Some(point);
        }
    }

    /// Forgets the last battle's view, as a new battle begins or a game is loaded.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Centres the view on the acting body whatever the window shows, as the Capture
    /// button does before capture mode begins.
    ///
    /// Original: centerstage2
    pub fn stage(&mut self, state: &Session) {
        if let Some(c) = &state.combat {
            self.begin_turn(c);
            self.body = c.active_body();
            self.stepped = None;
            self.centre_on(c.active_body().and_then(|body| place(c, body)));
        }
    }

    /// Centres the view on a battlefield point.
    pub fn pan(&mut self, state: &Session, point: (i16, i16)) {
        if let Some(c) = &state.combat {
            self.begin_turn(c);
            self.centre_on(Some(point));
            self.stepped = None;
            self.move_target = false;
            self.information = false;
            self.shown = None;
        }
    }

    /// Carries out a view button: Center returns the battle-order cursor to the body whose turn
    /// it is, Next and Previous step it to the next or previous slot that holds a body, and the
    /// panel shows that body while the field centres on it if it still stands; Move chooses a
    /// cell to move the view to, Return leaves that choice for the body whose turn it is, and
    /// Reveal Friends toggles. `cursor` is the view cell last
    /// chosen while targeting, which keeps a body under it while a spell is being readied.
    ///
    /// Original: centerstage
    pub fn change(&mut self, state: &Session, action: ViewAction, cursor: (i16, i16), large: bool) {
        let Some(c) = &state.combat else { return };
        self.begin_turn(c);
        if let ViewAction::Reveal = action {
            // Reveal Friends keeps the view: showrange(0), then centerfield at
            // the current centre once a click or key arrives.
            self.reveal = !self.reveal;
            return;
        }
        self.shown = None;
        self.stepped = None;
        self.information = matches!(
            action,
            ViewAction::Center | ViewAction::Next | ViewAction::Previous | ViewAction::Return
        );
        let direction = match action {
            ViewAction::Return => {
                self.body = c.active_body();
                self.move_target = false;
                self.centre_on(c.active_body().and_then(|body| place(c, body)));
                return;
            }
            ViewAction::Center => {
                self.aim = Some(c.battle_order_index);
                self.move_target = false;
                0
            }
            ViewAction::Move => {
                self.body = c.active_body();
                self.move_target = true;
                return;
            }
            ViewAction::Reveal => return,
            ViewAction::Next => 1,
            ViewAction::Previous => -1,
        };
        let mut aim = self.aim.unwrap_or(c.battle_order_index) as i32;
        // The cursor wraps through slots 1..=109 until one holds a body; bounded
        // even if none does.
        for _ in 0..109 {
            aim += direction;
            if aim > 109 {
                aim = 1;
            }
            if aim < 1 {
                aim = 109;
            }
            if c.battle_order
                .get(aim as usize)
                .is_some_and(|body| *body != -1)
            {
                break;
            }
        }
        self.aim = Some(aim as usize);
        let Some(&body) = c.battle_order.get(aim as usize).filter(|body| **body != -1) else {
            return;
        };
        self.body = Some(body);
        self.stepped = Some(body);
        self.centre_on(standing_point(state, c, body, cursor, large));
    }
}

/// The point centerstage centres the field on for `body` when it still stands: its position,
/// moved by the targeting cursor's offset from the view's middle cell times the in-spell word,
/// so that while a spell is being readied the body comes to rest under the cursor. A warrior
/// with no stamina has no such point.
///
/// Original: centerstage
fn standing_point(
    state: &Session,
    c: &centurions_core::combat::Combat,
    body: i16,
    cursor: (i16, i16),
    large: bool,
) -> Option<(i16, i16)> {
    let standing = if body < 9 {
        state
            .warriors
            .get(usize::try_from(body).ok()?)?
            .stamina()
            .unwrap_or(0)
            > 0
    } else {
        c.roster
            .records
            .get(usize::try_from(body - 10).ok()?)?
            .stamina()
            .unwrap_or(0)
            > 0
    };
    if !standing {
        return None;
    }
    let (x, y) = place(c, body)?;
    let middle = 2 * i16::from(large) + 5;
    Some((
        x.wrapping_sub(cursor.0.wrapping_sub(middle).wrapping_mul(c.in_spell)),
        y.wrapping_sub(cursor.1.wrapping_sub(middle).wrapping_mul(c.in_spell)),
    ))
}

/// A body's tactical position: a warrior's below ten, a creature's from ten.
fn place(c: &centurions_core::combat::Combat, body: i16) -> Option<(i16, i16)> {
    if crate::acting::is_warrior_body(body) {
        c.squad.pos.get(usize::try_from(body).ok()?).copied()
    } else {
        c.roster
            .mon_pos
            .get(usize::try_from(body - 10).ok()?)
            .copied()
    }
}

impl View {
    /// Starts a peek on the acting body; false when there is none to start from.
    fn begin_peek(&mut self, state: &Session) -> bool {
        let Some(combat) = state.combat.as_ref() else {
            return false;
        };
        let Some(acting) = combat.active_body() else {
            return false;
        };
        if combat.capture_actor.is_some() || self.reveal || self.move_target {
            return false;
        }
        self.peek = Some(Peek {
            current: acting,
            swept: false,
        });
        true
    }

    /// Moves a held peek to `body` when it differs from the body it is on.
    fn sweep_peek(&mut self, body: i16) {
        if let Some(peek) = self.peek.as_mut()
            && peek.current != body
        {
            peek.current = body;
            peek.swept = true;
        }
    }

    /// Ends the peek. The panel keeps the last body shown unless a spell is being
    /// readied, when it shows the acting warrior again.
    fn end_peek(&mut self, state: &Session) {
        let Some(peek) = self.peek.take() else { return };
        let Some(combat) = state.combat.as_ref() else {
            return;
        };
        self.shown = (peek.swept && combat.in_spell == 0).then_some((
            peek.current,
            (combat.combat_round, combat.battle_order_index),
        ));
    }
}

/// The body on the battlefield cell `point`, as the field map names it: a warrior
/// below nine or a creature from ten to a hundred and ten.
fn body_on(state: &Session, point: (i16, i16)) -> Option<i16> {
    let combat = state.combat.as_ref()?;
    let index = centurions_content::mission::OpeningMission::index(
        i32::from(point.0 + combat.field.map_shift.0 + 5),
        i32::from(point.1 + combat.field.map_shift.1 + 5),
    )
    .ok()?;
    let body = combat.field.tiles[index].wrapping_abs();
    let present = if (0..9).contains(&body) {
        state.warriors.get(body as usize).is_some()
    } else {
        (10..=110).contains(&body) && combat.roster.records.get((body - 10) as usize).is_some()
    };
    present.then_some(body)
}

/// Command-click and hold on the battlefield previews the information of each body
/// the pointer sweeps over: the body is framed, the panel shows it and a guarding
/// body brings up the shield cursor. Releasing the button ends the preview. Returns
/// whether the preview owns this frame's input.
///
/// Original: combatinfo
pub fn peek(state: &Session, ui: &mut UiState, pointer: Option<Vec2>) -> bool {
    if state.combat.is_none() {
        ui.combat_view.peek = None;
        return false;
    }
    if ui.combat_view.peek.is_some() {
        if !is_mouse_button_down(MouseButton::Left) {
            ui.combat_view.end_peek(state);
            return true;
        }
    } else {
        let allowed = ui.inspection.is_none() || crate::targeting::active(state, ui);
        if !(is_mouse_button_pressed(MouseButton::Left)
            && crate::application::command_modifier()
            && allowed
            && pointer.is_some_and(|point| ui.field_window().contains(point))
            && ui.combat_view.begin_peek(state))
        {
            return false;
        }
    }
    if let Some(point) = pointer.filter(|point| ui.field_window().contains(*point))
        && let Some(cell) = map_position(state, ui, point)
        && let Some(body) = body_on(state, cell)
    {
        ui.combat_view.sweep_peek(body);
    }
    true
}

/// The default colour cursor the game installs at startup and restores after modals: 'crsr' 128.
const DEFAULT_CURSOR: i16 = 128;
/// The colour cursor combatinfo shows over a guarding body: 'crsr' 132.
const SHIELD_CURSOR: i16 = 132;
/// Base resource id for the 3x3 directional movement cursors: 'crsr' 138..=146.
const WALK_ARROW_BASE: i16 = 138;
/// Base resource id for the 3x3 outer combat directional cursors: 'crsr' 164..=172.
const COMBAT_ARROW_BASE: i16 = 164;
/// Base resource id for remaining-pick countdown cursors: 'crsr' 147..=155.
const COUNT_CURSOR_BASE: i16 = 147;
/// The typed-encounter word-entry cursor: 'crsr' 155.
const TYPED_CURSOR: i16 = 155;

/// Computes the 3x3 sector (0..=8) of `point` around map cell `(cx, cy)` inside `viewport`.
///
/// Original: updatearrow
fn arrow_sector(viewport: Rect, point: Vec2, cx: i16, cy: i16) -> i16 {
    let lx = (point.x - viewport.x) as i32;
    let ly = (point.y - viewport.y) as i32;
    let mut sector = 0;
    if ly > i32::from(cy) * 32 - 32 {
        sector += 3;
    }
    if ly > i32::from(cy) * 32 + 64 {
        sector += 3;
    }
    if lx > i32::from(cx) * 32 - 32 {
        sector += 1;
    }
    if lx > i32::from(cx) * 32 + 64 {
        sector += 1;
    }
    sector
}

/// Chooses the active Cargo Pod colour cursor id for the current screen, modal and pointer.
///
/// Original: ToolBoxInit, combatinfo, updatespell, updatearrow, getchoice, actionpicker, bodycount, getword
fn active_cursor_id(state: &Session, ui: &UiState, pointer: Vec2, map_unobstructed: bool) -> i16 {
    if ui.combat_view.shield(state) {
        return SHIELD_CURSOR;
    }
    if let Some(id) = ui.targeting.count_cursor.take() {
        return id;
    }
    if let Some(actions) = &state.encounter_actions {
        let picked = actions.iter().filter(|chosen| **chosen).count() as i32;
        let remaining = (3 - picked).clamp(0, 7) as i16;
        return COUNT_CURSOR_BASE + remaining;
    }
    if let Some(selection) = &state.outdoor_psi {
        let remaining = (i32::from(selection.remaining)).clamp(0, 7) as i16;
        return COUNT_CURSOR_BASE + remaining;
    }
    if let Some(presentation) = state
        .exploration
        .as_ref()
        .and_then(|position| position.presentation.as_ref())
    {
        match presentation {
            centurions_core::Presentation::PartyPick { remaining, .. } => {
                return COUNT_CURSOR_BASE + (*remaining).clamp(0, 7);
            }
            centurions_core::Presentation::Survivors => {
                if let Some(survivors) = &state.survivors {
                    let picked = survivors.selected.iter().filter(|chosen| **chosen).count() as i32;
                    let remaining = (survivors.limit as i32 - picked).clamp(0, 7) as i16;
                    return COUNT_CURSOR_BASE + remaining;
                }
            }
            centurions_core::Presentation::Typed { .. } if ui.typed_entry => {
                return TYPED_CURSOR;
            }
            _ => {}
        }
    }
    if map_unobstructed && ui.inspection.is_none() && !crate::targeting::active(state, ui) {
        let large = ui.large_field();
        let cells = if large { 14 } else { 10 };
        let viewport = Rect::new(
            0.,
            crate::layout::MENU_BAR,
            cells as f32 * 32.,
            cells as f32 * 32.,
        );
        if viewport.contains(pointer) {
            if state.phase == centurions_core::Phase::Combat
                && let Some(combat) = &state.combat
            {
                let origin = origin(state, ui).unwrap_or((0, 0));
                let center = if large { 7 } else { 5 };
                let (cx, cy) = combat
                    .active_body()
                    .filter(|body| (0..6).contains(body))
                    .and_then(|body| combat.squad.pos.get(body as usize))
                    .map_or((center, center), |pos| (pos.0 - origin.0, pos.1 - origin.1));
                let sector = arrow_sector(viewport, pointer, cx, cy);
                let cell_x = ((pointer.x - viewport.x) as i16) / 32;
                let cell_y = ((pointer.y - viewport.y) as i16) / 32;
                let base =
                    if (cx - 1..=cx + 1).contains(&cell_x) && (cy - 1..=cy + 1).contains(&cell_y) {
                        WALK_ARROW_BASE
                    } else {
                        COMBAT_ARROW_BASE
                    };
                return base + sector;
            }
            if state.phase == centurions_core::Phase::Exploration
                && let Some(position) = &state.exploration
                && position.presentation.is_none()
            {
                let (ox, oy) = crate::layout::outdoor_origin(position.x, position.y, large);
                let cx = (position.x - ox) as i16;
                let cy = (position.y - oy) as i16;
                return WALK_ARROW_BASE + arrow_sector(viewport, pointer, cx, cy);
            }
        }
    }
    DEFAULT_CURSOR
}

/// Draws the active Cargo Pod colour cursor at `pointer` and hides the host pointer while it is
/// shown.
///
/// Original: ToolBoxInit, combatinfo, updatespell, updatearrow
pub fn draw_peek_cursor(
    state: &Session,
    assets: &crate::assets::Assets,
    ui: &UiState,
    pointer: Option<Vec2>,
    map_unobstructed: bool,
) {
    let cursor = pointer.and_then(|point| {
        let id = active_cursor_id(state, ui, point, map_unobstructed);
        assets
            .cursors
            .get(&id)
            .or_else(|| assets.cursors.get(&DEFAULT_CURSOR))
            .map(|entry| (entry, point))
    });
    show_mouse(cursor.is_none());
    if let Some(((texture, hotspot), point)) = cursor {
        draw_texture(
            texture,
            point.x - f32::from(hotspot.0),
            point.y - f32::from(hotspot.1),
            WHITE,
        );
    }
}

/// The battlefield cell at the view's top left: the playback's view while it runs,
/// otherwise the origin the view last followed, or before it has followed this battle the
/// origin centred on the body whose turn it is.
pub fn origin(state: &Session, ui: &UiState) -> Option<(i16, i16)> {
    if let Some(origin) = ui.playback.as_ref().and_then(|playback| playback.view) {
        return Some(origin);
    }
    let c = state.combat.as_ref()?;
    match ui.combat_view.field.origin {
        Some(origin) => Some(origin),
        None => Some(centered(c, place(c, c.active_body()?)?, ui.large_field())),
    }
}

/// Brings the view up to date with the session, once a frame and after each command. The view
/// keeps its origin until something recentres it: the playback while it runs; at the start of
/// each turn, the body whose turn it is when it stands outside the window; a warrior's step, on
/// the warrior; an action that leaves the warrior outside the window, centerstage(0) on the
/// battle-order cursor's body, which the panel then shows, centring on it if it still stands;
/// and the view controls. A battle begins centred on the body whose turn it is.
///
/// Original: getup, combat, combatchoice
pub fn follow(state: &Session, ui: &mut UiState) {
    let Some(c) = state.combat.as_ref() else {
        ui.combat_view.field = Field::default();
        return;
    };
    if let Some(origin) = ui.playback.as_ref().and_then(|playback| playback.view) {
        ui.combat_view.field.origin = Some(origin);
        return;
    }
    let large = ui.large_field();
    let cursor = ui.targeting.cursor;
    let view = &mut ui.combat_view;
    let field = view.field;
    let turn = (c.combat_round, c.battle_order_index);
    let actor = c.active_body();
    let actor_place = actor.and_then(|body| place(c, body));
    let warrior = actor
        .filter(|body| crate::acting::is_warrior_body(*body))
        .and_then(|body| Some((actor_place?, state.warriors.get(body as usize)?)))
        .map(|(point, warrior)| (point, warrior.record().action_points().unwrap_or(0)));
    let Some(mut origin) = field
        .origin
        .or_else(|| Some(centered(c, actor_place?, large)))
    else {
        return;
    };
    if field.turn != Some(turn) {
        if let Some(point) = actor_place
            && !in_window(origin, point, large)
        {
            origin = centered(c, point, large);
            view.stepped = None;
        }
    } else if let (Some((point, points)), Some((before, points_before))) = (warrior, field.actor) {
        if point != before {
            origin = centered(c, point, large);
            view.stepped = None;
        } else if points != points_before && !in_window(origin, point, large) {
            let aim = view
                .aim
                .filter(|_| view.turn == Some(turn))
                .unwrap_or(c.battle_order_index);
            if let Some(&body) = c.battle_order.get(aim).filter(|body| **body != -1) {
                view.begin_turn(c);
                view.aim = Some(aim);
                view.body = Some(body);
                view.information = true;
                view.shown = None;
                view.stepped = Some(body);
                if let Some(point) = standing_point(state, c, body, cursor, large) {
                    origin = centered(c, point, large);
                }
            }
        }
    }
    if let Some(point) = field.centre {
        origin = centered(c, point, large);
    }
    view.field = Field {
        origin: Some(origin),
        centre: None,
        turn: Some(turn),
        actor: warrior,
    };
}

/// Whether a body's place lies inside the window the field shows: view columns 1 to 12 and
/// rows 1 to 11 of the large field, columns and rows 1 to 7 of the small one.
///
/// Original: inwindow
pub fn in_window(origin: (i16, i16), point: (i16, i16), large: bool) -> bool {
    let large = i16::from(large);
    (1..8 + 5 * large).contains(&(point.0 - origin.0))
        && (1..8 + 4 * large).contains(&(point.1 - origin.1))
}

/// The origin center gives the view for a body at `point`: unchanged while the body stands in
/// view cells 1 to 8 on both axes, otherwise centred on it.
///
/// Original: center
pub fn center(
    c: &centurions_core::combat::Combat,
    origin: (i16, i16),
    point: (i16, i16),
    large: bool,
) -> (i16, i16) {
    if (1..=8).contains(&(point.0 - origin.0)) && (1..=8).contains(&(point.1 - origin.1)) {
        origin
    } else {
        centered(c, point, large)
    }
}

/// The view origin that puts a tactical position at the view's centre cell, cell 7 across and
/// down on the large field and cell 5 on the small one, with the view held on the field map to
/// 0..=75 (0..=79 on the small field) on both axes.
///
/// Original: centerfield
pub fn centered(c: &centurions_core::combat::Combat, point: (i16, i16), large: bool) -> (i16, i16) {
    let (centre, bound) = if large { (7, 75) } else { (5, 79) };
    let shift = (c.field.map_shift.0 + 5, c.field.map_shift.1 + 5);
    (
        (point.0 - centre).clamp(-shift.0, bound - shift.0),
        (point.1 - centre).clamp(-shift.1, bound - shift.1),
    )
}

/// The combat panel's button controls (PICT 153), enabled for the acting
/// warrior's current choices.
pub fn buttons(state: &Session, selected: usize) -> Vec<Control> {
    let actor = state
        .combat
        .as_ref()
        .and_then(|c| c.active_body())
        .filter(|i| (0..state.warriors.len() as i16).contains(i))
        .map_or(selected, |i| i as usize);
    let firearm = state.warriors[actor].record().toggle();
    // The controls sit 20 pixels lower here than in the game's window (combat's
    // Guard at 526, 436 is drawn at 526, 456).
    let entries = [
        (
            Rect::new(526., 456., 46., 15.),
            Action::Command(Command::Guard),
        ),
        (
            Rect::new(579., 456., 46., 15.),
            Action::Command(Command::DelayTurn),
        ),
        (
            Rect::new(632., 456., 47., 15.),
            Action::Command(Command::EndTurn),
        ),
        (
            Rect::new(684., 456., 41., 15.),
            Action::Command(Command::SetFirearmMode {
                warrior: actor,
                enabled: !firearm,
            }),
        ),
        (
            Rect::new(526., 476., 99., 15.),
            Action::CombatView(ViewAction::Reveal),
        ),
        (
            Rect::new(632., 476., 46., 15.),
            Action::CombatView(ViewAction::Move),
        ),
        (
            Rect::new(684., 476., 41., 15.),
            Action::Open(Inspection::FireTargets),
        ),
        (
            Rect::new(526., 496., 51., 15.),
            Action::Command(Command::RequestCombatEscape),
        ),
        (
            Rect::new(584., 496., 41., 15.),
            Action::Command(Command::UndoCombatMove),
        ),
        (
            Rect::new(632., 496., 47., 15.),
            Action::CombatView(ViewAction::Center),
        ),
        (
            Rect::new(526., 516., 57., 15.),
            Action::Open(Inspection::Bandage),
        ),
        (
            Rect::new(590., 516., 35., 15.),
            Action::CombatView(ViewAction::Next),
        ),
        (
            Rect::new(632., 516., 47., 15.),
            Action::CombatView(ViewAction::Previous),
        ),
        (
            Rect::new(468., 449., 50., 39.),
            Action::Command(Command::BeginAutomaticTurn),
        ),
        (
            Rect::new(468., 488., 50., 50.),
            Action::Open(Inspection::Items),
        ),
        (
            Rect::new(468., 538., 50., 50.),
            Action::Open(Inspection::Psi),
        ),
        (
            Rect::new(518., 538., 50., 50.),
            Action::Command(Command::BeginCapture),
        ),
        (
            Rect::new(45., 526., 16., 34.),
            Action::Command(Command::SetFirearmMode {
                warrior: actor,
                enabled: !firearm,
            }),
        ),
        (LOAD, input::refill_action(state, actor)),
        (
            Rect::new(125., 546., 178., 16.),
            Action::Open(Inspection::Weapons),
        ),
        (
            Rect::new(7., 455., 66., 66.),
            Action::Application(crate::application::ApplicationAction::CombatInformation(
                state
                    .combat
                    .as_ref()
                    .and_then(|c| c.active_body())
                    .unwrap_or(actor as i16),
            )),
        ),
    ];
    entries
        .into_iter()
        .map(|(rect, action)| Control {
            rect,
            enabled: input::available(state, actor, &action),
            action,
        })
        .collect()
}

/// The action a combat key press stands for (G, D, F, W and so on, one for
/// each panel button), if its button is available.
pub fn shortcut(key: KeyCode, state: &Session, selected: usize) -> Option<Action> {
    let index = match key {
        KeyCode::G => 0,
        KeyCode::D => 1,
        KeyCode::F | KeyCode::Space => 2,
        KeyCode::W => 3,
        KeyCode::R => 4,
        KeyCode::M => 5,
        KeyCode::T => 6,
        KeyCode::E => 7,
        KeyCode::U => 8,
        KeyCode::C => 9,
        KeyCode::B => 10,
        KeyCode::N => 11,
        KeyCode::P => 12,
        KeyCode::A => 13,
        KeyCode::I => 14,
        KeyCode::S => 15,
        KeyCode::L => 18,
        _ => return None,
    };
    buttons(state, selected)
        .get(index)
        .map(|c| c.action.clone())
}

/// The Auto boxes, CNTL 190..195, keep each warrior's automatic flag between
/// turns.
pub fn draw_automatic(
    state: &Session,
    assets: &crate::assets::Assets,
    controls: &mut Vec<Control>,
) {
    let Some(c) = &state.combat else { return };
    for member in 0..state.warriors.len() {
        let rect = assets.main_controls[&(crate::layout::control::AUTO_POSITION + member as i16)];
        assets.panel(if c.do_auto[member] { 179 } else { 180 }, rect);
        let action = Action::Command(Command::ToggleCombatAuto { warrior: member });
        controls.push(Control {
            rect,
            enabled: input::available(state, member, &action),
            action,
        });
    }
}

/// Draws changeweapon's menu for the acting warrior from the current page, at the change-weapon
/// control.
///
/// Original: changeweapon
pub fn draw_weapons(
    state: &Session,
    assets: &crate::assets::Assets,
    ui: &UiState,
    controls: &mut Vec<Control>,
) {
    let Ok(member) = centurions_core::combat::controls::actor(state) else {
        return;
    };
    let Ok(rows) = crate::weapon_menu::rows(&state.warriors[member], assets) else {
        return;
    };
    let shown: Vec<_> = rows.into_iter().skip(ui.page).take(WEAPON_ROWS).collect();
    let size = crate::weapon_menu::size(assets, &shown);
    let at = vec2((726. - size.x).max(0.), (456. - size.y).max(20.));
    crate::weapon_menu::draw(assets, &shown, at, controls, |slot| {
        Action::Command(Command::SelectCombatWeapon { slot })
    });
}

/// The rows of the combat weapon menu shown at once.
pub const WEAPON_ROWS: usize = 14;

/// Converts an in-map logical point using the same visible origin as targeting.
pub fn map_position(state: &Session, ui: &UiState, pointer: Vec2) -> Option<(i16, i16)> {
    let (x, y) = origin(state, ui)?;
    Some((
        x + ((pointer.x - crate::layout::MAP.x) / 32.) as i16,
        y + ((pointer.y - crate::layout::MAP.y) / 32.) as i16,
    ))
}
