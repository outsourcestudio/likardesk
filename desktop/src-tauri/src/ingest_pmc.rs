use reqwest::Client;
use roxmltree::{Document, Node};

#[derive(Debug, Clone)]
pub struct ParsedTextChunk {
    pub section: String,
    pub page_num: Option<i32>,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct ParsedArticle {
    pub chunks: Vec<ParsedTextChunk>,
    pub full_html: String,
}

pub async fn fetch_and_parse_pmc(
    client: &Client,
    xml_api_url: &str,
    title: &str,
    short: &str,
    license: &str,
    source_url: &str,
) -> Result<ParsedArticle, String> {
    let resp = client
        .get(xml_api_url)
        .header("User-Agent", "LikarDesk/0.1 (Open-Source Offline Medical Literature Navigator)")
        .send()
        .await
        .map_err(|e| format!("Не вдалося завантажити XML з Europe PMC: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("Europe PMC повернув HTTP {}", resp.status()));
    }

    let xml_str = resp
        .text()
        .await
        .map_err(|e| format!("Помилка читання XML: {}", e))?;

    parse_jats_xml(&xml_str, title, short, license, source_url)
}

pub fn parse_jats_xml(
    xml_str: &str,
    fallback_title: &str,
    short: &str,
    license: &str,
    source_url: &str,
) -> Result<ParsedArticle, String> {
    let doc = Document::parse(xml_str).map_err(|e| format!("Помилка розбору JATS XML: {}", e))?;
    let root = doc.root_element();

    let mut sections: Vec<(String, Vec<String>)> = Vec::new();

    // 1. Abstract
    if let Some(abs) = root.descendants().find(|n| n.has_tag_name("abstract")) {
        let mut paras = Vec::new();
        for p in abs.descendants().filter(|n| n.has_tag_name("p")) {
            let txt = clean_ws(&collect_text(p));
            if txt.len() >= 40 {
                paras.push(txt);
            }
        }
        if !paras.is_empty() {
            sections.push(("Abstract".to_string(), paras));
        }
    }

    // 2. Body sections
    if let Some(body) = root.descendants().find(|n| n.has_tag_name("body")) {
        collect_sections(body, "", &mut sections);
    }

    if sections.is_empty() {
        return Err("У XML-файлі статті не знайдено текстових розділів.".to_string());
    }

    let mut chunks: Vec<ParsedTextChunk> = Vec::new();
    let mut html_parts: Vec<String> = Vec::new();

    html_parts.push(format!(
        "<article class=\"reader-article\"><h2>{}</h2><p class=\"reader-meta\"><strong>{}</strong> · Ліцензія: {} · <a href=\"{}\" target=\"_blank\" rel=\"noopener\">Оригінал на PMC</a></p>",
        html_escape::encode_text(fallback_title),
        html_escape::encode_text(short),
        html_escape::encode_text(license),
        html_escape::encode_double_quoted_attribute(source_url),
    ));

    for (sec_title, paras) in &sections {
        html_parts.push(format!(
            "<h3>{}</h3>",
            html_escape::encode_text(sec_title)
        ));
        for p in paras {
            html_parts.push(format!("<p>{}</p>", html_escape::encode_text(p)));
        }

        for chunk_text in chunk_paragraphs(paras, 1100, 180) {
            let formatted = format!("[{} — {}] {}", short, sec_title, chunk_text);
            chunks.push(ParsedTextChunk {
                section: sec_title.clone(),
                page_num: None,
                text: formatted,
            });
        }
    }

    html_parts.push("</article>".to_string());

    // Cap extreme length articles cleanly to keep local index snappy
    if chunks.len() > 80 {
        chunks.truncate(80);
    }

    Ok(ParsedArticle {
        chunks,
        full_html: html_parts.join("\n"),
    })
}

fn collect_sections(node: Node<'_, '_>, prefix: &str, out: &mut Vec<(String, Vec<String>)>) {
    let mut direct_paras = Vec::new();
    let mut sec_title = String::new();

    for child in node.children() {
        if child.has_tag_name("title") && sec_title.is_empty() {
            sec_title = clean_ws(&collect_text(child));
        } else if child.has_tag_name("p") {
            let txt = clean_ws(&collect_text(child));
            if txt.len() >= 45 {
                direct_paras.push(txt);
            }
        }
    }

    let full_title = match (prefix.is_empty(), sec_title.is_empty()) {
        (true, true) => "Main text".to_string(),
        (true, false) => sec_title.clone(),
        (false, true) => prefix.to_string(),
        (false, false) => format!("{} / {}", prefix, sec_title),
    };

    if !direct_paras.is_empty() {
        out.push((full_title.clone(), direct_paras));
    }

    for child in node.children() {
        if child.has_tag_name("sec") {
            let next_prefix = if sec_title.is_empty() { prefix } else { &full_title };
            collect_sections(child, next_prefix, out);
        }
    }
}

fn collect_text(node: Node<'_, '_>) -> String {
    let mut s = String::new();
    for desc in node.descendants() {
        if let Some(t) = desc.text() {
            s.push_str(t);
            s.push(' ');
        }
    }
    s
}

pub fn clean_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn chunk_paragraphs(paras: &[String], target_chars: usize, min_chars: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();

    for p in paras {
        if p.len() > target_chars * 2 {
            // Split very long paragraph by sentences
            if !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
            let mut buf = String::new();
            for sentence in p.split_inclusive(". ") {
                if buf.len() + sentence.len() > target_chars && buf.len() >= min_chars {
                    out.push(std::mem::take(&mut buf).trim().to_string());
                }
                buf.push_str(sentence);
            }
            if !buf.trim().is_empty() {
                out.push(buf.trim().to_string());
            }
            continue;
        }

        if !current.is_empty() && current.len() + p.len() + 1 > target_chars && current.len() >= min_chars {
            out.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push('\n');
        }
        current.push_str(p);
    }

    if !current.trim().is_empty() {
        out.push(current.trim().to_string());
    }
    out
}
