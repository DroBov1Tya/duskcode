//! `sed`, read for the approval check: its scripts may only substitute, delete, print
//! and insert text, never write a file of their own (`w`), read one (`r`) or run a
//! command (`e`). With `-i` the files it names are written; without, only read.

use super::{Use, parse::Word};

/// What `sed` with `arguments` reads and writes; `None` when a script or option is not
/// one known to stay within that.
pub(super) fn uses(arguments: &[Word]) -> Option<Vec<Use>> {
    let mut scripts = 0;
    let mut in_place = false;
    let mut positional: Vec<&Word> = Vec::new();
    let mut ended = false;
    let mut index = 0;
    while let Some(word) = arguments.get(index) {
        index += 1;
        let text = word.text.as_str();
        if ended || !text.starts_with('-') || text == "-" {
            positional.push(word);
            continue;
        }
        if text == "--" {
            ended = true;
            continue;
        }
        if let Some(long) = text.strip_prefix("--") {
            let (name, value) = match long.split_once('=') {
                Some((name, value)) => (name, Some(value)),
                None => (long, None),
            };
            match name {
                "quiet" | "silent" | "regexp-extended" | "separate" | "unbuffered"
                | "null-data" | "posix" | "sandbox" | "debug"
                    if value.is_none() => {}
                "expression" => {
                    let script = match value {
                        Some(value) => value,
                        None => {
                            let next = arguments.get(index)?;
                            index += 1;
                            if next.glob {
                                return None;
                            }
                            next.text.as_str()
                        }
                    };
                    if word.glob || !script_safe(script) {
                        return None;
                    }
                    scripts += 1;
                }
                "in-place" => {
                    if value.is_some_and(bad_suffix) {
                        return None;
                    }
                    in_place = true;
                }
                _ => return None,
            }
            continue;
        }
        let cluster = &text[1..];
        for (at, letter) in cluster.char_indices() {
            let rest = &cluster[at + 1..];
            match letter {
                'n' | 'E' | 'r' | 's' | 'u' | 'z' => continue,
                'e' => {
                    let script = match rest.is_empty() {
                        true => {
                            let next = arguments.get(index)?;
                            index += 1;
                            if next.glob {
                                return None;
                            }
                            next.text.as_str()
                        }
                        false if word.glob => return None,
                        false => rest,
                    };
                    if !script_safe(script) {
                        return None;
                    }
                    scripts += 1;
                }
                'i' => {
                    in_place = true;
                    if !rest.is_empty() {
                        if bad_suffix(rest) {
                            return None;
                        }
                    } else if cfg!(target_os = "macos") {
                        // The system's sed takes the next word as the backup's suffix.
                        let suffix = arguments.get(index)?;
                        index += 1;
                        if suffix.glob || bad_suffix(&suffix.text) {
                            return None;
                        }
                    }
                }
                _ => return None,
            }
            break;
        }
    }
    let files = match scripts {
        0 => {
            let (script, files) = positional.split_first()?;
            if script.glob || !script_safe(&script.text) {
                return None;
            }
            files
        }
        _ => &positional[..],
    };
    Some(files.iter().map(|word| Use::of(word, in_place)).collect())
}

/// A backup suffix that would put the backup in another folder.
fn bad_suffix(suffix: &str) -> bool {
    suffix.contains(['/', '*'])
}

/// Whether every command of `script` only edits the text going through: `s` and `y`
/// without the `w` or `e` flags, `d`, `p`, `a`, `i`, `c`, `q` and the hold-space ones,
/// each with up to two addresses. No groups, no file commands, no `e`.
pub(super) fn script_safe(script: &str) -> bool {
    let c: Vec<char> = script.chars().collect();
    let mut i = 0;
    loop {
        while c.get(i).is_some_and(|&ch| ch.is_whitespace() || ch == ';') {
            i += 1;
        }
        if i >= c.len() {
            return true;
        }
        if !address(&c, &mut i) {
            return false;
        }
        blanks(&c, &mut i);
        if c.get(i) == Some(&',') {
            i += 1;
            blanks(&c, &mut i);
            if !address(&c, &mut i) {
                return false;
            }
        }
        blanks(&c, &mut i);
        if c.get(i) == Some(&'!') {
            i += 1;
            blanks(&c, &mut i);
        }
        let Some(&command) = c.get(i) else {
            return false;
        };
        i += 1;
        match command {
            's' => {
                if !delimited(&c, &mut i, 2) {
                    return false;
                }
                while c
                    .get(i)
                    .is_some_and(|&ch| "gpiImM".contains(ch) || ch.is_ascii_digit())
                {
                    i += 1;
                }
            }
            'y' => {
                if !delimited(&c, &mut i, 2) {
                    return false;
                }
            }
            // Text to the end of the line, a continued line included.
            'a' | 'i' | 'c' => {
                while let Some(&ch) = c.get(i) {
                    match ch {
                        '\\' => i += 2,
                        '\n' => break,
                        _ => i += 1,
                    }
                }
            }
            'd' | 'D' | 'p' | 'P' | 'n' | 'N' | 'g' | 'G' | 'h' | 'H' | 'x' | '=' | 'l' | 'q'
            | 'Q' | 'z' => {
                while c.get(i).is_some_and(char::is_ascii_digit) {
                    i += 1;
                }
            }
            _ => return false,
        }
        blanks(&c, &mut i);
        match c.get(i) {
            None => return true,
            Some(';' | '\n') => i += 1,
            Some(_) => return false,
        }
    }
}

fn blanks(c: &[char], i: &mut usize) {
    while matches!(c.get(*i), Some(' ' | '\t')) {
        *i += 1;
    }
}

/// An optional address: a line number (with a `~step`), `$`, or a `/regex/`. False only
/// when one begins and does not end.
fn address(c: &[char], i: &mut usize) -> bool {
    match c.get(*i) {
        Some(ch) if ch.is_ascii_digit() => {
            while c.get(*i).is_some_and(char::is_ascii_digit) {
                *i += 1;
            }
            if c.get(*i) == Some(&'~') {
                *i += 1;
                while c.get(*i).is_some_and(char::is_ascii_digit) {
                    *i += 1;
                }
            }
            true
        }
        Some('$') => {
            *i += 1;
            true
        }
        Some('/') => {
            *i += 1;
            let ended = until(c, i, '/');
            while matches!(c.get(*i), Some('I' | 'M')) {
                *i += 1;
            }
            ended
        }
        _ => true,
    }
}

/// Past the next unescaped `delimiter` on this line; false when there is none.
fn until(c: &[char], i: &mut usize, delimiter: char) -> bool {
    while let Some(&ch) = c.get(*i) {
        *i += 1;
        if ch == '\\' {
            *i += 1;
        } else if ch == delimiter {
            return true;
        } else if ch == '\n' {
            return false;
        }
    }
    false
}

/// `parts` parts after the delimiter at `i`, each ended by it: `/a/b/` for `s`.
fn delimited(c: &[char], i: &mut usize, parts: usize) -> bool {
    let Some(&delimiter) = c.get(*i) else {
        return false;
    };
    if delimiter == '\\' || delimiter.is_whitespace() {
        return false;
    }
    *i += 1;
    (0..parts).all(|_| until(c, i, delimiter))
}
