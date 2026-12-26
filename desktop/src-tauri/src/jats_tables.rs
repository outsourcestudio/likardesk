//! Turns JATS tables into text that can be quoted safely.
//!
//! Doses in guidelines mostly live in tables. A dose separated from its drug name or
//! column heading is dangerous, so every rule here serves one goal: a quoted row always
//! carries its headings, and a row is never cut in half.

use crate::ingest_pmc::{clean_ws, collect_text};
use roxmltree::Node;

const TARGET_CHARS: usize = 1100;
/// Rows that continue the row above may push a chunk past the target up to this size.
const HARD_CHARS: usize = 2600;

#[derive(Debug, Clone, PartialEq)]
struct Cell {
    /// Same id = one source cell spread over several columns or rows.
    id: usize,
    text: String,
}

type Row = Vec<Cell>;

#[derive(Debug, Clone)]
pub struct ArticleTable {
    pub title: String,
    header: Vec<Row>,
    body: Vec<Row>,
    foot: String,
    /// The publisher supplied the table as a picture: there is no text to quote.
    pub image_only: bool,
}

pub fn collect_tables(article: Node<'_, '_>) -> Vec<ArticleTable> {
    article
        .descendants()
        .filter(|n| n.has_tag_name("table-wrap"))
        .filter(|n| !n.ancestors().any(|a| a.has_tag_name("sub-article")))
        .map(parse_table_wrap)
        .collect()
}

fn child_text(node: Node<'_, '_>, tag: &str) -> String {
    node.children()
        .find(|c| c.has_tag_name(tag))
        .map(|c| clean_ws(&collect_text(c)))
        .unwrap_or_default()
}

fn parse_table_wrap(wrap: Node<'_, '_>) -> ArticleTable {
    let label = child_text(wrap, "label");
    let caption = child_text(wrap, "caption");
    let title = match (label.is_empty(), caption.is_empty()) {
        (true, true) => "Table".to_string(),
        (true, false) => caption,
        (false, true) => label,
        (false, false) => format!("{}. {}", label.trim_end_matches('.'), caption),
    };

    let mut next_id = 0;
    let mut header = Vec::new();
    let mut body = Vec::new();
    for table in wrap.descendants().filter(|n| n.has_tag_name("table")) {
        let in_head = |tr: &Node<'_, '_>| {
            tr.parent().map(|p| p.has_tag_name("thead")).unwrap_or(false)
        };
        let rows: Vec<Node<'_, '_>> = table
            .descendants()
            .filter(|n| n.has_tag_name("tr"))
            .collect();
        let (head_rows, body_rows): (Vec<_>, Vec<_>) = rows.into_iter().partition(in_head);
        header.extend(expand_rows(&head_rows, &mut next_id));
        body.extend(expand_rows(&body_rows, &mut next_id));
    }

    ArticleTable {
        title,
        image_only: header.is_empty() && body.is_empty(),
        header,
        body,
        foot: child_text(wrap, "table-wrap-foot"),
    }
}

/// Lays rows out on a full grid, repeating cells over their rowspan / colspan.
fn expand_rows(rows: &[Node<'_, '_>], next_id: &mut usize) -> Vec<Row> {
    let mut out = Vec::new();
    let mut pending: Vec<Option<(usize, Cell)>> = Vec::new();

    for tr in rows {
        let mut row: Row = Vec::new();
        let take_pending = |pending: &mut Vec<Option<(usize, Cell)>>, row: &mut Row| {
            while let Some(Some((left, cell))) = pending.get(row.len()).cloned() {
                let col = row.len();
                pending[col] = if left > 1 { Some((left - 1, cell.clone())) } else { None };
                row.push(cell);
            }
        };

        for td in tr.children().filter(|c| c.has_tag_name("td") || c.has_tag_name("th")) {
            take_pending(&mut pending, &mut row);
            let span = |name: &str| {
                td.attribute(name)
                    .and_then(|v| v.trim().parse::<usize>().ok())
                    .unwrap_or(1)
                    .clamp(1, 200)
            };
            let cell = Cell { id: *next_id, text: clean_ws(&collect_text(td)) };
            *next_id += 1;
            for _ in 0..span("colspan") {
                let col = row.len();
                if pending.len() <= col {
                    pending.resize(col + 1, None);
                }
                if span("rowspan") > 1 {
                    pending[col] = Some((span("rowspan") - 1, cell.clone()));
                }
                row.push(cell.clone());
            }
        }
        take_pending(&mut pending, &mut row);
        if row.iter().any(|c| !c.text.is_empty()) {
            out.push(row);
        }
    }
    out
}

