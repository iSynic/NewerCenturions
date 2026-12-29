use crate::presentation::Action;
use centurions_content::Content;
use centurions_core::original_save::{self, scenario_missing};
use centurions_core::{Phase, RuleError, Session, feedback::GameFeedback, load, save};
use std::path::{Path, PathBuf};

/// Why a save or load did not happen: the refusal, and a failure that came with it.
#[derive(Debug)]
pub struct Refusal {
    pub error: RuleError,
    pub failure: Option<RuleError>,
}

impl From<RuleError> for Refusal {
    fn from(error: RuleError) -> Self {
        Self {
            error,
            failure: None,
        }
    }
}

impl From<std::io::Error> for Refusal {
    fn from(error: std::io::Error) -> Self {
        RuleError::from(error).into()
    }
}

/// The paths for saving and loading: the current game, the default, the one
/// named on the command line and the original game folders that are never
/// written.
pub struct SaveFiles {
    pub current: Option<PathBuf>,
    pub default: PathBuf,
    pub explicit: Option<PathBuf>,
    pub protected: Vec<PathBuf>,
}

impl SaveFiles {
    /// Saves or loads the game, asking the player for a path unless one is already
    /// known. Saving never writes inside an original game folder or over a file that
    /// is not a saved game; an original Data I1 file or folder is imported when
    /// loading. A load finding no saved game gives warning 11 and changes nothing. A
    /// load during play whose scenario is not installed loses the party and refuses
    /// with warning 69 after that effect; if the party cannot be lost, warning 69 is
    /// still refused and the failure is returned beside it. An original saved game
    /// read during play is read over the game with its party lost. Returns whether a
    /// game was saved or loaded.
    ///
    /// Original: load
    pub fn perform(
        &mut self,
        action: &Action,
        state: &mut Session,
        content: &Content,
        mut choose: impl FnMut(bool, &Path) -> std::io::Result<Option<PathBuf>>,
    ) -> Result<bool, Refusal> {
        let saving = matches!(action, Action::Save | Action::FastSave);
        let path = if let Some(path) = &self.explicit {
            Some(path.clone())
        } else if matches!(action, Action::FastSave) && self.current.is_some() {
            self.current.clone()
        } else {
            choose(saving, self.current.as_ref().unwrap_or(&self.default))?
        };
        let Some(path) = path else { return Ok(false) };
        let path = if path.is_absolute() {
            path
        } else {
            std::env::current_dir()?.join(path)
        };
        if saving {
            let mut ancestor = path.as_path();
            while !ancestor.exists() {
                ancestor = ancestor
                    .parent()
                    .ok_or_else(|| RuleError::Invalid("Invalid save path.".into()))?;
            }
            let ancestor = ancestor.canonicalize()?;
            if self
                .protected
                .iter()
                .filter_map(|p| p.canonicalize().ok())
                .any(|p| ancestor.starts_with(p))
            {
                return Err(RuleError::Invalid(
                    "Cannot save inside original game data directories.".into(),
                )
                .into());
            }
            if path.exists() && load(&path, content).is_err() {
                return Err(RuleError::Invalid(
                    "Cannot overwrite a file that is not a compatible reconstructed save.".into(),
                )
                .into());
            }
            save(&path, state, content)?;
        } else {
            let original = path.file_name().is_some_and(|name| name == "Data I1") || path.is_dir();
            let information = if path.is_dir() {
                path.join("Data I1")
            } else {
                path.clone()
            };
            if !information.is_file() {
                return Err(RuleError::Refused {
                    feedback: vec![GameFeedback::Warning { index: 11 }],
                }
                .into());
            }
            let in_play = matches!(state.phase, Phase::Exploration | Phase::Combat);
            let loaded = if original && in_play {
                centurions_core::original_save::import_in_play(&path, content, state)
            } else if original {
                centurions_core::original_save::import(
                    &path,
                    content,
                    &state.random,
                    (state.library_random_seed, state.library_random_draws),
                )
            } else {
                load(&path, content)
            };
            let loaded = match loaded {
                Err(error) if in_play && scenario_missing(&error) => {
                    let RuleError::Refused { feedback } = error else {
                        unreachable!()
                    };
                    return Err(match original_save::lose_party(state, content) {
                        Ok(()) => RuleError::RefusedAfterEffects { feedback }.into(),
                        Err(failure) => Refusal {
                            error: RuleError::Refused { feedback },
                            failure: Some(failure),
                        },
                    });
                }
                loaded => loaded?,
            };
            *state = loaded;
            if original {
                self.current = None;
                self.explicit = None;
                return Ok(true);
            }
        }
        self.current = Some(path);
        Ok(true)
    }
}

#[cfg(test)]
#[path = "../tests/unit/save_files.rs"]
mod tests;
