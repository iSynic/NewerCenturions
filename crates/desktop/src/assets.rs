use centurions_content::{Content, ContentError, graphics, read_resource, ui};
use macroquad::prelude::*;
use std::{collections::HashMap, path::Path};

/// The PICT ids the game draws from the application's own resources: the
/// screens, dialog backgrounds, buttons and combat panels.
const APPLICATION_PICTURES: &[i16] = &[
    1, 2, 4, 6, 7, 19, 128, 130, 131, 132, 142, 149, 151, 154, 158, 159, 160, 162, 165, 168, 173,
    179, 180, 181, 182, 183, 187, 195, 203, 204, 214, 215, 216, 221, 222, 233, 234, 235, 15, 16,
    133, 134, 136, 137, 138, 144, 147, 148, 150, 152, 153, 156, 167, 170, 175, 190, 191, 202, 193,
    194, 145, 201, 161, 176, 184, 198, 207, 230, 232, 212, 213, 226, 227, 216, 402, 403, 163, 229,
    231, 401, 146, 192, 206, 185, 186,
];

/// The Cargo Pod colour cursors the game switches among with SetCCursor: 'crsr' 128 to 172.
const COLOUR_CURSORS: std::ops::RangeInclusive<i16> = 128..=172;

/// Dialog windows whose 'DLOG' bounds and 'DITL' items are loaded from the
/// Cargo Pod; 'DITL' 145 is loaded with them but has no 'DLOG' size.
const DIALOG_IDS: &[i16] = &[
    RESTRICTIONS_DIALOG,
    128,
    131,
    132,
    133,
    136,
    137,
    139,
    140,
    143,
    144,
    147,
    148,
    149,
    150,
    153,
    156,
    157,
    158,
    159,
    160,
    161,
    166,
    167,
    169,
    177,
    190,
    200,
];

/// The read-only Scenario Restrictions dialog (DLOG -7931) the squad screen opens; its backdrop
/// picture has a negative number, which no other dialog's pictures do.
pub const RESTRICTIONS_DIALOG: i16 = -7931;

/// 'DITL' 145 holds the squad text and has no matching 'DLOG' bounds.
const SQUAD_DIALOG_ITEMS: i16 = 145;

/// Main-window 'CNTL' resources other than the 300..=309 and 190..=195 ranges.
const MAIN_CONTROL_IDS: [i16; 8] = [142, 154, 155, 166, 167, 168, 169, 175];

/// Every main-window 'CNTL' the desktop places.
fn main_control_ids() -> impl Iterator<Item = i16> {
    (300..=309).chain(190..=195).chain(MAIN_CONTROL_IDS)
}

/// The Cargo Pod's reference strings and dialog resources, loaded before
/// anything else so dialog pictures are known when pictures are decoded.
struct Dialogs {
    reference_strings: HashMap<i16, Vec<String>>,
    items: HashMap<i16, Vec<ui::DialogItem>>,
    sizes: HashMap<i16, Vec2>,
    backgrounds: HashMap<i16, Color>,
    pictures: std::collections::HashSet<i16>,
}

/// The executable's 'vers' 1 short version string.
///
/// Original: GetVersStr
fn load_executable_version(content: &Content, extracted: &Path) -> Result<String, ContentError> {
    let version = content
        .resources
        .iter()
        .find(|resource| {
            resource.original.ends_with("/New Centurions")
                && resource.r#type == "vers"
                && resource.id == 1
        })
        .ok_or_else(|| ContentError::Invalid("executable version resource missing".into()))?;
    let version_bytes = read_resource(extracted, version)?;
    ui::pascal_text(
        version_bytes
            .get(6..)
            .ok_or_else(|| ContentError::Invalid("truncated executable version resource".into()))?,
    )
}

/// The words appended to Preferences menu items 10 to 15: the short version of the executable,
/// of the item, scan, race and caste data files and of the troop editor. A data file that cannot
/// be opened shows "Unknown ???"; a troop editor that cannot be opened shows "Not Installed".
///
/// Original: MenuInit
fn load_version_suffixes(content: &Content, extracted: &Path) -> Vec<String> {
    let short_version = |file: &str, id: i16| -> Option<String> {
        let resource = content.resources.iter().find(|resource| {
            resource.original.ends_with(file) && resource.r#type == "vers" && resource.id == id
        })?;
        let bytes = read_resource(extracted, resource).ok()?;
        ui::pascal_text(bytes.get(6..)?).ok()
    };
    let data_file =
        |file: &str, id: i16| short_version(file, id).unwrap_or_else(|| "Unknown ???".to_string());
    vec![
        short_version("/New Centurions", 1).unwrap_or_default(),
        short_version("/Data Files/Data ID", 5).unwrap_or_default(),
        data_file("/Data Files/Data S", 6),
        data_file("/Data Files/Data Race", 20),
        data_file("/Data Files/Data MOS", 21),
        short_version("/NC Troop Editor 1.0", 1)
            .or_else(|| short_version("/NC Troop Editor (DEMO)", 1))
            .unwrap_or_else(|| "Not Installed".to_string()),
    ]
}

/// Replaces each parameter mark `^0` to `^3` in dialog text with the parameter of that number; a
/// mark without a parameter becomes empty.
///
/// Original: ParamText
fn substitute_parameters(text: &str, parameters: &[&str]) -> String {
    let mut result = String::new();
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        let number = characters
            .peek()
            .and_then(|next| next.to_digit(10))
            .filter(|number| character == '^' && *number < 4);
        if let Some(number) = number {
            characters.next();
            result.push_str(parameters.get(number as usize).copied().unwrap_or_default());
        } else {
            result.push(character);
        }
    }
    result
}

