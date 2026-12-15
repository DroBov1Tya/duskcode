//! Shell commands Ask mode runs without asking, as the file tools worked before the
//! shell took their place: those that only read, and edits inside the project. Read as
//! Codex reads a command before it runs: the line is split as `sh` would run it, and
//! passes only when every command of it, in a pipeline, `&&`, `||` or `;` chain, is
//! one on the list below, and every file it reads or writes resolves, after `..` and
//! links, inside the tools' folders (the project, the chat's own folder). A write into
//! `.git` is asked, since git runs what its config there names. Whatever cannot be read
//! plainly is asked as before: substitutions, variables, interpreters, scripts, network
//! tools, `sudo`, `rm`, and anything this list does not name.

mod parse;
mod sed;
#[cfg(test)]
mod tests;

use std::path::{Component, Path, PathBuf};

use parse::{Joint, Redirect, Word};

use crate::tools::scope::{Place, ToolScope};

/// Programs that only read the files they name and print. Each with the options that
/// would make it write, run a program or read files named elsewhere: a short letter, or
/// a long option or its abbreviation.
const READERS: &[(&str, &str, &[&str])] = &[
    ("cat", "", &[]),
    ("ls", "", &[]),
    ("head", "", &[]),
    ("tail", "", &[]),
    ("wc", "", &["files0-from"]),
    ("nl", "", &[]),
    ("cut", "", &[]),
    ("stat", "", &[]),
    ("file", "", &[]),
    ("du", "", &["files0-from"]),
    ("realpath", "", &[]),
    ("readlink", "", &[]),
    ("diff", "", &[]),
    ("cmp", "", &[]),
    ("comm", "", &[]),
    ("strings", "", &[]),
    (
        "sort",
        "oT",
        &[
            "output",
            "compress-program",
            "files0-from",
            "temporary-directory",
        ],
    ),
    ("md5sum", "c", &["check"]),
    ("sha1sum", "c", &["check"]),
    ("sha256sum", "c", &["check"]),
    ("sha512sum", "c", &["check"]),
    ("shasum", "c", &["check"]),
    ("cksum", "", &[]),
    ("md5", "", &[]),
];

/// Programs whose arguments are text, never files.
const PRINTERS: &[&str] = &[
    "echo", "printf", "pwd", "true", "false", "basename", "dirname", "which", "whoami", "uname",
    "id", "tr",
];

/// Git subcommands that only read the repository.
const GIT_READS: &[&str] = &[
    "status",
    "log",
    "diff",
    "show",
    "blame",
    "ls-files",
    "ls-tree",
    "rev-parse",
    "rev-list",
    "grep",
    "describe",
    "shortlog",
    "cat-file",
    "merge-base",
    "show-ref",
];

/// A file a command reads or writes, as its word.
#[derive(Debug)]
struct Use {
    text: String,
    glob: bool,
    write: bool,
}

impl Use {
    fn of(word: &Word, write: bool) -> Self {
        Self {
            text: word.text.clone(),
            glob: word.glob,
            write,
        }
    }

    fn read(word: &Word) -> Self {
        Self::of(word, false)
    }

    fn write(word: &Word) -> Self {
        Self::of(word, true)
    }

    /// Whether it stays in the tools' folders, read from `base`.
    fn allowed(&self, base: &Path, scope: &ToolScope) -> bool {
        let text = self.text.as_str();
        if matches!(text, "/dev/null" | "/dev/stdout" | "/dev/stderr") || text == "-" && !self.write
        {
            return true;
        }
        if self.glob && (self.write || dot_glob(text)) {
            return false;
        }
        match scope.locate(&base.join(text).to_string_lossy()) {
            Ok((resolved, Place::Inside)) => {
                !self.write || !resolved.components().any(|part| part.as_os_str() == ".git")
            }
            _ => false,
        }
    }
}

/// A glob that may match `..`, such as `.*`.
fn dot_glob(text: &str) -> bool {
    Path::new(text).components().any(|part| match part {
        Component::Normal(name) => {
            let name = name.to_string_lossy();
            name.starts_with('.') && name.contains(['*', '?', '['])
        }
        _ => false,
    })
}

