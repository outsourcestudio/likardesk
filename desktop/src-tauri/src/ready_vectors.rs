//! Search vectors of a specialty set, computed in advance and shipped with the application.
//! Without a graphics card a set takes half an hour to index; with these it takes a minute or two.
//!
//! The file holds numbers only: a fingerprint of each excerpt and its vector. The text itself is
//! still downloaded from PubMed Central. An excerpt that has changed there has another
//! fingerprint, and its vector is computed on this computer as before.

use crate::engine::l2_normalize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::Path;

const MAGIC: &[u8; 8] = b"LDVEC001";
const DIGEST: usize = 32;
const HEADER: usize = 8 + DIGEST + 4 + 4;
const KEY: usize = 8;

pub struct ReadyVectors {
    dim: usize,
    vectors: Vec<u8>,
    place: HashMap<[u8; KEY], usize>,
}

impl ReadyVectors {
    /// None when there is no file for the installed build of the model, or it is damaged.
    pub fn load(packs_dir: &Path, pack_id: &str, model_digest: &str) -> Option<Self> {
        let path = packs_dir.join(file_name(pack_id, model_digest)?);
        Self::parse(&std::fs::read(path).ok()?, model_digest)
    }

    pub fn parse(bytes: &[u8], model_digest: &str) -> Option<Self> {
        let (header, body) = bytes.split_at_checked(HEADER)?;
        if &header[..8] != MAGIC || header[8..8 + DIGEST] != digest_bytes(model_digest)? {
            return None;
        }
        let number = |at: usize| u32::from_le_bytes(header[at..at + 4].try_into().unwrap()) as usize;
        let (dim, count) = (number(8 + DIGEST), number(12 + DIGEST));
        let row = KEY + dim.checked_mul(2)?;
        if dim == 0 || body.len() != row.checked_mul(count)? {
            return None;
        }
        let mut vectors = Vec::with_capacity(body.len());
        let mut place = HashMap::with_capacity(count);
        for (i, r) in body.chunks_exact(row).enumerate() {
            place.insert(r[..KEY].try_into().unwrap(), i);
            vectors.extend_from_slice(&r[KEY..]);
        }
        Some(Self { dim, vectors, place })
    }

    pub fn get(&self, text: &str) -> Option<Vec<f32>> {
        let size = self.dim * 2;
        let at = self.place.get(&fingerprint(text))? * size;
        let numbers = self.vectors[at..at + size].chunks_exact(2);
        let v: Vec<f32> = numbers.map(|b| i16::from_le_bytes([b[0], b[1]]) as f32).collect();
        Some(l2_normalize(&v))
    }
}

/// "cardiology.879aaee2d543.vec". macOS gets another build of the model than Windows and Linux, and
/// with vectors of the other build one question in four had another first quote. So each build has
/// a file of its own.
pub fn file_name(pack_id: &str, model_digest: &str) -> Option<String> {
    digest_bytes(model_digest)?;
    Some(format!("{pack_id}.{}.vec", &model_digest.trim_start_matches("sha256:")[..12]))
}

fn fingerprint(text: &str) -> [u8; KEY] {
    Sha256::digest(text.as_bytes())[..KEY].try_into().unwrap()
}