/// Loads the dialogs' DLOG sizes and DITL items, the pictures they draw, and the
/// reference strings (STR# 128, 134, 137, 138 and 1201) from the Cargo Pod.
fn load_dialogs(content: &Content, extracted: &Path) -> Result<Dialogs, ContentError> {
    let mut dialogs = Dialogs {
        reference_strings: HashMap::new(),
        items: HashMap::new(),
        sizes: HashMap::new(),
        backgrounds: HashMap::new(),
        pictures: std::collections::HashSet::new(),
    };
    for resource in &content.resources {
        if resource.original.ends_with("/Cargo Pod")
            && resource.r#type == "STR#"
            && matches!(resource.id, 128 | 134 | 137 | 138 | 1201)
        {
            dialogs.reference_strings.insert(
                resource.id,
                ui::string_list(&read_resource(extracted, resource)?)?,
            );
        }
        if resource.original.ends_with("/Cargo Pod")
            && resource.r#type == "DITL"
            && (DIALOG_IDS.contains(&resource.id) || resource.id == SQUAD_DIALOG_ITEMS)
        {
            let items = ui::dialog_items(&read_resource(extracted, resource)?)?;
            for item in &items {
                if item.kind & 0x7f == 64 && item.data.len() == 2 {
                    let id = i16::from_be_bytes(item.data[..2].try_into().unwrap());
                    if id > 0 || resource.id == RESTRICTIONS_DIALOG {
                        dialogs.pictures.insert(id);
                    }
                }
            }
            dialogs.items.insert(resource.id, items);
        }
        if resource.original.ends_with("/Cargo Pod")
            && resource.r#type == "DLOG"
            && DIALOG_IDS.contains(&resource.id)
        {
            let bytes = read_resource(extracted, resource)?;
            dialogs.sizes.insert(
                resource.id,
                vec2(
                    (centurions_content::word(&bytes, 6)? - centurions_content::word(&bytes, 2)?)
                        as f32,
                    (centurions_content::word(&bytes, 4)? - centurions_content::word(&bytes, 0)?)
                        as f32,
                ),
            );
        }
        if resource.original.ends_with("/Cargo Pod")
            && resource.r#type == "dctb"
            && DIALOG_IDS.contains(&resource.id)
        {
            let bytes = read_resource(extracted, resource)?;
            if bytes.len() >= 16 {
                let count = usize::from(u16::from_be_bytes([bytes[6], bytes[7]])) + 1;
                for index in 0..count {
                    let offset = 8 + index * 8;
                    if offset + 8 > bytes.len() {
                        break;
                    }
                    if u16::from_be_bytes([bytes[offset], bytes[offset + 1]]) == 0 {
                        dialogs.backgrounds.insert(
                            resource.id,
                            Color::from_rgba(
                                bytes[offset + 2],
                                bytes[offset + 4],
                                bytes[offset + 6],
                                255,
                            ),
                        );
                        break;
                    }
                }
            }
        }
    }
    Ok(dialogs)
}

/// Collections filled in one pass over the resources, in resource order.
#[derive(Default)]
struct Loaded {
    terrain: HashMap<u8, Texture2D>,
    icons: HashMap<i16, Texture2D>,
    target_patterns: HashMap<i16, Texture2D>,
    portraits: HashMap<i16, Texture2D>,
    panels: HashMap<i16, Texture2D>,
    menus: HashMap<i16, ui::Menu>,
    menu_bar: Option<Vec<i16>>,
    font: Option<Font>,
    movie_background: Option<Texture2D>,
    list_background: Option<Texture2D>,
    button_pens: [Option<graphics::Image>; 2],
    names: HashMap<i16, String>,
    spell_names: HashMap<i16, String>,
    warnings: Vec<String>,
    conditions: Vec<String>,
    questions: Vec<String>,
    squad_text: Vec<String>,
    upgrade_dialog: Vec<ui::DialogItem>,
    information_dialog: Vec<ui::DialogItem>,
    appearance_dialog: Vec<ui::DialogItem>,
    character_strings: std::collections::BTreeMap<i16, Vec<u8>>,
    item_dialog: Vec<ui::DialogItem>,
    scan_dialog: Vec<ui::DialogItem>,
    upgrade_names: Vec<String>,
    upgrade_formulas: Vec<String>,
    main_controls: HashMap<i16, Rect>,
    preference_descriptions: Vec<String>,
    cursors: HashMap<i16, (Texture2D, (i16, i16))>,
}