/// Whether Ask mode may run `command`, started in `dir`, without asking: every command
/// of it reads, or edits only inside the tools' folders.
pub(crate) fn needs_no_approval(command: &str, dir: &Path, scope: &ToolScope) -> bool {
    let Some(commands) = parse::parse(command) else {
        return false;
    };
    // `cd` moves the folder the later commands read from; only plain `&&` and `;`
    // chains, where it surely does, may hold one.
    let plain = commands
        .iter()
        .all(|(joint, _)| matches!(joint, Joint::Start | Joint::And | Joint::Then));
    let mut base: PathBuf = dir.to_owned();
    for (_, simple) in &commands {
        let redirected = simple.redirects.iter().all(|redirect| match redirect {
            Redirect::Read(word) => Use::read(word).allowed(&base, scope),
            Redirect::Write(word) => Use::write(word).allowed(&base, scope),
            Redirect::Duplicate | Redirect::Data => true,
        });
        if !redirected {
            return false;
        }
        let Some((program, arguments)) = simple.words.split_first() else {
            continue;
        };
        if program.glob {
            return false;
        }
        if program.text == "cd" {
            match (plain, arguments) {
                (true, [folder]) if simple.redirects.is_empty() => {
                    match moved(&base, folder, scope) {
                        Some(folder) => base = folder,
                        None => return false,
                    }
                }
                _ => return false,
            }
            continue;
        }
        let Some(uses) = uses(&program.text, arguments) else {
            return false;
        };
        if !uses.iter().all(|used| used.allowed(&base, scope)) {
            return false;
        }
    }
    true
}

/// The folder `cd folder` moves to from `base`, when it is one inside the tools' folders.
fn moved(base: &Path, folder: &Word, scope: &ToolScope) -> Option<PathBuf> {
    if folder.glob || folder.text.is_empty() || folder.text == "-" {
        return None;
    }
    let (resolved, place) = scope
        .locate(&base.join(&folder.text).to_string_lossy())
        .ok()?;
    (place == Place::Inside && resolved.is_dir()).then_some(resolved)
}

/// The files `program` with `arguments` reads and writes; `None` when it is not known to
/// keep to them.
fn uses(program: &str, arguments: &[Word]) -> Option<Vec<Use>> {
    if let Some((_, letters, long)) = READERS.iter().find(|(name, ..)| *name == program) {
        return reads(arguments, letters, long, false);
    }
    if PRINTERS.contains(&program) {
        return Some(Vec::new());
    }
    match program {
        "uniq" => reads(arguments, "", &[], true),
        "date" => arguments
            .iter()
            .all(|word| word.text.starts_with('+') || matches!(word.text.as_str(), "-u" | "-R"))
            .then(Vec::new),
        "grep" | "egrep" | "fgrep" => search(arguments, "", &[]),
        "rg" => search(
            arguments,
            "z",
            &["pre", "pre-glob", "search-zip", "hostname-bin"],
        ),
        "find" => find(arguments),
        "git" => git(arguments),
        "jq" => jq(arguments),
        "sed" => sed::uses(arguments),
        "tee" => writes(arguments, "aip", &["append", "ignore-interrupts"]),
        "touch" => writes(arguments, "acmh", &["no-create", "no-dereference"]),
        "mkdir" => mkdir(arguments),
        "cp" => copy(arguments, "rRpfnvaiP", false),
        "mv" => copy(arguments, "fniv", true),
        _ => None,
    }
}

/// Options and the other words, as getopt splits them: after `--` every word is one of
/// the others, and `-` alone is one too.
fn split(arguments: &[Word]) -> (Vec<&Word>, Vec<&Word>) {
    let (mut options, mut others) = (Vec::new(), Vec::new());
    let mut ended = false;
    for word in arguments {
        match word.text.as_str() {
            "--" if !ended => ended = true,
            text if !ended && text.starts_with('-') && text != "-" => options.push(word),
            _ => others.push(word),
        }
    }
    (options, others)
}

