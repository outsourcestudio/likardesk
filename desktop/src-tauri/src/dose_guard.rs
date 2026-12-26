//! The AI model must never be the source of a drug dose: a small local model can state a
//! wrong number convincingly. Dose questions are answered with verbatim quotes only, and
//! any dose the model writes on its own is masked before it reaches the screen.

use regex::{Captures, Regex};
use std::collections::HashSet;
use std::sync::OnceLock;

/// Placeholder the UI replaces with a translated "see the quotes" note.
pub const DOSE_MARK: &str = "⟦dose⟧";

/// Milligrams, micrograms, grams, millilitres and units in the scripts of the UI languages:
/// first the full words ("0.1 одиниць/кг"), which must win over the signs they begin with.
macro_rules! unit_words {
    () => {
        r"milli?gram\p{L}*|mili?gram\p{L}*|miligrám\p{L}*|micro?gram\p{L}*|mi[ck]rogram\p{L}*|mikrogram\p{L}*|mikrográm\p{L}*|millilit\p{L}*|mililit\p{L}*|м[иі]лл?[иі]грам\p{L}*|м[иі]крограм\p{L}*|м[иі]лл?[иі]л[иі]тр\p{L}*|одиниц\p{L}*|единиц\p{L}*|unidad(?:es?)?|unités?|unit(?:à|ate|ăți|ati|ăţi)|einheit(?:en)?|eenhe(?:id|den)|jednost\p{L}*|jednot\p{L}*|ünite\p{L}*|birim\p{L}*|đơn vị|หน่วย|ยูนิต|มิลลิลิตร|यूनिट|इकाई|मिलीग्राम|माइक्रोग्राम|मिलीलीटर|وحد(?:ات|ة)|مليغرام|ملليغرام|مليجرام|ملليجرام|ميكروغرام|ميكروجرام|מיליגרם|מיקרוגרם|מיליליטר|יחיד(?:ות|ה)|단위|유닛|밀리리터"
    };
}
macro_rules! unit_signs {
    () => {
        r"mg|mcg|[µμ]\s?g|ug|ng|g|ml|cc|mmol|mEq|IU|UI|IE|units?|unités?|unidades|unità|einheiten|мг|мкг|мл|ммоль|МО|МЕ|ОД|ЕД|毫克|微克|毫升|单位|ミリグラム|マイクログラム|ミリリットル|単位|มก\.?|มคก\.?|มล\.?|มิลลิกรัม|ไมโครกรัม|मिग्रा|मि\.ग्रा\.?|एमजी|मिलीग्राम|मिली|ملغم|ملغ|مجم|ملجم|مكغ|مل|وحدة|밀리그램|마이크로그램|מ״ג|מ\x22ג|מג|מק״ג|מק\x22ג|מ״ל|מ\x22ל"
    };
}
const UNITS: &str = concat!("(?:", unit_words!(), "|", unit_signs!(), ")");

fn dose_value() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        let num = r"\d+(?:[.,\s]\d+)*";
        // Spaces and Markdown emphasis: the reader sees "**5** mg" as "5 mg". A marker after
        // a line break is a list bullet, not emphasis.
        let gap = r"(?:[^\S\n]*[*_`]+)*\s*";
        Regex::new(&format!(
            r"(?i){num}(?:{gap}(?:-|–|—|~|to|до|a|à|bis){gap}{num})?{gap}(?P<unit>{UNITS}|г\s*/\s*(?:кг|сут|доб|день|м)|г\s+(?:на|кожн|кажд|раз))(?P<rest>(?:{gap}[/·⋅]{gap}[\p{{L}}\d²]+|\s*{UNITS}?\s*kg\s*[-−^⁻]+\s*1)*)"
        ))
        .expect("dose value pattern")
    })
}

fn is_emphasis(c: char) -> bool {
    matches!(c, '*' | '_' | '`')
}

/// Keeps emphasis balanced when a masked dose had one of the two markers inside it:
/// "**5** mg" becomes "**⟦dose⟧**".
fn mark_with_emphasis(before: &str, dose: &str) -> String {
    let markers: Vec<&str> = dose.split(|c| !is_emphasis(c)).filter(|m| !m.is_empty()).collect();
    if markers.len() % 2 == 0 {
        return DOSE_MARK.to_string();
    }
    let marker = markers[0];
    let line = before.rsplit('\n').next().unwrap_or("");
    if line.matches(marker).count() % 2 == 1 {
        format!("{DOSE_MARK}{marker}")
    } else {
        format!("{marker}{DOSE_MARK}")
    }
}

