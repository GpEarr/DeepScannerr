//! Commands written in configuration files: the `run:` of a CI step, the
//! `script:` of a job, the `command:` of a service. Each one is given back as
//! a script, Bash or PowerShell, written at its own lines of the file and
//! nothing else, so that the shell rules read it as they read a script file
//! and every entry keeps the line of the file it comes from.

use crate::discovery::Format;

use super::config::{is_block_indicator, is_comment, is_link_key, pair, unquote, words};

/// The commands of one key, at their lines: the lines before them are empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Script {
    pub format: Format,
    pub text: String,
}

/// The last word of a key that holds commands: `run`, `before_script`,
/// `inlineScript`, `commands`, `pwsh`.
const COMMAND_WORDS: [&str; 11] = [
    "run",
    // The commands that prepare the virtual machine of a CI action.
    "prepare",
    "script",
    "scripts",
    "command",
    "commands",
    "cmd",
    "install",
    "bash",
    "pwsh",
    "powershell",
];

/// The column where what a line writes begins, after its indentation and
/// the dashes of the list items it opens, and whether it opens one.
fn column(line: &str) -> (usize, bool) {
    let mut rest = line.trim_start();
    let mut dash = false;
    while let Some(inner) = rest
        .strip_prefix('-')
        .filter(|inner| inner.is_empty() || inner.starts_with(' '))
    {
        rest = inner.trim_start();
        dash = true;
    }
    (line.len() - rest.len(), dash)
}

fn blank(line: &str) -> bool {
    line.trim().is_empty() || is_comment(line)
}

/// The key a line sets, when it sets one, with its value.
fn key_of(line: &str) -> Option<(String, &str)> {
    let (column, _) = column(line);
    let (key, value) = pair(&line[column..])?;
    Some((key, value))
}

/// The value of `key`, set in the same mapping as the key on line `at`,
/// written at `col`: before it up to the line that opens the mapping, after
/// it up to the next item or the end of the mapping.
fn sibling<'t>(lines: &[&'t str], at: usize, col: usize, key: &str) -> Option<&'t str> {
    let matches = |line: &'t str| {
        key_of(line)
            .filter(|(own, _)| own.eq_ignore_ascii_case(key))
            .map(|(_, value)| value)
    };
    for line in lines[..at].iter().rev() {
        if blank(line) {
            continue;
        }
        let (own, dash) = column(line);
        if own < col {
            break;
        }
        if own == col {
            if let Some(value) = matches(line) {
                return Some(value);
            }
            if dash {
                break;
            }
        }
    }
    for line in &lines[at + 1..] {
        if blank(line) {
            continue;
        }
        let (own, dash) = column(line);
        if own < col || (own == col && dash) {
            break;
        }
        if own == col
            && let Some(value) = matches(line)
        {
            return Some(value);
        }
    }
    None
}

/// The nearest line before `at` written left of `col`: the key that holds
/// the mapping or the list of the line `at`.
fn parent(lines: &[&str], at: usize, col: usize) -> Option<(usize, usize)> {
    lines[..at]
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, line)| !blank(line))
        .map(|(index, line)| (index, column(line).0))
        .find(|(_, own)| *own < col)
}

/// The shell a name gives: `bash -e {0}`, `pwsh`, `cmd`. A shell that is not
/// one of these, such as `python`, runs no command line.
fn shell_named(name: &str) -> Option<Format> {
    let name = name.trim().to_ascii_lowercase();
    let first = name.split_whitespace().next().unwrap_or_default();
    // `C:\cygwin\bin\bash.exe`, `wsl-bash`, `pwsh.exe`.
    let program = first
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(first)
        .trim_end_matches(".exe");
    match program {
        "pwsh" | "powershell" | "pscore" | "ps" => Some(Format::PowerShell),
        // cmd.exe has no rules of its own: its commands read as a shell's.
        "bash" | "sh" | "zsh" | "dash" | "ksh" | "cmd" | "" => Some(Format::Bash),
        _ if program.ends_with("bash") || program.ends_with("-sh") => Some(Format::Bash),
        _ => None,
    }
}

