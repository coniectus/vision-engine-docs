//! Finds what a question is about. No word is required: rare words weigh most, guides and examples
//! point at the names they use, everyday words lead to engine words, and typing errors are corrected.
use super::{spread, Row};
use crate::DocCodeSample;
use std::collections::{HashMap, HashSet};

/// Everyday words and the pages they mean, with how surely.
const EVERYDAY: &str = include_str!("everyday.json");
/// Questions that the common pages answer, in the words of beginners.
const ASKS: &str = include_str!("asks.json");
/// Points of a page whose written question is the typed one, as a share of the best page.
/// A question that is only partly the same counts much less.
const ASKED: f32 = 1.6;
/// Share of the points of a passage that go to the names in it.
const LINK: f32 = 0.65;
/// Points of an engine word that only an everyday word led to, compared with a typed one.
const LED: f32 = 0.5;
/// Points of a page that an everyday word names, as a share of the best page.
const MEANT: f32 = 0.3;
/// How much surer a phrase of several words is than one word.
const PHRASE: f32 = 1.2;
/// Weight of a word that only says who or where, next to words that say more.
const STAGE: f32 = 0.6;
/// Points of a type that stands in the question by its full name, as a share of the best page.
const TYPED: f32 = 0.6;
/// Words of a guide that belong together.
const PASSAGE: usize = 60;

/// What a row was made from.
pub struct Source<'a> {
    pub row: u32,
    pub body: &'a str,
    pub samples: &'a [DocCodeSample],
}
/// Pieces of text, and the rows of the names in them.
#[derive(Default)]
struct Passages {
    words: HashMap<u32, Vec<u32>>,
    rows: Vec<Box<[u32]>>,
}
/// Written questions with the page that answers each.
#[derive(Default)]
struct Asks {
    /// The questions that have a word, by its stem.
    words: HashMap<String, Vec<u32>>,
    /// The page and the weight of all words of each question.
    each: Vec<(u32, f32)>,
}
#[derive(Default)]
pub struct Questions {
    asks: Asks,
    terms: HashMap<Box<str>, u32>,
    spelled: Vec<Box<str>>,
    /// For each term the rows that have it, with a weight.
    lists: Vec<Vec<(u32, f32)>>,
    /// How well known each row is, from the examples.
    known: Vec<f32>,
    /// The first words of each row in their order.
    heads: Vec<Box<[u32]>>,
    guides: Passages,
    examples: Passages,
    grams: HashMap<[u8; 3], Vec<u32>>,
    names: HashSet<String>,
    /// Classes and other types whose name is several words, written as one.
    types: HashMap<String, u32>,
    everyday: HashMap<String, Vec<(u32, f32)>>,
}

