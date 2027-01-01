//! Does what its arguments say.

use std::io::{Read, Write};

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words[..] {
        ["exit", status] => std::process::exit(status.parse().unwrap()),
        ["abort"] => std::process::abort(),
        ["cat"] => {
            let mut text = Vec::new();
            std::io::stdin().read_to_end(&mut text).unwrap();
            std::io::stdout().write_all(&text).unwrap();
        }
        ["env", name] => println!("{}", std::env::var(name).unwrap_or_default()),
        ["say", word] => println!("{word}"),
        ["both"] => {
            println!("to out");
            eprintln!("to err");
        }
        ["read", path] => print!("{}", std::fs::read_to_string(path).unwrap()),
        ["write", path, text] => {
            let path = std::path::Path::new(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        // Silent after the first word, so that no broken pipe ends it.
        ["beat", path] => {
            println!("beat");
            loop {
                let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();
                file.write_all(b".").unwrap();
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
        ["size", path] => println!("{}", std::fs::metadata(path).map_or(0, |meta| meta.len())),
        ["where"] => println!("{}", std::env::current_dir().unwrap().display()),
        _ => panic!("unknown: {words:?}"),
    }
}