fn digest_bytes(hex: &str) -> Option<[u8; DIGEST]> {
    let hex = hex.trim_start_matches("sha256:");
    if hex.len() != DIGEST * 2 || !hex.is_ascii() {
        return None;
    }
    let mut out = [0; DIGEST];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

/// Two bytes per number instead of four. One byte is not enough: it changed the first quote for
/// 3 questions of 40. The length of a vector does not matter for the search, only its direction.
#[cfg(test)]
fn encode(model_digest: &str, items: &[(String, Vec<f32>)]) -> Vec<u8> {
    let dim = items.first().map_or(0, |(_, v)| v.len());
    let mut out = MAGIC.to_vec();
    out.extend(digest_bytes(model_digest).expect("model digest"));
    out.extend((dim as u32).to_le_bytes());
    out.extend((items.len() as u32).to_le_bytes());
    for (text, v) in items {
        assert_eq!(v.len(), dim);
        let max = v.iter().fold(1e-12f32, |m, x| m.max(x.abs()));
        out.extend(fingerprint(text));
        out.extend(v.iter().flat_map(|x| ((x / max * 32767.0).round() as i16).to_le_bytes()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: &str = "7907646426070047a77226ac3e684fbbe8410524f7b4a74d02837e43f2146bab";
    const OTHER_MODEL: &str = "0007646426070047a77226ac3e684fbbe8410524f7b4a74d02837e43f2146bab";

    fn sample() -> Vec<(String, Vec<f32>)> {
        (0..20)
            .map(|n| {
                let v: Vec<f32> = (0..768).map(|i| ((i * 7 + n * 131) as f32).sin()).collect();
                (format!("[Guideline — Section] Excerpt {n}, діагностика"), l2_normalize(&v))
            })
            .collect()
    }

    #[test]
    fn a_ready_vector_points_where_the_computed_one_does() {
        let items = sample();
        let ready = ReadyVectors::parse(&encode(MODEL, &items), MODEL).unwrap();
        for (text, v) in &items {
            let got = ready.get(text).unwrap();
            let cos: f32 = got.iter().zip(v).map(|(a, b)| a * b).sum();
            assert!(cos > 0.999_999, "{cos}");
        }
    }

    #[test]
    fn a_changed_excerpt_has_no_ready_vector() {
        let items = sample();
        let ready = ReadyVectors::parse(&encode(MODEL, &items), MODEL).unwrap();
        assert!(ready.get(&format!("{}.", items[0].0)).is_none());
    }

    #[test]
    fn vectors_of_another_model_are_not_used() {
        let file = encode(MODEL, &sample());
        assert!(ReadyVectors::parse(&file, OTHER_MODEL).is_none());
        assert!(ReadyVectors::parse(&file, "").is_none());
    }

    #[test]
    fn each_build_of_the_model_has_its_own_file() {
        let name = file_name("cardiology", MODEL).unwrap();
        assert_eq!(name, "cardiology.790764642607.vec");
        assert_eq!(file_name("cardiology", &format!("sha256:{MODEL}")).unwrap(), name);
        assert_ne!(file_name("cardiology", OTHER_MODEL).unwrap(), name);
        assert!(file_name("cardiology", "").is_none());
    }

    #[test]
    fn a_damaged_file_is_not_used() {
        let file = encode(MODEL, &sample());
        assert!(ReadyVectors::parse(&file[..file.len() - 1], MODEL).is_none());
        assert!(ReadyVectors::parse(&file[..20], MODEL).is_none());
        assert!(ReadyVectors::parse(b"", MODEL).is_none());
    }

    /// One excerpt with the vector the engine gave for it, kept in LD_WORK between the steps below
    #[derive(serde::Serialize, serde::Deserialize)]
    struct Computed {
        doc: String,
        section: String,
        text: String,
        vector: Vec<f32>,
    }

    fn work_file(pack: &str) -> std::path::PathBuf {
        std::path::Path::new(&std::env::var("LD_WORK").expect("LD_WORK")).join(format!("{pack}.json"))
    }

    fn packs_dir() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs")
    }

    /// LD_OUT, or packs/, whose files go into the installers
    fn ready_dir() -> std::path::PathBuf {
        std::env::var("LD_OUT").map_or(packs_dir(), Into::into)
    }

    fn pack_articles(pack: &str) -> Vec<serde_json::Value> {
        let raw = std::fs::read_to_string(packs_dir().join(format!("{pack}.json"))).unwrap();
        let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
        v["documents"].as_array().unwrap().clone()
    }

    /// The engine, the name of the build in LD_MODEL (by default the one of this system) and its digest
    async fn engine_and_model() -> (crate::engine::EngineManager, String, String) {
        use crate::engine::{EngineManager, BIOMED_MODEL};
        let engine = EngineManager::new(std::path::PathBuf::from("."));
        let model = std::env::var("LD_MODEL").unwrap_or(BIOMED_MODEL.to_string());
        let digest = engine.status("medgemma2").await.model_digest(&model).to_string();
        assert!(!digest.is_empty(), "{model} is not installed");
        (engine, model, digest)
    }

    // Vectors already in LD_WORK are packed again without computing them.
    // LD_MODEL=embeddinggemma-biomed:740m-q8_0 makes the file for Windows and Linux on a Mac; give
    // each build its own LD_WORK.
    // Makes packs/<set>.<build>.vec. Needs a running engine with the search model and the internet:
    // LD_PACK=cardiology LD_WORK=/some/folder cargo test --release make_the_file -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn make_the_file() {
        use crate::ingest_pmc::fetch_and_parse_pmc;
        let pack = std::env::var("LD_PACK").expect("LD_PACK");
        let (engine, model, digest) = engine_and_model().await;
        let saved = std::fs::read(work_file(&pack)).ok();
        let mut all: Vec<Computed> = saved.map_or(Vec::new(), |f| serde_json::from_slice(&f).unwrap());
        let articles = if all.is_empty() { pack_articles(&pack) } else { Vec::new() };
        for d in articles {
            let s = |key: &str| d[key].as_str().unwrap().to_string();
            let article = fetch_and_parse_pmc(
                &engine.client, &s("pmcid"), &s("xml_api_url"), &s("title"), &s("short"), &s("license"), &s("source_url"),
            )
            .await
            .unwrap_or_else(|e| panic!("{}: {e}", s("short")));
            let texts: Vec<String> = article.chunks.iter().map(|c| c.text.clone()).collect();
            let started = std::time::Instant::now();
            let vectors = engine.embed_texts(&texts, &model, |_| {}).await.unwrap();
            assert_eq!(vectors.len(), texts.len());
            println!("{}: {} excerpts, {:.1} s", s("short"), texts.len(), started.elapsed().as_secs_f32());
            all.extend(article.chunks.into_iter().zip(vectors).map(|(c, vector)| Computed {
                doc: s("pmcid"),
                section: c.section,
                text: c.text,
                vector,
            }));
            tokio::time::sleep(std::time::Duration::from_millis(380)).await;
        }
        std::fs::write(work_file(&pack), serde_json::to_vec(&all).unwrap()).unwrap();
        let items: Vec<_> = all.into_iter().map(|c| (c.text, c.vector)).collect();
        let file = encode(&digest, &items);
        println!("{pack}: {} excerpts, {} bytes", items.len(), file.len());
        std::fs::write(ready_dir().join(file_name(&pack, &digest).unwrap()), file).unwrap();
    }

    // Asks both libraries the same questions, after make_the_file with the same variables.
    // LD_QUESTIONS is a text file with one question per line.
    #[tokio::test]
    #[ignore]
    async fn the_same_quotes_are_found() {
        use crate::db::{LibraryDb, NewChunk, NewDocument};
        use crate::engine::query_prefix;
        let pack = std::env::var("LD_PACK").expect("LD_PACK");
        let (engine, model, digest) = engine_and_model().await;
        let all: Vec<Computed> = serde_json::from_slice(&std::fs::read(work_file(&pack)).unwrap()).unwrap();
        let ready = ReadyVectors::load(&ready_dir(), &pack, &digest).unwrap();
        let library = |name: &str, vector: &dyn Fn(&Computed) -> Vec<f32>| {
            let path = work_file(&pack).with_extension(format!("{name}.sqlite3"));
            let _ = std::fs::remove_file(&path);
            let db = LibraryDb::open(&path).unwrap();
            for d in pack_articles(&pack) {
                let id = d["pmcid"].as_str().unwrap().to_string();
                let chunks: Vec<NewChunk> = all
                    .iter()
                    .filter(|c| c.doc == id)
                    .map(|c| NewChunk {
                        section: c.section.clone(),
                        page_num: None,
                        text: c.text.clone(),
                        embedding: vector(c),
                    })
                    .collect();
                let doc = NewDocument {
                    doc_id: id,
                    pack_id: Some(pack.clone()),
                    source_type: "preset".into(),
                    short: d["short"].as_str().unwrap().into(),
                    title: String::new(),
                    year: None,
                    condition: String::new(),
                    journal: String::new(),
                    license: String::new(),
                    license_url: String::new(),
                    source_url: String::new(),
                    local_path: None,
                    full_html: String::new(),
                };
                db.upsert_document(&doc, &chunks).unwrap();
            }
            db
        };
        let old = library("computed", &|c| c.vector.clone());
        let new = library("ready", &|c| ready.get(&c.text).unwrap());
        let questions = std::fs::read_to_string(std::env::var("LD_QUESTIONS").unwrap()).unwrap();
        for dim in [768, 256] {
            let (mut asked, mut same_list, mut same_first, mut shared) = (0, 0, 0, 0);
            for q in questions.lines().filter(|l| !l.trim().is_empty()) {
                let input = format!("{}{}", query_prefix("clinical_guideline"), q);
                let v = engine.embed_texts(&[input], &model, |_| {}).await.unwrap().remove(0);
                let ids = |db: &LibraryDb| -> Vec<i64> {
                    db.search(&v, dim, 8, None, None).unwrap().iter().map(|h| h.chunk_id).collect()
                };
                let (a, b) = (ids(&old), ids(&new));
                asked += 1;
                same_list += (a == b) as usize;
                same_first += (a[0] == b[0]) as usize;
                shared += a.iter().filter(|id| b.contains(id)).count();
            }
            println!("{dim} numbers: {asked} questions, first quote the same {same_first}, whole list and order the same {same_list}, shared quotes {shared} of {}", asked * 8);
            assert_eq!((same_first, same_list), (asked, asked));
        }
    }
}