fn lower_words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_ascii_lowercase)
}
/// Words that tell nothing about what is looked for.
fn empty(word: &str) -> bool {
    const LIST: &[&str] = &[
        "how", "do", "i", "make", "my", "a", "an", "the", "is", "are", "can", "you", "to", "in",
        "on", "of", "it", "and", "with", "from", "for", "when", "what", "does", "by", "if", "that",
        "at", "me", "this",
    ];
    LIST.contains(&word)
}
/// Words that stand in many questions and say who or where, not what to do.
fn stage(word: &str) -> bool {
    const LIST: &[&str] = &[
        "player",
        "players",
        "part",
        "parts",
        "script",
        "scripts",
        "code",
        "game",
        "server",
        "client",
        "gui",
        "screen",
        "object",
        "thing",
        "something",
        "someone",
    ];
    LIST.contains(&word)
}
fn grams(word: &str) -> HashSet<[u8; 3]> {
    let framed: Vec<u8> = [b"^", word.as_bytes(), b"$"].concat();
    framed.windows(3).map(|g| [g[0], g[1], g[2]]).collect()
}
/// Insertions, deletions, substitutions and swapped pairs, up to `most`.
fn distance(a: &[u8], b: &[u8], most: usize) -> usize {
    let (mut older, mut last) = (vec![], (0..=b.len()).collect::<Vec<_>>());
    for i in 1..=a.len() {
        let mut row = vec![most + 1; b.len() + 1];
        row[0] = i;
        for j in i.saturating_sub(most).max(1)..=(i + most).min(b.len()) {
            let other = usize::from(a[i - 1] != b[j - 1]);
            row[j] = (last[j] + 1).min(row[j - 1] + 1).min(last[j - 1] + other);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                row[j] = row[j].min(older[j - 2] + 1)
            }
        }
        if row.iter().all(|d| *d > most) {
            return most + 1;
        }
        older = std::mem::replace(&mut last, row)
    }
    last[b.len()]
}
/// The text without its code blocks, and those blocks.
fn fences(text: &str) -> (String, Vec<&str>) {
    let (mut prose, mut code) = (String::with_capacity(text.len()), Vec::new());
    let (mut at, mut open) = (0, None);
    for line in text.split_inclusive('\n') {
        let fence = line.trim_start().starts_with("```");
        match (open, fence) {
            (None, true) => open = Some(at + line.len()),
            (None, false) => prose.push_str(line),
            (Some(from), true) => {
                code.push(&text[from..at]);
                open = None
            }
            (Some(_), false) => {}
        }
        at += line.len()
    }
    (prose, code)
}

/// Finds the rows of the names in a text or a script.
struct Names<'a> {
    ids: HashMap<String, u32>,
    /// Members whose name belongs to one owner only.
    single: HashMap<&'a str, Option<u32>>,
}
impl<'a> Names<'a> {
    fn new(rows: &'a [Row]) -> Self {
        let mut names = Self {
            ids: HashMap::new(),
            single: HashMap::new(),
        };
        for (i, r) in rows.iter().enumerate() {
            if r.kind == "guide" || r.kind == "enumItem" || r.deprecated || r.internal {
                continue;
            }
            let i = i as u32;
            names.ids.entry(id(r)).or_insert(i);
            names
                .single
                .entry(&r.name)
                .and_modify(|one| *one = None)
                .or_insert(Some(i));
        }
        names
    }
    fn find(&self, text: &str) -> Vec<u32> {
        let bytes = text.as_bytes();
        let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
        let end = |from: usize| {
            from + bytes[from..]
                .iter()
                .position(|c| !word(*c))
                .unwrap_or(bytes.len() - from)
        };
        let one = |name: &str| self.single.get(name).copied().flatten();
        let (mut at, mut found) = (0, Vec::new());
        while at < bytes.len() {
            if !word(bytes[at]) {
                at += 1;
                continue;
            }
            let stop = end(at);
            let first = &text[at..stop];
            at = stop;
            if !first.as_bytes()[0].is_ascii_alphabetic() {
                continue;
            }
            found.extend(self.ids.get(first));
            if matches!(bytes.get(at), Some(b'.' | b':'))
                && bytes.get(at + 1).is_some_and(u8::is_ascii_alphabetic)
            {
                let stop = end(at + 1);
                let second = &text[at + 1..stop];
                at = stop;
                found.extend(
                    self.ids
                        .get(&format!("{first}.{second}"))
                        .copied()
                        .or_else(|| one(second)),
                )
            }
            let mixed = first
                .as_bytes()
                .windows(2)
                .any(|w| w[0].is_ascii_lowercase() && w[1].is_ascii_uppercase());
            if first.len() > 4 && mixed {
                found.extend(one(first))
            }
        }
        found.sort_unstable();
        found.dedup();
        found
    }
}
fn id(r: &Row) -> String {
    if r.owner.is_empty() {
        r.name.clone()
    } else {
        format!("{}.{}", r.owner, r.name)
    }
}

