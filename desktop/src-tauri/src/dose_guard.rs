//! The AI model must never be the source of a drug dose: a small local model can state a
//! wrong number convincingly. Dose questions are answered with verbatim quotes only, and
//! any dose the model writes on its own is masked before it reaches the screen.

use regex::{Captures, Regex};
use std::sync::OnceLock;

/// Placeholder the UI replaces with a translated "see the quotes" note.
pub const DOSE_MARK: &str = "⟦dose⟧";

/// Milligrams, micrograms, grams, millilitres and units in the scripts of the UI languages.
const UNITS: &str = r"(?:mg|mcg|µg|μg|ug|ng|g|ml|cc|mmol|mEq|IU|UI|IE|units?|unités?|unidades|unità|einheiten|мг|мкг|мл|ммоль|МО|МЕ|ОД|ЕД|毫克|微克|毫升|单位|ミリグラム|マイクログラム|ミリリットル|単位|มก\.?|มคก\.?|มล\.?|มิลลิกรัม|ไมโครกรัม|मिग्रा|मि\.ग्रा\.?|एमजी|मिलीग्राम|मिली|ملغم|ملغ|مجم|ملجم|مكغ|مل|وحدة|밀리그램|마이크로그램|מ״ג|מ\x22ג|מג|מק״ג|מק\x22ג|מ״ל|מ\x22ל)";

fn dose_value() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        let num = r"\d+(?:[.,\s]\d+)*";
        Regex::new(&format!(
            r"(?i){num}(?:\s*(?:-|–|—|~|to|до|a|à|bis)\s*{num})?\s*(?P<unit>{UNITS}|г\s*/\s*(?:кг|сут|доб|день|м)|г\s+(?:на|кожн|кажд|раз))(?P<rest>(?:\s*[/·⋅]\s*[\p{{L}}\d²]+|\s*{UNITS}?\s*kg\s*[-−^⁻]+\s*1)*)"
        ))
        .expect("dose value pattern")
    })
}

/// Lab results such as "10 mg/dL" or "5 mmol/L" are not doses.
fn is_concentration(rest: &str) -> bool {
    let r: String = rest.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
    ["/dl", "/l", "/дл", "/л", "/mm", "/мм"].iter().any(|p| r.starts_with(p))
}

/// Replaces every dose-like number in the model's text; returns the text and how many.
pub fn mask_doses(text: &str) -> (String, usize) {
    let mut count = 0;
    let out = dose_value().replace_all(text, |c: &Captures| {
        let whole = &c[0];
        let after = text[c.get(0).unwrap().end()..].chars().next();
        // "5 garçons": the unit must be a whole word (scripts without spaces are exempt).
        let unit_is_latin_or_cyrillic = c["unit"]
            .chars()
            .last()
            .map(|ch| ch.is_ascii_alphabetic() || ('а'..='я').contains(&ch.to_lowercase().next().unwrap_or(ch)))
            .unwrap_or(false);
        let glued = c["rest"].is_empty()
            && unit_is_latin_or_cyrillic
            && after.map(|ch| ch.is_alphabetic()).unwrap_or(false);
        if glued || is_concentration(&c["rest"]) {
            return whole.to_string();
        }
        count += 1;
        DOSE_MARK.to_string()
    });
    (out.into_owned(), count)
}

