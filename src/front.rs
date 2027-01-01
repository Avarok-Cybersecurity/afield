//! Two processes: the one in front starts cargo and is what Ctrl-C ends; the host behind it keeps
//! the devices connected, ignores Ctrl-C, and cleans up when the one in front is gone.
//!
//! The host's standard output carries the variables for cargo, each ended by a zero byte, with an
//! empty one at the end. Its standard input stays open while cargo runs. [`DONE`] before the end of
//! it says that cargo ended by itself.

use crate::error::{Context, Error, Result};
use std::io::{BufRead as _, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::Duration;

/// The first argument of the host.
pub const HOST: &str = "--host";
const DONE: &[u8] = b"done";
/// Nobody watches a host whose front is gone: a device that does not answer must not keep it.
const LAST_WORK: Duration = Duration::from_secs(20);

/// Variables, by name.
pub type Variables = Vec<(String, String)>;

/// The host process, seen from the front.
#[derive(Debug)]
pub struct Host {
    child: Child,
    input: ChildStdin,
}

/// A command that does not end when the terminal interrupts the others.
#[cfg(unix)]
fn shielded(program: &std::path::Path) -> Command {
    let mut command = Command::new("sh");
    command.args(["-c", "trap '' INT HUP TERM; exec \"$0\" \"$@\""]).arg(program);
    command
}

/// A command that does not end when the terminal interrupts the others.
#[cfg(windows)]
fn shielded(program: &std::path::Path) -> Command {
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x200;
    let mut command = Command::new(program);
    std::os::windows::process::CommandExt::creation_flags(&mut command, CREATE_NEW_PROCESS_GROUP);
    command
}

/// Read the variables up to the empty one.
fn read_variables(from: impl Read) -> Result<Variables> {
    let mut from = BufReader::new(from);
    let mut variables = Vec::new();
    loop {
        let mut record = Vec::new();
        from.read_until(0, &mut record)?;
        if record.pop() != Some(0) {
            return Err(Error::new("no session"));
        }
        if record.is_empty() {
            return Ok(variables);
        }
        let record =
            String::from_utf8(record).map_err(|_| Error::new("the session sent something unknown"))?;
        let (name, value) =
            record.split_once('=').ok_or_else(|| Error::new("the session sent no variable"))?;
        variables.push((name.to_owned(), value.to_owned()));
    }
}

/// Write what [`read_variables`] reads.
pub fn write_variables(mut to: impl Write, variables: &[(String, String)]) -> Result<()> {
    for (name, value) in variables {
        write!(to, "{name}={value}\0")?;
    }
    to.write_all(b"\0")?;
    Ok(to.flush()?)
}

/// Wait until the front is done or gone; `true` when it was done.
pub fn wait_for_front() -> bool {
    let mut said = Vec::new();
    // An input that breaks says the same as one that ends.
    let _ = std::io::stdin().lock().read_to_end(&mut said);
    let done = said == DONE;
    if !done {
        std::thread::spawn(|| {
            std::thread::sleep(LAST_WORK);
            std::process::exit(1);
        });
    }
    done
}

impl Host {
    /// Start the host with the same arguments. `None` when it has failed; it has said why.
    pub fn start(arguments: &[String]) -> Result<Option<(Self, Variables)>> {
        let mut command = shielded(&std::env::current_exe()?);
        command.arg(HOST).args(arguments).stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut child = command.spawn().context(|| "cannot start the session".into())?;
        let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(Error::new("the session has no streams"));
        };
        match read_variables(output) {
            Ok(variables) => Ok(Some((Self { child, input }, variables))),
            Err(error) => {
                drop(input);
                if child.wait()?.success() { Err(error) } else { Ok(None) }
            }
        }
    }

    /// Cargo has ended: have the host clean up and say what was done. Returns whether that went well.
    pub fn finish(mut self) -> Result<bool> {
        // A host that is gone shows in its exit status.
        let _ = self.input.write_all(DONE);
        drop(self.input);
        Ok(self.child.wait()?.success())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variables_arrive_or_nothing_does() {
        let sent = [("A".to_owned(), "x=\ny z".to_owned()), ("B".to_owned(), String::new())];
        let mut bytes = Vec::new();
        write_variables(&mut bytes, &sent).unwrap();
        assert_eq!(read_variables(&bytes[..]).unwrap(), sent);
        for length in 0..bytes.len() {
            assert!(read_variables(&bytes[..length]).is_err(), "{length}");
        }
    }
}