impl ArticleTable {
    fn heading_for(&self, col: usize) -> String {
        let mut parts: Vec<&str> = Vec::new();
        for row in &self.header {
            if let Some(c) = row.get(col) {
                if !c.text.is_empty() && parts.last() != Some(&c.text.as_str()) {
                    parts.push(&c.text);
                }
            }
        }
        parts.join(" / ")
    }

    /// A single cell stretched over the whole table is a subheading for the rows below it.
    fn is_group_row(row: &Row) -> bool {
        row.len() > 1 && row.iter().all(|c| c.id == row[0].id)
    }

    fn row_text(&self, row: &Row) -> String {
        let mut parts = Vec::new();
        let mut col = 0;
        while col < row.len() {
            let start = col;
            while col < row.len() && row[col].id == row[start].id {
                col += 1;
            }
            let text = &row[start].text;
            if text.is_empty() {
                continue;
            }
            let mut heads: Vec<String> = Vec::new();
            for h in (start..col).map(|c| self.heading_for(c)) {
                if !h.is_empty() && !heads.contains(&h) {
                    heads.push(h);
                }
            }
            if heads.is_empty() {
                parts.push(text.clone());
            } else {
                parts.push(format!("{}: {}", heads.join(" + "), text));
            }
        }
        parts.join(if self.header.is_empty() { " | " } else { "; " })
    }

    /// Text chunks for the search index; each one starts with the table title.
    pub fn chunks(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut current = self.title.clone();
        let mut lines = 0; // table rows in `current`
        let mut lead = String::new(); // first column of the row being continued
        // Full-width rows since the last ordinary row. They may be headings or, in some
        // tables, the data itself, so they are always printed and never only remembered.
        let mut group: Vec<String> = Vec::new();
        let mut in_group = false;
        // Without <thead> the first row is normally the headings: repeat it everywhere.
        let first_row = match self.body.first() {
            Some(r) if self.header.is_empty() && self.body.len() > 1 && !Self::is_group_row(r) => {
                self.row_text(r)
            }
            _ => String::new(),
        };

        for row in &self.body {
            let is_group = Self::is_group_row(row);
            let continues_above = !is_group && row[0].text.is_empty();
            let text = if is_group { format!("[{}]", row[0].text) } else { self.row_text(row) };

            let limit = if is_group && !in_group {
                TARGET_CHARS / 2 // prefer to start a new part of the table in a new chunk
            } else if continues_above || (is_group && in_group) {
                HARD_CHARS
            } else {
                TARGET_CHARS
            };
            if lines > 0 && current.len() + text.len() > limit {
                let mut next = self.title.clone();
                if !first_row.is_empty() {
                    next.push_str(&format!("\n{}", first_row));
                }
                if !is_group || in_group {
                    for g in &group {
                        next.push_str(&format!("\n{}", g));
                    }
                }
                if continues_above && !lead.is_empty() {
                    next.push_str(&format!("\n({} …)", lead));
                }
                out.push(std::mem::replace(&mut current, next));
                lines = 0;
            }
            current.push('\n');
            current.push_str(&text);
            lines += 1;

            if is_group {
                if !in_group {
                    group.clear();
                }
                // Repeating a very long run of full-width rows would only repeat data
                if group.iter().map(String::len).sum::<usize>() + text.len() <= TARGET_CHARS / 2 {
                    group.push(text);
                }
                lead.clear();
            } else if !continues_above {
                lead = row[0].text.clone();
            }
            in_group = is_group;
        }

        // A table with headings only still gets quoted
        if self.body.is_empty() {
            for row in &self.header {
                current.push_str(&format!("\n{}", row.iter().map(|c| c.text.as_str()).collect::<Vec<_>>().join(" | ")));
                lines += 1;
            }
        }
        if lines > 0 {
            out.push(current);
        }
        if !self.foot.is_empty() {
            match out.last_mut() {
                Some(last) if last.len() + self.foot.len() <= HARD_CHARS => {
                    last.push('\n');
                    last.push_str(&self.foot);
                }
                _ => out.push(format!("{} — notes\n{}", self.title, self.foot)),
            }
        }
        out
    }

    /// Data cells that did not make it into the chunks. Must always be empty.
    #[cfg(test)]
    pub fn missing_cells(&self) -> Vec<String> {
        let all = self.chunks().join("\n");
        self.body
            .iter()
            .flatten()
            .filter(|c| !all.contains(&c.text))
            .map(|c| c.text.clone())
            .collect()
    }

