//! Carries messages to the windows, in their order and without holding up the sender.

use lingua_engine::ports::Events;
use lingua_types::{AppError, AppEvent, AppResult, AudioLevels, Notice};
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};

/// The windows of LINGUA. The calls come from a thread of their own, one after the other.
pub trait Windows: Send + Sync {
    fn event(&self, event: AppEvent);
    fn levels(&self, levels: AudioLevels);
}

enum Message {
    Event(Box<AppEvent>),
    Levels(AudioLevels),
}

pub(crate) struct Outbox(Sender<Message>);

impl Outbox {
    pub fn new(windows: Arc<dyn Windows>) -> AppResult<Self> {
        let (sender, messages) = channel();
        std::thread::Builder::new()
            .name("lingua-events".into())
            .spawn(move || {
                for message in messages {
                    match message {
                        Message::Event(event) => windows.event(*event),
                        Message::Levels(levels) => windows.levels(levels),
                    }
                }
            })
            .map_err(|e| AppError::internal(format!("The thread for messages could not start: {e}")))?;
        Ok(Self(sender))
    }

    pub fn problem(&self, title: &str, error: &AppError) {
        if !error.is_cancelled() {
            self.event(AppEvent::Notice { notice: Notice::from_error(title, error) });
        }
    }
}

impl Events for Outbox {
    fn event(&self, event: AppEvent) {
        // Nobody listens any more only while LINGUA closes.
        let _ = self.0.send(Message::Event(Box::new(event)));
    }

    fn levels(&self, levels: AudioLevels) {
        let _ = self.0.send(Message::Levels(levels));
    }
}
