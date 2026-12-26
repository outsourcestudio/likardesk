//! Saves a library document as one self-contained HTML file: opens in any browser,
//! offline, and can be printed to PDF from there.

use crate::db::{DocDetail, DocSummary};
use html_escape::{encode_double_quoted_attribute as attr, encode_text as esc};

const STYLE: &str = "body{max-width:46rem;margin:2rem auto;padding:0 1rem;font:16px/1.6 system-ui,sans-serif;color:#111;background:#fff}\
h2{line-height:1.25}h3{margin-top:2rem}.reader-table{overflow-x:auto}table{border-collapse:collapse;font-size:.88rem}\
th,td{border:1px solid #bbb;padding:5px 8px;text-align:start;vertical-align:top}.source{margin-top:3rem;padding-top:1rem;border-top:1px solid #bbb;font-size:.88rem}";

/// The licences require the source and the licence to travel with the text.
fn source_note(doc: &DocSummary) -> String {
    let mut parts = vec![esc(&doc.title).into_owned()];
    let journal: Vec<String> = [Some(doc.journal.clone()), doc.year.map(|y| y.to_string())]
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty())
        .collect();
    if !journal.is_empty() {
        parts.push(esc(&journal.join(", ")).into_owned());
    }
    if doc.source_url.starts_with("https://") {
        parts.push(format!("<a href=\"{}\">{}</a>", attr(&doc.source_url), esc(&doc.source_url)));
    }
    if doc.license_url.starts_with("https://") {
        parts.push(format!("<a href=\"{}\">{}</a>", attr(&doc.license_url), esc(&doc.license)));
    } else if !doc.license.is_empty() {
        parts.push(esc(&doc.license).into_owned());
    }
    parts.join("<br>")
}

pub fn document_page(doc: &DocDetail) -> String {
    format!(
        "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\">\n\
         <title>{}</title>\n<style>{STYLE}</style>\n</head>\n<body>\n{}\n<p class=\"source\">{}</p>\n</body>\n</html>\n",
        esc(&doc.summary.title),
        doc.full_html,
        source_note(&doc.summary),
    )
}

/// "DKA/HHS Consensus 2024" -> "DKA-HHS Consensus 2024.html", valid on every system.
pub fn file_name(doc: &DocSummary) -> String {
    let name: String = doc
        .short
        .chars()
        .map(|c| if c.is_control() || r#"/\:*?"<>|"#.contains(c) { '-' } else { c })
        .take(100)
        .collect();
    let name = name.trim_matches(|c: char| c == '.' || c.is_whitespace());
    format!("{}.html", if name.is_empty() { "document" } else { name })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc() -> DocDetail {
        DocDetail {
            summary: DocSummary {
                doc_id: "1".into(),
                pack_id: None,
                source_type: "pmc".into(),
                short: "DKA/HHS Consensus 2024".into(),
                title: "Crises in <adults>".into(),
                year: Some(2024),
                condition: String::new(),
                journal: "Diabetologia".into(),
                license: "CC-BY-4.0".into(),
                license_url: "https://creativecommons.org/licenses/by/4.0/".into(),
                source_url: "https://pmc.ncbi.nlm.nih.gov/articles/PMC1/".into(),
                local_path: None,
                n_chunks: 1,
                created_at: String::new(),
            },
            full_html: "<article><p>Глюкоза ≥11.1</p></article>".into(),
        }
    }

    #[test]
    fn page_keeps_the_text_source_and_licence() {
        let page = document_page(&doc());
        for part in [
            "<p>Глюкоза ≥11.1</p>",
            "<title>Crises in &lt;adults&gt;</title>",
            "Diabetologia, 2024",
            "href=\"https://pmc.ncbi.nlm.nih.gov/articles/PMC1/\"",
            "href=\"https://creativecommons.org/licenses/by/4.0/\">CC-BY-4.0<",
        ] {
            assert!(page.contains(part), "missing {part}");
        }
    }

    #[test]
    fn file_names_are_valid_everywhere() {
        let mut d = doc().summary;
        assert_eq!(file_name(&d), "DKA-HHS Consensus 2024.html");
        d.short = " ..".into();
        assert_eq!(file_name(&d), "document.html");
    }

    // LD_DB=library.sqlite3 LD_OUT_DIR=folder cargo test real_library -- --ignored
    #[test]
    #[ignore]
    fn real_library_exports_every_document() {
        let db = crate::db::LibraryDb::open(std::path::Path::new(&std::env::var("LD_DB").unwrap())).unwrap();
        let out = std::path::PathBuf::from(std::env::var("LD_OUT_DIR").unwrap());
        let docs = db.list_documents().unwrap();
        for d in &docs {
            let detail = db.get_document(&d.doc_id).unwrap();
            std::fs::write(out.join(file_name(d)), document_page(&detail)).unwrap();
        }
        assert_eq!(std::fs::read_dir(&out).unwrap().count(), docs.len());
    }
}
