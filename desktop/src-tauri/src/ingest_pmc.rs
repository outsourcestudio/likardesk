use crate::jats_tables::collect_tables;
use reqwest::Client;
use roxmltree::{Document, Node, ParsingOptions};
use std::time::Duration;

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

/// Back matter at the top level of an article, unless it has sections of its own.
/// Inside a topic these headings carry clinical text.
const SKIP_TOP_HEADINGS: &[&str] = &["supplementary information", "additional information"];

/// Shorter sections say nothing on their own ("None.", "Not applicable.").
const MIN_SECTION_LEN: usize = 20;

const SKIP_HEADINGS: &[&str] = &[
    "references",
    "acknowledgements",
    "acknowledgments",
    "funding",
    "author contributions",
    "authors' contributions",
    "competing interests",
    "conflict of interest",
    "conflicts of interest",
    "declarations",
    "ethics approval and consent to participate",
    "consent for publication",
    "availability of data and materials",
    "data availability",
    "abbreviations",
    "publisher's note",
];

/// Fetches full-text JATS XML for an open-access PMC article using official public mirrors:
/// 1. NCBI PMC E-utilities (`efetch.fcgi?db=pmc`) — primary mirror
/// 2. Europe PMC (`fullTextXML`) — automatic fallback mirror
/// Includes per-request timeouts and polite backoff on HTTP 429 / 5xx.
pub async fn fetch_and_parse_pmc(
    client: &Client,
    pmcid: &str,
    xml_api_url: &str,
    title: &str,
    short: &str,
    license: &str,
    source_url: &str,
) -> Result<ParsedArticle, String> {
    let ncbi_url = format!(
        "https://eutils.ncbi.nlm.nih.gov/entrez/eutils/efetch.fcgi?db=pmc&id={}&retmode=xml",
        pmcid.trim()
    );

    let mut candidates: Vec<(&str, String)> = vec![("NCBI PMC", ncbi_url)];
    if !xml_api_url.trim().is_empty() {
        candidates.push(("Europe PMC", xml_api_url.trim().to_string()));
    }

    let mut last_err = String::from("Unknown XML fetch error");

    for (mirror_name, url) in candidates {
        for attempt in 0..2 {
            if attempt > 0 {
                tokio::time::sleep(Duration::from_millis(800 * attempt as u64)).await;
            }

            let resp = match client
                .get(&url)
                .timeout(Duration::from_secs(25))
                .header(
                    "User-Agent",
                    "LikarDesk/0.1 (Open-Source Offline Medical Literature Navigator)",
                )
                .send()
                .await
            {
                Ok(r) => r,
                Err(e) => {
                    last_err = format!("{}: network error ({})", mirror_name, e);
                    continue;
                }
            };

            let status = resp.status();
            if status.as_u16() == 429 || status.is_server_error() {
                last_err = format!("{}: HTTP {}", mirror_name, status);
                // Extra backoff on rate limit before retry
                if status.as_u16() == 429 {
                    tokio::time::sleep(Duration::from_millis(1200)).await;
                }
                continue;
            }
            if !status.is_success() {
                last_err = format!("{}: HTTP {}", mirror_name, status);
                break; // 4xx (non-429): move straight to next mirror
            }

            let xml_str = match resp.text().await {
                Ok(t) => t,
                Err(e) => {
                    last_err = format!("{}: failed to read XML body ({})", mirror_name, e);
                    continue;
                }
            };

            match parse_jats_xml(&xml_str, title, short, license, source_url) {
                Ok(parsed) if !parsed.chunks.is_empty() => return Ok(parsed),
                Ok(_) => {
                    last_err = format!("{}: XML contained no extractable sections", mirror_name);
                    break;
                }
                Err(e) => {
                    last_err = format!("{}: {}", mirror_name, e);
                    break;
                }
            }
        }
    }

    Err(last_err)
}

