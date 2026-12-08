//! Auto-generated module structure

pub mod completer_traits;
pub mod errorrecovery_traits;
pub mod frontend_eval;
pub mod functions;
pub mod history_search;
pub mod history_traits;
pub mod inputbuffer_traits;
pub mod repl_traits;
pub mod reploptions_traits;
pub mod replstate_traits;
pub mod syntaxhighlighter_traits;
pub mod types;

// Re-export all types
pub use completer_traits::*;
pub use errorrecovery_traits::*;
pub use functions::*;
pub use history_traits::*;
pub use inputbuffer_traits::*;
pub use repl_traits::*;
pub use reploptions_traits::*;
pub use replstate_traits::*;
pub use syntaxhighlighter_traits::*;
pub use types::*;