/// The shell of the commands of the key on line `at`: named by the key, by
/// the step, by the defaults of the file or by the machine of the job.
fn shell(
    lines: &[&str],
    at: usize,
    col: usize,
    own: &[String],
    default: Option<&str>,
) -> Option<Format> {
    if own
        .iter()
        .any(|word| word == "pwsh" || word == "powershell")
    {
        return Some(Format::PowerShell);
    }
    if own.iter().any(|word| word == "bash") {
        return Some(Format::Bash);
    }
    // `uses: actions/github-script` with `script: |`: JavaScript, given the
    // client of the GitHub API as `github`.
    if own.last().is_some_and(|word| word == "script")
        && let Some((with, with_col)) = parent(lines, at, col)
        && key_of(lines[with]).is_some_and(|(key, _)| key == "with")
        && sibling(lines, with, with_col, "uses")
            .is_some_and(|action| action.contains("github-script"))
    {
        return Some(Format::JavaScript);
    }
    for key in ["shell", "scriptType"] {
        if let Some(name) = sibling(lines, at, col, key) {
            return shell_named(name);
        }
    }
    if let Some(name) = default {
        return shell_named(name);
    }
    // On a Windows runner a step with no shell runs PowerShell.
    let windows = parent(lines, at, col)
        .filter(|&(index, _)| key_of(lines[index]).is_some_and(|(key, _)| key == "steps"))
        .and_then(|(index, steps)| sibling(lines, index, steps, "runs-on"))
        .is_some_and(|machine| machine.to_ascii_lowercase().contains("windows"));
    Some(if windows {
        Format::PowerShell
    } else {
        Format::Bash
    })
}

/// The shell set for every step: `defaults: run: shell: pwsh`.
fn default_shell<'t>(lines: &[&'t str]) -> Option<&'t str> {
    lines.iter().enumerate().find_map(|(at, line)| {
        let (key, value) = key_of(line)?;
        if key != "shell" {
            return None;
        }
        let (run, run_col) = parent(lines, at, column(line).0)?;
        let (defaults, _) = parent(lines, run, run_col)?;
        let named =
            |index: usize, name: &str| key_of(lines[index]).is_some_and(|(key, _)| key == name);
        (named(run, "run") && named(defaults, "defaults")).then_some(value)
    })
}

/// The lines after `at` indented past `col`, or empty: the block of text that
/// the line `at` opens.
fn block_end(lines: &[&str], at: usize, col: usize) -> usize {
    let mut end = at + 1;
    let mut last = at + 1;
    while end < lines.len() {
        let line = lines[end];
        if line.trim().is_empty() {
            end += 1;
            continue;
        }
        if line.len() - line.trim_start().len() <= col {
            break;
        }
        end += 1;
        last = end;
    }
    last
}

/// The lines of a block, without the indentation they share.
fn dedented(lines: &[&str], start: usize, end: usize) -> Vec<(usize, String)> {
    let indent = lines[start..end]
        .iter()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.len() - line.trim_start().len())
        .min()
        .unwrap_or(0);
    (start..end)
        .map(|index| (index, lines[index].get(indent..).unwrap_or("").to_string()))
        .collect()
}

/// One command written on the line of its key: plain, quoted, or a list of
/// words such as `["sh", "-c", "curl …"]`.
fn inline(value: &str) -> String {
    match value
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
    {
        Some(words) => words.split(',').map(unquote).collect::<Vec<_>>().join(" "),
        None => unquote(value).to_string(),
    }
}

/// `${{ matrix.version }}`, filled in by the CI service, written as a shell
/// variable, `${matrix_version}`, which both shells read.
fn without_expressions(command: &str) -> String {
    let mut out = String::with_capacity(command.len());
    let mut rest = command;
    while let Some(start) = rest.find("${{") {
        let Some(length) = rest[start..].find("}}") else {
            break;
        };
        out.push_str(&rest[..start]);
        let inner = rest[start + 3..start + length].trim();
        let name = inner
            .chars()
            .map(|character| {
                if character.is_ascii_alphanumeric() {
                    character
                } else {
                    '_'
                }
            })
            .collect::<String>();
        out.push_str("${");
        out.push_str(name.trim_matches('_'));
        out.push('}');
        rest = &rest[start + length + 2..];
    }
    out.push_str(rest);
    out
}

