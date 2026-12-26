//! Read the entire ref set, independent of the graph's current scope.
use app_core::{
    Error, Result,
    model::{CommitId, RepoHandle},
    op::history::SearchHit,
};
use std::process::Command;

fn invalid(message: &str) -> Error {
    Error::Config {
        message: message.into(),
    }
}

fn day(value: &str) -> Result<&str> {
    let valid = value.len() == 10
        && value.bytes().enumerate().all(|(i, b)| {
            if i == 4 || i == 7 {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        });
    if !valid {
        return Err(invalid("Use YYYY-MM-DD for dates."));
    }
    let year = value[..4].parse::<u32>().unwrap_or_default();
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let end = match &value[5..7] {
        "01" | "03" | "05" | "07" | "08" | "10" | "12" => 31,
        "04" | "06" | "09" | "11" => 30,
        "02" => {
            if leap {
                29
            } else {
                28
            }
        }
        _ => 0,
    };
    if !(1..=end).contains(&value[8..].parse::<u32>().unwrap_or_default()) {
        return Err(invalid("Invalid calendar date."));
    }
    Ok(value)
}

#[derive(Default)]
struct Filters<'a> {
    message: String,
    author: Option<&'a str>,
    sha: Option<&'a str>,
    path: Option<&'a str>,
    since: Option<&'a str>,
    until: Option<&'a str>,
}
impl<'a> Filters<'a> {
    fn parse(query: &'a str) -> Result<Self> {
        let mut f = Self::default();
        let mut rest = query.trim();
        while !rest.is_empty() {
            let mut quoted = false;
            let stop = rest
                .find(|c: char| {
                    if c == '"' {
                        quoted = !quoted;
                    }
                    !quoted && c.is_whitespace()
                })
                .unwrap_or(rest.len());
            if quoted {
                return Err(invalid("Close the double quote to search."));
            }
            let term = &rest[..stop];
            rest = rest[stop..].trim_start();
            let (key, val) = term.split_once(':').unwrap_or(("", term));
            let val = val.trim_matches('"');
            if val.is_empty() {
                return Err(invalid("Enter a filter value."));
            }
            match key {
                "author" => f.author = Some(val),
                "path" => f.path = Some(val),
                "since" => f.since = Some(day(val)?),
                "until" => f.until = Some(day(val)?),
                "sha" => f.sha = Some(val),
                _ => {
                    if !f.message.is_empty() {
                        f.message.push(' ')
                    }
                    f.message.push_str(term.trim_matches('"'));
                }
            }
        }
        if let (Some(a), Some(b)) = (f.since, f.until)
            && a > b
        {
            return Err(invalid("Start date is after end date."));
        }
        if f.sha.is_some_and(|v| {
            !(4..=64).contains(&v.len()) || !v.bytes().all(|b| b.is_ascii_hexdigit())
        }) {
            return Err(invalid("Use at least four hexadecimal digits for sha:."));
        }
        Ok(f)
    }
}

pub(super) fn search(repo: &RepoHandle, query: &str) -> Result<Vec<SearchHit>> {
    let mut f = Filters::parse(query)?;
    let mut git = Command::new("git");
    git.current_dir(&repo.workdir).args([
        "--literal-pathspecs",
        "log",
        "--no-color",
        "--no-show-signature",
        "--no-notes",
        "--no-patch",
        "-z",
        "--format=%H%x00%an%x00%cs%x00%s",
        "--max-count=60",
        "--fixed-strings",
        "--regexp-ignore-case",
    ]);
    let raw = query.trim();
    let maybe_id = (4..=64).contains(&raw.len()) && raw.bytes().all(|b| b.is_ascii_hexdigit());
    // A hex-looking ref name must not redirect a SHA search to another commit.
    let repository = crate::reader::open_repo(repo)?;
    let commit = if let Some(prefix) = f.sha.or(maybe_id.then_some(raw)) {
        match repository.find_commit_by_prefix(prefix) {
            Ok(commit) => {
                if maybe_id {
                    f.message.clear();
                }
                Some(commit.id())
            }
            Err(err) if err.code() == git2::ErrorCode::Ambiguous => {
                return Err(invalid("Ambiguous SHA. Type more digits."));
            }
            Err(_) if f.sha.is_some() => return Ok(Vec::new()),
            Err(_) => None,
        }
    } else {
        None
    };
    if let Some(v) = f.author {
        git.arg(format!("--author={v}"));
    }
    if let Some(v) = f.since {
        git.arg(format!("--since-as-filter={v} 00:00:00"));
    }
    if let Some(v) = f.until {
        git.arg(format!("--until={v} 23:59:59"));
    }
    if !f.message.is_empty() {
        git.arg(format!("--grep={}", f.message));
    }
    if let Some(id) = commit {
        git.arg("--no-walk").arg(id.to_string());
    } else {
        git.args(["--branches", "--remotes", "--tags"]);
        if repository.head().is_ok() {
            git.arg("HEAD");
        }
    }
    git.arg("--");
    if let Some(path) = f.path {
        git.arg(path);
    }
    let output = git.output().map_err(|e| invalid(&e.to_string()))?;
    if !output.status.success() {
        return Err(Error::Git {
            command: "git log".into(),
            exit_code: output.status.code(),
            stderr: String::from_utf8_lossy(&output.stderr).trim().into(),
        });
    }
    let data = String::from_utf8_lossy(&output.stdout);
    let fields: Vec<_> = data.split_terminator(char::from(0)).collect();
    fields
        .as_chunks::<4>()
        .0
        .iter()
        .map(|r| {
            Ok(SearchHit {
                id: CommitId::from_hex(r[0])?,
                author: r[1].into(),
                date: r[2].into(),
                subject: r[3].into(),
            })
        })
        .collect()
}