    pub fn html(&self) -> String {
        let esc = |s: &str| html_escape::encode_text(s).to_string();
        let mut s = format!("<h3>{}</h3>", esc(&self.title));
        if self.image_only {
            s.push_str("<p><em>This table is a picture in the source. Open the original article to view it.</em></p>");
        } else {
            s.push_str("<div class=\"reader-table\"><table>");
            for (rows, tag) in [(&self.header, "th"), (&self.body, "td")] {
                for row in rows {
                    s.push_str("<tr>");
                    let mut col = 0;
                    while col < row.len() {
                        let start = col;
                        while col < row.len() && row[col].id == row[start].id {
                            col += 1;
                        }
                        s.push_str(&format!(
                            "<{tag} colspan=\"{}\">{}</{tag}>",
                            col - start,
                            esc(&row[start].text)
                        ));
                    }
                    s.push_str("</tr>");
                }
            }
            s.push_str("</table></div>");
        }
        if !self.foot.is_empty() {
            s.push_str(&format!("<p>{}</p>", esc(&self.foot)));
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use roxmltree::Document;

    fn table(xml: &str) -> ArticleTable {
        let doc = Document::parse(xml).unwrap();
        collect_tables(doc.root_element()).remove(0)
    }

    #[test]
    fn every_row_keeps_drug_name_and_headings() {
        let t = table(
            r#"<a><table-wrap><label>Table 2</label><caption><p>Oral antibiotics</p></caption><table>
            <thead><tr><th rowspan="2">Drug</th><th colspan="2">Dose</th></tr><tr><th>Mild</th><th>Severe</th></tr></thead>
            <tbody><tr><td rowspan="2">DrugA</td><td>10 mg/kg</td><td>20 mg/kg</td></tr>
            <tr><td colspan="2">max 1 g<sup>a</sup></td></tr></tbody></table>
            <table-wrap-foot><p>a, per day</p></table-wrap-foot></table-wrap></a>"#,
        );
        let c = t.chunks();
        assert_eq!(c.len(), 1);
        assert!(c[0].starts_with("Table 2. Oral antibiotics"));
        assert!(c[0].contains("Drug: DrugA; Dose / Mild: 10 mg/kg; Dose / Severe: 20 mg/kg"));
        assert!(c[0].contains("Drug: DrugA; Dose / Mild + Dose / Severe: max 1 g^a"));
        assert!(c[0].ends_with("a, per day"));
    }

    #[test]
    fn long_tables_repeat_title_group_and_first_row() {
        let rows: String = (0..60)
            .map(|i| format!("<tr><td>Drug{i}</td><td>{i} mg/kg once daily for seven days</td></tr>"))
            .collect();
        let t = table(&format!(
            "<a><table-wrap><label>T1</label><table><tr><td>Name</td><td>Regimen</td></tr>\
             <tr><td colspan=\"2\">Second line</td></tr>{rows}</table></table-wrap></a>"
        ));
        let c = t.chunks();
        assert!(c.len() > 2);
        for chunk in &c[1..] {
            assert!(chunk.starts_with("T1\nName | Regimen\n[Second line]"), "{chunk}");
        }
        for i in 0..60 {
            let want = format!("Drug{i} | {i} mg/kg once daily for seven days");
            assert_eq!(c.iter().filter(|x| x.lines().any(|l| l == want)).count(), 1);
        }
    }

    #[test]
    fn continuation_rows_name_the_drug_after_a_split() {
        let rows: String = (0..80)
            .map(|i| format!("<tr><td></td><td>step {i}: {i} mg/kg every eight hours</td></tr>"))
            .collect();
        let t = table(&format!(
            "<a><table-wrap><table><thead><tr><th>Drug</th><th>Dose</th></tr></thead>\
             <tbody><tr><td>DrugB</td><td>start</td></tr>{rows}</tbody></table></table-wrap></a>"
        ));
        let c = t.chunks();
        assert!(c.len() > 1);
        assert!(c.iter().all(|x| x.contains("DrugB")));
    }

    #[test]
    fn full_width_rows_are_data_too() {
        // Shape of the heparin nomogram in PMC12235321
        let t = table(
            r#"<a><table-wrap><label>Table 6</label><table><tbody>
            <tr><td colspan="4">Loading dose</td></tr><tr><td colspan="4">under 1 y: 75 IU/kg</td></tr>
            <tr><td colspan="4">over 15 y: 80 IU/kg</td></tr><tr><td colspan="4">Maintenance</td></tr>
            <tr><td colspan="4">under 1 y: 28 IU/kg per h</td></tr>
            <tr><td>aPTT</td><td>Bolus</td><td>Hold</td><td>Rate</td></tr></tbody></table></table-wrap></a>"#,
        );
        assert!(t.missing_cells().is_empty(), "{:?}", t.missing_cells());
        assert!(t.chunks()[0].contains("[Loading dose]\n[under 1 y: 75 IU/kg]"));
    }

    #[test]
    fn picture_tables_are_flagged() {
        let t = table("<a><table-wrap><label>Table 1</label><graphic/></table-wrap></a>");
        assert!(t.image_only && t.chunks().is_empty());
        assert!(t.html().contains("picture"));
    }
}
