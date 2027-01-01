//! Following one running program, and stopping it when nobody waits for it any more.

use super::engine::Kind;
use crate::device::{Event, Input, Process, simulator};
use crate::error::{Error, Result};
use crate::script::{FirstLine, stop};
use tokio::sync::mpsc;

/// Pass input and output on until the program ends. The output starts with the process number, by
/// which a program nobody waits for is killed.
pub async fn follow(
    mut process: Process,
    mut input: Option<mpsc::Receiver<Input>>,
    out: &mpsc::Sender<Event>,
    kind: &Kind,
) -> Result<i32> {
    let mut first = FirstLine::default();
    let mut number = None;
    if input.is_none() {
        // A program that has ended already needs no end of input.
        let _ = process.input.send(Input::End).await;
    }
    loop {
        let event = tokio::select! {
            () = out.closed() => break,
            next = async { match &mut input { Some(from) => from.recv().await, None => std::future::pending().await } } => {
                let next = next.unwrap_or(Input::End);
                if next == Input::End {
                    input = None;
                }
                let _ = process.input.send(next).await;
                continue;
            }
            event = process.events.recv() => event,
        };
        let event = match event {
            Some(Event::Exit(status)) => return Ok(status),
            Some(Event::Lost(why)) => return Err(Error::new(why)),
            None => return Err(Error::new("the device closed the connection")),
            Some(Event::Out(bytes)) => {
                let (rest, found) = first.push(&bytes);
                number = number.or(found);
                let rest = bytes.slice_ref(rest);
                if rest.is_empty() {
                    continue;
                }
                Event::Out(rest)
            }
            Some(event) => event,
        };
        if out.send(event).await.is_err() {
            break;
        }
    }
    match (kind, number) {
        (Kind::Shell(device, _), Some(number)) => drop(device.output(&stop(number)).await?),
        (Kind::Simulator(..), Some(number)) => simulator::stop(number).await?,
        (_, None) => {}
    }
    Err(Error::new("stopped"))
}
