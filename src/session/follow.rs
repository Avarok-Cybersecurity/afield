//! Following one running program, and stopping it when nobody waits for it any more.

use super::caller::Caller;
use super::engine::Kind;
use crate::device::{Event, Events, Input, QUEUE, Started, simulator};
use crate::error::{Error, Result};
use crate::script::{FirstLine, stop};
use std::sync::mpsc::{Receiver, sync_channel};

/// Takes what a program says; `false` when nobody reads it.
pub type Sink<'a> = dyn FnMut(Event) -> bool + 'a;

/// Give the program its input: `None` in the queue is the end of it.
fn feed(mut to: Box<dyn Input>, from: &Receiver<Option<Vec<u8>>>) {
    while let Ok(Some(bytes)) = from.recv() {
        // The program may end without reading everything; its exit status tells the story.
        if to.data(&bytes).is_err() {
            return;
        }
    }
    to.end();
}

/// Start a program and pass input and output on until it ends. The output starts with the process
/// number, by which a program nobody waits for is killed.
pub fn follow(
    start: impl FnOnce(Events) -> Result<Started>,
    input: Option<Receiver<Option<Vec<u8>>>>,
    caller: &Caller,
    out: &mut Sink<'_>,
    kind: &Kind,
) -> Result<i32> {
    let (to, events) = sync_channel(QUEUE);
    let (mut stdin, _closer) = start(to.clone())?;
    caller.attach(to);
    match input {
        Some(from) => drop(std::thread::spawn(move || feed(stdin, &from))),
        None => stdin.end(),
    }
    let mut first = FirstLine::default();
    let mut number = None;
    for event in &events {
        let event = match event {
            Event::Exit(status) => return Ok(status),
            Event::Lost(why) => return Err(Error::new(why)),
            Event::Unwanted => break,
            Event::Out(bytes) => {
                let (rest, found) = first.push(&bytes);
                number = number.or(found);
                if rest.is_empty() {
                    continue;
                }
                let rest = if rest.len() == bytes.len() { bytes } else { rest.to_vec() };
                Event::Out(rest)
            }
            event @ Event::Err(_) => event,
        };
        if !out(event) {
            break;
        }
    }
    match (kind, number) {
        (Kind::Shell(device, _), Some(number)) => drop(device.output(&stop(number))?),
        (Kind::Simulator(..), Some(number)) => simulator::stop(number)?,
        (_, None) => {}
    }
    Err(Error::new("stopped"))
}