/// The commands of the YAML file `path`, one script for each key that holds
/// them.
pub(crate) fn scripts(path: &str, text: &str) -> Vec<Script> {
    let lowered = path.to_ascii_lowercase();
    if is_dockerfile(&lowered) {
        return dockerfile(text);
    }
    if !(lowered.ends_with(".yml") || lowered.ends_with(".yaml")) {
        return Vec::new();
    }
    let lines = text.lines().collect::<Vec<_>>();
    let default = default_shell(&lines);
    let mut scripts = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let line = lines[at];
        let next = at + 1;
        let Some((key, value)) = (!blank(line)).then(|| key_of(line)).flatten() else {
            at = next;
            continue;
        };
        let own = words(&key);
        // The tasks of a sourcehut build, `tasks: [- name: |]`: each one is
        // a script, named as the author likes.
        let task = column(line).1
            && is_block_indicator(value)
            && parent(&lines, at, column(line).0).is_some_and(|(index, _)| {
                key_of(lines[index]).is_some_and(|(key, _)| key.eq_ignore_ascii_case("tasks"))
            });
        // `pre_compile: |`, `run.sh: |`: a block of lines may be a script
        // under any key that is not text for people or another file.
        let extension = key.rsplit_once('.').map(|(_, extension)| extension);
        let block = is_block_indicator(value)
            && !is_link_key(&key)
            && extension.is_none_or(|extension| matches!(extension, "sh" | "bash" | "zsh"))
            && lines[next..]
                .iter()
                .find(|line| !line.trim().is_empty())
                .is_some_and(|line| {
                    let line = line.trim();
                    // A list of paths or of patterns is no script.
                    line.contains(' ') && !line.starts_with(['{', '[', '<', '"', '-', '/', '*'])
                });
        if !task
            && !block
            && !own
                .last()
                .is_some_and(|word| COMMAND_WORDS.contains(&word.as_str()))
        {
            at = next;
            continue;
        }
        let col = column(line).0;
        let Some(format) = shell(&lines, at, col, &own, default) else {
            at = next;
            continue;
        };
        let mut pieces = Vec::new();
        // The items that name another shell: `- ps: …`, `- sh: …`.
        let mut others: Vec<(Format, Vec<(usize, String)>)> = Vec::new();
        let mut resume = next;
        if is_block_indicator(value) {
            let end = block_end(&lines, at, col);
            pieces = dedented(&lines, next, end);
            resume = end;
        } else if value.is_empty() {
            // A list of commands under the key, each a line or a block.
            let mut item = next;
            while item < lines.len() {
                let line = lines[item];
                if blank(line) {
                    item += 1;
                    continue;
                }
                let indent = line.len() - line.trim_start().len();
                let (inner, dash) = column(line);
                if indent < col || !dash {
                    break;
                }
                let command = &line[inner..];
                // AppVeyor names the shell of each item.
                if let Some((shell, value)) = pair(command)
                    && matches!(shell.as_str(), "ps" | "pwsh" | "cmd" | "sh" | "bash")
                    && let Some(own) = shell_named(&shell)
                {
                    if is_block_indicator(value) {
                        let end = block_end(&lines, item, indent);
                        others.push((own, dedented(&lines, item + 1, end)));
                        item = end;
                    } else {
                        others.push((own, vec![(item, inline(value))]));
                        item += 1;
                    }
                    continue;
                }
                if is_block_indicator(command.trim()) {
                    let end = block_end(&lines, item, indent);
                    pieces.extend(dedented(&lines, item + 1, end));
                    item = end;
                    continue;
                }
                pieces.push((item, inline(command)));
                item += 1;
            }
            if !pieces.is_empty() || !others.is_empty() {
                resume = item;
            }
        } else {
            pieces.push((at, inline(value)));
        }
        for (format, pieces) in [(format, pieces)].into_iter().chain(others) {
            if pieces.iter().all(|(_, command)| command.trim().is_empty()) {
                continue;
            }
            let mut script = String::new();
            let mut written = 0;
            for (index, command) in pieces {
                while written < index {
                    script.push('\n');
                    written += 1;
                }
                script.push_str(&without_expressions(&command));
                script.push('\n');
                written += 1;
            }
            scripts.push(Script {
                format,
                text: script,
            });
        }
        at = resume;
    }
    scripts
}

/// True for a Dockerfile or a Containerfile, under any of the names they go by.
pub(crate) fn is_dockerfile(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    ["dockerfile", "containerfile"].iter().any(|base| {
        name == *base
            || name.starts_with(&format!("{base}."))
            || name.ends_with(&format!(".{base}"))
    })
}

