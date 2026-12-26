//! "And in children?" means nothing to the search on its own. The model rewrites a follow-up
//! into a complete question, which the physician sees and which is then asked like any other.
//! The previous answer only helps to understand the follow-up: it never reaches the prompt
//! that writes the next answer, so a mistake in it cannot be carried on.

use crate::dose_guard::{dose_values, is_dose_query};
use regex::Regex;
use serde::Deserialize;
use std::collections::HashSet;
use std::sync::OnceLock;

const RECENT_QUESTIONS: usize = 3;
const ANSWER_CHARS: usize = 1500;
const MAX_QUESTION_CHARS: usize = 400;

#[derive(Debug, Clone, Deserialize)]
pub struct Turn {
    pub question: String,
    /// Empty when only quotes were shown.
    pub answer: String,
}

pub const SYSTEM: &str = "You turn a physician's follow-up into one complete question that can be understood without the conversation.\n\
    Fill in, in this order:\n\
    'subject': the disease, drug or procedure the follow-up is about. If the follow-up names one, use that one and forget the old one; otherwise take it from the last question. Only its name, without words like treatment or diagnosis.\n\
    'patients': the patient group. If the follow-up names one, use that one; otherwise the one of the last question; empty if there is none or the subject is new.\n\
    'aspect': what is asked about the subject: criteria, treatment, prevention, dose, side effects and so on. If the follow-up names one, it replaces the old one; otherwise keep the one of the last question.\n\
    'question': one natural question about this aspect of this subject, in the language of the follow-up. It must name the subject, and must not mention an old aspect that was replaced. If the follow-up is already complete, repeat it.\n\
    Do not answer. Do not add facts, numbers or conditions that the physician did not mention.\n\
    EXAMPLES after the question 'Symptoms of hypothyroidism in adults':\n\
    'and treatment?' -> subject 'hypothyroidism', patients 'adults', aspect 'treatment', question 'What is the treatment of hypothyroidism in adults?'\n\
    'and in the elderly?' -> subject 'hypothyroidism', patients 'the elderly', aspect 'symptoms', question 'What are the symptoms of hypothyroidism in the elderly?'\n\
    'How is gout diagnosed?' -> subject 'gout', patients '', aspect 'diagnosis', question 'How is gout diagnosed?'";

/// Naming the subject and the aspect first keeps a small model from mixing the old question
/// into the new one.
pub fn reply_schema() -> serde_json::Value {
    let text = serde_json::json!({ "type": "string" });
    serde_json::json!({
        "type": "object",
        "properties": { "subject": text, "patients": text, "aspect": text, "question": text },
        "required": ["subject", "patients", "aspect", "question"]
    })
}

fn recent(turns: &[Turn]) -> &[Turn] {
    &turns[turns.len().saturating_sub(RECENT_QUESTIONS)..]
}

pub fn prompt(turns: &[Turn], followup: &str) -> String {
    let mut out = String::from("CONVERSATION:\n");
    let turns = recent(turns);
    for (i, t) in turns.iter().enumerate() {
        out.push_str(&format!("Physician: {}\n", t.question.trim()));
        if i + 1 == turns.len() && !t.answer.trim().is_empty() {
            let answer: String = t.answer.trim().chars().take(ANSWER_CHARS).collect();
            out.push_str(&format!("Assistant: {answer}\n"));
        }
    }
    out.push_str(&format!("\nFOLLOW-UP:\n{}", followup.trim()));
    out
}

/// The beginnings of the words: their endings change with the case.
fn stems(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() > 1)
        .map(|w| w.chars().take(5).collect())
        .collect()
}

fn same_words(a: &str, b: &str) -> bool {
    let words = |s: &str| s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect::<Vec<_>>();
    words(a) == words(b)
}

fn names(text: &str, subject: &str) -> bool {
    let text = text.to_lowercase();
    stems(subject).iter().any(|w| text.contains(w))
}

fn numbers(text: &str) -> HashSet<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\d+(?:[.,]\d+)?").expect("number pattern"))
        .find_iter(text)
        .map(|m| m.as_str().replace(',', "."))
        .collect()
}

