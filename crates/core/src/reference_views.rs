use crate::story::allies::ALLY_BYTES;
use crate::{Event, RuleError, Session};
use centurions_content::combat::MONSTER_BYTES;
use centurions_content::records::{EnemyRecord, MapNote};
use centurions_content::{Content, span, ui, word};

/// Shows a note the party holds: its record and text, held up by a flash that waits for a click.
/// A nonzero show value names a movie, which replaces everything else and needs no map, picture
/// or text. Refused when the note is not held,
/// when the movie is not installed, when a note without a picture names a map the scenario lacks
/// or draws its section in cells of no size, or when its picture is not installed.
///
/// Original: showmap
pub fn note(state: &Session, content: &Content, index: usize) -> Result<Vec<Event>, RuleError> {
    if state.notes.get(index).copied().unwrap_or(0) == 0 {
        return Err(crate::RuleError::Refused { feedback: vec![] });
    }
    let map = state.land(content).ok_or("note scenario unavailable")?;
    let record = span(&map.map_notes, index * MapNote::BYTES, MapNote::BYTES)?.to_vec();
    let view = MapNote(&record);
    if view.show()? != 0 {
        if !map.movies.contains_key(&view.show()?) {
            return Err("note movie unavailable in installed resources".into());
        }
        return Ok(vec![Event::NoteViewed {
            index,
            record,
            text: String::new(),
        }]);
    }
    let picture = view.picture()?;
    if picture == 0 {
        if state.map(content, i32::from(view.level()?)).is_none() {
            return Err("note map unavailable".into());
        }
        if view.icon_size()? == 0 {
            return Err("note map section has cells of no size".into());
        }
    } else if !content
        .resources
        .iter()
        .any(|resource| resource.r#type == "PICT" && resource.id == picture)
    {
        return Err("note picture unavailable in installed resources".into());
    }
    let text = ui::pascal_text(&record[84..])?;
    // The note stays up under a flash that waits for a click, and the flash opens with its sound.
    Ok(vec![
        Event::NoteViewed {
            index,
            record,
            text,
        },
        Event::Sound {
            resource_id: NOTE_FLASH_SOUND,
        },
    ])
}

/// The sound of the flash that holds a note up until the player clicks.
const NOTE_FLASH_SOUND: i16 = 30005;

/// The bestiary entries: the records before the terminator, minus hidden ones. Without a shipped
/// archive table they are sorted by name byte by byte.
///
/// Original: updatemonstermenu
pub fn archive_entries(
    state: &Session,
    content: &Content,
) -> Result<Vec<(usize, String)>, RuleError> {
    let map = state.land(content).ok_or("archive scenario unavailable")?;
    let records = &map
        .combat
        .as_ref()
        .ok_or("archive creature table unavailable")?
        .monsters;
    let mut entries = Vec::new();
    let order: Vec<_> = map
        .archive_order()
        .unwrap_or_else(|| (0..records.len() / MONSTER_BYTES).collect());
    for index in order {
        let record = span(records, index * MONSTER_BYTES, MONSTER_BYTES)?;
        if word(record, 0)? == 255 {
            break;
        }
        if word(record, 0)? != 0 && record[167] == 0 {
            entries.push((index, centurions_content::combat::monster_name(record)?));
        }
    }
    if map.archive_table.is_none() {
        entries.sort_by(|(a, _), (b, _)| {
            let a = a * MONSTER_BYTES + 218;
            let b = b * MONSTER_BYTES + 218;
            records[a + 1..a + 1 + usize::from(records[a])]
                .cmp(&records[b + 1..b + 1 + usize::from(records[b])])
        });
    }
    Ok(entries)
}

/// Shows a bestiary creature's record and description: the creature of an Archives entry, or the
/// creature a held-over ally was made from, which the Allies menu finds by the ally's bestiary
/// number. Refused when the entry is not available.
///
/// Original: beast
pub fn view(
    state: &Session,
    content: &Content,
    index: usize,
    ally: bool,
) -> Result<Vec<Event>, RuleError> {
    let map = state.land(content).ok_or("creature scenario unavailable")?;
    let creature = if ally {
        if index >= state.held_over {
            return Err("ally entry unavailable".into());
        }
        let record = span(&state.holdover, index * ALLY_BYTES, ALLY_BYTES)?;
        usize::try_from(EnemyRecord::from_bytes(record).monster_id())
            .ok()
            .filter(|number| *number != 0)
            .ok_or("ally bestiary number unavailable")?
    } else {
        if !archive_entries(state, content)?
            .iter()
            .any(|(id, _)| *id == index)
        {
            return Err("archive entry unavailable".into());
        }
        index
    };
    let monsters = &map
        .combat
        .as_ref()
        .ok_or("creature table unavailable")?
        .monsters;
    let record = span(monsters, creature * MONSTER_BYTES, MONSTER_BYTES)?.to_vec();
    let description = ui::pascal_text(span(&map.creature_descriptions, creature * 256, 256)?)?;
    Ok(vec![Event::CreatureViewed {
        index,
        ally,
        record,
        description,
    }])
}

/// The portrait of a selected body in battle shows the creature as it is now,
/// including changed conditions; the page has no description.
///
/// Original: beast
pub fn combat_body(
    state: &Session,
    _content: &Content,
    body: i16,
) -> Result<Vec<Event>, RuleError> {
    crate::combat::controls::actor(state)?;
    if (0..state.warriors.len() as i16).contains(&body) {
        return Ok(vec![]);
    }
    let record = state
        .combat
        .as_ref()
        .unwrap()
        .roster
        .records
        .get(usize::try_from(body - 10).map_err(|_| "combat body invalid")?)
        .ok_or("combat body missing")?
        .bytes
        .clone();
    Ok(vec![Event::CreatureViewed {
        index: body as usize,
        ally: false,
        record,
        description: String::new(),
    }])
}