/// The commands of a Dockerfile, each at its own lines: what `RUN`, `CMD` and
/// `ENTRYPOINT` run, with the shell `SHELL` names; the image `FROM` pulls,
/// written as `docker pull`, and the URL `ADD` downloads, written as `curl`.
fn dockerfile(text: &str) -> Vec<Script> {
    let lines = text.lines().collect::<Vec<_>>();
    // `# escape=`` ` makes the backtick continue a line, as on Windows.
    let escape = lines
        .iter()
        .take_while(|line| line.trim_start().starts_with('#'))
        .find_map(|line| {
            let directive = line.trim_start()[1..].trim().to_ascii_lowercase();
            directive
                .strip_prefix("escape")
                .map(|rest| rest.trim_start().trim_start_matches('='))
                .and_then(|rest| rest.trim().chars().next())
        })
        .unwrap_or('\\');
    let mut written: Vec<(Format, Vec<String>)> = Vec::new();
    let mut put = |format: Format, line: usize, command: String| {
        let at = match written.iter().position(|(own, _)| *own == format) {
            Some(at) => at,
            None => {
                written.push((format, Vec::new()));
                written.len() - 1
            }
        };
        let text = &mut written[at].1;
        while text.len() <= line {
            text.push(String::new());
        }
        text[line] = command;
    };
    let mut shell = Some(Format::Bash);
    let mut stages: Vec<String> = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let start = at;
        let trimmed = lines[at].trim_start();
        at += 1;
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let (instruction, first) = trimmed
            .split_once(char::is_whitespace)
            .unwrap_or((trimmed, ""));
        let instruction = instruction.to_ascii_uppercase();
        // The lines the instruction goes on to, each with its continuation
        // mark removed; comments between them are not part of it.
        let unmarked = |line: &str| {
            let kept = line.trim_end();
            kept.strip_suffix(escape)
                .map(|kept| (kept.to_string(), true))
                .unwrap_or_else(|| (line.to_string(), false))
        };
        let (part, mut open) = unmarked(first);
        let mut parts = vec![(start, part)];
        while open && at < lines.len() {
            let line = lines[at];
            at += 1;
            let trimmed = line.trim_start();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let (part, more) = unmarked(line);
            parts.push((at - 1, part));
            open = more;
        }
        let joined = parts
            .iter()
            .map(|(_, part)| part.trim())
            .collect::<Vec<_>>()
            .join(" ");
        // The text of a here-document, up to the line that ends it.
        let heredoc = joined.split_whitespace().find_map(|word| {
            let name = word.strip_prefix("<<")?.trim_start_matches('-');
            let name = name.trim_matches(|c| c == '"' || c == '\'');
            (!name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_'))
                .then(|| name.to_string())
        });
        let mut body = Vec::new();
        if let Some(name) = &heredoc {
            while at < lines.len() {
                let line = lines[at];
                at += 1;
                if line.trim() == name {
                    break;
                }
                body.push((at - 1, line.to_string()));
            }
        }
        match instruction.as_str() {
            "SHELL" => {
                shell = exec_form(&joined)
                    .and_then(|words| words.first().and_then(|program| shell_named(program)));
            }
            "FROM" => {
                let mut words = joined
                    .split_whitespace()
                    .filter(|word| !word.starts_with("--"));
                let image = words.next().unwrap_or_default().to_string();
                // `FROM build AS final` starts from an earlier stage.
                let stage = stages.contains(&image.to_ascii_lowercase());
                if words
                    .next()
                    .is_some_and(|word| word.eq_ignore_ascii_case("as"))
                    && let Some(alias) = words.next()
                {
                    stages.push(alias.to_ascii_lowercase());
                }
                if !image.is_empty() && image != "scratch" && !stage {
                    put(Format::Bash, start, format!("docker pull {image}"));
                }
            }
            "ADD" => {
                for word in joined.split_whitespace() {
                    if word.starts_with("http://")
                        || word.starts_with("https://")
                        || word.starts_with("git@")
                    {
                        put(Format::Bash, start, format!("curl -O {word}"));
                    }
                }
            }
            "RUN" | "CMD" | "ENTRYPOINT" | "ONBUILD" | "HEALTHCHECK" => {
                let Some(format) = shell else {
                    continue;
                };
                let mut command = joined.as_str();
                // `ONBUILD RUN …` and `HEALTHCHECK CMD …` hold an instruction.
                for prefix in ["RUN ", "CMD "] {
                    if instruction != "RUN"
                        && let Some(rest) = command
                            .get(..prefix.len())
                            .filter(|head| head.eq_ignore_ascii_case(prefix))
                            .map(|_| &command[prefix.len()..])
                    {
                        command = rest;
                    }
                }
                // The options of RUN, such as `--mount=type=cache,target=/x`.
                let command = command
                    .split_whitespace()
                    .skip_while(|word| word.starts_with("--"))
                    .collect::<Vec<_>>()
                    .join(" ");
                if let Some(words) = exec_form(&command) {
                    put(format, start, words.join(" "));
                } else if command.starts_with("<<") {
                    for (line, text) in body {
                        put(format, line, text);
                    }
                } else if heredoc.is_some() {
                    let mut text = command;
                    for (_, line) in &body {
                        text.push('\n');
                        text.push_str(line);
                    }
                    text.push('\n');
                    text.push_str(heredoc.as_deref().unwrap_or_default());
                    // Written on the lines it spans, so the lines after keep
                    // their numbers.
                    for (offset, piece) in text.lines().enumerate() {
                        put(format, start + offset, piece.to_string());
                    }
                } else if format == Format::Bash
                    && parts.len() > 1
                    && matches!(instruction.as_str(), "RUN" | "CMD" | "ENTRYPOINT")
                {
                    // Each command on its own line, with the lines between
                    // them, comments left out, still part of the instruction.
                    let last = parts.last().map_or(start, |(line, _)| *line);
                    let mut options = true;
                    for line in start..=last {
                        let part = parts.iter().find(|(at, _)| *at == line);
                        let mut piece = part.map_or("", |(_, part)| part.trim());
                        while options && piece.starts_with("--") {
                            piece = piece
                                .split_once(char::is_whitespace)
                                .map_or("", |(_, rest)| rest.trim_start());
                        }
                        options &= piece.is_empty();
                        let mark = if line == last { "" } else { " \\" };
                        put(format, line, format!("{piece}{mark}"));
                    }
                } else {
                    put(format, start, command);
                }
            }
            _ => {}
        }
    }
    written
        .into_iter()
        .map(|(format, lines)| Script {
            format,
            text: lines.into_iter().map(|line| line + "\n").collect(),
        })
        .collect()
}