/// Everything the physician asked, without the AI answers.
fn physician_text(turns: &[Turn], followup: &str) -> String {
    recent(turns).iter().map(|t| t.question.as_str()).chain([followup]).collect::<Vec<_>>().join("\n")
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Reply {
    subject: String,
    patients: String,
    aspect: String,
    question: String,
}

/// Must the complete question be about a dose? Yes, if the follow-up asks for one. After a
/// question about a dose also yes, until the physician's own words name another aspect:
/// "and for newborns?" does not, "and side effects?" does, and so does a question that is
/// already complete: "What is gout?".
fn must_ask_for_dose(reply: &Reply, turns: &[Turn], followup: &str) -> bool {
    if is_dose_query(followup) {
        return true;
    }
    let already_complete = same_words(&reply.question, followup) && !names(&reply.patients, &reply.subject);
    let followup = followup.to_lowercase();
    let aspect = stems(&reply.aspect);
    let new_aspect = !aspect.is_empty()
        && aspect.iter().all(|w| followup.contains(w))
        && !names(&reply.patients, &reply.aspect)
        && !names(&reply.subject, &reply.aspect);
    turns.last().is_some_and(|t| is_dose_query(&t.question)) && !new_aspect && !already_complete
}

/// The complete question from the model's reply. A reply that is broken, does not name its
/// subject, loses the word "dose" or has a number or a dose that the physician did not write
/// is dropped: the previous question and the follow-up are joined instead.
pub fn complete(reply: &str, turns: &[Turn], followup: &str) -> String {
    let followup = followup.trim();
    let reply: Reply = serde_json::from_str(reply).unwrap_or_default();
    let question = reply.question.split_whitespace().collect::<Vec<_>>().join(" ");
    let physician = physician_text(turns, followup);

    let usable = !question.is_empty()
        && names(&question, &reply.subject)
        && question.chars().count() <= MAX_QUESTION_CHARS.max(followup.chars().count())
        && numbers(&question).is_subset(&numbers(&physician))
        && dose_values(&question).is_subset(&dose_values(&physician))
        && (is_dose_query(&question) || !must_ask_for_dose(&reply, turns, followup));
    if usable {
        return question;
    }
    match turns.last() {
        Some(last) => format!("{} {followup}", last.question.trim()),
        None => followup.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(question: &str, answer: &str) -> Turn {
        Turn { question: question.into(), answer: answer.into() }
    }

    fn reply(subject: &str, question: &str) -> String {
        serde_json::json!({ "subject": subject, "question": question }).to_string()
    }

    #[test]
    fn uses_the_complete_question() {
        let turns = [turn("Які критерії ДКА при глюкозі 11,1 ммоль/л?", "Кетони ≥3 ммоль/л")];
        for q in ["Які критерії ДКА у дітей?", "Чому поріг глюкози при ДКА 11.1 ммоль/л?"] {
            assert_eq!(complete(&reply("діабетичний кетоацидоз (ДКА)", q), &turns, "а у дітей?"), q);
        }
    }

    #[test]
    fn joins_the_questions_when_the_reply_cannot_be_trusted() {
        let turns = [turn("Лікування отиту амоксициліном", "")];
        for (bad, followup) in [
            ("not json".to_string(), "а у дітей?"),
            (reply("", ""), "а у дітей?"),
            (reply("отит", "А у дітей?"), "а у дітей?"), // subject lost
            (reply("отит", "Чи давати амоксицилін 500 мг при отиті?"), "а у дітей?"), // invented number
            (reply("отит", "Амоксицилін при отиті"), "а яка доза?"),              // lost the dose
            (reply("отит", &"отит".repeat(101)), "а у дітей?"),
        ] {
            let q = complete(&bad, &turns, followup);
            assert_eq!(q, format!("Лікування отиту амоксициліном {followup}"));
            assert_eq!(is_dose_query(&q), is_dose_query(followup));
        }
    }

    fn slots(subject: &str, patients: &str, aspect: &str, question: &str) -> String {
        serde_json::json!({ "subject": subject, "patients": patients, "aspect": aspect, "question": question }).to_string()
    }

    #[test]
    fn a_dose_question_stays_one_until_the_physician_changes_the_aspect() {
        let turns = [turn("What is the dose of amoxicillin in children?", "")];
        for (patients, aspect, question) in [
            ("newborns", "dose", "Amoxicillin for newborns"),
            ("newborns", "treatment", "Amoxicillin treatment for newborns"),
            ("newborns", "newborns", "Amoxicillin for newborns"),
            ("newborns", "use in newborns", "Amoxicillin for newborns"),
            ("newborns", "", "Amoxicillin for newborns"),
        ] {
            let q = complete(&slots("amoxicillin", patients, aspect, question), &turns, "and for newborns?");
            assert_eq!(q, "What is the dose of amoxicillin in children? and for newborns?", "aspect {aspect:?}");
            assert!(is_dose_query(&q));
        }
        let q = "What are the side effects of amoxicillin in children?";
        assert_eq!(complete(&slots("amoxicillin", "children", "side effects", q), &turns, "and side effects?"), q);
        let q = "What is gout?";
        assert_eq!(complete(&slots("gout", "", "definition", q), &turns, q), q);
        // Repeating a follow-up that is not complete does not count.
        for subject in ["amoxicillin", "newborns"] {
            let q = complete(&slots(subject, "newborns", "treatment", "And for newborns?"), &turns, "and for newborns?");
            assert!(is_dose_query(&q), "subject {subject}");
        }
    }

    #[test]
    fn numbers_and_doses_come_only_from_the_physician() {
        let turns = [turn("Treatment of otitis for 5 days", "Amoxicillin 80 mg/kg [1].")];
        for bad in ["Is 80 mg/kg right for otitis?", "Otitis: why 80?", "Is 5 mg right for otitis?"] {
            assert_eq!(complete(&reply("otitis", bad), &turns, "is that right?"), "Treatment of otitis for 5 days is that right?");
        }
        let q = "Is 0.5 mg right for otitis for 5 days?";
        assert_eq!(complete(&reply("otitis", q), &turns, "is 0,5mg right?"), q);
    }

    #[test]
    fn schema_asks_for_the_subject_before_the_question() {
        let schema = reply_schema().to_string();
        let at = |field: &str| schema.find(&format!("\"{field}\":")).unwrap();
        assert!(at("subject") < at("patients") && at("patients") < at("aspect") && at("aspect") < at("question"));
    }

    #[test]
    fn prompt_keeps_recent_questions_and_only_the_last_answer() {
        let turns: Vec<Turn> = (1..=4).map(|i| turn(&format!("Q{i}"), &format!("A{i}"))).collect();
        assert_eq!(
            prompt(&turns, " more? "),
            "CONVERSATION:\nPhysician: Q2\nPhysician: Q3\nPhysician: Q4\nAssistant: A4\n\nFOLLOW-UP:\nmore?"
        );
    }
}