impl Loaded {
    /// String lists and the text-bearing dialog item lists.
    fn load_strings(
        &mut self,
        resource: &centurions_content::Resource,
        extracted: &Path,
    ) -> Result<(), ContentError> {
        let cargo = resource.original.ends_with("/Cargo Pod");
        if cargo && resource.r#type == "STR#" && resource.id == 6001 {
            self.preference_descriptions = ui::string_list(&read_resource(extracted, resource)?)?;
        }
        if resource.r#type == "STR#" && !resource.original.contains("/Scenarios/") {
            self.character_strings
                .insert(resource.id, read_resource(extracted, resource)?);
        }
        if cargo && resource.r#type == "DITL" && resource.id == 138 {
            self.information_dialog = ui::dialog_items(&read_resource(extracted, resource)?)?;
        }
        if cargo && resource.r#type == "DITL" && resource.id == 170 {
            self.appearance_dialog = ui::dialog_items(&read_resource(extracted, resource)?)?;
        }
        if cargo && resource.r#type == "STR#" && resource.id == 133 {
            self.conditions = ui::string_list(&read_resource(extracted, resource)?)?;
        }
        if cargo && resource.r#type == "STR#" && resource.id == 3 {
            self.warnings = ui::string_list(&read_resource(extracted, resource)?)?;
        }
        if cargo
            && resource.r#type == "STR#"
            && (1..=4).contains(&(resource.id / 1000))
            && (0..=6).contains(&(resource.id % 1000))
        {
            let base = resource.id / 1000 * 1000 + (resource.id % 1000 + 1) * 100;
            for (index, name) in ui::string_list(&read_resource(extracted, resource)?)?
                .into_iter()
                .enumerate()
            {
                self.spell_names.insert(base + index as i16 + 1, name);
            }
        }
        if cargo && resource.r#type == "STR#" && resource.id == 135 {
            self.questions = ui::string_list(&read_resource(extracted, resource)?)?;
        }
        if cargo && resource.r#type == "DITL" && resource.id == SQUAD_DIALOG_ITEMS {
            self.squad_text = ui::dialog_strings(&read_resource(extracted, resource)?)?;
        }
        if cargo && resource.r#type == "DITL" && resource.id == 155 {
            self.upgrade_dialog = ui::dialog_items(&read_resource(extracted, resource)?)?;
        }
        if cargo && resource.r#type == "DITL" && resource.id == 141 {
            self.item_dialog = ui::dialog_items(&read_resource(extracted, resource)?)?;
        }
        if cargo && resource.r#type == "DITL" && resource.id == 135 {
            self.scan_dialog = ui::dialog_items(&read_resource(extracted, resource)?)?;
        }
        if cargo && resource.r#type == "STR#" && resource.id == 143 {
            self.upgrade_names = ui::string_list(&read_resource(extracted, resource)?)?;
        }
        if cargo && resource.r#type == "STR#" && resource.id == 144 {
            self.upgrade_formulas = ui::string_list(&read_resource(extracted, resource)?)?;
        }
        if resource.r#type == "STR#"
            && resource.original.ends_with("/Data ID")
            && [1, 201, 401, 601].contains(&resource.id)
        {
            for (i, name) in ui::string_prefix(&read_resource(extracted, resource)?, 200)?
                .into_iter()
                .enumerate()
            {
                self.names.insert(resource.id - 1 + i as i16, name);
            }
        }
        Ok(())
    }

    /// Main-window controls, button pens, the movie pattern, menus and the font.
    fn load_interface(
        &mut self,
        resource: &centurions_content::Resource,
        extracted: &Path,
    ) -> Result<(), ContentError> {
        let cargo = resource.original.ends_with("/Cargo Pod");
        if cargo && resource.r#type == "CNTL" && main_control_ids().any(|id| id == resource.id) {
            let bytes = read_resource(extracted, resource)?;
            let top = f32::from(centurions_content::word(&bytes, 0)?);
            let left = f32::from(centurions_content::word(&bytes, 2)?);
            let bottom = f32::from(centurions_content::word(&bytes, 4)?);
            let right = f32::from(centurions_content::word(&bytes, 6)?);
            // mainscreeninit moves the bottom-left combat controls down and the Auto boxes across.
            let dx = if matches!(resource.id, 166 | 167) {
                0.
            } else {
                160.
            };
            let dy = if (190..=195).contains(&resource.id) {
                20.
            } else {
                128.
            };
            self.main_controls.insert(
                resource.id,
                Rect::new(left + dx, top + dy, right - left, bottom - top),
            );
        }
        if cargo && resource.r#type == "ppat" && matches!(resource.id, 133 | 136) {
            self.button_pens[usize::from(resource.id == 136)] = Some(graphics::decode_pattern(
                &read_resource(extracted, resource)?,
            )?);
        }
        if cargo && resource.r#type == "ppat" && matches!(resource.id, 131 | 134) {
            let image = graphics::decode_pattern(&read_resource(extracted, resource)?)?;
            let texture = Texture2D::from_rgba8(image.width, image.height, &image.rgba);
            texture.set_filter(FilterMode::Nearest);
            if resource.id == 131 {
                self.movie_background = Some(texture);
            } else {
                self.list_background = Some(texture);
            }
        }
        if cargo && resource.r#type == "MENU" {
            let menu = ui::menu(&read_resource(extracted, resource)?)
                .map_err(|error| ContentError::Invalid(format!("MENU {}: {error}", resource.id)))?;
            self.menus.insert(resource.id, menu);
        }
        if cargo && resource.r#type == "MBAR" && resource.id == 128 {
            self.menu_bar = Some(ui::menu_bar(&read_resource(extracted, resource)?).map_err(
                |error| ContentError::Invalid(format!("MBAR {}: {error}", resource.id)),
            )?);
        }
        if cargo && resource.r#type == "sfnt" && resource.id == 30600 {
            self.font = Some(
                load_ttf_font_from_bytes(&read_resource(extracted, resource)?)
                    .map_err(|e| ContentError::Invalid(format!("Textile font: {e}")))?,
            );
        }
        Ok(())
    }

    /// Terrain, panel and dialog pictures, portraits, icons and target patterns.
    ///
    /// Original: allocatebuilding
    fn load_textures(
        &mut self,
        resource: &centurions_content::Resource,
        extracted: &Path,
        dialog_pictures: &std::collections::HashSet<i16>,
    ) -> Result<(), ContentError> {
        let cargo = resource.original.ends_with("/Cargo Pod");
        let picture = (cargo
            && resource.r#type == "PICT"
            && (centurions_content::tile_sets::picture_terrain(resource.id).is_some()
                || ui::PANEL_PICTURES.contains(&resource.id)
                || APPLICATION_PICTURES.contains(&resource.id)
                || dialog_pictures.contains(&resource.id)))
            || (resource.original.ends_with("/Data Files/Buildings")
                && resource.r#type == "PICT"
                && (23000..24000).contains(&resource.id));
        if cargo && resource.r#type == "crsr" && COLOUR_CURSORS.contains(&resource.id) {
            let cursor = graphics::decode_crsr(&read_resource(extracted, resource)?)?;
            let texture =
                Texture2D::from_rgba8(cursor.image.width, cursor.image.height, &cursor.image.rgba);
            texture.set_filter(FilterMode::Nearest);
            self.cursors.insert(resource.id, (texture, cursor.hotspot));
            return Ok(());
        }
        let portrait = resource.original.ends_with("/Portraits") && resource.r#type == "cicn";
        let icon =
            (cargo || resource.original.ends_with("/Tacticals")) && resource.r#type == "cicn";
        if !picture && !portrait && !icon {
            return Ok(());
        }
        let bytes = read_resource(extracted, resource)?;
        if cargo && resource.r#type == "cicn" && (10000..=10050).contains(&resource.id) {
            let bitmap = graphics::decode_cicn_bitmap(&bytes)?;
            let texture = Texture2D::from_rgba8(bitmap.width, bitmap.height, &bitmap.rgba);
            texture.set_filter(FilterMode::Nearest);
            self.target_patterns.insert(resource.id, texture);
        }
        let decoded = if picture {
            graphics::decode_pict(&bytes)
                .map_err(|error| ContentError::Invalid(format!("PICT {}: {error}", resource.id)))?
        } else {
            graphics::decode_cicn(&bytes)?
        };
        let texture = Texture2D::from_rgba8(decoded.width, decoded.height, &decoded.rgba);
        texture.set_filter(FilterMode::Nearest);
        if picture && let Some(set) = centurions_content::tile_sets::picture_terrain(resource.id) {
            self.terrain.insert(set, texture);
        } else if picture {
            self.panels.insert(resource.id, texture);
        } else if portrait {
            self.portraits.insert(resource.id, texture);
        } else {
            self.icons.insert(resource.id, texture);
        }
        Ok(())
    }
}

