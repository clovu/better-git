//! A snapshot of both index stages and the exact editable worktree text.
use crate::model::WorktreeStamp;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictFile {
    pub stamp: WorktreeStamp,
    pub left: String,
    pub right: String,
    pub base: Option<String>,
    pub text: String,
    pub labels: [String; 2],
    pub rebasing: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum Choice {
    Left,
    Right,
    Both,
}

pub fn has_markers(text: &str) -> bool {
    text.lines()
        .any(|l| l.starts_with("<<<<<<<") || l.starts_with(">>>>>>>") || l == "=======")
}

/// Replace one block, retaining diff3 context outside the chosen range and
/// preserving terminators (including CRLF) in the selected side.
pub fn accept(text: &str, choice: Choice) -> Option<String> {
    let mut lines = text.split_inclusive('\n');
    let mut out = String::new();
    loop {
        let line = lines.next()?;
        if line.starts_with("<<<<<<< ") {
            break;
        }
        out.push_str(line);
    }
    let mut base = false;
    loop {
        let line = lines.next()?;
        if line.trim_end_matches(['\r', '\n']) == "=======" {
            break;
        }
        if line.starts_with("||||||| ") {
            base = true;
        }
        if has_markers(line) {
            return None;
        }
        if !base && !matches!(choice, Choice::Right) {
            out.push_str(line);
        }
    }
    loop {
        let line = lines.next()?;
        if line.starts_with(">>>>>>> ") {
            break;
        }
        if has_markers(line) {
            return None;
        }
        if !matches!(choice, Choice::Left) {
            out.push_str(line);
        }
    }
    out.extend(lines);
    Some(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_each_block_without_erasing_other_edits() {
        let block = "<<<<<<< HEAD\r\na\r\n||||||| base\r\nold\r\n=======\r\nb\r\n>>>>>>> topic\r\n";
        let text = format!("before\n{block}edited\n{block}end");
        let next = accept(&text, Choice::Both).unwrap();
        assert_eq!(
            accept(&next, Choice::Right).unwrap(),
            "before\na\r\nb\r\nedited\nb\r\nend"
        );
        assert!(accept("<<<<<<< HEAD\na\n=======\n", Choice::Left).is_none());
    }
}
