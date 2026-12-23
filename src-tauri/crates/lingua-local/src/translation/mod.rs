//! Translation on this computer.

mod dialogue;
mod local;
mod quick;
mod text_model;

pub use dialogue::DialogueTranslator;
pub use local::LocalTranslator;
pub use quick::{QuickTranslator, Students, connects};
