use crate::name_match::NameMatcher;
use crate::engine::truncate_mrl;
use rusqlite::{params, Connection};
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize)]
pub struct DocSummary {
    pub doc_id: String,
    pub pack_id: Option<String>,
    pub source_type: String,
    pub short: String,
    pub title: String,
    pub year: Option<i32>,
    pub condition: String,
    pub journal: String,
    pub license: String,
    pub license_url: String,
    pub source_url: String,
    pub local_path: Option<String>,
    pub n_chunks: usize,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DocDetail {
    pub summary: DocSummary,
    pub full_html: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchHit {
    pub chunk_id: i64,
    pub doc_id: String,
    pub pack_id: Option<String>,
    pub source_type: String,
    pub short: String,
    pub title: String,
    pub year: Option<i32>,
    pub condition: String,
    pub license: String,
    pub source_url: String,
    pub section: String,
    pub page_num: Option<i32>,
    pub text: String,
    pub score: f32,
    /// Words of the question found in the text, as they are spelled there
    pub marks: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LibraryStats {
    pub total_docs: usize,
    pub total_chunks: usize,
    pub user_docs: usize,
    pub preset_docs: usize,
    pub installed_packs: HashMap<String, usize>,
}

pub struct NewDocument {
    pub doc_id: String,
    pub pack_id: Option<String>,
    pub source_type: String,
    pub short: String,
    pub title: String,
    pub year: Option<i32>,
    pub condition: String,
    pub journal: String,
    pub license: String,
    pub license_url: String,
    pub source_url: String,
    pub local_path: Option<String>,
    pub full_html: String,
}

pub struct NewChunk {
    pub section: String,
    pub page_num: Option<i32>,
    pub text: String,
    pub embedding: Vec<f32>,
}

pub struct LibraryDb {
    conn: Mutex<Connection>,
}

/// Removes only preset documents that no longer belong to any pack
fn delete_orphans(conn: &Connection) -> Result<usize, String> {
    conn.execute(
        "DELETE FROM documents
         WHERE source_type = 'preset'
           AND doc_id NOT IN (SELECT doc_id FROM document_packs)",
        [],
    )
    .map_err(|e| e.to_string())
}

impl LibraryDb {
    pub fn open(db_path: &Path) -> Result<Self, String> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Cannot create the database folder: {}", e))?;
        }
        let conn = Connection::open(db_path)
            .map_err(|e| format!("Cannot open the database: {}", e))?;

        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS settings (
               key TEXT PRIMARY KEY,
               value TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS documents (
               doc_id TEXT PRIMARY KEY,
               pack_id TEXT,
               source_type TEXT NOT NULL,
               short TEXT NOT NULL,
               title TEXT NOT NULL,
               year INTEGER,
               condition TEXT NOT NULL DEFAULT '',
               journal TEXT NOT NULL DEFAULT '',
               license TEXT NOT NULL DEFAULT '',
               license_url TEXT NOT NULL DEFAULT '',
               source_url TEXT NOT NULL DEFAULT '',
               local_path TEXT,
               full_html TEXT NOT NULL DEFAULT '',
               n_chunks INTEGER NOT NULL DEFAULT 0,
               created_at TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS chunks (
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               doc_id TEXT NOT NULL REFERENCES documents(doc_id) ON DELETE CASCADE,
               section TEXT NOT NULL,
               page_num INTEGER,
               text TEXT NOT NULL,
               embedding BLOB NOT NULL
             );
             CREATE TABLE IF NOT EXISTS document_packs (
               doc_id TEXT NOT NULL REFERENCES documents(doc_id) ON DELETE CASCADE,
               pack_id TEXT NOT NULL,
               PRIMARY KEY (doc_id, pack_id)
             );
             CREATE INDEX IF NOT EXISTS idx_chunks_doc_id ON chunks(doc_id);
             CREATE INDEX IF NOT EXISTS idx_docs_pack_id ON documents(pack_id);
             CREATE INDEX IF NOT EXISTS idx_doc_packs_pack_id ON document_packs(pack_id);
             INSERT OR IGNORE INTO document_packs (doc_id, pack_id)
             SELECT doc_id, pack_id FROM documents WHERE pack_id IS NOT NULL;",
        )
        .map_err(|e| format!("Cannot set up the database: {}", e))?;

        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn get_setting(&self, key: &str) -> Option<String> {
        let conn = self.conn.lock().unwrap();
        conn.query_row("SELECT value FROM settings WHERE key = ?1", params![key], |r| {
            r.get(0)
        })
        .ok()
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )
        .map_err(|e| format!("Cannot save the setting: {}", e))?;
        Ok(())
    }

    pub fn has_document(&self, doc_id: &str) -> bool {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT 1 FROM documents WHERE doc_id = ?1 LIMIT 1",
            params![doc_id],
            |_| Ok(true),
        )
        .unwrap_or(false)
    }

    pub fn link_document_to_pack(&self, doc_id: &str, pack_id: &str) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO document_packs (doc_id, pack_id) VALUES (?1, ?2)",
            params![doc_id, pack_id],
        )
        .map_err(|e| format!("Failed to link document to pack: {}", e))?;
        Ok(())
    }

    pub fn upsert_document(&self, doc: &NewDocument, chunks: &[NewChunk]) -> Result<(), String> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn
            .transaction()
            .map_err(|e| format!("Database transaction failed: {}", e))?;

        let now = chrono::Utc::now().to_rfc3339();
        tx.execute("DELETE FROM chunks WHERE doc_id = ?1", params![doc.doc_id])
            .map_err(|e| format!("Cannot remove the old excerpts: {}", e))?;

        tx.execute(
            "INSERT INTO documents (
                doc_id, pack_id, source_type, short, title, year, condition,
                journal, license, license_url, source_url, local_path, full_html, n_chunks, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
             ON CONFLICT(doc_id) DO UPDATE SET
                pack_id = excluded.pack_id,
                source_type = excluded.source_type,
                short = excluded.short,
                title = excluded.title,
                year = excluded.year,
                condition = excluded.condition,
                journal = excluded.journal,
                license = excluded.license,
                license_url = excluded.license_url,
                source_url = excluded.source_url,
                local_path = excluded.local_path,
                full_html = excluded.full_html,
                n_chunks = excluded.n_chunks,
                created_at = excluded.created_at",
            params![
                doc.doc_id,
                doc.pack_id,
                doc.source_type,
                doc.short,
                doc.title,
                doc.year,
                doc.condition,
                doc.journal,
                doc.license,
                doc.license_url,
                doc.source_url,
                doc.local_path,
                doc.full_html,
                chunks.len() as i64,
                now
            ],
        )
        .map_err(|e| format!("Cannot save the document: {}", e))?;

        {
            let mut stmt = tx
                .prepare(
                    "INSERT INTO chunks (doc_id, section, page_num, text, embedding)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                )
                .map_err(|e| format!("Cannot prepare the excerpts: {}", e))?;

            for ch in chunks {
                let blob = vec_to_bytes(&ch.embedding);
                stmt.execute(params![doc.doc_id, ch.section, ch.page_num, ch.text, blob])
                    .map_err(|e| format!("Cannot save an excerpt: {}", e))?;
            }
        }

        if let Some(ref pid) = doc.pack_id {
            tx.execute(
                "INSERT OR IGNORE INTO document_packs (doc_id, pack_id) VALUES (?1, ?2)",
                params![doc.doc_id, pid],
            )
            .map_err(|e| format!("Cannot link the preset: {}", e))?;
        }

        tx.commit()
            .map_err(|e| format!("Cannot commit the transaction: {}", e))?;
        Ok(())
    }

    pub fn list_documents(&self) -> Result<Vec<DocSummary>, String> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT doc_id, pack_id, source_type, short, title, year, condition,
                        journal, license, license_url, source_url, local_path, n_chunks, created_at
                 FROM documents
                 ORDER BY CASE WHEN source_type = 'preset' THEN 1 ELSE 0 END, created_at DESC",
            )
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map([], |r| {
                Ok(DocSummary {
                    doc_id: r.get(0)?,
                    pack_id: r.get(1)?,
                    source_type: r.get(2)?,
                    short: r.get(3)?,
                    title: r.get(4)?,
                    year: r.get(5)?,
                    condition: r.get(6)?,
                    journal: r.get(7)?,
                    license: r.get(8)?,
                    license_url: r.get(9)?,
                    source_url: r.get(10)?,
                    local_path: r.get(11)?,
                    n_chunks: r.get::<_, i64>(12)? as usize,
                    created_at: r.get(13)?,
                })
            })
            .map_err(|e| e.to_string())?;

        let mut docs = Vec::new();
        for row in rows {
            docs.push(row.map_err(|e| e.to_string())?);
        }
        Ok(docs)
    }

    pub fn get_document(&self, doc_id: &str) -> Result<DocDetail, String> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT doc_id, pack_id, source_type, short, title, year, condition,
                    journal, license, license_url, source_url, local_path, n_chunks, created_at, full_html
             FROM documents WHERE doc_id = ?1",
            params![doc_id],
            |r| {
                Ok(DocDetail {
                    summary: DocSummary {
                        doc_id: r.get(0)?,
                        pack_id: r.get(1)?,
                        source_type: r.get(2)?,
                        short: r.get(3)?,
                        title: r.get(4)?,
                        year: r.get(5)?,
                        condition: r.get(6)?,
                        journal: r.get(7)?,
                        license: r.get(8)?,
                        license_url: r.get(9)?,
                        source_url: r.get(10)?,
                        local_path: r.get(11)?,
                        n_chunks: r.get::<_, i64>(12)? as usize,
                        created_at: r.get(13)?,
                    },
                    full_html: r.get(14)?,
                })
            },
        )
        .map_err(|e| format!("Document not found: {}", e))
    }

    pub fn delete_document(&self, doc_id: &str) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM documents WHERE doc_id = ?1", params![doc_id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_pack(&self, pack_id: &str) -> Result<usize, String> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM document_packs WHERE pack_id = ?1", params![pack_id])
            .map_err(|e| e.to_string())?;
        let n = delete_orphans(&tx)?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(n)
    }

    pub fn pack_documents(&self, pack_id: &str) -> Result<Vec<String>, String> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn
            .prepare("SELECT doc_id FROM document_packs WHERE pack_id = ?1")
            .map_err(|e| e.to_string())?;
        let ids = stmt.query_map(params![pack_id], |r| r.get(0)).map_err(|e| e.to_string())?;
        ids.collect::<Result<_, _>>().map_err(|e| e.to_string())
    }

    /// Takes the articles that are not `listed` out of a set, and out of the library if no other
    /// set has them.
    pub fn keep_only_in_pack(&self, pack_id: &str, listed: &[&str]) -> Result<(), String> {
        let gone = self.pack_documents(pack_id)?.into_iter().filter(|id| !listed.contains(&id.as_str()));
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        for id in gone {
            tx.execute("DELETE FROM document_packs WHERE pack_id = ?1 AND doc_id = ?2", params![pack_id, id])
                .map_err(|e| e.to_string())?;
        }
        delete_orphans(&tx)?;
        tx.commit().map_err(|e| e.to_string())
    }

    pub fn stats(&self) -> Result<LibraryStats, String> {
        let conn = self.conn.lock().unwrap();
        let total_docs: i64 = conn
            .query_row("SELECT COUNT(*) FROM documents", [], |r| r.get(0))
            .unwrap_or(0);
        let total_chunks: i64 = conn
            .query_row("SELECT COUNT(*) FROM chunks", [], |r| r.get(0))
            .unwrap_or(0);
        let user_docs: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM documents WHERE source_type != 'preset'",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let preset_docs = (total_docs - user_docs).max(0);

        let mut installed_packs = HashMap::new();
        let mut stmt = conn
            .prepare("SELECT pack_id, COUNT(DISTINCT doc_id) FROM document_packs GROUP BY pack_id")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as usize)))
            .map_err(|e| e.to_string())?;
        for row in rows {
            if let Ok((k, v)) = row {
                installed_packs.insert(k, v);
            }
        }

        Ok(LibraryStats {
            total_docs: total_docs as usize,
            total_chunks: total_chunks as usize,
            user_docs: user_docs as usize,
            preset_docs: preset_docs as usize,
            installed_packs,
        })
    }

    pub fn search(
        &self,
        query_vec: &[f32],
        mrl_dim: usize,
        top_k: usize,
        selected_sources: Option<&[String]>,
        names: Option<&NameMatcher>,
    ) -> Result<Vec<SearchHit>, String> {
        let q = truncate_mrl(query_vec, mrl_dim);
        let conn = self.conn.lock().unwrap();

        let use_all = match selected_sources {
            None => true,
            Some(list) => list.is_empty() || list.iter().any(|s| s == "all"),
        };

        let mut include_user = false;
        let mut pack_ids: Vec<String> = Vec::new();
        if !use_all {
            if let Some(list) = selected_sources {
                for s in list {
                    if s == "__user__" {
                        include_user = true;
                    } else if !s.is_empty() {
                        pack_ids.push(s.clone());
                    }
                }
            }
        }

        let mut where_parts: Vec<String> = Vec::new();
        if !use_all {
            if include_user {
                where_parts.push("d.source_type != 'preset'".to_string());
            }
            if !pack_ids.is_empty() {
                let placeholders = vec!["?"; pack_ids.len()].join(", ");
                where_parts.push(format!(
                    "EXISTS (SELECT 1 FROM document_packs dp WHERE dp.doc_id = d.doc_id AND dp.pack_id IN ({}))",
                    placeholders
                ));
            }
            if where_parts.is_empty() {
                return Ok(vec![]);
            }
        }

        let sql = if use_all {
            "SELECT c.id, c.doc_id, d.pack_id, d.source_type, d.short, d.title, d.year,
                    d.condition, d.license, d.source_url, c.section, c.page_num, c.text, c.embedding
             FROM chunks c JOIN documents d ON d.doc_id = c.doc_id".to_string()
        } else {
            format!(
                "SELECT c.id, c.doc_id, d.pack_id, d.source_type, d.short, d.title, d.year,
                        d.condition, d.license, d.source_url, c.section, c.page_num, c.text, c.embedding
                 FROM chunks c JOIN documents d ON d.doc_id = c.doc_id
                 WHERE {}",
                where_parts.join(" OR ")
            )
        };

        let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
        let map_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<(SearchHit, Vec<u8>)> {
            let hit = SearchHit {
                chunk_id: r.get(0)?,
                doc_id: r.get(1)?,
                pack_id: r.get(2)?,
                source_type: r.get(3)?,
                short: r.get(4)?,
                title: r.get(5)?,
                year: r.get(6)?,
                condition: r.get(7)?,
                license: r.get(8)?,
                source_url: r.get(9)?,
                section: r.get(10)?,
                page_num: r.get(11)?,
                text: r.get(12)?,
                score: 0.0,
                marks: Vec::new(),
            };
            let blob: Vec<u8> = r.get(13)?;
            Ok((hit, blob))
        };

        let param_refs: Vec<&dyn rusqlite::ToSql> = pack_ids
            .iter()
            .map(|s| s as &dyn rusqlite::ToSql)
            .collect();

        let mut scored: Vec<SearchHit> = Vec::new();
        let rows_iter = stmt
            .query_map(param_refs.as_slice(), map_row)
            .map_err(|e| e.to_string())?;

        for item in rows_iter {
            let (mut hit, blob) = item.map_err(|e| e.to_string())?;
            let emb = bytes_to_vec(&blob);
            let emb_mrl = truncate_mrl(&emb, mrl_dim);
            if emb_mrl.len() == q.len() {
                let score: f32 = emb_mrl.iter().zip(q.iter()).map(|(a, b)| a * b).sum();
                hit.score = score;
                scored.push(hit);
            }
        }

        let mut bonus = vec![0.0; scored.len()];
        if let Some(names) = names {
            let mut found: Vec<_> = scored.iter().map(|h| names.find(&h.text)).collect();
            bonus = names.bonuses(&mut found);
            for (hit, words) in scored.iter_mut().zip(found) {
                hit.marks = words.into_iter().flatten().collect();
            }
        }
        let mut ranked: Vec<(f32, SearchHit)> =
            scored.into_iter().zip(bonus).map(|(h, b)| (h.score + b, h)).collect();
        ranked.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        ranked.truncate(top_k.clamp(1, 30));
        Ok(ranked.into_iter().map(|(_, h)| h).collect())
    }
}