/// Lab results such as "10 mg/dL" or "5 mmol/L" are not doses.
fn is_concentration(rest: &str) -> bool {
    let r: String = rest.chars().filter(|c| !c.is_whitespace() && !is_emphasis(*c)).collect::<String>().to_lowercase();
    ["/dl", "/l", "/дл", "/л", "/mm", "/мм"].iter().any(|p| r.starts_with(p))
}

/// Replaces every dose-like number in the model's text; returns the text and how many.
pub fn mask_doses(text: &str) -> (String, usize) {
    let mut count = 0;
    let out = dose_value().replace_all(text, |c: &Captures| {
        let whole = &c[0];
        if !is_dose(text, c) {
            return whole.to_string();
        }
        count += 1;
        mark_with_emphasis(&text[..c.get(0).unwrap().start()], whole)
    });
    (out.into_owned(), count)
}

/// The doses written in the text, value and unit together, in one spelling: "0,5 mg" is "0.5mg".
pub fn dose_values(text: &str) -> HashSet<String> {
    dose_value()
        .captures_iter(text)
        .filter(|c| is_dose(text, c))
        .map(|c| {
            c[0].to_lowercase()
                .chars()
                .filter(|ch| !ch.is_whitespace() && !is_emphasis(*ch))
                .map(|ch| if ch == ',' { '.' } else { ch })
                .collect()
        })
        .collect()
}

fn is_dose(text: &str, c: &Captures) -> bool {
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
    !glued && !is_concentration(&c["rest"])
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
    fn masks_units_written_as_words() {
        for dose in [
            "0.1 Одиниць/кг/год", "0,05 одиниці/кг", "0,1 единицы/кг/ч", "10 міліграмів", "10 миллиграммов", "5 мікрограмів/кг",
            "2 мілілітри", "10 milligrams", "5 micrograms/kg", "10 millilitres", "0.1 units/kg/h", "0,1 unité/kg/h",
            "10 milligrammes", "0,1 unidades/kg", "1 unidad/kg", "10 miligramos", "5 microgramos", "0,1 unità/kg", "10 milligrammi", "0,1 Einheiten/kg", "1 Einheit/kg",
            "10 Milligramm", "0,1 eenheden/kg", "0,1 jednostki/kg", "10 miligramów", "0,1 jednotky/kg", "10 miligramů",
            "0,1 единици/кг", "0,1 unități/kg", "10 miligrame", "0,1 ünite/kg", "10 miligram", "0,1 đơn vị/kg",
            "0.1 หน่วย/กก", "10 มิลลิกรัม", "0.1 यूनिट/किग्रा", "10 मिलीग्राम", "0.1 وحدات/كغ", "10 ملليغرام",
            "0.1 יחידות/ק״ג", "10 מיליגרם", "0.1 단위/kg", "10 밀리그램", "0.1单位/kg", "0.1単位/kg", "10ミリグラム",
        ] {
            let (masked, n) = mask_doses(&format!("x {dose}."));
            assert_eq!(n, 1, "missed: {dose} -> {masked}");
            let left = masked.replace(DOSE_MARK, "");
            assert!(!left.contains(|c: char| c.is_ascii_digit()), "left over: {dose} -> {masked}");
        }
        for text in ["2 однакові групи", "3 united centres", "5 jednoznacznych kryteriów", "3 miles", "4 міліметри"] {
            assert_eq!(mask_doses(text), (text.to_string(), 0));
        }
    }

    #[test]
    fn emphasis_does_not_hide_a_dose() {
        for (text, expected) in [
            ("give **5** mg/kg daily", "give **⟦dose⟧** daily"),
            ("give 5 **mg** daily", "give **⟦dose⟧** daily"),
            ("give `5` mg daily", "give `⟦dose⟧` daily"),
            ("give **5 mg/kg** daily", "give **⟦dose⟧** daily"),
            ("give **5**–**10** mg daily", "give **⟦dose⟧** daily"),
            ("по __10__ мг/кг", "по __⟦dose⟧__"),
            ("give 5 *mg*/kg daily", "give ⟦dose⟧ daily"),
            ("give 5 µ g daily", "give ⟦dose⟧ daily"),
        ] {
            assert_eq!(mask_doses(text), (expected.to_string(), 1), "{text}");
        }
        for text in ["глюкоза **200** mg/dL", "**3.0** ммоль/л", "рівень 200 **мг**/дл", "stage 5\n* G protein"] {
            assert_eq!(mask_doses(text), (text.to_string(), 0));
        }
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
