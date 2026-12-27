//! Compile-time "did you mean ...?" suggestions for `#[bok(...)]` options and
//! `[package.metadata.bok]` keys.

const MAX_LEN: usize = 48;
const MAX_COST: u8 = 49;

/// Returns the closest candidate name when `input` looks like a short typo.
pub(crate) fn closest<'a, S: AsRef<str>>(input: &str, candidates: &'a [S]) -> Option<&'a str> {
    if input.is_empty() {
        return None;
    }
    let input_len = input.chars().count();
    candidates
        .iter()
        .map(AsRef::as_ref)
        .filter_map(|candidate| {
            let distance = bounded_osa(input, candidate)?;
            let cand_len = candidate.chars().count();
            let max_len = input_len.max(cand_len);
            let threshold = if max_len <= 4 { 1_u8 } else { 2_u8 };
            (distance <= threshold).then_some((candidate, distance, input_len.abs_diff(cand_len)))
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

fn bounded_osa(left: &str, right: &str) -> Option<u8> {
    let mut a = ['\0'; MAX_LEN];
    let mut b = ['\0'; MAX_LEN];
    let len_a = fill_lower(left, &mut a)?;
    let len_b = fill_lower(right, &mut b)?;

    let mut prev_prev = [0_u8; MAX_LEN + 1];
    let mut prev = [0_u8; MAX_LEN + 1];
    let mut curr = [0_u8; MAX_LEN + 1];

    for (col, slot) in prev.iter_mut().enumerate().take(len_b + 1) {
        *slot = u8::try_from(col).unwrap_or(MAX_COST);
    }

    let a_slice = a.get(..len_a)?;
    let b_slice = b.get(..len_b)?;
    for (row_idx, &a_cur) in a_slice.iter().enumerate() {
        let row = row_idx + 1;
        let a_prev = row_idx
            .checked_sub(1)
            .and_then(|idx| a_slice.get(idx))
            .copied();
        if let Some(slot) = curr.first_mut() {
            *slot = u8::try_from(row).unwrap_or(MAX_COST);
        }
        for (col_idx, &b_cur) in b_slice.iter().enumerate() {
            let col = col_idx + 1;
            let b_prev = col_idx
                .checked_sub(1)
                .and_then(|idx| b_slice.get(idx))
                .copied();
            let sub_cost = u8::from(a_cur != b_cur);
            let deletion = prev.get(col).copied().unwrap_or(MAX_COST) + 1;
            let insertion = curr.get(col_idx).copied().unwrap_or(MAX_COST) + 1;
            let substitution = prev.get(col_idx).copied().unwrap_or(MAX_COST) + sub_cost;
            let mut cost = deletion.min(insertion).min(substitution);
            if a_prev == Some(b_cur)
                && b_prev == Some(a_cur)
                && let Some(prev_col) = col_idx.checked_sub(1)
            {
                let transpose = prev_prev.get(prev_col).copied().unwrap_or(MAX_COST) + 1;
                cost = cost.min(transpose);
            }
            if let Some(slot) = curr.get_mut(col) {
                *slot = cost;
            }
        }
        prev_prev = prev;
        prev = curr;
    }

    prev.get(len_b).copied()
}

fn fill_lower(text: &str, out: &mut [char; MAX_LEN]) -> Option<usize> {
    let mut count = 0_usize;
    for ch in text.chars() {
        let slot = out.get_mut(count)?;
        *slot = ch.to_ascii_lowercase();
        count += 1;
    }
    Some(count)
}