/// Whether `option` is none of the banned: a short letter in `letters`, or a long name in
/// `long` or an abbreviation of one, as GNU tools take.
fn banned(option: &str, letters: &str, long: &[&str]) -> bool {
    match option.strip_prefix("--") {
        Some(name) => {
            let name = name.split('=').next().unwrap_or(name);
            !name.is_empty() && long.iter().any(|banned| banned.starts_with(name))
        }
        None => option[1..].contains(|c| letters.contains(c)),
    }
}

/// An option's value given with `=`, read as a file; one glued to a short option or
/// following it is read as the other words are. A path glued to a short option cannot
/// be told from letters, so it is refused.
fn option_value(option: &Word) -> Option<Option<Use>> {
    match option.text.split_once('=') {
        Some((_, value)) => Some(Some(Use {
            text: value.to_owned(),
            glob: option.glob,
            write: false,
        })),
        None if option.text.contains('/') => None,
        None => Some(None),
    }
}

/// A program that reads every file it is given. `one` for `uniq`, whose second word is
/// the file it writes.
fn reads(arguments: &[Word], letters: &str, long: &[&str], one: bool) -> Option<Vec<Use>> {
    let (options, others) = split(arguments);
    if one && others.len() > 1 {
        return None;
    }
    let mut uses = Vec::new();
    for option in options {
        if banned(&option.text, letters, long) {
            return None;
        }
        uses.extend(option_value(option)?);
    }
    uses.extend(others.into_iter().map(Use::read));
    Some(uses)
}

/// `grep` or `rg`: the first word is the pattern unless `-e` or `-f` gives it; the
/// rest are files read.
fn search(arguments: &[Word], letters: &str, long: &[&str]) -> Option<Vec<Use>> {
    let mut uses = Vec::new();
    let mut others: Vec<&Word> = Vec::new();
    let mut pattern_given = false;
    let mut ended = false;
    let mut words = arguments.iter();
    while let Some(word) = words.next() {
        let text = word.text.as_str();
        if ended || !text.starts_with('-') || text == "-" {
            others.push(word);
            continue;
        }
        if text == "--" {
            ended = true;
            continue;
        }
        if banned(text, letters, long) {
            return None;
        }
        match text {
            "-e" | "--regexp" => {
                words.next()?;
                pattern_given = true;
            }
            "-f" | "--file" => {
                uses.push(Use::read(words.next()?));
                pattern_given = true;
            }
            _ if text.starts_with("--regexp=") => pattern_given = true,
            _ if text.starts_with("--file=") => {
                uses.extend(option_value(word)?);
                pattern_given = true;
            }
            // `-ie pattern` and `-fFILE` hide where the pattern or file is.
            _ if !text.starts_with("--") && text[1..].contains(['e', 'f']) => return None,
            _ => uses.extend(option_value(word)?),
        }
    }
    let files = match pattern_given {
        true => &others[..],
        false => others.get(1..).unwrap_or_default(),
    };
    uses.extend(files.iter().map(|word| Use::read(word)));
    Some(uses)
}

/// `find`: the folders before the expression are read; an expression that runs,
/// deletes or writes is refused.
fn find(arguments: &[Word]) -> Option<Vec<Use>> {
    const ACTS: &[&str] = &[
        "-exec", "-execdir", "-ok", "-okdir", "-delete", "-fls", "-fprint", "-fprint0", "-fprintf",
    ];
    if arguments
        .iter()
        .any(|word| ACTS.contains(&word.text.as_str()))
    {
        return None;
    }
    let words = arguments
        .iter()
        .skip_while(|word| matches!(word.text.as_str(), "-H" | "-L" | "-P"));
    Some(
        words
            .take_while(|word| !word.text.starts_with(['-', '(', '!']))
            .map(Use::read)
            .collect(),
    )
}