impl Questions {
    pub fn new(rows: &[Row], sources: &[Source<'_>]) -> Self {
        let mut all = Self::default();
        let names = Names::new(rows);
        let texts = spread(sources, |s| {
            let (prose, blocks) = fences(s.body);
            (crate::text::plain(&prose), prose, blocks)
        });
        let mut uses: HashMap<String, u32> = HashMap::new();
        for (s, (text, _, blocks)) in sources.iter().zip(&texts) {
            all.add(&rows[s.row as usize], text);
            let code = s.samples.iter().map(|s| s.code.as_str());
            for script in code.chain(blocks.iter().copied()) {
                for word in lower_words(script) {
                    *uses.entry(word).or_default() += 1
                }
            }
        }
        // The passages of guides and examples: their words and the names in them.
        let pieces: Vec<_> = sources.iter().zip(&texts).collect();
        let found = spread(&pieces, |(s, (_, prose, blocks))| {
            let r = &rows[s.row as usize];
            let (mut guides, mut examples) = (Vec::new(), Vec::new());
            if r.kind == "guide" {
                let mut part = String::new();
                for line in prose.split_inclusive('\n').chain(["##"]) {
                    if line.starts_with("##") {
                        let text = crate::text::plain(&part);
                        for words in text.split_whitespace().collect::<Vec<_>>().chunks(PASSAGE) {
                            let text = words.join(" ");
                            let mut rows = names.find(&text);
                            rows.push(s.row);
                            guides.push((all.terms_of(lower_words(&text)), rows))
                        }
                        part.clear()
                    }
                    part.push_str(line)
                }
            }
            let code = s.samples.iter().map(|s| s.code.as_str());
            for script in code.chain(blocks.iter().copied()) {
                let (words, plain) = said(script);
                let mut rows = names.find(&plain);
                if matches!(r.kind, "class" | "member") {
                    rows.push(s.row)
                }
                examples.push((all.terms_of(words.into_iter()), rows))
            }
            (guides, examples)
        });
        for (guides, examples) in found {
            for (words, rows) in guides {
                all.guides.add(words, rows)
            }
            for (words, rows) in examples {
                all.examples.add(words, rows)
            }
        }
        all.known = rows
            .iter()
            .map(|r| 1.0 + 0.1 * (*uses.get(&r.lower).unwrap_or(&0) as f32).ln_1p())
            .collect();
        for (term, word) in all.spelled.iter().enumerate() {
            if word.len() > 3
                && all.lists[term].len() >= 3
                && word.bytes().all(|c| c.is_ascii_alphabetic())
            {
                for gram in grams(word) {
                    all.grams.entry(gram).or_default().push(term as u32)
                }
            }
        }
        all.names = rows
            .iter()
            .filter(|r| r.kind != "guide")
            .map(|r| r.compact.clone())
            .collect();
        all.types = rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.owner.is_empty() && r.kind != "guide" && r.parts.len() > 1)
            .map(|(i, r)| (r.compact.clone(), i as u32))
            .collect();
        let ids: HashMap<_, _> = rows
            .iter()
            .enumerate()
            .filter(|(_, r)| !r.internal)
            .map(|(i, r)| (id(r), i as u32))
            .collect();
        let list: HashMap<String, HashMap<String, f32>> =
            serde_json::from_str(EVERYDAY).unwrap_or_default();
        all.everyday = list
            .into_iter()
            .map(|(word, pages)| {
                let pages = pages
                    .iter()
                    .filter_map(|(page, sure)| Some((*ids.get(page)?, *sure)))
                    .collect();
                (word, pages)
            })
            .collect();
        let asks: HashMap<String, Vec<String>> = serde_json::from_str(ASKS).unwrap_or_default();
        let asks = asks
            .iter()
            .filter_map(|(page, asks)| Some((*ids.get(page)?, asks.as_slice())));
        all.asks = Asks::new(asks);
        all
    }
    fn terms_of(&self, words: impl Iterator<Item = String>) -> HashSet<u32> {
        words
            .filter_map(|w| self.terms.get(w.as_str()).copied())
            .collect()
    }
    fn term(&mut self, word: String) -> u32 {
        let next = self.spelled.len() as u32;
        match self.terms.entry(word.into_boxed_str()) {
            std::collections::hash_map::Entry::Occupied(e) => *e.get(),
            std::collections::hash_map::Entry::Vacant(e) => {
                self.spelled.push(e.key().clone());
                self.lists.push(Vec::new());
                *e.insert(next)
            }
        }
    }
    fn add(&mut self, r: &Row, text: &str) {
        let row = self.heads.len() as u32;
        let mut weights: HashMap<u32, f32> = HashMap::new();
        let mut head = Vec::new();
        for (name, parts, weight) in [(&r.owner, &r.owner_parts, 1.5), (&r.name, &r.parts, 24.0)] {
            for word in parts {
                let term = self.term(word.clone());
                head.push(term);
                *weights.entry(term).or_default() += weight
            }
            for word in lower_words(name) {
                let term = self.term(word);
                *weights.entry(term).or_default() += weight
            }
        }
        for (text, weight, usual) in [(r.summary.as_str(), 2.5, 20.0), (text, 0.25, 200.0)] {
            let terms: Vec<_> = lower_words(text).map(|w| self.term(w)).collect();
            let weight = weight / (0.4 + 0.6 * terms.len() as f32 / usual);
            for term in &terms {
                *weights.entry(*term).or_default() += weight
            }
            head.extend(terms.iter().take(80))
        }
        let first = text
            .char_indices()
            .find(|(i, c)| {
                *i >= 250
                    || (matches!(c, '.' | '!' | '?')
                        && text[i + 1..].starts_with(char::is_whitespace))
            })
            .map_or(text.len(), |(i, _)| i);
        for word in lower_words(&text[..first]) {
            let term = self.term(word);
            *weights.entry(term).or_default() += 4.0
        }
        for (term, v) in weights {
            self.lists[term as usize].push((row, v * 2.2 / (v + 1.2)))
        }
        self.heads.push(head.into())
    }
    fn rarity(&self, term: u32) -> f32 {
        ((self.heads.len() as f32 + 1.0) / (self.lists[term as usize].len() as f32 + 0.5)).ln()
    }
    /// A word that stands nowhere in the documentation is a typing error of one that does.
    fn correct(&self, word: &str) -> Option<&str> {
        if word.len() < 4 || !word.bytes().all(|c| c.is_ascii_alphabetic()) || self.knows(word) {
            return None;
        }
        let most = if word.len() < 6 { 1 } else { 2 };
        let mine = grams(word);
        let mut shared: HashMap<u32, usize> = HashMap::new();
        for term in mine.iter().filter_map(|g| self.grams.get(g)).flatten() {
            *shared.entry(*term).or_default() += 1
        }
        let enough = mine.len().saturating_sub(3 * most).max(1);
        shared
            .into_iter()
            .filter(|(_, n)| *n >= enough)
            .filter_map(|(term, _)| {
                let other = &self.spelled[term as usize];
                if other.len().abs_diff(word.len()) > most {
                    return None;
                }
                let d = distance(word.as_bytes(), other.as_bytes(), most);
                let first = other.as_bytes()[0] != word.as_bytes()[0];
                let common = 0.08 * (self.lists[term as usize].len() as f32).ln_1p();
                (d <= most).then_some((d as f32 + 0.5 * f32::from(u8::from(first)) - common, other))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(b.1)))
            .map(|(_, w)| &**w)
    }
    /// The pages that a short form or an everyday word means, surest first.
    pub fn means(&self, word: &str) -> Vec<usize> {
        let mut pages = self.everyday.get(word).cloned().unwrap_or_default();
        pages.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        pages.into_iter().map(|(row, _)| row as usize).collect()
    }
    /// Two known words written as one.
    fn parted(&self, word: &str) -> Option<String> {
        if word.len() < 7 || !word.is_ascii() || self.knows(word) {
            return None;
        }
        let usual = |w: &str| {
            self.terms
                .get(w)
                .is_some_and(|t| self.lists[*t as usize].len() >= 3)
        };
        (3..=word.len() - 3)
            .rev()
            .map(|at| word.split_at(at))
            .find(|(a, b)| usual(a) && usual(b))
            .map(|(a, b)| format!("{a} {b}"))
    }
    fn knows(&self, word: &str) -> bool {
        self.terms.contains_key(word)
            || self.names.contains(word)
            || self.everyday.contains_key(word)
    }
    /// The question without typing errors, when it has any.
    pub fn corrected(&self, words: &[&str]) -> Option<String> {
        let fixed: Vec<_> = words
            .iter()
            .map(|w| {
                self.correct(w)
                    .map(str::to_owned)
                    .or_else(|| self.parted(w))
            })
            .collect();
        fixed.iter().any(Option::is_some).then(|| {
            let words = words.iter().zip(fixed);
            words
                .map(|(w, f)| f.unwrap_or_else(|| (*w).to_owned()))
                .collect::<Vec<_>>()
                .join(" ")
        })
    }
    /// The pages of the everyday phrase that is the whole question, surest first.
    pub fn phrase(&self, words: &[&str]) -> Vec<usize> {
        let told: Vec<_> = words.iter().copied().filter(|w| !empty(w)).collect();
        let asked = if words.len() > 1 {
            self.means(&words.join(" "))
        } else {
            vec![]
        };
        if asked.is_empty() && told.len() > 1 {
            return self.means(&told.join(" "));
        }
        asked
    }
    /// The pages that the longest everyday phrases of a question mean. One other word may stand
    /// inside a phrase of two: "stop the player from moving" has "stop moving".
    fn meant(&self, words: &[&str]) -> HashMap<u32, f32> {
        let mut out: HashMap<u32, f32> = HashMap::new();
        let mut lead = |pages: &[(u32, f32)], share: f32| {
            for (row, sure) in pages {
                let v = out.entry(*row).or_default();
                *v = v.max(*sure * share)
            }
        };
        let told: Vec<_> = words.iter().copied().filter(|w| !empty(w)).collect();
        let staged = told.iter().any(|w| !stage(w));
        for words in [words, told.as_slice()] {
            let mut at = 0;
            while at < words.len() {
                let longest = (1..=4usize.min(words.len() - at))
                    .rev()
                    .find_map(|n| Some((n, self.everyday.get(&words[at..at + n].join(" "))?)));
                let Some((n, pages)) = longest else {
                    at += 1;
                    continue;
                };
                let share = match n {
                    1 if staged && stage(words[at]) => STAGE,
                    1 => 1.0,
                    _ => PHRASE,
                };
                lead(pages, share);
                at += n
            }
        }
        for w in told.windows(3) {
            if let Some(pages) = self.everyday.get(&format!("{} {}", w[0], w[2])) {
                lead(pages, PHRASE)
            }
        }
        out
    }
    /// The best rows for a question, best first.
    pub fn ask(
        &self,
        rows: &[Row],
        q: &str,
        limit: usize,
        allowed: impl Fn(&Row) -> bool,
    ) -> Vec<usize> {
        let typed: Vec<_> = lower_words(q).take(40).collect();
        let fixed: Vec<&str> = typed.iter().map(|w| self.correct(w).unwrap_or(w)).collect();
        let mut told: Vec<_> = fixed.iter().copied().filter(|w| !empty(w)).collect();
        if told.is_empty() {
            told = fixed.clone()
        }
        let mut points = vec![0f32; rows.len()];
        let mut terms: Vec<(u32, f32)> = Vec::new();
        let staged = told.iter().any(|w| !stage(w));
        for word in &told {
            let Some(term) = self.terms.get(*word) else {
                continue;
            };
            if terms.iter().all(|(t, _)| t != term) {
                let share = if staged && stage(word) { STAGE } else { 1.0 };
                terms.push((*term, self.rarity(*term) * share))
            }
        }
        for (term, rare) in &terms {
            for (row, v) in &self.lists[*term as usize] {
                points[*row as usize] += rare * rare * v
            }
        }
        for passages in [&self.guides, &self.examples] {
            for (row, v) in passages.best(&terms) {
                points[row as usize] += LINK * v
            }
        }
        let meant = self.meant(&fixed);
        let mut led: HashMap<u32, f32> = HashMap::new();
        for (row, sure) in &meant {
            let r = &rows[*row as usize];
            for word in r.parts.iter().cloned().chain(lower_words(&r.name)) {
                if let Some(term) = self.terms.get(word.as_str()) {
                    let v = led.entry(*term).or_default();
                    *v = v.max(*sure)
                }
            }
        }
        for (term, sure) in led {
            if terms.iter().any(|(t, _)| *t == term) {
                continue;
            }
            let rare = self.rarity(term);
            for (row, v) in &self.lists[term as usize] {
                points[*row as usize] += LED * sure * rare * rare * v
            }
        }
        let top = points.iter().copied().fold(1.0, f32::max);
        for (row, sure) in &meant {
            points[*row as usize] += MEANT * sure * top
        }
        for (row, like) in self.asks.like(&told) {
            points[row as usize] += ASKED * like * like * top
        }
        // "Move a part with AlignPosition" is about AlignPosition.
        for row in told.iter().filter_map(|w| self.types.get(*w)) {
            points[*row as usize] += TYPED * top
        }
        let mut found: Vec<(f32, usize)> = Vec::new();
        for (i, v) in points.into_iter().enumerate() {
            let r = &rows[i];
            if v <= 0.0 || !allowed(r) {
                continue;
            }
            let old = if r.deprecated { 0.6 } else { 1.0 };
            let item = if r.kind == "enumItem" { 0.7 } else { 1.0 };
            found.push((v * self.known[i] * old * item, i))
        }
        let by = |a: &(f32, usize), b: &(f32, usize)| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1));
        let keep = limit.max(40);
        if found.len() > keep {
            found.select_nth_unstable_by(keep, by);
            found.truncate(keep)
        }
        found.sort_unstable_by(by);
        // Two words next to each other in the question and in the text belong together.
        let pairs: HashSet<_> = told
            .windows(2)
            .filter_map(|w| Some([*self.terms.get(w[0])?, *self.terms.get(w[1])?]))
            .collect();
        for (v, i) in found.iter_mut().take(40) {
            if self.heads[*i].windows(2).any(|w| pairs.contains(w)) {
                *v *= 1.25
            }
        }
        found.sort_unstable_by(by);
        found.truncate(limit);
        found.into_iter().map(|(_, i)| i).collect()
    }
}
/// A word without its usual endings: moving, moves and moved are one word.
fn stem(word: &str) -> String {
    let cut = |end: &str, least: usize| {
        word.strip_suffix(end)
            .filter(|w| w.len() >= least && w.is_ascii())
    };
    let base = cut("ing", 3)
        .or_else(|| cut("ed", 3))
        .or_else(|| cut("er", 4))
        .or_else(|| cut("ly", 4))
        .or_else(|| cut("es", 3))
        .or_else(|| cut("s", 3).filter(|w| !w.ends_with('s')))
        .unwrap_or(word);
    let mut base = base.strip_suffix('e').unwrap_or(base).to_owned();
    let b = base.as_bytes();
    if base.len() > 3 && b[b.len() - 1] == b[b.len() - 2] && base.is_ascii() {
        base.pop();
    }
    base
}
impl Asks {
    fn new<'a>(pages: impl Iterator<Item = (u32, &'a [String])>) -> Self {
        let mut all = Self::default();
        let mut stems = Vec::new();
        for (row, asks) in pages {
            for ask in asks {
                let words: HashSet<String> = lower_words(ask)
                    .filter(|w| !empty(w))
                    .map(|w| stem(&w))
                    .collect();
                for word in &words {
                    let list = all.words.entry(word.clone()).or_default();
                    list.push(all.each.len() as u32)
                }
                all.each.push((row, 0.0));
                stems.push(words)
            }
        }
        for (at, words) in stems.iter().enumerate() {
            all.each[at].1 = words.iter().map(|w| all.weight(w)).sum()
        }
        all
    }
    fn weight(&self, stem: &str) -> f32 {
        let uses = self.words.get(stem).map_or(0, Vec::len);
        let rare = ((self.each.len() as f32 + 1.0) / (uses as f32 + 0.5)).ln();
        rare * rare
    }
    /// How much the typed words are like a written question of each page, up to 1.
    fn like(&self, told: &[&str]) -> HashMap<u32, f32> {
        let words: HashSet<String> = told.iter().map(|w| stem(w)).collect();
        let whole: f32 = words.iter().map(|w| self.weight(w)).sum();
        let mut shared: HashMap<u32, f32> = HashMap::new();
        for word in &words {
            let weight = self.weight(word);
            for at in self.words.get(word).into_iter().flatten() {
                *shared.entry(*at).or_default() += weight
            }
        }
        let mut best: HashMap<u32, f32> = HashMap::new();
        for (at, weight) in shared {
            let (row, all) = self.each[at as usize];
            let v = best.entry(row).or_default();
            *v = v.max(weight / (all * whole).sqrt())
        }
        best
    }
}
impl Passages {
    fn add(&mut self, words: HashSet<u32>, mut rows: Vec<u32>) {
        if rows.is_empty() || words.is_empty() {
            return;
        }
        rows.sort_unstable();
        rows.dedup();
        let at = self.rows.len() as u32;
        self.rows.push(rows.into());
        for word in words {
            self.words.entry(word).or_default().push(at)
        }
    }
    /// Every row with the points of the best passage that names it.
    fn best(&self, terms: &[(u32, f32)]) -> HashMap<u32, f32> {
        let mut fits: HashMap<u32, f32> = HashMap::new();
        for (term, rare) in terms.iter().filter(|(_, rare)| *rare >= 1.5) {
            for at in self.words.get(term).into_iter().flatten() {
                *fits.entry(*at).or_default() += rare * rare
            }
        }
        let mut best: HashMap<u32, f32> = HashMap::new();
        for (at, v) in fits {
            for row in &self.rows[at as usize] {
                let b = best.entry(*row).or_default();
                *b = b.max(v)
            }
        }
        best
    }
}
/// The words a script says in comments, texts and its own names, and the script without its comments.
fn said(script: &str) -> (Vec<String>, String) {
    let (mut words, mut plain) = (Vec::new(), String::with_capacity(script.len()));
    for line in script.lines() {
        let (code, note) = line.split_once("--").unwrap_or((line, ""));
        words.extend(lower_words(note));
        plain.push_str(code);
        plain.push('\n');
        let mut rest = code;
        while let Some(from) = rest.find(['"', '\'']) {
            let quote = rest.as_bytes()[from] as char;
            let Some(to) = rest[from + 1..].find(quote) else {
                break;
            };
            words.extend(lower_words(&rest[from + 1..from + 1 + to]));
            rest = &rest[from + to + 2..]
        }
        let mut tokens = code.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'));
        while let Some(token) = tokens.next() {
            if token == "local" || token == "function" {
                let mut name = tokens.next().unwrap_or_default();
                if name == "function" {
                    name = tokens.next().unwrap_or_default()
                }
                words.extend(super::parts(name))
            }
        }
    }
    (words, plain)
}