fn vec_to_bytes(v: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(v.len() * 4);
    for &f in v {
        out.extend_from_slice(&f.to_le_bytes());
    }
    out
}

fn bytes_to_vec(b: &[u8]) -> Vec<f32> {
    let mut out = Vec::with_capacity(b.len() / 4);
    for chunk in b.chunks_exact(4) {
        out.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Real library and model: LD_DB=/path/likardesk.sqlite3 cargo test real_dose -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn real_dose_questions_find_the_drug() {
        let db = LibraryDb::open(Path::new(&std::env::var("LD_DB").unwrap())).unwrap();
        let src = vec!["pediatric_pharmacotherapy".to_string()];
        let mut wrong = Vec::new();
        for (q, drug) in [
            ("Яка доза амоксициліну для дитини?", "amoxicillin"),
            ("дозировка амоксициллина детям", "amoxicillin"),
            ("доза гентаміцину новонародженому", "gentamicin"),
            ("dawka amoksycyliny u dzieci", "amoxicillin"),
            ("Яка доза парацетамолу для дитини?", "paracetamol"),
            ("levetiracetam dose status epilepticus", "levetiracetam"),
            ("доза ондансетрону при гастроентериті", "ondansetron"),
            ("доза ванкоміцину", "vancomycin"),
            ("доза гепарину дитині", "heparin"),
            ("доза адреналіну при анафілаксії", "adrenaline"),
            ("meropenem dosing", "meropenem"),
            ("доза цефтриаксону при менінгіті", "ceftriaxone"),
        ] {
            let body = serde_json::json!({"model": "embeddinggemma-biomed", "input": format!("task: clinical guideline | query: {q}")});
            let r: serde_json::Value = reqwest::Client::new()
                .post("http://127.0.0.1:11434/api/embed").json(&body).send().await.unwrap().json().await.unwrap();
            let mut v: Vec<f32> = serde_json::from_value(r["embeddings"][0].clone()).unwrap();
            let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
            v.iter_mut().for_each(|x| *x /= norm);
            let has = |h: &SearchHit| h.text.to_lowercase().contains(drug);
            let before = db.search(&v, 768, 6, Some(&src), None).unwrap();
            let t = std::time::Instant::now();
            let after = db.search(&v, 768, 6, Some(&src), Some(&NameMatcher::new(q))).unwrap();
            println!("{q}: with the drug {} -> {} of 6, first {} -> {}, {:?}, {} ms", before.iter().filter(|h| has(h)).count(),
                after.iter().filter(|h| has(h)).count(), has(&before[0]), has(&after[0]), after[0].marks, t.elapsed().as_millis());
            println!("    {}", after[0].text.chars().take(170).collect::<String>().replace('\n', " / "));
            if !has(&after[0]) { wrong.push(q); }
        }
        assert!(wrong.is_empty(), "{wrong:?}");
    }
}
