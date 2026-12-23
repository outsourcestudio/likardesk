use crate::ingest_pmc::{chunk_paragraphs, clean_ws, ParsedTextChunk};
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, Serialize)]
pub struct EphemeralCaseDoc {
    pub file_name: String,
    pub text: String,
    pub chars: usize,
    pub truncated: bool,
    pub is_likely_scan: bool,
}

/// Extract text from a PDF/TXT/MD file purely into RAM (never persisted to SQLite).
pub fn extract_ephemeral_case_file(path: &Path) -> Result<EphemeralCaseDoc, String> {
    let parsed = parse_local_file(path)?;
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("case_file")
        .to_string();

    let combined = parsed
        .chunks
        .iter()
        .map(|c| c.text.as_str())
        .collect::<Vec<_>>()
        .join("\n\n");

    const MAX_CHARS: usize = 16000;
    let total_chars = combined.chars().count();
    let truncated = total_chars > MAX_CHARS;
    let text: String = if truncated {
        combined.chars().take(MAX_CHARS).collect()
    } else {
        combined
    };
    let chars = text.chars().count();

    Ok(EphemeralCaseDoc {
        file_name,
        text,
        chars,
        truncated,
        is_likely_scan: parsed.is_likely_scan,
    })
}

#[derive(Debug, Clone)]
pub struct LocalDocParsed {
    pub title: String,
    pub short: String,
    pub source_type: String,
    pub chunks: Vec<ParsedTextChunk>,
    pub full_html: String,
    pub is_likely_scan: bool,
}

pub fn parse_local_file(path: &Path) -> Result<LocalDocParsed, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Документ")
        .to_string();

    let short: String = stem.chars().take(42).collect();

    match ext.as_str() {
        "pdf" => parse_pdf_file(path, &stem, &short),
        "txt" | "md" => parse_text_file(path, &stem, &short, &ext),
        _ => Err(format!(
            "Формат .{} поки не підтримується (підтримуються .pdf, .txt, .md).",
            ext
        )),
    }
}

fn parse_pdf_file(path: &Path, title: &str, short: &str) -> Result<LocalDocParsed, String> {
    let pages = pdf_extract::extract_text_by_pages(path)
        .map_err(|e| format!("Не вдалося прочитати PDF '{}': {}", title, e))?;

    let page_count = pages.len();
    let total_chars: usize = pages.iter().map(|p| clean_ws(p).len()).sum();
    let avg_chars = if page_count > 0 {
        total_chars / page_count
    } else {
        0
    };

    if total_chars < 60 {
        return Err(format!(
            "Файл '{}' схожий на скан (зображення без текстового шару: знайдено лише {} символів на {} стор.). Додайте PDF із текстовим шаром.",
            title, total_chars, page_count
        ));
    }

    let is_likely_scan = avg_chars < 80;
    let mut chunks = Vec::new();
    let mut html_parts = vec![format!(
        "<article class=\"reader-article\"><h2>{}</h2><p class=\"reader-meta\">Особистий PDF-документ · {} стор. · Локальний файл (не передається в інтернет)</p>",
        html_escape::encode_text(title),
        page_count
    )];

    for (idx, raw_page) in pages.iter().enumerate() {
        let page_num = (idx + 1) as i32;
        let paras: Vec<String> = raw_page
            .split("\n\n")
            .map(|p| clean_ws(p))
            .filter(|p| p.len() >= 30)
            .collect();

        if paras.is_empty() {
            let fallback = clean_ws(raw_page);
            if fallback.len() >= 30 {
                html_parts.push(format!(
                    "<h3>Сторінка {}</h3><p>{}</p>",
                    page_num,
                    html_escape::encode_text(&fallback)
                ));
                for piece in chunk_paragraphs(&[fallback], 1100, 180) {
                    chunks.push(ParsedTextChunk {
                        section: format!("Стор. {}", page_num),
                        page_num: Some(page_num),
                        text: format!("[{} · стор. {}] {}", short, page_num, piece),
                    });
                }
            }
            continue;
        }

        html_parts.push(format!("<h3>Сторінка {}</h3>", page_num));
        for p in &paras {
            html_parts.push(format!("<p>{}</p>", html_escape::encode_text(p)));
        }

        for piece in chunk_paragraphs(&paras, 1100, 180) {
            chunks.push(ParsedTextChunk {
                section: format!("Стор. {}", page_num),
                page_num: Some(page_num),
                text: format!("[{} · стор. {}] {}", short, page_num, piece),
            });
        }
    }

    html_parts.push("</article>".to_string());

    Ok(LocalDocParsed {
        title: title.to_string(),
        short: short.to_string(),
        source_type: "user_pdf".to_string(),
        chunks,
        full_html: html_parts.join("\n"),
        is_likely_scan,
    })
}

fn parse_text_file(
    path: &Path,
    title: &str,
    short: &str,
    ext: &str,
) -> Result<LocalDocParsed, String> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| format!("Не вдалося прочитати файл '{}': {}", title, e))?;

    let paras: Vec<String> = raw
        .split("\n\n")
        .map(|p| clean_ws(p))
        .filter(|p| p.len() >= 25)
        .collect();

    if paras.is_empty() {
        return Err(format!("Файл '{}' не містить достатньо тексту.", title));
    }

    let mut html_parts = vec![format!(
        "<article class=\"reader-article\"><h2>{}</h2><p class=\"reader-meta\">Особистий документ (.{}) · Локальний файл</p>",
        html_escape::encode_text(title),
        html_escape::encode_text(ext)
    )];
    for p in &paras {
        html_parts.push(format!("<p>{}</p>", html_escape::encode_text(p)));
    }
    html_parts.push("</article>".to_string());

    let chunks = chunk_paragraphs(&paras, 1100, 180)
        .into_iter()
        .enumerate()
        .map(|(i, piece)| ParsedTextChunk {
            section: format!("Фрагмент {}", i + 1),
            page_num: None,
            text: format!("[{}] {}", short, piece),
        })
        .collect();

    Ok(LocalDocParsed {
        title: title.to_string(),
        short: short.to_string(),
        source_type: "user_text".to_string(),
        chunks,
        full_html: html_parts.join("\n"),
        is_likely_scan: false,
    })
}
