//! A command line read as `sh` runs it, for the approval check alone: its simple
//! commands, how each joins the one before, their words with the quotes taken off, and
//! their redirections. Whatever would run or expand more than the line shows gives no
//! reading: a substitution, a variable, a subshell or group, a background job, `~`,
//! braces, `!`, a here-document that expands. `command_line::split` reads lines for
//! other ends and follows what this refuses.

/// One word as the program gets it; `glob` when an unquoted `*`, `?` or `[` may expand it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Word {
    pub text: String,
    pub glob: bool,
}

/// How a command joins the one before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Joint {
    Start,
    And,
    Or,
    Then,
    Pipe,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Redirect {
    /// `< file`.
    Read(Word),
    /// `> file` or `>> file`.
    Write(Word),
    /// `2>&1` and the like: no file.
    Duplicate,
    /// A here-document or here-string: text on the line itself.
    Data,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct Simple {
    pub words: Vec<Word>,
    pub redirects: Vec<Redirect>,
}

/// What a redirection operator waits for: the word after it.
#[derive(Clone, Copy)]
enum Waiting {
    Read,
    Write,
    Duplicate,
    HereString,
    HereDocument { strip_tabs: bool },
}

/// A here-document whose text starts on the next line.
struct Body {
    end: String,
    quoted: bool,
    strip_tabs: bool,
}

/// The line's simple commands in order, or `None` when it cannot be read plainly.
pub(super) fn parse(line: &str) -> Option<Vec<(Joint, Simple)>> {
    let chars: Vec<char> = line.chars().collect();
    let mut at = 0;
    let mut commands = Vec::new();
    let mut joint = Joint::Start;
    let mut current = Simple::default();
    let mut bodies: Vec<Body> = Vec::new();
    loop {
        while matches!(chars.get(at), Some(' ' | '\t')) {
            at += 1;
        }
        let Some(&c) = chars.get(at) else { break };
        let next = chars.get(at + 1).copied();
        let joined = match c {
            '\n' => {
                at += 1;
                read_bodies(&chars, &mut at, &mut bodies)?;
                Joint::Then
            }
            ';' if next != Some(';') => {
                at += 1;
                Joint::Then
            }
            '&' if next == Some('&') => {
                at += 2;
                Joint::And
            }
            '|' if next == Some('|') => {
                at += 2;
                Joint::Or
            }
            '|' if next != Some('&') => {
                at += 1;
                Joint::Pipe
            }
            ';' | '&' | '|' => return None,
            '#' => {
                while chars.get(at).is_some_and(|&c| c != '\n') {
                    at += 1;
                }
                continue;
            }
            '<' | '>' => {
                let waiting = operator(&chars, &mut at)?;
                redirect(&chars, &mut at, waiting, &mut current, &mut bodies)?;
                continue;
            }
            _ => {
                let (word, quoted) = read_word(&chars, &mut at)?;
                // `2>file`: digits right before the operator name the stream.
                let stream = !quoted
                    && word.text.chars().all(|c| c.is_ascii_digit())
                    && matches!(chars.get(at), Some('<' | '>'));
                // A line continuation alone leaves no word.
                if !stream && (quoted || !word.text.is_empty()) {
                    current.words.push(word);
                }
                continue;
            }
        };
        if current.words.is_empty() && current.redirects.is_empty() {
            // Blank lines, and a line break after `&&` or `|`, join nothing.
            if c == '\n' {
                continue;
            }
            return None;
        }
        commands.push((joint, std::mem::take(&mut current)));
        joint = joined;
    }
    if !bodies.is_empty() {
        return None;
    }
    if current.words.is_empty() && current.redirects.is_empty() {
        // A line may end with `;` or a line break, never with `&&`, `||` or `|`.
        if !matches!(joint, Joint::Start | Joint::Then) {
            return None;
        }
    } else {
        commands.push((joint, current));
    }
    (!commands.is_empty()).then_some(commands)
}

/// The redirection operator at `at`, past it.
fn operator(chars: &[char], at: &mut usize) -> Option<Waiting> {
    let first = chars[*at];
    let second = chars.get(*at + 1).copied();
    let third = chars.get(*at + 2).copied();
    let (waiting, length) = match (first, second, third) {
        ('>', Some('>'), _) => (Waiting::Write, 2),
        ('>', Some('&'), _) | ('<', Some('&'), _) => (Waiting::Duplicate, 2),
        ('>', Some('|'), _) | ('<', Some('>'), _) => return None,
        ('>', _, _) => (Waiting::Write, 1),
        ('<', Some('<'), Some('<')) => (Waiting::HereString, 3),
        ('<', Some('<'), Some('-')) => (Waiting::HereDocument { strip_tabs: true }, 3),
        ('<', Some('<'), _) => (Waiting::HereDocument { strip_tabs: false }, 2),
        ('<', _, _) => (Waiting::Read, 1),
        _ => return None,
    };
    *at += length;
    Some(waiting)
}

/// The word after a redirection operator, as the redirection it makes.
fn redirect(
    chars: &[char],
    at: &mut usize,
    waiting: Waiting,
    current: &mut Simple,
    bodies: &mut Vec<Body>,
) -> Option<()> {
    while matches!(chars.get(*at), Some(' ' | '\t')) {
        *at += 1;
    }
    if matches!(
        chars.get(*at),
        None | Some('\n' | ';' | '&' | '|' | '<' | '>' | '#')
    ) {
        return None;
    }
    let (word, quoted) = read_word(chars, at)?;
    let made = match waiting {
        Waiting::Read => Redirect::Read(word),
        Waiting::Write => Redirect::Write(word),
        Waiting::Duplicate => {
            let stream = word.text == "-" || word.text.chars().all(|c| c.is_ascii_digit());
            if !stream || word.text.is_empty() {
                return None;
            }
            Redirect::Duplicate
        }
        Waiting::HereString => Redirect::Data,
        Waiting::HereDocument { strip_tabs } => {
            bodies.push(Body {
                end: word.text,
                quoted,
                strip_tabs,
            });
            Redirect::Data
        }
    };
    current.redirects.push(made);
    Some(())
}

/// The here-documents begun on the line just ended: each body up to its end line. An
/// unquoted end lets the shell expand the body, so `$` or a backquote there is refused.
fn read_bodies(chars: &[char], at: &mut usize, bodies: &mut Vec<Body>) -> Option<()> {
    for body in bodies.drain(..) {
        loop {
            if *at >= chars.len() {
                return None;
            }
            let start = *at;
            while chars.get(*at).is_some_and(|&c| c != '\n') {
                *at += 1;
            }
            let line: String = chars[start..*at].iter().collect();
            if *at < chars.len() {
                *at += 1;
            }
            let compared = match body.strip_tabs {
                true => line.trim_start_matches('\t'),
                false => &line,
            };
            if compared == body.end {
                break;
            }
            if !body.quoted && line.contains(['$', '`']) {
                return None;
            }
        }
    }
    Some(())
}

/// One word from `at`, and whether any of it was quoted or escaped.
fn read_word(chars: &[char], at: &mut usize) -> Option<(Word, bool)> {
    let mut word = Word {
        text: String::new(),
        glob: false,
    };
    let mut quoted = false;
    while let Some(&c) = chars.get(*at) {
        let starts = word.text.is_empty() && !quoted;
        match c {
            ' ' | '\t' | '\n' | ';' | '&' | '|' | '<' | '>' => break,
            '\'' => {
                quoted = true;
                *at += 1;
                loop {
                    match chars.get(*at) {
                        Some('\'') => break,
                        Some(&c) => word.text.push(c),
                        None => return None,
                    }
                    *at += 1;
                }
            }
            '"' => {
                quoted = true;
                *at += 1;
                loop {
                    match chars.get(*at) {
                        Some('"') => break,
                        Some('$' | '`') | None => return None,
                        Some('\\') => {
                            *at += 1;
                            match chars.get(*at) {
                                Some('\n') => {}
                                Some(&c @ ('"' | '\\')) => word.text.push(c),
                                Some(&c) => {
                                    word.text.push('\\');
                                    word.text.push(c);
                                }
                                None => return None,
                            }
                        }
                        Some(&c) => word.text.push(c),
                    }
                    *at += 1;
                }
            }
            '\\' => {
                *at += 1;
                match chars.get(*at) {
                    Some('\n') => {}
                    Some(&c) => {
                        quoted = true;
                        word.text.push(c);
                    }
                    None => return None,
                }
            }
            '$' | '`' | '(' | ')' | '{' | '}' | '!' => return None,
            // `~` expands at the start of a word and after `=` or `:`.
            '~' if starts || word.text.ends_with(['=', ':']) => return None,
            '*' | '?' | '[' => {
                word.glob = true;
                word.text.push(c);
            }
            c => word.text.push(c),
        }
        *at += 1;
    }
    Some((word, quoted))
}
