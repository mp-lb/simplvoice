//! Shows the dictation to the user while it happens: on macOS, through the
//! recording bubble's window (GNOME's bubble reads files instead).

use super::bubble;

#[derive(Clone)]
pub struct Runtime;

impl Runtime {
    pub fn start() -> anyhow::Result<Self> {
        Ok(Self)
    }

    pub fn set_state(&self, state: &str) {
        bubble::set_state(state);
    }

    /// Shows how a dictation ended: ok, no_speech, error or output_failed.
    pub fn set_outcome(&self, outcome: &str) {
        bubble::set_outcome(outcome);
    }

    /// A callback for the recorder that sends levels to the bubble.
    pub fn level_sender(&self) -> crate::dictation::recorder::LevelFn {
        bubble::level_sender()
    }

    pub fn stop(&self) {
        bubble::close();
    }
}
