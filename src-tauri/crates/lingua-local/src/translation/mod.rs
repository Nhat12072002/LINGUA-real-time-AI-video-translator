//! Translation on this computer.

mod automatic;
mod dialogue;
mod local;
mod quick;
mod repair;
mod text_model;
mod writer;

pub use automatic::{AutomaticTranslator, quick_is_good_enough};
pub use dialogue::DialogueTranslator;
pub use local::LocalTranslator;
pub use quick::{QuickTranslator, Students, connects};
