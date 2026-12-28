//! Compile-time "did you mean ...?" suggestions for `#[bok(...)]` options and
//! `[package.metadata.bok]` keys.

use core::mem;

/// Returns the closest candidate name when `input` looks like a short typo.
pub(crate) fn closest<'a, S: AsRef<str>>(input: &str, candidates: &'a [S]) -> Option<&'a str> {
    if input.is_empty() {
        return None;
    }
    let input_chars: Vec<char> = input.chars().map(|ch| ch.to_ascii_lowercase()).collect();
    candidates
        .iter()
        .map(AsRef::as_ref)
        .filter_map(|candidate| {
            let cand_chars: Vec<char> = candidate
                .chars()
                .map(|ch| ch.to_ascii_lowercase())
                .collect();
            let max_len = input_chars.len().max(cand_chars.len());
            let threshold = if max_len <= 4 { 1 } else { 2 };
            let len_diff = input_chars.len().abs_diff(cand_chars.len());
            if len_diff > threshold {
                return None;
            }
            let distance = osa_distance(&input_chars, &cand_chars);
            (distance <= threshold).then_some((candidate, distance, len_diff))
        })
        .min_by_key(|&(_, distance, len_diff)| (distance, len_diff))
        .map(|(candidate, _, _)| candidate)
}

/// Formats a did-you-mean suffix when a close match exists.
pub(crate) fn suffix<S: AsRef<str>>(input: &str, candidates: &[S]) -> String {
    closest(input, candidates).map_or_else(String::new, |candidate| {
        format!("; did you mean `{candidate}`?")
    })
}

fn osa_distance(left: &[char], right: &[char]) -> usize {
    let cols = right.len() + 1;
    let mut prev_prev = vec![0_usize; cols];
    let mut prev: Vec<usize> = (0..cols).collect();
    let mut curr = vec![0_usize; cols];

    for (row_idx, &left_cur) in left.iter().enumerate() {
        if let Some(first) = curr.first_mut() {
            *first = row_idx + 1;
        }
        for (col_idx, &right_cur) in right.iter().enumerate() {
            let col = col_idx + 1;
            let deletion = prev.get(col).copied().unwrap_or(usize::MAX - 1) + 1;
            let insertion = curr.get(col_idx).copied().unwrap_or(usize::MAX - 1) + 1;
            let substitution = prev.get(col_idx).copied().unwrap_or(usize::MAX - 1)
                + usize::from(left_cur != right_cur);
            let mut cost = deletion.min(insertion).min(substitution);
            if let Some(prev_row) = row_idx.checked_sub(1)
                && let Some(prev_col) = col_idx.checked_sub(1)
                && left.get(prev_row) == Some(&right_cur)
                && right.get(prev_col) == Some(&left_cur)
            {
                let transpose = prev_prev.get(prev_col).copied().unwrap_or(usize::MAX - 1) + 1;
                cost = cost.min(transpose);
            }
            if let Some(slot) = curr.get_mut(col) {
                *slot = cost;
            }
        }
        mem::swap(&mut prev_prev, &mut prev);
        mem::swap(&mut prev, &mut curr);
    }

    prev.last().copied().unwrap_or(usize::MAX)
}