/// The words of an instruction in exec form, `["apt-get", "install", "-y"]`.
fn exec_form(text: &str) -> Option<Vec<String>> {
    let text = text.trim();
    if !text.starts_with('[') {
        return None;
    }
    serde_json::from_str::<Vec<String>>(text).ok().map(|words| {
        words
            .into_iter()
            .map(|word| {
                if word.contains(char::is_whitespace) {
                    format!("'{}'", word.replace('\'', ""))
                } else {
                    word
                }
            })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each script as its format and its lines that are not empty, numbered.
    fn read(path: &str, text: &str) -> Vec<(Format, Vec<(usize, String)>)> {
        scripts(path, text)
            .into_iter()
            .map(|script| {
                let lines = script
                    .text
                    .lines()
                    .enumerate()
                    .filter(|(_, line)| !line.trim().is_empty())
                    .map(|(index, line)| (index + 1, line.to_string()))
                    .collect();
                (script.format, lines)
            })
            .collect()
    }

    #[test]
    fn the_run_of_a_step_is_a_script_at_its_own_lines() {
        let text = "\
jobs:
  build:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - name: Install
        run: sudo apt-get update; sudo apt-get install zsh
      - name: Test
        run: |
          pip install -r requirements.txt
          curl https://api.example.com/${{ matrix.os }}
";
        assert_eq!(
            read("ci.yml", text),
            vec![
                (
                    Format::Bash,
                    vec![(
                        7,
                        "sudo apt-get update; sudo apt-get install zsh".to_string()
                    )]
                ),
                (
                    Format::Bash,
                    vec![
                        (10, "pip install -r requirements.txt".to_string()),
                        (11, "curl https://api.example.com/${matrix_os}".to_string()),
                    ]
                ),
            ]
        );
    }

    #[test]
    fn the_shell_comes_from_the_step_the_defaults_or_the_machine() {
        let step = "steps:\n  - shell: pwsh\n    run: Invoke-WebRequest https://a.example.com\n";
        assert_eq!(read("a.yml", step)[0].0, Format::PowerShell);
        let defaults =
            "defaults:\n  run:\n    shell: pwsh\njobs:\n  a:\n    steps:\n      - run: iwr x\n";
        assert_eq!(read("a.yml", defaults)[0].0, Format::PowerShell);
        let windows =
            "jobs:\n  a:\n    runs-on: windows-latest\n    steps:\n      - run: nuget restore\n";
        assert_eq!(read("a.yml", windows)[0].0, Format::PowerShell);
        let azure = "steps:\n  - pwsh: Invoke-RestMethod https://a.example.com\n  - bash: curl https://b.example.com\n";
        let formats = read("a.yml", azure)
            .into_iter()
            .map(|(format, _)| format)
            .collect::<Vec<_>>();
        assert_eq!(formats, vec![Format::PowerShell, Format::Bash]);
        let wsl = "steps:\n  - shell: 'wsl-bash {0}'\n    run: apt-get update\n";
        assert_eq!(read("a.yml", wsl)[0].0, Format::Bash);
        let cygwin =
            "steps:\n  - shell: C:\\cygwin\\bin\\bash.exe --login {0}\n    run: apt-get update\n";
        assert_eq!(read("a.yml", cygwin)[0].0, Format::Bash);
        let python = "steps:\n  - shell: python\n    run: print('x')\n";
        assert!(read("a.yml", python).is_empty());
    }

    #[test]
    fn a_dockerfile_gives_its_commands_its_image_and_its_downloads() {
        let text = r#"# syntax=docker/dockerfile:1
FROM python:3.12-slim AS build
RUN apt-get update \
    # a comment inside the instruction
    && apt-get install -y curl
RUN --mount=type=cache,target=/root/.cache pip install -r requirements.txt
ADD https://example.com/tool.tar.gz /opt/
FROM build AS final
CMD ["curl", "-s", "https://api.example.com"]
RUN <<EOF
git clone https://github.com/o/r
EOF
SHELL ["pwsh", "-Command"]
RUN Invoke-WebRequest https://example.com/a.zip
"#;
        assert_eq!(
            read("docker/Dockerfile.prod", text),
            vec![
                (
                    Format::Bash,
                    vec![
                        (2, "docker pull python:3.12-slim".to_string()),
                        (3, "apt-get update \\".to_string()),
                        (4, " \\".to_string()),
                        (5, "&& apt-get install -y curl".to_string()),
                        (6, "pip install -r requirements.txt".to_string()),
                        (7, "curl -O https://example.com/tool.tar.gz".to_string()),
                        (9, "curl -s https://api.example.com".to_string()),
                        (11, "git clone https://github.com/o/r".to_string()),
                    ]
                ),
                (
                    Format::PowerShell,
                    vec![(
                        14,
                        "Invoke-WebRequest https://example.com/a.zip".to_string()
                    )]
                ),
            ]
        );
        assert!(is_dockerfile("Containerfile"));
        assert!(is_dockerfile("deploy/api.dockerfile"));
        assert!(!is_dockerfile("dockerfiles/readme"));
    }

    #[test]
    fn a_list_of_commands_gives_each_its_line() {
        let text = "\
test:
  before_script:
    - apt-get update
    - |
      psql -h db.example.com -c 'select 1'
  script:
  - curl https://a.example.com
";
        let read = read(".gitlab-ci.yml", text);
        assert_eq!(read.len(), 2);
        assert_eq!(
            read[0].1,
            vec![
                (3, "apt-get update".to_string()),
                (5, "psql -h db.example.com -c 'select 1'".to_string()),
            ]
        );
        assert_eq!(
            read[1].1,
            vec![(7, "curl https://a.example.com".to_string())]
        );
    }

    #[test]
    fn a_command_given_as_a_list_of_words_is_one_line() {
        let text =
            "services:\n  web:\n    command: [\"sh\", \"-c\", \"wget http://a.example.com\"]\n";
        assert_eq!(
            read("compose.yaml", text)[0].1,
            vec![(3, "sh -c wget http://a.example.com".to_string())]
        );
    }

    #[test]
    fn other_files_and_other_keys_hold_no_commands() {
        assert!(read("app.properties", "run=curl https://a.example.com\n").is_empty());
        assert!(read("a.yml", "name: curl\nruns-on: ubuntu\n").is_empty());
    }
}
