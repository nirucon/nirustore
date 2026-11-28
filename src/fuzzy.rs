//! Fuzzy matching for type-to-search: every word of the query must be
//! found in the name (in order, gaps allowed: "nsy" finds NIRUSYS) or,
//! as a plain substring, in the summary. Matches at the start, at word
//! starts and in one run score higher; the name counts more than the
//! summary.
use crate::model::Item;

/// The score of `word` (lower case) as a subsequence of `hay`, or None.
fn subseq(word: &[u8], hay: &str) -> Option<i32> {
    if word.is_empty() {
        return Some(0);
    }
    let h = hay.as_bytes();
    let lower: Vec<u8> = h.iter().map(|b| b.to_ascii_lowercase()).collect();
    // A plain substring is best: score it directly.
    if let Some(pos) = find(&lower, word) {
        let mut s = 60 + 4 * word.len() as i32;
        if pos == 0 {
            s += 40;
        } else if !lower[pos - 1].is_ascii_alphanumeric() {
            s += 20;
        }
        if word.len() == lower.len() {
            s += 50;
        }
        return Some(s - (lower.len() as i32 / 8));
    }
    let mut score = 0;
    let mut wi = 0;
    let mut last: Option<usize> = None;
    for (i, &c) in lower.iter().enumerate() {
        if wi < word.len() && c == word[wi] {
            score += 4;
            if i == 0 || !lower[i - 1].is_ascii_alphanumeric() {
                score += 8;
            }
            if let Some(l) = last {
                if l + 1 == i {
                    score += 6;
                } else {
                    score -= ((i - l) as i32).min(6);
                }
            }
            last = Some(i);
            wi += 1;
        }
    }
    (wi == word.len()).then_some(score.max(1))
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.len() > hay.len() {
        return None;
    }
    (0..=hay.len() - needle.len()).find(|&i| &hay[i..i + needle.len()] == needle)
}

/// The score of an item for `query`, or None when a word does not match.
pub fn score(query: &str, name: &str, title: &str, summary: &str) -> Option<i32> {
    let mut total = 0;
    let mut any = false;
    for w in query.split_whitespace() {
        let w = w.to_ascii_lowercase();
        let wb = w.as_bytes();
        let by_name = subseq(wb, name).max(subseq(wb, title));
        let lsum = summary.to_ascii_lowercase();
        let by_summary = find(lsum.as_bytes(), wb).map(|_| 20 + wb.len() as i32);
        let s = match (by_name, by_summary) {
            (Some(a), Some(b)) => a.max(b) + 5,
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => return None,
        };
        total += s;
        any = true;
    }
    any.then_some(total)
}

pub fn item_score(query: &str, it: &Item) -> Option<i32> {
    score(query, &it.name, &it.title, &it.summary)
}

/// Keep the items that match, best first, at most `max`. An empty query
/// keeps the order.
pub fn rank(items: &mut Vec<Item>, query: &str, max: usize) {
    if query.trim().is_empty() {
        items.truncate(max);
        return;
    }
    let mut scored: Vec<(i32, Item)> = std::mem::take(items)
        .into_iter()
        .filter_map(|it| item_score(query, &it).map(|s| (s, it)))
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
    *items = scored.into_iter().take(max).map(|(_, it)| it).collect();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Source;

    fn it(name: &str, summary: &str) -> Item {
        let mut i = Item::new(Source::System, name);
        i.summary = summary.into();
        i
    }

    #[test]
    fn subsequence_and_ranking() {
        assert!(score("nsy", "nirusys", "", "").is_some());
        assert!(score("xyz", "nirusys", "", "").is_none());
        // Exact beats prefix beats subsequence beats summary.
        let exact = score("mpv", "mpv", "", "").unwrap();
        let prefix = score("mpv", "mpv-mpris", "", "").unwrap();
        let sub = score("mpv", "my-player-v", "", "").unwrap();
        let summ = score("mpv", "celluloid", "", "a frontend for mpv").unwrap();
        assert!(exact > prefix, "{exact} {prefix}");
        assert!(prefix > sub, "{prefix} {sub}");
        assert!(sub > 0 && summ > 0);
        // Every word must match.
        assert!(score(
            "music player",
            "nplay",
            "",
            "Terminal music, radio and podcast player"
        )
        .is_some());
        assert!(score("music zebra", "nplay", "", "Terminal music player").is_none());
        let mut v = vec![
            it("celluloid", "a frontend for mpv"),
            it("mpv-mpris", "MPRIS plugin"),
            it("mpv", "media player"),
            it("vim", "editor"),
        ];
        rank(&mut v, "mpv", 10);
        let names: Vec<&str> = v.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["mpv", "mpv-mpris", "celluloid"]);
    }
}
