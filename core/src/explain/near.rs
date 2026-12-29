//! Which known name a wrong one was meant to be.

/// Length of everything both words share in the same order, longest pieces first.
fn shared(a: &[char], b: &[char]) -> usize {
    let (mut best, mut at_a, mut at_b) = (0, 0, 0);
    // How long the piece is that ends at each letter of `b`.
    let mut runs = vec![0; b.len() + 1];
    for (i, ch) in a.iter().enumerate() {
        for j in (0..b.len()).rev() {
            runs[j + 1] = if b[j] == *ch { runs[j] + 1 } else { 0 }
        }
        for (j, run) in runs.iter().enumerate().skip(1) {
            if *run > best {
                (best, at_a, at_b) = (*run, i + 1 - run, j - run)
            }
        }
    }
    if best == 0 {
        return 0;
    }
    best + shared(&a[..at_a], &b[..at_b]) + shared(&a[at_a + best..], &b[at_b + best..])
}

fn alike(a: &[char], b: &[char]) -> f64 {
    2.0 * shared(a, b) as f64 / (a.len() + b.len()).max(1) as f64
}

/// The closest name. The same letters in another case win.
pub fn closest<'a>(
    word: &str,
    pool: impl IntoIterator<Item = &'a str>,
    least: f64,
) -> Option<&'a str> {
    let low = word.to_lowercase();
    let letters: Vec<char> = word.chars().collect();
    let mut best: Option<(f64, &str)> = None;
    let mut same: Option<&str> = None;
    for name in pool {
        if name == word {
            continue;
        }
        if name.to_lowercase() == low {
            same = same.map_or(Some(name), |s| Some(s.min(name)));
            continue;
        }
        let other: Vec<char> = name.chars().collect();
        // More letters than the shorter word has cannot be shared.
        let most =
            2.0 * letters.len().min(other.len()) as f64 / (letters.len() + other.len()) as f64;
        if most < least {
            continue;
        }
        let score = alike(&other, &letters);
        if score >= least && best.is_none_or(|b| (score, name) > b) {
            best = Some((score, name))
        }
    }
    same.or(best.map(|b| b.1))
}
