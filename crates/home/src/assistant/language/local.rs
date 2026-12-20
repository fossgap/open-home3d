//! Localized catalogue names and design terms become the same small set of
//! checked slots as English. No edit, plugin code or JSON can come from these
//! tables. Keep the original request in the editor for review.
use super::*;

const WORDS: &str = include_str!("../../../../../assets/locales/commands.tsv");
const TABLES: [&str; 3] = [
    include_str!("../../../../../assets/locales/fr.tsv"),
    include_str!("../../../../../assets/locales/de.tsv"),
    include_str!("../../../../../assets/locales/es.tsv"),
];

#[derive(Default)]
struct Vocabulary {
    terms: BTreeMap<String, (&'static str, bool)>,
    rooms: BTreeMap<String, &'static str>,
    longest: usize,
    nouns: BTreeMap<String, &'static str>,
}

fn folded(s: &str) -> String {
    search_text(&normalize(s))
        .replace('\'', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

impl Vocabulary {
    fn insert(&mut self, phrase: &str, meaning: &'static str, action: bool) {
        let key = folded(phrase);
        if key.is_empty() {
            return;
        }
        self.longest = self.longest.max(key.split_whitespace().count());
        self.terms.insert(key, (meaning, action));
    }
    fn new(index: usize) -> Self {
        let mut v = Self::default();
        for row in WORDS
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
        {
            let mut fields = row.split('\t');
            let key = fields.next().unwrap();
            let value = key.trim_start_matches(['!', '@']);
            for term in fields.nth(index).unwrap().split(',') {
                if key.starts_with('@') {
                    v.rooms.insert(folded(term), value);
                }
                v.insert(term, value, key.starts_with('!'));
            }
        }
        let labels = TABLES[index]
            .lines()
            .filter_map(|s| s.split_once('\t'))
            .collect::<BTreeMap<_, _>>();
        for &(name, _) in PALETTE {
            if let Some(label) = labels.get(name) {
                v.insert(label, name, false);
            }
        }
        for item in CATALOG {
            if let Some(name) = labels.get(item.name) {
                let label = folded(name);
                if v.terms.get(&label).is_some_and(|&(_, verb)| verb) {
                    v.nouns.insert(label, item.key);
                } else {
                    v.insert(name, item.key, false);
                }
            }
        }
        v
    }

    fn translate(&self, tokens: &[&str], question: bool) -> Option<(usize, String)> {
        let mut parts = Vec::new();
        let mut actions = 0;
        let mut has_action = false;
        let mut matches = 0;
        let mut i = 0;
        while i < tokens.len() {
            let end = (tokens.len() - i).min(self.longest);
            // Longest match first so "table basse" stays a coffee table.
            let term = (1..=end).rev().find_map(|len| {
                let key = tokens[i..i + len].join(" ");
                // "Applique" can start a French styling request or name
                // a wall sconce after a verb such as "ajoute".
                if has_action && let Some(&noun) = self.nouns.get(&key) {
                    return Some((len, (noun, false)));
                }
                self.terms.get(&key).map(|&entry| (len, entry))
            });
            if let Some((len, (out, action))) = term {
                if action {
                    actions += 1;
                    has_action = true;
                } else if out == "and" {
                    has_action = false;
                }
                if out != "_" {
                    parts.push(out);
                }
                matches += len;
                i += len;
            } else {
                parts.push(tokens[i]);
                i += 1;
            }
        }
        (actions > 0 || question && matches > 0).then(|| {
            (
                actions * (tokens.len() + 1) + matches,
                parts.join(" ").to_lowercase(),
            )
        })
    }
}

fn vocabularies() -> &'static [Vocabulary; 3] {
    static DATA: OnceLock<[Vocabulary; 3]> = OnceLock::new();
    DATA.get_or_init(|| std::array::from_fn(Vocabulary::new))
}

pub(in crate::assistant) fn room_name(name: &str) -> Option<&'static str> {
    let key = folded(name);
    vocabularies()
        .iter()
        .find_map(|v| v.rooms.get(&key).copied())
}

pub(in crate::assistant) fn negated(text: &str) -> bool {
    let t = normalize(text);
    if t.split_whitespace().any(|w| {
        matches!(
            w,
            "not"
                | "never"
                | "don't"
                | "dont"
                | "except"
                | "avoid"
                | "without"
                | "nothing"
                | "no"
                | "non"
                | "não"
        )
    }) {
        return true;
    }
    folded(text).split_whitespace().any(|w| {
        vocabularies()
            .iter()
            .any(|v| matches!(v.terms.get(w), Some(&("not", _))))
    })
}

pub(in crate::assistant) fn request(s: &str) -> String {
    localize(s, false)
}

/// Questions can refer to an object without an action verb. This is only
/// for looking up facts and never expands the command grammar.
pub(in crate::assistant) fn topic(s: &str) -> String {
    localize(s, true)
}
fn localize(s: &str, question: bool) -> String {
    let mut t = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    let mut digit = false;
    while let Some(c) = chars.next() {
        if c == ',' && digit && chars.peek().is_some_and(char::is_ascii_digit) {
            t.push('.');
        } else {
            t.push(c);
        }
        digit = c.is_ascii_digit();
    }
    let text = folded(&t);
    let words = text.split_whitespace().collect::<Vec<_>>();
    vocabularies()
        .iter()
        .filter_map(|v| v.translate(&words, question))
        .max_by_key(|(score, _)| *score)
        .map_or_else(|| normalize(s), |(_, t)| t)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn use_every_local_catalogue_label_in_a_request() {
        let project = Project::blank();
        for (index, verb) in ["Ajoute", "Füge", "Añade"].into_iter().enumerate() {
            let terms = TABLES[index]
                .lines()
                .filter_map(|s| s.split_once('\t'))
                .collect::<BTreeMap<_, _>>();
            for item in CATALOG {
                let s = format!("{verb} {}", terms[item.name]);
                let normalized = request(&s);
                assert!(!negated(&s), "{s}");
                assert_eq!(
                    product(&project, &normalized),
                    Some(item.key),
                    "{s} yields {normalized}"
                );
            }
            for &(name, color) in PALETTE {
                let verb = ["Peins", "Färbe", "Pinta"][index];
                let s = format!("{verb} {} {}", terms["Lounge sofa"], terms[name]);
                let query = request(&s);
                let words = query.split_whitespace().collect::<Vec<_>>();
                assert_eq!(paint(&words), Ok(color), "{s} yields {query}");
            }
        }
    }
}
