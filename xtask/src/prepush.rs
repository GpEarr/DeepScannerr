//! What `git push` hands to the `pre-push` hook on its standard input, one
//! line per reference: `<local ref> <local sha> <remote ref> <remote sha>`
//! (docs/spec-verification.md, S2.3, S2.4).

use crate::tools::Level;

/// One reference pushed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Update {
    pub local_sha: String,
    pub remote_ref: String,
    pub remote_sha: String,
}

/// The commits to verify: each distinct one, at the highest level any of
/// its destinations asks, with what the remote already has of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub sha: String,
    pub level: Level,
    /// The commit the destination had before the push, when the remote
    /// had one: the commits the push adds are those after it.
    pub base: Option<String>,
}

fn zero(sha: &str) -> bool {
    !sha.is_empty() && sha.bytes().all(|byte| byte == b'0')
}

/// The references of `input`; a line that is not four words is left out.
pub fn parse(input: &str) -> Vec<Update> {
    input
        .lines()
        .filter_map(|line| {
            let words = line.split_whitespace().collect::<Vec<_>>();
            let [_, local_sha, remote_ref, remote_sha] = words[..] else {
                return None;
            };
            Some(Update {
                local_sha: local_sha.to_string(),
                remote_ref: remote_ref.to_string(),
                remote_sha: remote_sha.to_string(),
            })
        })
        .collect()
}

/// The level a push to `remote_ref` needs: full for `main` and for tags.
pub fn level(remote_ref: &str) -> Level {
    if remote_ref == "refs/heads/main" || remote_ref.starts_with("refs/tags/") {
        Level::Full
    } else {
        Level::Quick
    }
}

/// The commits to verify for `updates`. A deletion (a local sha of zeros)
/// is left out. `commit` turns what is pushed into the commit it is, as an
/// annotated tag is not one; what it cannot turn is left out.
pub fn targets(updates: &[Update], commit: impl Fn(&str) -> Option<String>) -> Vec<Target> {
    let mut targets: Vec<Target> = Vec::new();
    for update in updates {
        if zero(&update.local_sha) {
            continue;
        }
        let Some(sha) = commit(&update.local_sha) else {
            continue;
        };
        let level = level(&update.remote_ref);
        let base = (!zero(&update.remote_sha) && !update.remote_sha.is_empty())
            .then(|| update.remote_sha.clone());
        match targets.iter_mut().find(|target| target.sha == sha) {
            Some(target) => {
                target.level = target.level.max(level);
                if target.base.is_none() {
                    target.base = base;
                }
            }
            None => targets.push(Target { sha, level, base }),
        }
    }
    targets
}

#[cfg(test)]
mod tests {
    use super::{Target, level, parse, targets};
    use crate::tools::Level;

    const ZERO: &str = "0000000000000000000000000000000000000000";

    #[test]
    fn main_and_tags_get_the_full_level() {
        assert_eq!(level("refs/heads/main"), Level::Full);
        assert_eq!(level("refs/tags/v1.0.0"), Level::Full);
        assert_eq!(level("refs/heads/develop"), Level::Quick);
        assert_eq!(level("refs/heads/main-old"), Level::Quick);
    }

    #[test]
    fn distinct_commits_are_verified_once_and_deletions_are_left_out() {
        let input = format!(
            "refs/heads/develop aaa refs/heads/develop bbb\n\
             refs/heads/develop aaa refs/heads/main ccc\n\
             (delete) {ZERO} refs/heads/old ddd\n\
             refs/tags/v1 tagobject refs/tags/v1 {ZERO}\n\
             refs/heads/new eee refs/heads/new {ZERO}\n\
             not a line\n"
        );
        let updates = parse(&input);
        assert_eq!(updates.len(), 5);
        let found = targets(&updates, |sha| match sha {
            "tagobject" => Some("aaa".to_string()),
            other => Some(other.to_string()),
        });
        assert_eq!(
            found,
            [
                Target {
                    sha: "aaa".to_string(),
                    level: Level::Full,
                    base: Some("bbb".to_string()),
                },
                Target {
                    sha: "eee".to_string(),
                    level: Level::Quick,
                    base: None,
                },
            ]
        );
    }
}
