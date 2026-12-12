//! fork(search-names): fuzzy matching for the command search (split from `hr_palette.rs`).

use crate::i18n::Lang;

/// A fuzzy match: higher scores are better; `marks` are char indices into the matched text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Match {
    pub score: i32,
    pub marks: Vec<usize>,
}

/// Best subsequence alignment of `query` in `text`, case-insensitive in `lang`. Rewards letters
/// at word starts (after a space, punctuation or a lower-to-upper case change), runs of
/// consecutive letters and a match at the very start; each skipped letter costs a little.
/// Spaces in the query are ignored. `None` when the letters don't all appear in order.
pub(crate) fn fuzzy(lang: Lang, query: &str, text: &str) -> Option<Match> {
    let q: Vec<char> = lang.lowercase(query).chars().filter(|c| !c.is_whitespace()).collect();
    if q.is_empty() {
        return Some(Match { score: 0, marks: Vec::new() });
    }
    // Lowercase per character, remembering which original character each lowered one came from,
    // so the marks point into `text` even where lowercasing changes the length.
    let src: Vec<char> = text.chars().collect();
    let mut t: Vec<char> = Vec::new();
    let mut orig: Vec<usize> = Vec::new();
    for (i, c) in src.iter().enumerate() {
        for lc in lang.lowercase(&c.to_string()).chars() {
            t.push(lc);
            orig.push(i);
        }
    }
    let (n, m) = (q.len(), t.len());
    if n > m || m > 400 {
        return None;
    }
    let word_start = |j: usize| -> bool {
        if j == 0 {
            return true;
        }
        let (Some(&prev), Some(&oi), Some(&pi)) = (t.get(j - 1), orig.get(j), orig.get(j - 1)) else { return false };
        if !prev.is_alphanumeric() {
            return true;
        }
        let cur = src.get(oi).copied().unwrap_or(' ');
        let before = src.get(pi).copied().unwrap_or(' ');
        oi != pi && cur.is_uppercase() && before.is_lowercase()
    };
    const NONE: i32 = i32::MIN / 4;
    let mut sc = vec![NONE; n * m];
    let mut from = vec![usize::MAX; n * m];
    for (i, &qc) in q.iter().enumerate() {
        // The best earlier match of the previous query letter at k <= j - 2, stored as score + k
        // so the gap penalty (j - 1 - k skipped letters) is one subtraction.
        let mut best = NONE;
        let mut best_k = usize::MAX;
        for j in i..m {
            if i > 0 && j >= 2 {
                let k = j - 2;
                let v = sc[(i - 1) * m + k];
                if v > NONE && v + k as i32 > best {
                    best = v + k as i32;
                    best_k = k;
                }
            }
            if t[j] != qc {
                continue;
            }
            let bonus = 1 + if word_start(j) { 8 } else { 0 };
            if i == 0 {
                sc[j] = bonus + if j == 0 { 6 } else { -(j.min(6) as i32) };
                continue;
            }
            let mut cand = NONE;
            let mut ck = usize::MAX;
            let cons = sc[(i - 1) * m + j - 1];
            if cons > NONE {
                cand = cons + 6;
                ck = j - 1;
            }
            if best > NONE {
                let g = best - (j as i32 - 1);
                if g > cand {
                    cand = g;
                    ck = best_k;
                }
            }
            if cand > NONE {
                sc[i * m + j] = cand + bonus;
                from[i * m + j] = ck;
            }
        }
    }
    let last = (n - 1) * m;
    let (mut j, score) = (0..m).map(|j| (j, sc[last + j])).filter(|(_, s)| *s > NONE).max_by_key(|(j, s)| (*s, std::cmp::Reverse(*j)))?;
    let mut marks = Vec::with_capacity(n);
    for i in (0..n).rev() {
        if let Some(&o) = orig.get(j) {
            marks.push(o);
        }
        if i > 0 {
            j = from[i * m + j];
            if j == usize::MAX {
                return None;
            }
        }
    }
    marks.reverse();
    marks.dedup();
    Some(Match { score: score - (m as i32 / 10), marks })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_starts_beat_scattered_letters() {
        let a = fuzzy(Lang::EN, "gb", "Gaussian Blur").map(|m| m.score);
        let b = fuzzy(Lang::EN, "gb", "Debug Settings").map(|m| m.score);
        assert!(a > b);
        assert_eq!(fuzzy(Lang::EN, "gblur", "Gaussian Blur").map(|m| m.marks), Some(vec![0, 9, 10, 11, 12]));
        assert!(fuzzy(Lang::EN, "xyz", "Gaussian Blur").is_none());
    }

    #[test]
    fn marks_follow_the_best_alignment() {
        // "lay" should mark "Lay" of "Layer", not scattered letters.
        let m = fuzzy(Lang::EN, "lay", "Delete Layer").map(|m| m.marks);
        assert_eq!(m, Some(vec![7, 8, 9]));
    }
}