pub fn parse_jats_xml(
    xml_str: &str,
    fallback_title: &str,
    short: &str,
    license: &str,
    source_url: &str,
) -> Result<ParsedArticle, String> {
    let opts = ParsingOptions {
        allow_dtd: true,
        ..ParsingOptions::default()
    };

    // Most JATS XML files from NCBI / Europe PMC include <!DOCTYPE article ...>
    // or <!DOCTYPE pmc-articleset ...>. allow_dtd: true permits these cleanly.
    // If an article also contains an undeclared HTML/JATS named entity (e.g. &nbsp;),
    // sanitize unknown entities and retry parsing once.
    let sanitized_storage: String;
    let doc = match Document::parse_with_options(xml_str, opts) {
        Ok(d) => d,
        Err(_) => {
            sanitized_storage = sanitize_xml_entities(xml_str);
            Document::parse_with_options(&sanitized_storage, opts)
                .map_err(|e| format!("JATS XML parse error: {}", e))?
        }
    };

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
        for floats in root.descendants().filter(|n| n.has_tag_name("floats-group")) {
            collect_sections(floats, "", &mut sections);
        }

        // Fallback if body had paragraphs only inside nested containers (e.g. boxed-text/list)
        if sections.len() <= 1 {
            let mut fallback_paras = Vec::new();
            for p in body.descendants().filter(|n| n.has_tag_name("p")) {
                let txt = clean_ws(&collect_text(p));
                if txt.len() >= 45 {
                    fallback_paras.push(txt);
                }
            }
            if !fallback_paras.is_empty() && sections.iter().all(|(t, _)| t == "Abstract") {
                sections.push(("Main text".to_string(), fallback_paras));
            }
        }
    }

    if sections.is_empty() {
        return Err("No text sections found in article XML.".to_string());
    }

    let mut chunks: Vec<ParsedTextChunk> = Vec::new();
    let mut html_parts: Vec<String> = Vec::new();

    html_parts.push(format!(
        "<article class=\"reader-article\"><h2>{}</h2><p class=\"reader-meta\"><strong>{}</strong> · License: {} · <a href=\"{}\" target=\"_blank\" rel=\"noopener\">Original on PMC</a></p>",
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
            chunks.push(ParsedTextChunk {
                section: sec_title.clone(),
                page_num: None,
                text: format!("[{} — {}] {}", short, sec_title, chunk_text),
            });
        }
    }

    let article = root
        .descendants()
        .find(|n| n.has_tag_name("article"))
        .unwrap_or(root);
    let mut table_chunks: Vec<ParsedTextChunk> = Vec::new();
    for table in collect_tables(article) {
        html_parts.push(table.html());
        for text in table.chunks() {
            table_chunks.push(ParsedTextChunk {
                section: cap_utf8_chars(&table.title, 160),
                page_num: None,
                text: format!("[{}] {}", short, text),
            });
        }
    }

    html_parts.push("</article>".to_string());

    chunks.extend(table_chunks);

    Ok(ParsedArticle {
        chunks,
        full_html: html_parts.join("\n"),
    })
}

fn collect_sections(node: Node<'_, '_>, prefix: &str, out: &mut Vec<(String, Vec<String>)>) {
    let sec_title = section_title(node);
    let heading = sec_title.to_lowercase();
    if SKIP_HEADINGS.contains(&heading.as_str())
        || (prefix.is_empty()
            && SKIP_TOP_HEADINGS.contains(&heading.as_str())
            && !node.children().any(|n| n.has_tag_name("sec")))
    {
        return;
    }

    // Guidelines often print their recommendations as lists, quotes and boxes, not as paragraphs
    let mut direct_paras = Vec::new();
    for child in node.children() {
        match child.tag_name().name() {
            "p" | "disp-quote" | "statement" => direct_paras.push(clean_ws(&collect_text(child))),
            "list" | "def-list" => direct_paras.extend(
                child
                    .children()
                    .filter(|n| n.has_tag_name("list-item") || n.has_tag_name("def-item"))
                    .map(|n| clean_ws(&collect_text(n)))
                    .filter(|t| !t.is_empty())
                    .map(|t| format!("• {}", t)),
            ),
            "caption" => direct_paras.extend(
                child
                    .children()
                    .filter(|n| n.has_tag_name("p"))
                    .map(|n| clean_ws(&collect_text(n))),
            ),
            _ => {}
        }
    }
    direct_paras.retain(|t| !t.is_empty());

    let full_title = match (prefix.is_empty(), sec_title.is_empty()) {
        (true, true) => "Main text".to_string(),
        (true, false) => sec_title.clone(),
        (false, true) => prefix.to_string(),
        (false, false) => format!("{} / {}", prefix, sec_title),
    };

    if direct_paras.iter().map(String::len).sum::<usize>() >= MIN_SECTION_LEN {
        out.push((full_title.clone(), direct_paras));
    }

    for child in node.children() {
        if child.has_tag_name("sec") || child.has_tag_name("boxed-text") {
            let next_prefix = if sec_title.is_empty() {
                prefix
            } else {
                &full_title
            };
            collect_sections(child, next_prefix, out);
        }
    }
}

