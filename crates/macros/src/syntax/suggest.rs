//! Compile-time "did you mean ...?" suggestion helper for `#[bok(...)]`
//! options.

const MAX_LEN: usize = 48;

/// Returns the closest candidate name when `input` looks like a short typo.
pub(crate) fn closest<'a, S: AsRef<str>>(input: &str, candidates: &'a [S]) -> Option<&'a str> {
    if input.is_empty() {
        return None;
    }
    let mut best: Option<(&'a str, u8)> = None;
    for candidate_entry in candidates {
        let candidate = candidate_entry.as_ref();
        let Some(distance) = bounded_osa(input, candidate) else {
            continue;
        };
        let max_len = input.chars().count().max(candidate.chars().count());
        let threshold = if max_len <= 4 { 1_u8 } else { 2_u8 };
        if distance <= threshold && best.is_none_or(|(_, prev)| distance < prev) {
            best = Some((candidate, distance));
        }
    }
    best.map(|(candidate, _)| candidate)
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

    for (col, slot) in prev.iter_mut().enumerate().take(len_b.saturating_add(1)) {
        *slot = u8::try_from(col).unwrap_or(u8::MAX);
    }

    for row in 1..=len_a {
        if let Some(slot) = curr.first_mut() {
            *slot = u8::try_from(row).unwrap_or(u8::MAX);
        }
        let a_cur = a.get(row.saturating_sub(1)).copied().unwrap_or('\0');
        let a_prev = row
            .checked_sub(2)
            .and_then(|idx| a.get(idx).copied())
            .unwrap_or('\0');

        for col in 1..=len_b {
            let b_cur = b.get(col.saturating_sub(1)).copied().unwrap_or('\0');
            let b_prev = col
                .checked_sub(2)
                .and_then(|idx| b.get(idx).copied())
                .unwrap_or('\0');

            let sub_cost = u8::from(a_cur != b_cur);
            let deletion = prev.get(col).copied().unwrap_or(u8::MAX).saturating_add(1);
            let insertion = curr
                .get(col.saturating_sub(1))
                .copied()
                .unwrap_or(u8::MAX)
                .saturating_add(1);
            let substitution = prev
                .get(col.saturating_sub(1))
                .copied()
                .unwrap_or(u8::MAX)
                .saturating_add(sub_cost);
            let mut cost = deletion.min(insertion).min(substitution);

            if row > 1 && col > 1 && a_cur == b_prev && a_prev == b_cur {
                let transpose = prev_prev
                    .get(col.saturating_sub(2))
                    .copied()
                    .unwrap_or(u8::MAX)
                    .saturating_add(1);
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
        count = count.saturating_add(1);
    }
    Some(count)
}
