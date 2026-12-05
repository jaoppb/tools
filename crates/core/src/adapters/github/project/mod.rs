//! The Project through `gh`: its cards ([`GhProject`]) and its settings ([`GhProjectSettings`]).

mod cards;
mod settings;

pub use self::cards::GhProject;
pub use self::settings::GhProjectSettings;