/// A section has a title; a box has a label ("Box 1"), a title in its caption, or both.
fn section_title(node: Node<'_, '_>) -> String {
    let text_of = |parent: Node<'_, '_>, tag: &str| {
        parent
            .children()
            .find(|n| n.has_tag_name(tag))
            .map(|n| clean_ws(&collect_text(n)))
            .filter(|t| !t.is_empty())
    };
    let title = text_of(node, "title");
    if !node.has_tag_name("boxed-text") {
        return title.unwrap_or_default();
    }
    let caption = node.children().find(|n| n.has_tag_name("caption"));
    let parts: Vec<String> = [
        text_of(node, "label"),
        caption.and_then(|c| text_of(c, "title")).or(title),
    ]
    .into_iter()
    .flatten()
    .collect();
    parts.join(". ")
}

pub(crate) fn collect_text(node: Node<'_, '_>) -> String {
    let mut s = String::new();
    collect_text_rec(node, &mut s);
    s
}

fn collect_text_rec(node: Node<'_, '_>, out: &mut String) {
    if node.is_text() {
        if let Some(t) = node.text() {
            out.push_str(t);
            out.push(' ');
        }
        return;
    }
    if node.is_element() {
        let tag = node.tag_name().name();
        if matches!(
            tag,
            "table-wrap" | "fig" | "supplementary-material" | "disp-formula"
        ) {
            return;
        }
        if tag == "xref" && node.attribute("ref-type") == Some("bibr") {
            return;
        }
        if tag == "sup" {
            // "50<sup>1</sup> mg" must not read as "50 1 mg"
            let mut inner = String::new();
            for child in node.children() {
                collect_text_rec(child, &mut inner);
            }
            let inner = clean_ws(&inner);
            if !inner.is_empty() {
                out.truncate(out.trim_end().len());
                out.push('^');
                out.push_str(&inner);
                out.push(' ');
            }
            return;
        }
    }
    for child in node.children() {
        collect_text_rec(child, out);
    }
}

