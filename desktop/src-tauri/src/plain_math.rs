//! The model sometimes writes symbols and numbers as LaTeX: `$\ge$ 11.1`, `$5 \text{ mg}$`.
//! Turns that into plain text, so that a physician can read it and the dose filter can see it.

use regex::{Captures, Regex};
use std::sync::OnceLock;

fn symbol(command: &str) -> Option<&'static str> {
    Some(match command {
        "ge" | "geq" | "geqslant" => "≥",
        "le" | "leq" | "leqslant" => "≤",
        "gt" => ">",
        "lt" => "<",
        "ne" | "neq" => "≠",
        "approx" => "≈",
        "sim" => "~",
        "pm" => "±",
        "times" => "×",
        "cdot" => "·",
        "div" => "÷",
        "to" | "rightarrow" => "→",
        "leftarrow" => "←",
        "uparrow" => "↑",
        "downarrow" => "↓",
        "infty" => "∞",
        "circ" | "degree" => "°",
        "alpha" => "α",
        "beta" => "β",
        "gamma" => "γ",
        "delta" => "δ",
        "Delta" => "Δ",
        "epsilon" | "varepsilon" => "ε",
        "kappa" => "κ",
        "lambda" => "λ",
        "mu" => "µ",
        "sigma" => "σ",
        "omega" => "ω",
        "quad" | "qquad" => " ",
        "left" | "right" => "",
        _ => return None,
    })
}

fn convert(math: &str) -> String {
    static WRAPPER: OnceLock<Regex> = OnceLock::new();
    static FRACTION: OnceLock<Regex> = OnceLock::new();
    static COMMAND: OnceLock<Regex> = OnceLock::new();
    static SCRIPT: OnceLock<Regex> = OnceLock::new();
    static SPACE: OnceLock<Regex> = OnceLock::new();
    let wrapper = WRAPPER.get_or_init(|| {
        Regex::new(r"\\(?:text|mathrm|mathbf|mathit|textbf|textit|operatorname)\s*\{([^{}]*)\}").unwrap()
    });
    let fraction = FRACTION.get_or_init(|| Regex::new(r"\\[dt]?frac\s*\{([^{}]*)\}\s*\{([^{}]*)\}").unwrap());
    let command = COMMAND.get_or_init(|| Regex::new(r"\\([A-Za-z]+)(\s*)").unwrap());
    let script = SCRIPT.get_or_init(|| Regex::new(r"([_^])\{([^{}]*)\}|_(\w)").unwrap());
    let space = SPACE.get_or_init(|| Regex::new(r"\\[,;:! ]|~").unwrap());

    // Commands first: unwrapping `\mu\text{g}` first would glue them into `\mug`
    let s = command.replace_all(math, |c: &Captures| match symbol(&c[1]) {
        // The space only ends the command: `\mu g` is "µg". Around ≥ or × it is kept to read well
        Some(letter) if letter.chars().any(char::is_alphabetic) => letter.to_string(),
        Some(sign) => format!("{sign}{}", &c[2]),
        None => c[0].to_string(),
    });
    let s = wrapper.replace_all(&s, "$1");
    let s = fraction.replace_all(&s, "$1/$2");
    let s = script.replace_all(&s, |c: &Captures| match c.get(1).map(|m| m.as_str()) {
        Some("^") if &c[2] == "°" => "°".to_string(),
        Some("^") => format!("^{}", &c[2]),
        Some(_) => c[2].to_string(),
        None => c[3].to_string(),
    });
    let s = space.replace_all(&s, " ");
    s.replace("\\%", "%").replace("^°", "°").trim().to_string()
}

pub fn plain_math(text: &str) -> String {
    static SPAN: OnceLock<Regex> = OnceLock::new();
    static NUMBER: OnceLock<Regex> = OnceLock::new();
    let span = SPAN.get_or_init(|| Regex::new(r"\$\$([^$]+)\$\$|\$([^$\n]+)\$|\\\((.+?)\\\)|(?s:\\\[(.+?)\\\])").unwrap());
    let number = NUMBER.get_or_init(|| Regex::new(r"^\s*[<>=]?\s*\d[\d.,\s–-]*$").unwrap());

    span.replace_all(text, |c: &Captures| {
        let math = (1..=4).find_map(|i| c.get(i)).map_or("", |m| m.as_str());
        // "costs $100 and $200" is money, not a formula
        let is_formula = c.get(2).is_none() || math.contains(['\\', '^', '_']) || number.is_match(math);
        if is_formula { convert(math) } else { c[0].to_string() }
    })
    .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dose_guard::mask_doses;

    #[test]
    fn converts_what_the_model_writes() {
        for (latex, plain) in [
            (r"глюкози $\ge$ 11.1 ммоль/л", "глюкози ≥ 11.1 ммоль/л"),
            (r"$\beta$-гідроксибутиру $\ge$ 3 ммоль/л", "β-гідроксибутиру ≥ 3 ммоль/л"),
            (r"$\text{pH} < 7.3$ та $\text{HCO}_3^-$", "pH < 7.3 та HCO3^-"),
            (r"$38.3^{\circ}\text{C}$", "38.3°C"),
            (r"\(\text{HbA}_{1c} \geq 6.5\%\)", "HbA1c ≥ 6.5%"),
            (r"$0.5 \times 10^{9}/\text{L}$", "0.5 × 10^9/L"),
            (r"$$\frac{a}{b}$$", "a/b"),
        ] {
            assert_eq!(plain_math(latex), plain);
        }
    }

    #[test]
    fn leaves_ordinary_text_alone() {
        for s in ["costs $100 and $200 per year", "HLA-A*02:01 [1, 4]", "a_b and 10^9", "5 $", "⟦dose⟧"] {
            assert_eq!(plain_math(s), s);
        }
    }

    #[test]
    fn a_dose_written_as_a_formula_is_still_masked() {
        for s in [r"give $5 \text{ mg/kg}$ daily", r"give $5$ mg/kg daily", r"дайте $10\,\text{мг}$", r"$5\,\mu\text{g/kg}$", r"$5\ \mu g$", r"5 $\mu$g", r"$\mathbf{5}\ \mathrm{mg}$"] {
            let (masked, count) = mask_doses(&plain_math(s));
            assert_eq!(count, 1, "{masked}");
        }
    }
}
