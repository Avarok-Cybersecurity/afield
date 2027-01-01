//! The runner that waits for a program, as the parent sees it.

use crate::device::{Event, Events};
use std::sync::{Mutex, PoisonError};

#[derive(Debug, Default)]
struct State {
    gone: bool,
    running: Vec<Events>,
}

/// Knows which programs run for a runner, and tells them when it goes away.
#[derive(Debug, Default)]
pub struct Caller(Mutex<State>);

impl Caller {
    /// A program was started; `events` is where its own events go too.
    pub fn attach(&self, events: Events) {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if state.gone {
            // The program may have ended; then there is nothing to stop.
            let _ = events.send(Event::Unwanted);
        } else {
            state.running.push(events);
        }
    }

    /// The runner is gone: nobody wants its programs any more.
    pub fn leave(&self) {
        let running = {
            let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            state.gone = true;
            std::mem::take(&mut state.running)
        };
        for events in running {
            let _ = events.send(Event::Unwanted);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::sync_channel;

    #[test]
    fn programs_hear_of_it_before_and_after() {
        let caller = Caller::default();
        let (early, heard_early) = sync_channel(1);
        caller.attach(early);
        assert!(heard_early.try_recv().is_err());
        caller.leave();
        assert_eq!(heard_early.recv(), Ok(Event::Unwanted));
        let (late, heard_late) = sync_channel(1);
        caller.attach(late);
        assert_eq!(heard_late.recv(), Ok(Event::Unwanted));
    }
}
