//! Finds the drug named in a question inside quotes written in another language.
//!
//! Embeddings place all antibiotic rows of a dose table close together, so a question about
//! amoxicillin could show amikacin first. Drug names are international: "амоксициліну",
//! "amoksycyliny" and "amoxicillin" turn into nearly the same letters once spelling
//! differences are removed. Scripts other than Latin and Cyrillic are left to embeddings.

use std::collections::BTreeSet;

const MIN_KEY: usize = 5;

/// Reduces a word to simplified Latin sounds: "Амоксициліну" -> "amoksisilinu".
fn sound_key(word: &str) -> String {
    let mut latin = String::new();
    for c in word.to_lowercase().chars() {
        let s = match c {
            'a'..='z' => {
                latin.push(c);
                continue;
            }
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ă' | 'ą' => "a",
            'è' | 'é' | 'ê' | 'ë' | 'ě' | 'ę' => "e",
            'ì' | 'í' | 'î' | 'ï' | 'ı' | 'ý' => "i",
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ő' => "o",
            'ù' | 'ú' | 'û' | 'ü' | 'ů' => "u",
            'ç' | 'š' | 'ś' | 'ș' | 'ş' | 'ž' | 'ź' | 'ż' => "s",
            'č' | 'ć' => "s",
            'ñ' | 'ń' | 'ň' => "n",
            'ł' => "l",
            'ř' => "r",
            'ț' | 'ţ' | 'ť' => "t",
            'ğ' => "g",
            'а' => "a",
            'б' => "b",
            'в' => "v",
            'г' | 'ґ' | 'х' => "g",
            'д' => "d",
            'е' | 'є' | 'э' | 'ё' => "e",
            'ж' | 'з' | 'с' | 'ц' | 'ч' | 'ш' | 'щ' => "s",
            'и' | 'і' | 'ї' | 'й' | 'ы' => "i",
            'к' => "k",
            'л' => "l",
            'м' => "m",
            'н' => "n",
            'о' => "o",
            'п' => "p",
            'р' => "r",
            'т' => "t",
            'у' => "u",
            'ф' => "f",
            'ю' => "iu",
            'я' => "ia",
            _ => "",
        };
        latin.push_str(s);
    }

    let b = latin.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    while i < b.len() {
        let next = b.get(i + 1).copied();
        let (s, used) = match (b[i], next) {
            (b'p', Some(b'h')) => ("f", 2),
            (b't', Some(b'h')) => ("t", 2),
            (b'c', Some(b'h')) => ("g", 2),
            (b'r', Some(b'h')) => ("r", 2),
            (b'q', Some(b'u')) => ("k", 2),
            (b'c', Some(b'e' | b'i' | b'y')) => ("s", 1),
            (b'c' | b'q', _) => ("k", 1),
            (b'x', _) => ("ks", 1),
            (b'y' | b'j', _) => ("i", 1),
            (b'z', _) => ("s", 1),
            (b'h', _) => ("g", 1),
            (b'w', _) => ("v", 1),
            _ => (&latin[i..i + 1], 1),
        };
        for c in s.chars() {
            if !out.ends_with(c) {
                out.push(c);
            }
        }
        i += used;
    }
    out
}

/// Same word up to its ending. 85% keeps prednisone and prednisolone apart.
fn same_name(a: &str, b: &str) -> bool {
    let shorter = a.len().min(b.len());
    let common = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    // Case endings are short: "amoxicillin" is not "amoxicillinclavulanate"
    shorter >= MIN_KEY && common * 100 >= shorter * 85 && a.len().max(b.len()) - common <= 4
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphabetic()).filter(|w| w.len() >= MIN_KEY)
}

pub struct NameMatcher {
    keys: Vec<String>,
}

impl NameMatcher {
    pub fn new(query: &str) -> Self {
        let keys: BTreeSet<String> = words(query).map(sound_key).filter(|k| k.len() >= MIN_KEY).collect();
        // A question is short; a pasted page is not a list of drug names
        Self { keys: keys.into_iter().take(24).collect() }
    }