fn sanitize_xml_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'&' {
            if let Some(rel_semi) = input[i..].find(';') {
                let end = i + rel_semi;
                if rel_semi > 1 && rel_semi <= 24 {
                    let name = &input[i + 1..end];
                    let is_valid = matches!(name, "amp" | "lt" | "gt" | "quot" | "apos")
                        || (name.starts_with('#')
                            && name[1..]
                                .chars()
                                .all(|c| c.is_ascii_hexdigit() || c == 'x' || c == 'X'));
                    if is_valid {
                        out.push_str(&input[i..=end]);
                        i = end + 1;
                        continue;
                    }
                    if name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-') {
                        let replacement = match name {
                            "nbsp" | "thinsp" | "ensp" | "emsp" => " ",
                            "ndash" | "minus" => "-",
                            "mdash" => "—",
                            "ge" | "geq" => "≥",
                            "le" | "leq" => "≤",
                            "pm" | "plusmn" => "±",
                            "times" => "×",
                            "mu" | "micro" => "μ",
                            "alpha" => "α",
                            "beta" => "β",
                            "gamma" => "γ",
                            "deg" => "°",
                            _ => " ",
                        };
                        out.push_str(replacement);
                        i = end + 1;
                        continue;
                    }
                }
            }
            out.push_str("&amp;");
            i += 1;
        } else {
            let ch = input[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn cap_utf8_chars(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    let mut cut: String = s.chars().take(max_chars).collect();
    cut.push_str(" […]"); // never hide that a quote is incomplete
    cut
}

pub fn clean_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Cuts an overlong sentence (usually a list without full stops) between words.
fn split_at_words(sentence: &str, max_len: usize) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut start, mut end) = (0, 0);
    for word in sentence.split_inclusive(' ') {
        if end > start && end - start + word.len() > max_len {
            parts.push(&sentence[start..end]);
            start = end;
        }
        end += word.len();
    }
    parts.push(&sentence[start..]);
    parts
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
            for sentence in p.split_inclusive(". ").flat_map(|s| split_at_words(s, target_chars)) {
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

        if !current.is_empty()
            && current.len() + p.len() + 1 > target_chars
            && current.len() >= min_chars
        {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_jats_with_doctype_and_pmc_articleset() {
        let xml = r#"<?xml version="1.0" ?>
<!DOCTYPE pmc-articleset PUBLIC "-//NLM//DTD ARTICLE SET 2.0//EN" "https://dtd.nlm.nih.gov/ncbi/pmc/articleset/nlm-articleset-2.0.dtd">
<pmc-articleset>
  <article>
    <front><article-meta><abstract>
      <p>This clinical practice guideline summarizes evidence-based recommendations for prophylaxis and treatment.</p>
    </abstract></article-meta></front>
    <body>
      <sec>
        <title>Recommendations</title>
        <p>Post-transplant cyclophosphamide (PTCy) is recommended as standard GVHD prophylaxis in mismatched unrelated and haploidentical donors.</p>
      </sec>
      <sec>
        <title>Funding</title>
        <p>This work was supported by an educational grant from the society.</p>
      </sec>
    </body>
  </article>
</pmc-articleset>"#;

        let parsed = parse_jats_xml(xml, "Test Guideline", "EBMT 2025", "CC-BY", "https://example.org")
            .expect("should parse JATS XML with DOCTYPE");
        assert_eq!(parsed.chunks.len(), 2);
        assert!(parsed.chunks.iter().any(|c| c.section == "Recommendations"));
        assert!(!parsed.chunks.iter().any(|c| c.section == "Funding"));
    }

    #[test]
    fn parses_jats_with_undeclared_named_entities() {
        let xml = r#"<!DOCTYPE article PUBLIC "-//NLM//DTD JATS (Z39.96) Journal Archiving and Interchange DTD v1.3//EN" "JATS-archivearticle1-3.dtd">
<article>
  <body>
    <sec>
      <title>Dosing</title>
      <p>Target dose is 10&ndash;15&nbsp;mg/kg/day with serum potassium &ge; 3.5&nbsp;mmol/L across all pediatric palliative cohorts.</p>
    </sec>
  </body>
</article>"#;

        let parsed = parse_jats_xml(xml, "Dosing", "Test 2025", "CC-BY", "https://example.org")
            .expect("should sanitize named entities and parse");
        assert_eq!(parsed.chunks.len(), 1);
        assert!(parsed.chunks[0].text.contains("10-15 mg/kg/day"));
        assert!(parsed.chunks[0].text.contains("≥ 3.5"));
    }

    #[test]
    fn lists_and_boxes_are_indexed() {
        let xml = r#"<article><body><sec><title>Treatment</title>
            <p>The panel agreed on the following recommendations for adults:</p>
            <list><list-item><p>Give drug A first.</p></list-item><list-item><p>Avoid drug B.</p></list-item></list>
            <disp-quote><p>Quoted statement of the society.</p></disp-quote>
            <def-list><def-item><term>LOE</term><def><p>Level of evidence</p></def></def-item></def-list>
            <boxed-text><label>Box 1</label><caption><title>Key points</title></caption>
              <p>Start within one hour.</p>
              <sec><title>Children</title><list><list-item><p>Refer sick children early.</p></list-item></list></sec>
            </boxed-text>
          </sec></body>
          <floats-group><boxed-text><caption><title>Floating box</title></caption><p>Repeat the test in a week.</p></boxed-text></floats-group>
        </article>"#;
        let parsed = parse_jats_xml(xml, "T", "S 2025", "CC-BY", "https://example.org").unwrap();
        let find = |needle: &str| {
            let hits: Vec<_> = parsed.chunks.iter().filter(|c| c.text.contains(needle)).collect();
            assert_eq!(hits.len(), 1, "{needle}: {:?}", parsed.chunks.iter().map(|c| &c.text).collect::<Vec<_>>());
            hits[0].section.clone()
        };
        assert_eq!(find("Give drug A first."), "Treatment");
        assert_eq!(find("Avoid drug B."), "Treatment");
        assert_eq!(find("Quoted statement"), "Treatment");
        assert_eq!(find("LOE Level of evidence"), "Treatment");
        assert_eq!(find("Start within one hour."), "Treatment / Box 1. Key points");
        assert_eq!(find("Refer sick children early."), "Treatment / Box 1. Key points / Children");
        assert_eq!(find("Repeat the test"), "Floating box");
        assert!(parsed.full_html.contains("<p>• Give drug A first.</p>"));
    }

    #[test]
    fn a_short_recommendation_is_kept() {
        let xml = r#"<article><body>
            <sec><title>Recommendation 3</title><p>Do not give antibiotics.</p></sec>
            <sec><title>Notes</title><p>None.</p></sec>
        </body></article>"#;
        let parsed = parse_jats_xml(xml, "T", "S 2025", "CC-BY", "https://example.org").unwrap();
        assert_eq!(parsed.chunks.len(), 1);
        assert_eq!(parsed.chunks[0].text, "[S 2025 — Recommendation 3] Do not give antibiotics.");
    }

    #[test]
    fn additional_information_inside_a_topic_is_clinical_text() {
        let xml = r#"<article><body>
            <sec><title>Blood pressure</title><sec><title>Additional information</title>
              <p>Lowering before thrombectomy was harmful in one trial.</p></sec></sec>
            <sec><title>Additional information</title><p>Correspondence should be sent to the publisher.</p></sec>
        </body></article>"#;
        let parsed = parse_jats_xml(xml, "T", "S 2025", "CC-BY", "https://example.org").unwrap();
        let sections: Vec<_> = parsed.chunks.iter().map(|c| c.section.as_str()).collect();
        assert_eq!(sections, ["Blood pressure / Additional information"]);
    }

    #[test]
    fn additional_information_with_topics_inside_is_clinical_text() {
        let xml = r#"<article><body><sec><title>Additional information</title>
            <p>Haematoma expansion occurs early.</p>
            <sec><title>PICO 8</title><p>Lower the blood pressure within one hour.</p></sec></sec></body></article>"#;
        let parsed = parse_jats_xml(xml, "T", "S 2025", "CC-BY", "https://example.org").unwrap();
        assert_eq!(parsed.chunks.len(), 2);
    }

    #[test]
    fn a_long_box_caption_is_text_not_a_title() {
        let caption = "Adults with a high risk need treatment on the same day. ".repeat(6);
        let xml = format!("<article><body><boxed-text><label>Box 2</label><caption><title>Risk</title><p>{caption}</p></caption></boxed-text></body></article>");
        let parsed = parse_jats_xml(&xml, "T", "S 2025", "CC-BY", "https://example.org").unwrap();
        assert_eq!(parsed.chunks[0].section, "Box 2. Risk");
        assert!(parsed.chunks[0].text.ends_with(caption.trim()));
    }

    #[test]
    fn long_articles_are_indexed_to_the_end() {
        let secs: String = (0..700)
            .map(|i| format!("<sec><title>Topic {i}</title><p>Recommendation number {i} applies to adults and is supported by randomised trials.</p></sec>"))
            .collect();
        let xml = format!("<article><body>{secs}</body></article>");
        let parsed = parse_jats_xml(&xml, "Long", "Long 2025", "CC-BY", "https://example.org").unwrap();
        assert_eq!(parsed.chunks.len(), 700);
        assert!(parsed.chunks.last().unwrap().text.contains("number 699"));
    }

    #[test]
    fn a_paragraph_without_sentences_is_split_not_cut() {
        let words: Vec<String> = (0..900).map(|i| format!("item{i};")).collect();
        let parts = chunk_paragraphs(&[words.join(" ")], 1100, 180);
        assert!(parts.iter().all(|p| p.len() <= 1100));
        assert_eq!(parts.join(" "), words.join(" "));
    }

    /// Reviews real articles: `LD_XML_DIR=<dir with *.xml> cargo test real_articles -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_articles() {
        let dir = std::env::var("LD_XML_DIR").expect("LD_XML_DIR");
        let out = std::env::var("LD_OUT_DIR").ok();
        let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).collect();
        files.sort();
        for f in files {
            let name = f.file_stem().unwrap().to_string_lossy().to_string();
            let xml = std::fs::read_to_string(&f).unwrap();
            let p = parse_jats_xml(&xml, &name, &name, "CC", "https://example.org").unwrap();
            let doc = Document::parse_with_options(&xml, ParsingOptions { allow_dtd: true, ..Default::default() }).unwrap();
            for t in collect_tables(doc.root_element()) {
                assert!(t.missing_cells().is_empty(), "{name} / {}: {:?}", t.title, t.missing_cells());
            }
            let max = p.chunks.iter().map(|c| c.text.len()).max().unwrap_or(0);
            let cut = p.chunks.iter().filter(|c| c.text.ends_with("[…]")).count();
            println!("{name}: {} chunks, longest {max}, cut {cut}", p.chunks.len());
            if let Some(o) = &out {
                let text: Vec<_> = p.chunks.iter().map(|c| format!("## {}\n{}", c.section, c.text)).collect();
                std::fs::write(format!("{o}/{name}.txt"), text.join("\n\n")).unwrap();
            }
        }
    }
}