/// The inverting blend the target pattern overlay draws with.
fn target_material() -> Result<Material, ContentError> {
    load_material(
        macroquad::miniquad::ShaderSource::Glsl {
            vertex: r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
varying lowp vec2 uv;
uniform mat4 Model;
uniform mat4 Projection;
void main() { gl_Position = Projection * Model * vec4(position, 1); uv = texcoord; }
"#,
            fragment: r#"#version 100
varying lowp vec2 uv;
uniform sampler2D Texture;
void main() { gl_FragColor = texture2D(Texture, uv); }
"#,
        },
        MaterialParams {
            pipeline_params: macroquad::miniquad::PipelineParams {
                color_blend: Some(macroquad::miniquad::BlendState::new(
                    macroquad::miniquad::Equation::Add,
                    macroquad::miniquad::BlendFactor::OneMinusValue(
                        macroquad::miniquad::BlendValue::DestinationColor,
                    ),
                    macroquad::miniquad::BlendFactor::OneMinusValue(
                        macroquad::miniquad::BlendValue::SourceColor,
                    ),
                )),
                alpha_blend: Some(macroquad::miniquad::BlendState::new(
                    macroquad::miniquad::Equation::Add,
                    macroquad::miniquad::BlendFactor::Zero,
                    macroquad::miniquad::BlendFactor::One,
                )),
                ..Default::default()
            },
            ..Default::default()
        },
    )
    .map_err(|error| ContentError::Invalid(format!("target overlay: {error}")))
}

/// Everything the screens draw or print from the game's resources: terrain, icons
/// (cicn), portraits, pictures, menus, fonts, dialogs and strings.
pub struct Assets {
    pub reference_strings: HashMap<i16, Vec<String>>,
    pub game_text: centurions_content::game_text::GameText,
    pub terrain: HashMap<u8, Texture2D>,
    base_terrain: HashMap<u8, Texture2D>,
    pub icons: HashMap<i16, Texture2D>,
    target_patterns: HashMap<i16, Texture2D>,
    target_material: Material,
    pub portraits: HashMap<i16, Texture2D>,
    pub panels: HashMap<i16, Texture2D>,
    base_panels: HashMap<i16, Texture2D>,
    base_icons: HashMap<i16, Texture2D>,
    pub movie_background: Texture2D,
    /// 'ppat' 134, which the Items window's rows are erased with.
    pub list_background: Texture2D,
    /// The button pens ToolBoxInit loads: 'ppat' 133 (light) and 136 (dark).
    pub button_pens: [Option<graphics::Image>; 2],
    pub menus: HashMap<i16, ui::Menu>,
    pub menu_bar: Vec<i16>,
    pub font: Font,
    original_font: Font,
    pub menu_font: Font,
    /// The Apple menu's title: the game's icon as a silhouette, tinted like the menu text.
    pub menu_icon: Texture2D,
    pub music_ids: Vec<i16>,
    pub names: HashMap<i16, String>,
    pub spell_names: HashMap<i16, String>,
    pub warnings: Vec<String>,
    pub conditions: Vec<String>,
    pub questions: Vec<String>,
    pub squad_text: Vec<String>,
    pub upgrade_dialog: Vec<ui::DialogItem>,
    pub information_dialog: Vec<ui::DialogItem>,
    pub appearance_dialog: Vec<ui::DialogItem>,
    pub character_strings: std::collections::BTreeMap<i16, Vec<u8>>,
    pub item_dialog: Vec<ui::DialogItem>,
    pub scan_dialog: Vec<ui::DialogItem>,
    pub upgrade_names: Vec<String>,
    pub upgrade_formulas: Vec<String>,
    pub main_controls: HashMap<i16, Rect>,
    pub dialogs: HashMap<i16, Vec<ui::DialogItem>>,
    pub dialog_sizes: HashMap<i16, Vec2>,
    pub dialog_backgrounds: HashMap<i16, Color>,
    pub preference_descriptions: Vec<String>,
    /// The Cargo Pod colour cursors ('crsr' 128..=172), by resource id, with their hotspots.
    pub cursors: HashMap<i16, (Texture2D, (i16, i16))>,
    pub executable_version: String,
    /// The words appended to Preferences menu items 10 to 15.
    pub version_suffixes: Vec<String>,
    /// Pictures with white keyed out, for CopyBits' transparent mode.
    transparent: std::cell::RefCell<HashMap<i16, Texture2D>>,
}