/// `git` with a subcommand that only reads, and no option before it but `--no-pager`.
fn git(arguments: &[Word]) -> Option<Vec<Use>> {
    let mut words = arguments
        .iter()
        .skip_while(|word| matches!(word.text.as_str(), "--no-pager" | "-P"));
    let subcommand = words.next()?.text.as_str();
    let rest: Vec<Word> = words.cloned().collect();
    let (options, others) = split(&rest);
    let listing = |allowed: &[&str]| {
        others.is_empty()
            && options
                .iter()
                .all(|option| allowed.contains(&option.text.as_str()))
    };
    let known = match subcommand {
        _ if GIT_READS.contains(&subcommand) => true,
        "branch" => listing(&[
            "-a",
            "-r",
            "-v",
            "-vv",
            "--all",
            "--remotes",
            "--verbose",
            "--list",
            "-l",
            "--show-current",
            "--no-color",
        ]),
        "remote" => listing(&["-v", "--verbose"]),
        "stash" => rest.len() == 1 && rest[0].text == "list",
        "reflog" => rest.is_empty(),
        _ => false,
    };
    if !known {
        return None;
    }
    let mut uses = Vec::new();
    for option in options {
        if banned(
            &option.text,
            "O",
            &["output", "ext-diff", "open-files-in-pager", "textconv"],
        ) {
            return None;
        }
        uses.extend(option_value(option)?);
    }
    uses.extend(others.into_iter().map(Use::read));
    Some(uses)
}

/// `jq`: the first word is the filter, the rest are files read.
fn jq(arguments: &[Word]) -> Option<Vec<Use>> {
    let (options, others) = split(arguments);
    let mut uses = Vec::new();
    for option in options {
        if option.text.starts_with("--") && !option.text.contains('=') {
            // `--arg name value` and the like take words this cannot place.
            if !matches!(
                option.text.as_str(),
                "--raw-output" | "--compact-output" | "--slurp" | "--sort-keys" | "--tab"
            ) {
                return None;
            }
        }
        if banned(&option.text, "fL", &["from-file"]) {
            return None;
        }
        uses.extend(option_value(option)?);
    }
    uses.extend(others.iter().skip(1).map(|word| Use::read(word)));
    Some(uses)
}

/// A program that writes every file it is given, with only the options `letters` and
/// `long`.
fn writes(arguments: &[Word], letters: &str, long: &[&str]) -> Option<Vec<Use>> {
    let (options, others) = split(arguments);
    let known = options
        .iter()
        .all(|option| match option.text.strip_prefix("--") {
            Some(name) => long.contains(&name),
            None => option.text[1..].chars().all(|c| letters.contains(c)),
        });
    known.then(|| others.into_iter().map(Use::write).collect())
}

/// `mkdir`, with `-p`, `-v` and a mode.
fn mkdir(arguments: &[Word]) -> Option<Vec<Use>> {
    let mut uses = Vec::new();
    let mut words = arguments.iter();
    let mut ended = false;
    while let Some(word) = words.next() {
        match word.text.as_str() {
            "--" if !ended => ended = true,
            "-m" if !ended => {
                words.next()?;
            }
            text if !ended && text.starts_with("--mode=") => {}
            "--parents" | "--verbose" if !ended => {}
            text if !ended && text.starts_with('-') => {
                if !text[1..].chars().all(|c| "pv".contains(c)) {
                    return None;
                }
            }
            _ => uses.push(Use::write(word)),
        }
    }
    Some(uses)
}

/// `cp` or `mv`: the last word is written, the others read; `mv` takes them away, so it
/// writes them too.
fn copy(arguments: &[Word], letters: &str, moves: bool) -> Option<Vec<Use>> {
    let (options, others) = split(arguments);
    let known = options
        .iter()
        .all(|option| match option.text.strip_prefix("--") {
            Some(name) => matches!(
                name,
                "recursive" | "force" | "no-clobber" | "verbose" | "archive" | "interactive"
            ),
            None => option.text[1..].chars().all(|c| letters.contains(c)),
        });
    let (target, sources) = others.split_last()?;
    if !known || sources.is_empty() {
        return None;
    }
    let mut uses: Vec<Use> = sources.iter().map(|word| Use::of(word, moves)).collect();
    uses.push(Use::write(target));
    Some(uses)
}