    /// For every word of the question: the spelling found in `text`, if any.
    pub fn find(&self, text: &str) -> Vec<Option<String>> {
        let mut found = vec![None; self.keys.len()];
        for w in words(text) {
            let first = sound_key(&w.chars().take(2).collect::<String>());
            if !self.keys.iter().any(|k| k.as_bytes().first() == first.as_bytes().first()) {
                continue;
            }
            let key = sound_key(w);
            for (slot, k) in found.iter_mut().zip(&self.keys) {
                if slot.is_none() && same_name(k, &key) {
                    *slot = Some(w.to_string());
                }
            }
        }
        found
    }

    /// Rare words name the subject, frequent ones ("children", "dose") do not.
    /// Returns a score bonus per text and drops frequent words from `found`.
    pub fn bonuses(&self, found: &mut [Vec<Option<String>>]) -> Vec<f32> {
        let n = found.len() as f32;
        let weights: Vec<f32> = (0..self.keys.len())
            .map(|k| {
                let df = found.iter().filter(|f| f[k].is_some()).count() as f32;
                if df == 0.0 || df > n * 0.1 { 0.0 } else { 0.25 * (n / df).ln() / n.ln() }
            })
            .collect();
        found
            .iter_mut()
            .map(|f| {
                f.iter_mut()
                    .zip(&weights)
                    .map(|(slot, w)| {
                        if *w == 0.0 {
                            *slot = None;
                        }
                        if slot.is_some() { *w } else { 0.0 }
                    })
                    .sum()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_drug_across_languages() {
        for (q, t) in [
            ("амоксициліну", "Amoxicillin"),
            ("амоксициллина", "amoxicillin"),
            ("amoksycyliny", "amoxicillin"),
            ("amoxicilina", "Amoxicillin"),
            ("цефтриаксон", "ceftriaxone"),
            ("гентаміцину", "Gentamicin"),
            ("азитромицина", "azithromycin"),
            ("фенітоїну", "Phenytoin"),
            ("гідрокортизон", "hydrocortisone"),
            ("гепарину", "heparin"),
            ("парацетамолом", "paracetamol"),
            ("ацикловір", "acyclovir"),
            ("циклоспорину", "ciclosporin"),
            ("фентанілу", "fentanyl"),
            ("левофлоксацин", "levofloxacin"),
            ("дексаметазон", "dexamethasone"),
            ("теофілін", "theophylline"),
        ] {
            assert!(same_name(&sound_key(q), &sound_key(t)), "{q} {} / {t} {}", sound_key(q), sound_key(t));
        }
    }

    #[test]
    fn different_drugs_stay_apart() {
        for (a, b) in [
            ("амоксицилін", "amikacin"),
            ("амоксицилін", "ampicillin"),
            ("преднізолон", "prednisone"),
            ("цефотаксим", "ceftriaxone"),
            ("цефуроксим", "cefotaxime"),
            ("гідроксизин", "hydralazine"),
            ("вінкристин", "vinblastine"),
            ("морфін", "hydromorphone"),
            ("доза", "dopamine"),
            ("дитини", "digoxin"),
        ] {
            assert!(!same_name(&sound_key(a), &sound_key(b)), "{a} = {b}");
        }
    }

    #[test]
    fn rare_word_moves_its_row_up() {
        let m = NameMatcher::new("Amoxicillin dose in children");
        let mut texts: Vec<_> = (0..40).map(|_| m.find("Amikacin for children: 15 mg/kg")).collect();
        texts[7] = m.find("Amoxicillin for children: 30 mg/kg");
        let b = m.bonuses(&mut texts);
        assert!(b[7] > 0.1 && b[0] == 0.0, "{b:?}");
        assert_eq!(texts[7].iter().flatten().collect::<Vec<_>>(), ["Amoxicillin"]);
    }
}