/// Draws the whole of `texture` scaled into `rect`.
pub fn texture_in(texture: &Texture2D, rect: Rect) {
    draw_texture_ex(
        texture,
        rect.x,
        rect.y,
        WHITE,
        DrawTextureParams {
            dest_size: Some(rect.size()),
            ..Default::default()
        },
    );
}

/// Fills `rect` with a pixel pattern, its tiles lined up on the port's origin `anchor` as
/// QuickDraw lines a pattern up on its port.
pub fn fill_pattern(texture: &Texture2D, rect: Rect, anchor: Vec2) {
    let (width, height) = (texture.width(), texture.height());
    let first = vec2(
        anchor.x + ((rect.x - anchor.x) / width).floor() * width,
        anchor.y + ((rect.y - anchor.y) / height).floor() * height,
    );
    let mut y = first.y;
    while y < rect.bottom() {
        let mut x = first.x;
        while x < rect.right() {
            let tile = Rect::new(x, y, width, height);
            if let Some(clip) = tile.intersect(rect) {
                draw_texture_ex(
                    texture,
                    clip.x,
                    clip.y,
                    WHITE,
                    DrawTextureParams {
                        dest_size: Some(clip.size()),
                        source: Some(Rect::new(clip.x - x, clip.y - y, clip.w, clip.h)),
                        ..Default::default()
                    },
                );
            }
            x += width;
        }
        y += height;
    }
}

/// Draws `texture` as a 32 by 32 icon with its top left at `origin`.
pub fn icon_in(texture: &Texture2D, origin: Vec2) {
    texture_in(texture, Rect::new(origin.x, origin.y, 32., 32.));
}

