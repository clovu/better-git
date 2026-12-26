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
    RightFirst,
    Neither,
}

pub fn has_markers(text: &str) -> bool {
    text.lines().any(|l| {
        l.starts_with("|||||||")
            || l.starts_with("<<<<<<<")
            || l.starts_with(">>>>>>>")
            || l == "======="
    })
}

/// Offsets always refer to the current editable result, never stale stage blobs.
pub fn starts(text: &str) -> impl Iterator<Item = usize> + '_ {
    text.match_indices("<<<<<<< ")
        .filter_map(|(i, _)| (i == 0 || text.as_bytes()[i - 1] == b'\n').then_some(i))
}

pub fn accept(text: &str, choice: Choice) -> Option<String> {
    accept_at(text, 0, choice)
}

/// Replace only the requested block. Do not guess when the user has edited
/// part of a marker or when the selected block contains nested markers.
pub fn accept_at(text: &str, index: usize, choice: Choice) -> Option<String> {
    let start = starts(text).nth(index)?;
    let mut lines = text[start..].split_inclusive('\n');
    let mut pos = start + lines.next()?.len();
    let left_start = pos;
    let mut ancestor = None;
    let left = loop {
        let line = lines.next()?;
        if line.trim_end_matches(['\r', '\n']) == "=======" {
            let end = ancestor.unwrap_or(pos);
            pos += line.len();
            break &text[left_start..end];
        }
        if line.starts_with("||||||| ") {
            if ancestor.replace(pos).is_some() {
                return None;
            }
        } else if has_markers(line) {
            return None;
        }
        pos += line.len();
    };
    let right_start = pos;
    let right = loop {
        let line = lines.next()?;
        if line.starts_with(">>>>>>> ") {
            let end = pos;
            pos += line.len();
            break &text[right_start..end];
        }
        if has_markers(line) {
            return None;
        }
        pos += line.len();
    };
    let sides = match choice {
        Choice::Left => [left, ""],
        Choice::Right => [right, ""],
        Choice::Both => [left, right],
        Choice::RightFirst => [right, left],
        Choice::Neither => ["", ""],
    };
    Some([&text[..start], sides[0], sides[1], &text[pos..]].concat())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn out_of_order_and_unicode() {
        let block = "<<<<<<< HEAD\n左\n=======\n右\n>>>>>>> other\n";
        let text = format!("开头\n{block}手写\n{block}end");
        let second = accept_at(&text, 1, Choice::RightFirst).unwrap();
        assert_eq!(
            accept_at(&second, 0, Choice::Neither).unwrap(),
            "开头\n手写\n右\n左\nend"
        );
        assert!(accept_at(&second, 1, Choice::Both).is_none());
    }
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
