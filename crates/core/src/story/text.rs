//! Names in authored story text.
use crate::{RuleError, Session};
use centurions_content::{WARRIOR_BYTES, Warrior};

/// The warrior table records a name token can reach: the six party records, the two Upgrade
/// records and the editor backup.
const TOKEN_RECORDS: usize = 14;
/// The token that names the member a party pick chose.
const PICKED_MEMBER: i8 = 8;
/// The party pick entries the picked-member token looks through.
const PICK_ENTRIES: usize = 7;
/// Where a warrior record's name starts.
const NAME_OFFSET: usize = 0xa21;

/// The member the picked-member token stands for before any text has chosen one.
pub(crate) fn no_named_member() -> i16 {
    -1
}

/// Whether no text has chosen the picked-member token's member, so it can be omitted from a save.
pub(crate) fn named_member_unset(member: &i16) -> bool {
    *member == -1
}

/// The records and picks the name tokens read, and the member the picked-member token stands for.
struct Names<'a> {
    warriors: &'a [Warrior],
    held: Option<&'a Session>,
    picks: [i16; PICK_ENTRIES],
    named_member: i16,
}

impl Names<'_> {
    /// The warrior table record of a body, from the squad or held past it.
    fn record(&self, body: i8) -> Option<Warrior> {
        let body = usize::try_from(body).ok().filter(|b| *b < TOKEN_RECORDS)?;
        if let Some(warrior) = self.warriors.get(body) {
            return Some(warrior.clone());
        }
        let bytes = match self.held {
            Some(state) => state.table_record(body)?.bytes,
            None => vec![0; WARRIOR_BYTES],
        };
        let name = &bytes[NAME_OFFSET..];
        let length = name.iter().position(|b| *b == 0).unwrap_or(name.len());
        Some(Warrior {
            name: encoding_rs::MACINTOSH
                .decode(&name[..length])
                .0
                .into_owned(),
            original_sha256: String::new(),
            bytes,
        })
    }

    /// Whether the record in that place is still standing.
    fn standing(&self, body: i8) -> Result<bool, RuleError> {
        match self.record(body) {
            Some(warrior) => Ok(warrior.stamina()? > 0),
            None => Ok(false),
        }
    }

    /// The name one token gives.
    fn token(&mut self, code: u8) -> Result<String, RuleError> {
        let last = self.warriors.len() as i8 - 1;
        let mut member = code.wrapping_sub(b'1') as i8;
        if !self.standing(member)? {
            for candidate in (0..=last).rev() {
                if self.standing(candidate)? {
                    member = candidate;
                    break;
                }
            }
        }
        if member == PICKED_MEMBER {
            if self.named_member <= -1 {
                if let Some(pick) = self.picks.iter().position(|pick| *pick != 0) {
                    self.named_member = pick as i16;
                    member = pick as i8;
                }
            } else {
                member = self.named_member as u8 as i8;
            }
        } else if member < 0 || member > last || member > 5 {
            member = 0;
        }
        Ok(self
            .record(member)
            .map(|warrior| warrior.name)
            .unwrap_or_default())
    }

    /// Fills every token of the text.
    fn fill(&mut self, text: &str) -> Result<String, RuleError> {
        let mut filled = String::with_capacity(text.len());
        let mut characters = text.chars();
        while let Some(character) = characters.next() {
            if character != '^' {
                filled.push(character);
                continue;
            }
            let Some(token) = characters.next() else {
                filled.push(character);
                break;
            };
            let code = u8::try_from(u32::from(token)).unwrap_or(0xff);
            filled.push_str(&self.token(code)?);
        }
        Ok(filled)
    }
}

/// Fills a story text's name tokens from the squad alone, as if no record past it were held and no
/// member were picked. See `fill_names`.
///
/// Original: textbox
pub fn substitute_names(text: &str, warriors: &[Warrior]) -> Result<String, RuleError> {
    Names {
        warriors,
        held: None,
        picks: [0; PICK_ENTRIES],
        named_member: no_named_member(),
    }
    .fill(text)
}

/// Fills a story text's name tokens as the game shows it now, without choosing the picked-member
/// token's member for later texts. See `fill_names`.
///
/// Original: textbox
pub fn session_names(text: &str, state: &Session) -> Result<String, RuleError> {
    names(state)?.fill(text)
}

/// Fills a story text's name tokens as the text is shown. Each `^` and the character after it name
/// the record in that place (`^1` the first member, `^2` the second and so on). A record that is
/// not standing gives way to the last squad member still standing. `^9` names the member the last
/// party pick chose: the first text to use it after a pick takes the first picked member and keeps
/// him for every later text until the next pick begins. Any other token that still names no squad
/// member gives the first member's name. Both characters of a token are replaced at once, and the
/// name put in is never read as a token itself.
///
/// Original: textbox
pub(crate) fn fill_names(state: &mut Session, text: &str) -> Result<String, RuleError> {
    let mut names = names(state)?;
    let filled = names.fill(text)?;
    state.named_member = names.named_member;
    Ok(filled)
}

/// The names the tokens read in a session.
fn names(state: &Session) -> Result<Names<'_>, RuleError> {
    let targets = state.spell_targets()?;
    let mut picks = [0; PICK_ENTRIES];
    picks.copy_from_slice(&targets[..PICK_ENTRIES]);
    Ok(Names {
        warriors: &state.warriors,
        held: Some(state),
        picks,
        named_member: state.named_member,
    })
}
