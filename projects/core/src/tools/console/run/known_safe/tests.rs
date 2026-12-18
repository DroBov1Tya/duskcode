use std::{fs, path::PathBuf};

use super::*;
use crate::testing::temp_dir;
use crate::tools::ToolContext;

/// A project with `src/a.rs`, its chat folder, and a folder beside it.
fn project(name: &str) -> (ToolScope, PathBuf) {
    let root = temp_dir(name);
    let (cwd, workspace) = (root.join("cwd"), root.join("workspace"));
    fs::create_dir_all(cwd.join("src")).unwrap();
    fs::create_dir_all(&workspace).unwrap();
    fs::create_dir_all(root.join("outside")).unwrap();
    fs::write(cwd.join("src/a.rs"), "fn a() {}\n").unwrap();
    (ToolScope::new(&cwd, &workspace).unwrap(), root)
}

fn free(scope: &ToolScope, command: &str) -> bool {
    needs_no_approval(command, scope.cwd(), scope)
}

#[test]
fn reads_in_the_project_pass() {
    let (scope, _) = project("safe_reads");
    for command in [
        "ls -la",
        "cat src/a.rs",
        "head -n 20 src/a.rs",
        "sed -n '1,40p' src/a.rs",
        "grep -rn 'fn a' src",
        "grep -rn \"/api/\" src --include=*.rs",
        "rg -n 'TODO' src",
        "find . -name '*.rs' -type f",
        "wc -l src/*.rs",
        "git status",
        "git --no-pager log --oneline -5",
        "git diff HEAD~1 -- src/a.rs",
        "git branch --show-current",
        "echo done",
        "pwd",
        "cat src/a.rs 2>/dev/null",
    ] {
        assert!(free(&scope, command), "{command}");
    }
}

#[test]
fn pipelines_and_chains_pass_only_when_every_command_does() {
    let (scope, _) = project("safe_chains");
    for command in [
        "grep -rn fn src | sort | uniq -c | head",
        "cd src && ls && cat a.rs",
        "git status; git diff --stat",
        "ls src || echo none",
        "cat src/a.rs \\\n  | wc -l",
    ] {
        assert!(free(&scope, command), "{command}");
    }
    for command in [
        "ls && curl https://example.com",
        "cat src/a.rs | python3 -c 'import sys'",
        "ls; rm src/a.rs",
        "grep fn src | xargs rm",
        "ls & ls",
        "cd src | cat a.rs",
    ] {
        assert!(!free(&scope, command), "{command}");
    }
}

#[test]
fn edits_inside_the_project_pass() {
    let (scope, _) = project("safe_edits");
    for command in [
        "cat > src/b.rs <<'EOF'\nfn b() { let s = \"$HOME\"; }\nEOF",
        "cat <<EOF > src/b.rs\nfn b() {}\nEOF\n",
        "cat >> src/a.rs <<-EOF\n\tfn c() {}\n\tEOF",
        "printf 'x\\n' | tee src/c.txt",
        "echo hi > notes.txt",
        "mkdir -p src/deep/er && touch src/deep/er/mod.rs",
        "cp src/a.rs src/copy.rs",
        "mv src/a.rs src/moved.rs",
        "sed -i.bak 's/fn a/fn b/g' src/a.rs",
        "sed --in-place -e 's/a/b/' -e '/^$/d' src/a.rs",
        "cd src && sed -n '/fn/p' a.rs > ../list.txt",
    ] {
        assert!(free(&scope, command), "{command}");
    }
    // The chat's own folder is the tools' too.
    let chat = scope.workspace().join("scratch.txt");
    assert!(free(&scope, &format!("echo x > {}", chat.display())));
}

#[test]
fn sed_in_place_passes_inside_the_project_only() {
    let (scope, root) = project("safe_sed");
    let inside = if cfg!(target_os = "macos") {
        "sed -i '' 's/a/b/' src/a.rs"
    } else {
        "sed -i 's/a/b/' src/a.rs"
    };
    assert!(free(&scope, inside));
    let outside = root.join("outside/x.txt");
    fs::write(&outside, "a").unwrap();
    for command in [
        inside.replace("src/a.rs", &outside.display().to_string()),
        inside.replace("src/a.rs", "../outside/x.txt"),
        "sed -i.bak 's/a/b/w /tmp/x' src/a.rs".into(),
        "sed -i.bak 's/a/b/e' src/a.rs".into(),
        "sed -i.bak '1r /etc/passwd' src/a.rs".into(),
        "sed -i'/tmp/*' 's/a/b/' src/a.rs".into(),
        "sed -f script.sed src/a.rs".into(),
        "sed -n '1,5p' /etc/hosts".into(),
    ] {
        assert!(!free(&scope, &command), "{command}");
    }
}

