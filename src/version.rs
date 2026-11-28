//! Version numbers of the NIRUX suite and its extras ("0.12.393"). Distro
//! package versions are never compared here: the package manager says what
//! is newer.

/// The first word that looks like a version number ("NIRUSYS 0.1.0" ->
/// "0.1.0", "v1.2" -> "1.2").
pub fn parse(text: &str) -> Option<String> {
    text.split(|c: char| c.is_whitespace() || c == ',' || c == '"')
        .map(|w| w.trim_start_matches('v'))
        .find(|w| {
            w.contains('.')
                && w.chars().next().is_some_and(|c| c.is_ascii_digit())
                && w.chars().all(|c| c.is_ascii_digit() || c == '.')
        })
        .map(str::to_string)
}

fn parts(s: &str) -> Vec<u64> {
    s.trim_start_matches('v')
        .split(['.', '-', '+'])
        .map(|x| {
            x.chars()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse()
                .unwrap_or(0)
        })
        .collect()
}

/// `a` is older than `b` ("0.29.0" < "0.30").
pub fn older(a: &str, b: &str) -> bool {
    let (x, y) = (parts(a), parts(b));
    for i in 0..x.len().max(y.len()) {
        let (u, v) = (
            x.get(i).copied().unwrap_or(0),
            y.get(i).copied().unwrap_or(0),
        );
        if u != v {
            return u < v;
        }
    }
    false
}

/// A plain dotted version ("0.12.393"), as NIRUX accepts in a manifest.
pub fn valid(s: &str) -> bool {
    !s.is_empty()
        && s.split('.').count() >= 2
        && s.split('.')
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// Bytes as people read them: "1.2 MB", "640 kB", "12 B".
pub fn human_size(n: u64) -> String {
    const K: f64 = 1000.0;
    let f = n as f64;
    if f >= K * K * K {
        format!("{:.1} GB", f / (K * K * K))
    } else if f >= K * K {
        format!("{:.1} MB", f / (K * K))
    } else if f >= K {
        format!("{:.0} kB", f / K)
    } else {
        format!("{n} B")
    }
}

/// "1.23 MiB", "12.3 MB", "640 kB", "4 KiB" -> bytes.
pub fn parse_size(s: &str) -> Option<u64> {
    let s = s.trim().replace('\u{a0}', " ");
    let (num, unit) = match s.find(|c: char| c.is_ascii_alphabetic()) {
        Some(i) => (s[..i].trim(), s[i..].trim()),
        None => (s.as_str(), "B"),
    };
    let v: f64 = num.replace(',', ".").parse().ok()?;
    let m = match unit.to_ascii_lowercase().as_str() {
        "b" | "bytes" => 1.0,
        "k" | "kb" => 1e3,
        "kib" => 1024.0,
        "m" | "mb" => 1e6,
        "mib" => 1024.0 * 1024.0,
        "g" | "gb" => 1e9,
        "gib" => 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    Some((v * m).round() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(parse("NIRUWM 0.37.15\n").as_deref(), Some("0.37.15"));
        assert_eq!(parse("nirulock v0.29.0").as_deref(), Some("0.29.0"));
        assert_eq!(
            parse("{\"tag_name\":\"v0.12.393\"}").as_deref(),
            Some("0.12.393")
        );
        assert_eq!(parse("no version"), None);
        assert!(older("0.29.0", "0.30"));
        assert!(!older("0.30.0", "0.30"));
        assert!(older("0.12.99", "0.12.393"));
        assert!(!older("1.0", "0.30"));
        assert!(valid("0.12.393"));
        assert!(!valid("0.12.x"));
        assert!(!valid("12"));
    }

    #[test]
    fn sizes() {
        assert_eq!(human_size(1_234_567), "1.2 MB");
        assert_eq!(human_size(640_000), "640 kB");
        assert_eq!(human_size(12), "12 B");
        assert_eq!(parse_size("1.50 MiB"), Some(1_572_864));
        assert_eq!(parse_size("12.3 MB"), Some(12_300_000));
        assert_eq!(parse_size("4 KiB"), Some(4096));
        assert_eq!(parse_size("2,0 GB"), Some(2_000_000_000));
        assert_eq!(parse_size("lots"), None);
    }
}
