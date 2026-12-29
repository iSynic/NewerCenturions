//! The saved games the Load and Save chooser offers: eleven slots, A to K. Each slot is one
//! versioned saved game in the player's saves folder, and the Game Descriptions file there holds
//! the description the player gives each slot. The original game's own slots are read when the
//! player has no saved game of his own in that slot; they are never written or erased.
use std::{
    fs,
    io::{Read, Seek, SeekFrom, Write},
    path::PathBuf,
};

/// The chooser's item for slot A; the slots follow it in order.
pub const FIRST_SLOT: i16 = 4;
/// The chooser's item for slot K, the last slot.
pub const LAST_SLOT: i16 = 14;
/// The length of a slot's description record: a length byte and up to 255 characters.
pub const RECORD_BYTES: usize = 256;
/// Where the description records begin in the Game Descriptions file.
const RECORDS_START: u64 = 40;

/// The slots: the player's saves folder and, when the original game is installed, its Save
/// folder.
pub struct SaveSlots {
    folder: PathBuf,
    original: Option<PathBuf>,
}

impl SaveSlots {
    /// The slots kept in `folder`; the original game's Save folder is found among the
    /// installation's protected folders, as its own folder or inside the original application
    /// folder.
    pub fn new(folder: PathBuf, protected: &[PathBuf]) -> Self {
        let original = protected
            .iter()
            .flat_map(|folder| [folder.clone(), folder.join("TheNewCenturions").join("Save")])
            .find(|folder| folder.ends_with("Save") && folder.is_dir());
        Self { folder, original }
    }

    /// The slot's own saved game.
    pub fn game(&self, slot: i16) -> PathBuf {
        self.folder.join(format!("Game {}.json", letter(slot)))
    }

    /// The original game's saved game in the slot: the information file of its first level.
    fn original_game(&self, slot: i16) -> Option<PathBuf> {
        let path = self
            .original
            .as_ref()?
            .join(format!("Game {}", letter(slot)))
            .join("0")
            .join("Data I1");
        path.is_file().then_some(path)
    }

    /// The saved game a load reads from the slot: the player's own, or the original game's when
    /// the player has none there. A slot holding neither names the player's own, which the load
    /// then finds missing.
    pub fn saved_game(&self, slot: i16) -> PathBuf {
        let game = self.game(slot);
        if game.is_file() {
            return game;
        }
        self.original_game(slot).unwrap_or(game)
    }

    /// The number the slot's saved game holds first, the mission score, or none when the slot
    /// holds no saved game. The chooser names the scenario with the Mission menu item of that
    /// number, as the original does (see docs/source-notes/desktop.md, "Load and Save chooser").
    ///
    /// Original: fileprep
    pub fn first_number(&self, slot: i16) -> Option<i16> {
        let game = self.game(slot);
        if game.is_file() {
            let saved = fs::read(&game)
                .ok()
                .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
            return Some(
                saved
                    .and_then(|saved| saved["session"]["mission_score"].as_i64())
                    .and_then(|score| i16::try_from(score).ok())
                    .unwrap_or(0),
            );
        }
        let mut first = [0; 2];
        let mut file = fs::File::open(self.original_game(slot)?).ok()?;
        file.read_exact(&mut first).ok()?;
        Some(i16::from_be_bytes(first))
    }

    /// Reads the slot's description record over `record` and returns whether the whole record was
    /// there; a short record leaves the bytes past its end as they were. A missing descriptions
    /// file is created empty, and then holds no record.
    ///
    /// Original: fileprep
    pub fn read_description(&self, slot: i16, record: &mut [u8; RECORD_BYTES]) -> bool {
        let path = self.descriptions();
        let Ok(mut file) = fs::File::open(&path) else {
            if fs::create_dir_all(&self.folder).is_ok() {
                let _ = fs::File::create(&path);
            }
            return false;
        };
        if file.seek(SeekFrom::Start(record_offset(slot))).is_err() {
            return false;
        }
        let mut read = 0;
        while read < RECORD_BYTES {
            match file.read(&mut record[read..]) {
                Ok(0) | Err(_) => break,
                Ok(count) => read += count,
            }
        }
        read == RECORD_BYTES
    }

    /// Writes `record` as the slot's description when the descriptions file can be opened; a
    /// record past the file's end lengthens it with zeros.
    ///
    /// Original: fileprep
    pub fn write_description(&self, slot: i16, record: &[u8; RECORD_BYTES]) {
        let Ok(mut file) = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(self.descriptions())
        else {
            return;
        };
        if file.seek(SeekFrom::Start(record_offset(slot))).is_ok() {
            let _ = file.write_all(record);
        }
    }

    /// Erases the slot's own saved game; the original game's slot is left as it is, and a
    /// failure leaves the slot as it was.
    ///
    /// Original: fileprep
    pub fn erase(&self, slot: i16) {
        let _ = fs::remove_file(self.game(slot));
    }

    /// The file of slot descriptions.
    fn descriptions(&self) -> PathBuf {
        self.folder.join("Game Descriptions")
    }
}

/// The letter that names a slot.
fn letter(slot: i16) -> char {
    char::from(b'A' + (slot - FIRST_SLOT).clamp(0, LAST_SLOT - FIRST_SLOT) as u8)
}

/// Where the slot's description record lies in the descriptions file.
fn record_offset(slot: i16) -> u64 {
    RECORDS_START + (slot - FIRST_SLOT).max(0) as u64 * RECORD_BYTES as u64
}