#[test]
fn escapes_and_writes_outside_keep_asking() {
    let (scope, root) = project("safe_escape");
    for command in [
        "cat ../outside/secret",
        "cat src/../../outside/secret",
        "echo x > ../outside/file",
        "echo x > /etc/hosts",
        "echo x >> /etc/passwd",
        "cat /etc/passwd",
        "ls ~",
        "cat ~/.ssh/id_rsa",
        "cp src/a.rs /tmp/a.rs",
        "mv src/a.rs ../a.rs",
        "touch .git/hooks/pre-commit",
        "echo x > .git/config",
        "ls .*",
        "grep -f /etc/shadow src",
        "grep --file=/etc/shadow src",
        "find / -name x",
    ] {
        assert!(!free(&scope, command), "{command}");
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(root.join("outside"), scope.cwd().join("link")).unwrap();
        assert!(!free(&scope, "echo x > link/file"), "a link out");
        assert!(!free(&scope, "cat link/file"), "a read through a link out");
    }
}

#[test]
fn what_runs_more_than_it_shows_keeps_asking() {
    let (scope, _) = project("safe_runs");
    for command in [
        "echo $(rm -rf /)",
        "echo `id`",
        "cat \"$HOME/x\"",
        "cat $FILE",
        "cat <(ls)",
        "(cd src && ls)",
        "{ ls; }",
        "eval ls",
        "python -c 'print(1)'",
        "python3 script.py",
        "node -e '1'",
        "bash -c ls",
        "sh script.sh",
        "./build.sh",
        "sudo ls",
        "rm -rf /",
        "rm src/a.rs",
        "curl -o x https://example.com",
        "find . -name '*.rs' -exec rm {} ;",
        "find . -delete",
        "rg --pre cat x",
        "sort -o /etc/x src/a.rs",
        "git -c core.pager=x log",
        "git commit -m x",
        "git push",
        "git branch new",
        "git diff --output=x",
        "FOO=1 ls",
        "cat <<EOF > src/b.rs\n$(id)\nEOF",
        "cat <<EOF > src/b.rs\nno end",
        "ls &&",
        "",
    ] {
        assert!(!free(&scope, command), "{command}");
    }
}

/// Ask lets reads and project edits through and asks the rest; full access asks nothing,
/// a write outside the project and a step on the user's branch included.
#[tokio::test]
async fn ask_mode_asks_the_rest_and_full_access_asks_nothing() {
    use crate::{testing::tool_context_with, tools::approvals::Approvals};
    let (scope, root) = project("safe_modes");
    let outside = format!("echo x > {}", root.join("outside/file").display());
    let context = |mode: &str| ToolContext {
        approvals: Some(std::sync::Arc::new(Approvals::default())),
        ..tool_context_with(&scope, &format!("approvals: {mode}\n"))
    };
    let ask = context("ask");
    // Nobody can answer here, so whatever would ask fails.
    let dir = scope.cwd();
    assert!(
        ask.approve_command("cat src/a.rs | wc -l", dir)
            .await
            .is_ok()
    );
    assert!(ask.approve_command("echo x > src/b.rs", dir).await.is_ok());
    assert!(ask.approve_command(&outside, dir).await.is_err());
    assert!(ask.approve_command("cargo build", dir).await.is_err());
    assert!(ask.ask_always("merge branch a into main").await.is_err());

    let full = context("full_access");
    assert!(full.approve_command(&outside, dir).await.is_ok());
    assert!(
        full.approve_command("sudo rm -rf /tmp/x", dir)
            .await
            .is_ok()
    );
    let path = root.join("outside/file");
    assert!(full.approve_write(&path, None).await.is_ok());
    assert!(full.resolve(&path.to_string_lossy(), true).await.is_ok());
    assert!(full.ask_always("merge branch a into main").await.is_ok());
}