/// Does the question ask for a dose? Errs on the side of "yes": the cost of a false
/// positive is quotes without an AI summary.
pub fn is_dose_query(query: &str) -> bool {
    static WORDS: OnceLock<Regex> = OnceLock::new();
    let words = WORDS.get_or_init(|| {
        Regex::new(concat!(
            // Word starts: "acidosis", "sarcoidosis", "ацидоз" must not match.
            r"(?i)(?:^|[^\p{L}])(?:dos(?:e|es|ed|is|ing|age|ages|ages?|en|ed|ering|erung|ierung|ieren|aggi\w*|aj\w*|agem|agens|ificaci\w*|i|ar)|overdos\w*|posolog\w*|dozaj\w*|doz(?:a|e|u|y|aj|ele|ar\w*|ai|ą|ę|ı|lar\w*|owani\w*|ować)?|dawk\w*|dávk\w*|davk\w*|liều|доз\p{L}*|передоз\p{L}*)(?:[^\p{L}]|$)",
            // Compounds and scripts without word boundaries.
            r"|(?:tages|einzel|höchst|maximal|start|erhaltungs|onderhouds)dos|dosering|dosierung",
            r"|剂量|劑量|用量|用法|投与量|投薬量|服用量|ขนาดยา|ปริมาณยา|용량|투여량|खुराक|डोज़?|मात्रा|جرعة|جرعات|الجرعة|מינון|מינונים",
            // "how many mg", "mg/kg".
            r"|(?:mg|mcg|µg|μg|мг|мкг)\s*/\s*(?:kg|кг)|(?:сколько|скільки|how many|how much|wie viel|combien de|cuántos|quanti|ile)\s+(?:mg|ml|mcg|мг|мл|мкг|units|единиц|одиниць)"
        ))
        .expect("dose query pattern")
    });
    words.is_match(query) || mask_doses(query).1 > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_dose_questions_in_many_languages() {
        for q in [
            "amoxicillin dose in children",
            "Dosing of levetiracetam",
            "Яка доза парацетамолу для дитини 10 кг?",
            "дозировка ибупрофена",
            "передозування парацетамолом",
            "сколько мг ибупрофена дать ребёнку",
            "Dosierung von Ibuprofen bei Kindern",
            "Tagesdosis Paracetamol",
            "posologie du paracétamol",
            "dosis de amoxicilina",
            "dosaggio amoxicillina",
            "dawkowanie amoksycyliny",
            "dávkování paracetamolu",
            "parasetamol dozu",
            "小儿阿莫西林剂量",
            "小児のアセトアミノフェン投与量",
            "ขนาดยาพาราเซตามอลในเด็ก",
            "소아 아목시실린 용량",
            "liều paracetamol cho trẻ em",
            "doza de amoxicilină",
            "dosering paracetamol kind",
            "पैरासिटामोल की खुराक",
            "جرعة الباراسيتامول للأطفال",
            "מינון פרצטמול לילדים",
            "is paracetamol 500 mg ok for a 6 year old",
            "adrenaline 10 mcg/kg",
        ] {
            assert!(is_dose_query(q), "missed: {q}");
        }
    }

    #[test]
    fn leaves_other_questions_alone() {
        for q in [
            "first-line treatment of ketoacidosis",
            "sarcoidosis in adolescents",
            "Лечение кетоацидоза у детей",
            "саркоидоз у підлітків",
            "Diagnose der Azidose",
            "diabetik ketoasidoz tedavisi",
            "antibiotics for otitis media",
            "Kawasaki disease criteria",
            "a dozen cases of croup",
            "лікування бронхіоліту",
        ] {
            assert!(!is_dose_query(q), "false alarm: {q}");
        }
    }

    #[test]
    fn masks_doses_written_by_the_model() {
        for t in [
            "Give amoxicillin 90 mg/kg/day in two doses",
            "по 10–15 мг/кг кожні 6 годин",
            "max 1.5 g daily",
            "5 mcg/kg/min",
            "0,1 мл/кг",
            "500毫克",
            "15 mg kg^−1",
            "2 г/сут",
        ] {
            let (out, n) = mask_doses(t);
            assert_eq!(n, 1, "{t} -> {out}");
            assert!(!out.chars().any(|c| c.is_ascii_digit()) || t.contains("6 годин") || t.contains("kg^"), "{t} -> {out}");
        }
        assert_eq!(mask_doses("Give 90 mg/kg/day now").0, format!("Give {DOSE_MARK} now"));
    }

    #[test]
    fn keeps_labs_years_and_ages() {
        for t in [
            "glucose above 200 mg/dL",
            "калий 3.5 ммоль/л",
            "guideline of 2020 г.",
            "5 garçons",
            "children under 12 years",
            "[1] Kawasaki 2021, section 4",
            "38.5 °C for 5 days",
        ] {
            assert_eq!(mask_doses(t), (t.to_string(), 0));
        }
    }
}