impl Assets {
    /// Draws the targeting pattern for `shape` (a 224-pixel square) with its top left
    /// at `point`, clipped to `clip`.
    pub fn target_pattern(&self, shape: i16, point: Vec2, clip: Rect) {
        let Some(texture) = self.target_patterns.get(&(9999 + shape)) else {
            return;
        };
        let left = point.x.max(clip.x);
        let top = point.y.max(clip.y);
        let right = (point.x + 224.).min(clip.x + clip.w);
        let bottom = (point.y + 224.).min(clip.y + clip.h);
        if right <= left || bottom <= top {
            return;
        }
        let scale = vec2(texture.width() / 224., texture.height() / 224.);
        gl_use_material(&self.target_material);
        draw_texture_ex(
            texture,
            left,
            top,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(right - left, bottom - top)),
                source: Some(Rect::new(
                    (left - point.x) * scale.x,
                    (top - point.y) * scale.y,
                    (right - left) * scale.x,
                    (bottom - top) * scale.y,
                )),
                ..Default::default()
            },
        );
        gl_use_default_material();
    }

    /// Loads the pictures, strings, menus, dialogs and fonts, then selects the
    /// scenario's own resources over them.
    pub fn load(content: &Content, extracted: &Path) -> Result<Self, ContentError> {
        let executable_version = load_executable_version(content, extracted)?;
        let version_suffixes = load_version_suffixes(content, extracted);
        let dialogs = load_dialogs(content, extracted)?;
        let mut loaded = Loaded::default();
        for resource in &content.resources {
            loaded.load_strings(resource, extracted)?;
            loaded.load_interface(resource, extracted)?;
            loaded.load_textures(resource, extracted, &dialogs.pictures)?;
        }
        let Loaded {
            terrain,
            icons,
            target_patterns,
            portraits,
            panels,
            mut menus,
            menu_bar,
            font,
            movie_background,
            list_background,
            button_pens,
            names,
            spell_names,
            warnings,
            conditions,
            questions,
            squad_text,
            upgrade_dialog,
            information_dialog,
            appearance_dialog,
            character_strings,
            item_dialog,
            scan_dialog,
            upgrade_names,
            upgrade_formulas,
            main_controls,
            preference_descriptions,
            cursors,
        } = loaded;
        let menu_bar = menu_bar.ok_or_else(|| ContentError::Invalid("MBAR 128 missing".into()))?;
        for id in menu_bar.iter().chain([134, 135].iter()) {
            if !menus.contains_key(id) {
                return Err(ContentError::Invalid(format!("MENU {id} missing")));
            }
        }
        for id in APPLICATION_PICTURES {
            if !panels.contains_key(id) {
                return Err(ContentError::Invalid(format!(
                    "required UI PICT {id} missing"
                )));
            }
        }
        if questions.len() < 19
            || main_control_ids().any(|id| !main_controls.contains_key(&id))
            || squad_text.len() < 70
            || upgrade_dialog.len() < 102
            || item_dialog.len() < 99
            || scan_dialog.len() < 50
            || upgrade_names.len() < 33
            || upgrade_formulas.len() < 33
        {
            return Err(ContentError::Invalid(
                "incomplete original dialog text".into(),
            ));
        }
        let game_text = centurions_content::game_text::GameText::load(content, extracted)?;
        menus.get_mut(&136).unwrap().items[7].text =
            game_text.text(crate::game_strings::ACTIVATE_WARRIOR_EDIT, true)?;
        let font = font.ok_or_else(|| ContentError::Invalid("Textile font missing".into()))?;
        let target_material = target_material()?;
        let mut assets = Self {
            base_terrain: terrain.clone(),
            base_panels: panels.clone(),
            base_icons: icons.clone(),
            reference_strings: dialogs.reference_strings,
            game_text,
            terrain,
            icons,
            target_patterns,
            target_material,
            portraits,
            panels,
            movie_background: movie_background
                .ok_or_else(|| ContentError::Invalid("movie pixel pattern 131 missing".into()))?,
            list_background: list_background
                .ok_or_else(|| ContentError::Invalid("list pixel pattern 134 missing".into()))?,
            button_pens,
            menus,
            menu_bar,
            menu_icon: {
                let texture = Texture2D::from_rgba8(16, 16, &crate::app_icon::silhouette());
                texture.set_filter(FilterMode::Nearest);
                texture
            },
            original_font: font.clone(),
            menu_font: std::env::var_os("WINDIR")
                .and_then(|root| std::fs::read(Path::new(&root).join("Fonts/segoeui.ttf")).ok())
                .and_then(|bytes| load_ttf_font_from_bytes(&bytes).ok())
                .unwrap_or_else(get_default_font),
            font,
            music_ids: content
                .resources
                .iter()
                .filter(|r| r.r#type == "snd " && (20128..=20140).contains(&r.id))
                .map(|r| r.id)
                .collect(),
            names,
            spell_names,
            warnings,
            conditions,
            questions,
            squad_text,
            upgrade_dialog,
            information_dialog,
            appearance_dialog,
            character_strings,
            item_dialog,
            scan_dialog,
            upgrade_names,
            upgrade_formulas,
            main_controls,
            dialogs: dialogs.items,
            dialog_sizes: dialogs.sizes,
            dialog_backgrounds: dialogs.backgrounds,
            preference_descriptions,
            cursors,
            executable_version,
            version_suffixes,
            transparent: Default::default(),
        };
        let characters = Font::ascii_character_list();
        for size in [12, 14, 24] {
            assets.font.populate_font_cache(&characters, size);
        }
        assets.select_content(content, extracted)?;
        Ok(assets)
    }
    /// Chooses the font for game text: the original game font when `enabled`, the menu font
    /// otherwise.
    pub fn set_artistic_font(&mut self, enabled: bool) {
        self.font = if enabled {
            self.original_font.clone()
        } else {
            self.menu_font.clone()
        };
    }
    /// Layers the chosen scenario's own names, strings, pictures and icons over the
    /// application's, replacing the previous scenario's.
    pub fn select_content(&mut self, content: &Content, root: &Path) -> Result<(), ContentError> {
        let mut names = self.names.clone();
        names.retain(|id, _| *id < 800);
        let mut strings = self.character_strings.clone();
        strings.remove(&801);
        let mut panels = self.base_panels.clone();
        let mut icons = self.base_icons.clone();
        let mut terrain = self.base_terrain.clone();
        if let Some(scenario) = &content.scenario {
            let owner = format!(
                "TheNewCenturions/Scenarios/{}/{}/Scenario",
                scenario.name, scenario.level
            );
            for resource in content
                .resources
                .iter()
                .filter(|r| r.r#type == "STR#" && r.id == 801 && r.original == owner)
            {
                let bytes = read_resource(root, resource)?;
                for (index, name) in ui::string_prefix(&bytes, 200)?.into_iter().enumerate() {
                    names.insert(800 + index as i16, name);
                }
                strings.insert(801, bytes);
            }
            let owner = format!(
                "TheNewCenturions/Scenarios/{}/{}/Scenario",
                scenario.name, scenario.level
            );
            for resource in content.resources.iter().filter(|resource| {
                resource.original == owner && matches!(resource.r#type.as_str(), "PICT" | "cicn")
            }) {
                let bytes = read_resource(root, resource)?;
                let decoded = if resource.r#type == "PICT" {
                    graphics::decode_pict(&bytes)?
                } else {
                    graphics::decode_cicn(&bytes)?
                };
                let texture = Texture2D::from_rgba8(decoded.width, decoded.height, &decoded.rgba);
                texture.set_filter(FilterMode::Nearest);
                if resource.r#type == "PICT" {
                    if let Some(set) = centurions_content::tile_sets::picture_terrain(resource.id) {
                        terrain.insert(set, texture.clone());
                    }
                    panels.insert(resource.id, texture);
                } else {
                    icons.insert(resource.id, texture);
                }
            }
        }
        self.names = names;
        self.character_strings = strings;
        self.panels = panels;
        self.transparent.borrow_mut().clear();
        self.terrain = terrain;
        self.icons = icons;
        Ok(())
    }
    /// The title shown in the menu bar for a menu; the Apple menu's title is drawn as the
    /// game's icon in place of its Apple character, so its text is empty.
    pub fn menu_title(&self, resource_id: i16) -> Option<&str> {
        let title = self.menus.get(&resource_id)?.title.as_str();
        Some(if title == "\u{14}" { "" } else { title })
    }
    /// The name stored under `id`, empty if there is none.
    pub fn name(&self, id: i16) -> String {
        self.names.get(&id).cloned().unwrap_or_default()
    }
    /// Draws `source`, in picture pixels, of a PICT at `dest`.
    pub fn panel_part(&self, id: i16, source: Rect, dest: Rect) {
        if let Some(texture) = self.panels.get(&id) {
            draw_texture_ex(
                texture,
                dest.x,
                dest.y,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(dest.w, dest.h)),
                    source: Some(source),
                    ..Default::default()
                },
            );
        }
    }
    /// Draws with the inverting blend of a black pattern in QuickDraw's patXor.
    pub fn inverted(&self, draw: impl FnOnce()) {
        gl_use_material(&self.target_material);
        draw();
        gl_use_default_material();
    }
    /// A picture whose white pixels CopyBits' transparent mode (36) leaves out.
    pub fn transparent_picture(&self, id: i16) -> Option<Texture2D> {
        if let Some(texture) = self.transparent.borrow().get(&id) {
            return Some(texture.clone());
        }
        let mut image = self.panels.get(&id)?.get_texture_data();
        for pixel in image.get_image_data_mut() {
            if pixel[..3] == [255, 255, 255] {
                *pixel = [0, 0, 0, 0];
            }
        }
        let texture = Texture2D::from_image(&image);
        texture.set_filter(FilterMode::Nearest);
        self.transparent.borrow_mut().insert(id, texture.clone());
        Some(texture)
    }
    /// Copies `source`, in picture pixels, of picture `id` to `dest` with its white pixels left
    /// out, as CopyBits' transparent mode does.
    pub fn transparent_part(&self, id: i16, source: Rect, dest: Rect) {
        if let Some(texture) = self.transparent_picture(id) {
            draw_texture_ex(
                &texture,
                dest.x,
                dest.y,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(dest.w, dest.h)),
                    source: Some(source),
                    ..Default::default()
                },
            );
        }
    }
    /// Draws the whole of picture `id` scaled into `rect`.
    pub fn panel(&self, id: i16, rect: Rect) {
        if let Some(texture) = self.panels.get(&id) {
            draw_texture_ex(
                texture,
                rect.x,
                rect.y,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(rect.w, rect.h)),
                    ..Default::default()
                },
            );
        }
    }
    /// Where dialog `id` sits when the game never moves it and its resource centres it on the
    /// screen.
    pub fn dialog_origin(&self, id: i16) -> Vec2 {
        crate::placement::centred(
            self.dialog_sizes
                .get(&id)
                .copied()
                .unwrap_or(vec2(640., 460.)),
        )
    }
    /// Dialog `id`'s item number `item` (counting from 1) as a window rectangle.
    pub fn dialog_rect(&self, id: i16, item: usize) -> Rect {
        self.dialog_rect_at(id, item, self.dialog_origin(id))
    }
    /// Dialog `id`'s item number `item` (counting from 1) as a rectangle for a
    /// dialog drawn with its top left at `origin`.
    pub fn dialog_rect_at(&self, id: i16, item: usize, origin: Vec2) -> Rect {
        let [top, left, bottom, right] = self.dialogs[&id][item - 1].rect;
        Rect::new(
            origin.x + left as f32,
            origin.y + top as f32,
            (right - left) as f32,
            (bottom - top) as f32,
        )
    }
    /// Draws dialog `id` where its resource centres it on the screen.
    pub fn draw_dialog(&self, id: i16) {
        self.draw_dialog_at(id, self.dialog_origin(id));
    }
    /// Draws dialog `id` with its top left at `origin`: its pictures, then its
    /// static text. Text that holds a parameter mark is left for the caller to draw.
    pub fn draw_dialog_at(&self, id: i16, origin: Vec2) {
        self.draw_dialog_items(id, origin, self.dialog_sizes[&id], None, None);
    }
    /// Draws dialog `id` as `draw_dialog_at` does over the pixel pattern its window's background
    /// is set to instead of black.
    ///
    /// Original: BackPixPat, DrawDialog
    pub fn draw_patterned_dialog(&self, id: i16, origin: Vec2, background: &Texture2D) {
        self.draw_dialog_items(id, origin, self.dialog_sizes[&id], None, Some(background));
    }
    /// Draws dialog `id` as `draw_dialog_at` does in a window resized to `size`, which shows only
    /// the items inside it.
    ///
    /// Original: SizeWindow
    pub fn draw_sized_dialog(&self, id: i16, origin: Vec2, size: Vec2) {
        self.draw_dialog_items(id, origin, size, None, None);
    }
    /// Draws dialog `id` as `draw_dialog_at` does, with the parameter marks of its static text
    /// (`^0` to `^3`) replaced by `parameters`.
    ///
    /// Original: ParamText
    pub fn draw_dialog_with_parameters(&self, id: i16, origin: Vec2, parameters: &[&str]) {
        self.draw_dialog_items(id, origin, self.dialog_sizes[&id], Some(parameters), None);
    }
    /// Draws the dialog's pictures and static text inside a window of `size` over black or the
    /// window's background pattern; `parameters` fills its parameter marks, and without them text
    /// holding a mark is left out.
    fn draw_dialog_items(
        &self,
        id: i16,
        origin: Vec2,
        size: Vec2,
        parameters: Option<&[&str]>,
        background: Option<&Texture2D>,
    ) {
        match background {
            Some(pattern) => fill_pattern(
                pattern,
                Rect::new(origin.x, origin.y, size.x, size.y),
                origin,
            ),
            None => draw_rectangle(
                origin.x,
                origin.y,
                size.x,
                size.y,
                self.dialog_backgrounds.get(&id).copied().unwrap_or(BLACK),
            ),
        }
        let port = Rect::new(origin.x, origin.y, size.x, size.y);
        for (i, item) in self.dialogs[&id].iter().enumerate() {
            let rect = self.dialog_rect_at(id, i + 1, origin);
            let Some(clip) = rect.intersect(port) else {
                continue;
            };
            if item.kind & 0x7f == 64 && item.data.len() == 2 {
                let picture = i16::from_be_bytes(item.data[..2].try_into().unwrap());
                if let Some(image) = self.panels.get(&picture) {
                    draw_texture_ex(
                        image,
                        clip.x,
                        clip.y,
                        WHITE,
                        DrawTextureParams {
                            dest_size: Some(clip.size()),
                            source: Some(Rect::new(
                                (clip.x - rect.x) / rect.w * image.width(),
                                (clip.y - rect.y) / rect.h * image.height(),
                                clip.w / rect.w * image.width(),
                                clip.h / rect.h * image.height(),
                            )),
                            ..Default::default()
                        },
                    );
                }
            }
        }
        for (i, item) in self.dialogs[&id].iter().enumerate() {
            if item.kind & 0x7f != 8 {
                continue;
            }
            let text = match parameters {
                Some(parameters) => substitute_parameters(&item.text(), parameters),
                None if item.text().contains('^') => continue,
                None => item.text(),
            };
            if let Some(clip) = self.dialog_rect_at(id, i + 1, origin).intersect(port) {
                self.dialog_text(&text, clip);
            }
        }
    }
    /// Prints `text` at baseline `(x, y)` in the game font.
    pub fn text(&self, text: &str, x: f32, y: f32, size: u16, color: Color) {
        self.draw_text(text, x, y, size, color, &self.font);
    }
    /// The width of `text` in the game font.
    pub fn text_width(&self, text: &str, size: u16) -> f32 {
        measure_text(text, Some(&self.font), size, 1.).width
    }
    /// Prints `text` at baseline `(x, y)` in the menu font.
    pub fn menu_text(&self, text: &str, x: f32, y: f32, size: u16, color: Color) {
        self.draw_text(text, x, y, size, color, &self.menu_font);
    }
    /// Prints `text` in `font`.
    fn draw_text(&self, text: &str, x: f32, y: f32, size: u16, color: Color, font: &Font) {
        draw_text_ex(
            text,
            x,
            y,
            TextParams {
                font: Some(font),
                font_size: size,
                color,
                ..Default::default()
            },
        );
    }
    /// Prints `text` in bold at baseline `(x, y)` in the game font: each glyph is struck twice a
    /// pixel apart and the line advances a pixel further for each character, as QuickDraw's
    /// synthesised bold does.
    pub fn bold_text(&self, text: &str, x: f32, y: f32, size: u16, color: Color) {
        let mut left = x;
        for character in text.chars() {
            let glyph = character.to_string();
            self.text(&glyph, left, y, size, color);
            self.text(&glyph, left + 1., y, size, color);
            left += self.bold_width(&glyph, size);
        }
    }
    /// The width of `text` in the synthesised bold of the game font.
    pub fn bold_width(&self, text: &str, size: u16) -> f32 {
        self.text_width(text, size) + text.chars().count() as f32
    }
    /// Dialog text: 12-point yellow on the game font's 12-point lines.
    pub fn dialog_text(&self, text: &str, rect: Rect) -> f32 {
        self.wrapped_color(text, rect, 12, line_height(12), YELLOW)
    }
    /// Word-wraps white `text` into `rect`; returns the height used.
    pub fn wrapped(&self, text: &str, rect: Rect, size: u16, line_height: f32) -> f32 {
        self.wrapped_color(text, rect, size, line_height, WHITE)
    }
    /// Word-wraps `text` into `rect`; returns the height used. The introduction
    /// and popup help wrap with their own variants, which differ and are under
    /// review.
    pub fn wrapped_color(
        &self,
        text: &str,
        rect: Rect,
        size: u16,
        line_height: f32,
        color: Color,
    ) -> f32 {
        self.wrap(text, rect, size, line_height, color, false)
    }
    /// Word-wraps `text` in bold into `rect` on the game font's lines for `size`; returns the
    /// height used.
    pub fn bold_wrapped(&self, text: &str, rect: Rect, size: u16, color: Color) -> f32 {
        self.wrap(text, rect, size, line_height(size), color, true)
    }
    /// Word-wraps `text` into `rect` with the first baseline one em below its top, in plain or
    /// synthesised bold; returns the height used.
    fn wrap(
        &self,
        text: &str,
        rect: Rect,
        size: u16,
        line_height: f32,
        color: Color,
        bold: bool,
    ) -> f32 {
        let width = |line: &str| {
            if bold {
                self.bold_width(line, size)
            } else {
                self.text_width(line, size)
            }
        };
        let print = |line: &str, y: f32| {
            if y <= rect.y + rect.h {
                if bold {
                    self.bold_text(line, rect.x, y, size, color);
                } else {
                    self.text(line, rect.x, y, size, color);
                }
            }
        };
        let mut y = rect.y + f32::from(size);
        let mut line = String::new();
        let paragraphs = text.replace("\r\n", "\n").replace('\r', "\n");
        for paragraph in paragraphs.split('\n') {
            for word in paragraph.split_whitespace() {
                let proposed = if line.is_empty() {
                    word.to_owned()
                } else {
                    format!("{line} {word}")
                };
                if width(&proposed) > rect.w && !line.is_empty() {
                    print(&line, y);
                    y += line_height;
                    line.clear();
                }
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push_str(word);
            }
            print(&line, y);
            y += line_height;
            line.clear();
        }
        y - rect.y
    }
}

/// The distance between lines of the game font at `size` points: the em, the descent and the
/// leading of its font record, each rounded to whole pixels.
pub fn line_height(size: u16) -> f32 {
    let size = u32::from(size);
    (size + (size * 512 + 1023) / 2048 + (size * 171 + 1024) / 2048) as f32
}
