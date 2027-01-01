//! The shell script that starts one program on a device.

use crate::prelude::*;
use crate::quote::quote;

/// What the script needs to know.
#[derive(Debug, Clone, Default)]
pub struct Launch<'a> {
    /// The package's directory on the device.
    pub dir: &'a str,
    /// The program, relative to it.
    pub program: &'a str,
    /// Its arguments.
    pub arguments: &'a [String],
    /// Its variables.
    pub env: &'a [(String, String)],
    /// Directory of shared libraries, relative to `dir`.
    pub libraries: Option<&'a str>,
    /// Commands before it; their failure changes nothing.
    pub before: &'a [String],
    /// Commands after it; its exit status is what counts.
    pub after: &'a [String],
}

/// The script. Its first line of output is its own process number, so that it can be stopped.
pub fn launch(launch: &Launch<'_>) -> String {
    let mut lines = vec!["echo $$".to_owned(), format!("cd {} || exit 126", quote(launch.dir))];
    for (name, value) in launch.env {
        lines.push(format!("export {name}={}", quote(value)));
    }
    if let Some(libraries) = launch.libraries {
        let dir = quote(&format!("{}/{libraries}", launch.dir));
        lines.push(format!("export LD_LIBRARY_PATH={dir}${{LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}}"));
    }
    lines.extend(launch.before.iter().cloned());
    let mut words = vec![quote(&format!("./{}", launch.program))];
    words.extend(launch.arguments.iter().map(|word| quote(word)));
    lines.push(words.join(" "));
    lines.push("afield_status=$?".to_owned());
    lines.extend(launch.after.iter().cloned());
    lines.push("exit $afield_status".to_owned());
    lines.join("\n")
}

/// The script that stops what [`launch`] started, by its process number: the whole group where
/// the device made one, else the shell and its children.
pub fn stop(process: u32) -> String {
    format!(
        "kill -s KILL -- -{process} 2>/dev/null || {{ \
         for child in $(ps -A -o pid= -o ppid= 2>/dev/null | while read p q; do [ \"$q\" = {process} ] && echo $p; done); \
         do kill -KILL $child; done; kill -KILL {process}; }} 2>/dev/null; true"
    )
}

/// Takes the first line, the process number, off the front of the output.
#[derive(Debug, Default)]
pub struct FirstLine {
    line: Vec<u8>,
    done: bool,
}

impl FirstLine {
    /// Feed output; returns what belongs to the program, and the process number once it is known.
    pub fn push<'a>(&mut self, bytes: &'a [u8]) -> (&'a [u8], Option<u32>) {
        if self.done {
            return (bytes, None);
        }
        let Some(end) = bytes.iter().position(|byte| *byte == b'\n') else {
            self.line.extend_from_slice(bytes);
            return (&[], None);
        };
        self.line.extend_from_slice(&bytes[..end]);
        self.done = true;
        let number = String::from_utf8_lossy(&self.line).trim().parse().ok();
        (&bytes[end + 1..], number)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_line_is_taken_however_it_is_cut() {
        let mut first = FirstLine::default();
        assert_eq!(first.push(b"12"), (&b""[..], None));
        assert_eq!(first.push(b"3\nout\nput"), (&b"out\nput"[..], Some(123)));
        assert_eq!(first.push(b"4\n"), (&b"4\n"[..], None));
    }

    /// As a group of its own, as most devices start it, and without one.
    #[cfg(unix)]
    #[test]
    fn every_shell_stops_it_with_its_children() {
        use std::os::unix::process::CommandExt as _;
        use std::process::{Command, Stdio};
        let has = |shell: &&&str| Command::new(shell).args(["-c", "exit"]).status().is_ok();
        for shell in ["sh", "dash", "bash", "mksh", "ash"].iter().filter(has) {
            for own_group in [true, false] {
                let mut command = Command::new("sh");
                command.args(["-c", "sleep 60; exit 3"]).stdout(Stdio::piped());
                if own_group {
                    command.process_group(0);
                }
                let mut program = command.spawn().unwrap();
                std::thread::sleep(std::time::Duration::from_millis(50));
                assert!(Command::new(shell).args(["-c", &stop(program.id())]).status().unwrap().success());
                // The output ends only when the child, which holds it too, has ended.
                let mut rest = String::new();
                let mut output = program.stdout.take().unwrap();
                std::io::Read::read_to_string(&mut output, &mut rest).unwrap();
                assert_eq!(program.wait().unwrap().code(), None, "{shell}, {own_group}");
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_shell_runs_it() {
        let dir = std::env::temp_dir().to_string_lossy().into_owned();
        let program = format!("afield-script-{}", std::process::id());
        let path = std::path::Path::new(&dir).join(&program);
        std::fs::write(&path, "#!/bin/sh\necho \"$A|$1|$LD_LIBRARY_PATH\"; exit 7\n").unwrap();
        let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
        std::fs::set_permissions(&path, mode).unwrap();
        let script = launch(&Launch {
            dir: &dir,
            program: &program,
            arguments: &["it's two".to_owned()],
            env: &[("A".to_owned(), "$x y".to_owned())],
            libraries: Some("lib"),
            before: &["false".to_owned()],
            after: &["true".to_owned()],
        });
        let output = std::process::Command::new("sh")
            .args(["-c", &script])
            .env_remove("LD_LIBRARY_PATH")
            .output()
            .unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(output.status.code(), Some(7));
        let text = String::from_utf8(output.stdout).unwrap();
        let (number, rest) = text.split_once('\n').unwrap();
        assert!(number.parse::<u32>().is_ok());
        assert_eq!(rest, format!("$x y|it's two|{dir}/lib\n"));
    }
}
