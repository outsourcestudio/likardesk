//! The list of specialty sets published on GitHub apart from the application, so that new articles
//! need no new version of it. The list is signed with the key of the application updates; it names
//! the files with ready search vectors and their checksums, so those need no signature of their own.

use crate::PackFullFile;
use base64::{engine::general_purpose::STANDARD, Engine};
use minisign_verify::{PublicKey, Signature};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::time::Duration;

/// A release of its own, which is never "the latest" one: that name belongs to the application.
pub const CATALOG_URL: &str = "https://github.com/outsourcestudio/likardesk/releases/download/packs";
const LIST: &str = "catalog.json";
const SIGNATURE: &str = "catalog.json.sig";
/// Raised when an older application could not read the list correctly
const FORMAT: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Catalog {
    pub format: u32,
    /// Grows with every change of the sets; the list inside the application has one too
    pub revision: u64,
    pub packs: Vec<PackFullFile>,
    #[serde(default)]
    pub ready: Vec<ReadyFile>,
}

/// Search vectors of one set for one build of the search model
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReadyFile {
    pub file: String,
    pub sha256: String,
}

impl Catalog {
    /// The list saved at the last check. A damaged or changed one is not used.
    pub fn load(dir: &Path, public_key: &str) -> Option<Self> {
        let list = std::fs::read(dir.join(LIST)).ok()?;
        let signature = std::fs::read_to_string(dir.join(SIGNATURE)).ok()?;
        Self::open(&list, &signature, public_key).ok()
    }

    fn open(list: &[u8], signature: &str, public_key: &str) -> Result<Self, String> {
        verify(list, signature, public_key)?;
        let catalog: Self = serde_json::from_slice(list).map_err(|e| e.to_string())?;
        if catalog.format != FORMAT {
            return Err(format!("the list of presets has format {}", catalog.format));
        }
        Ok(catalog)
    }

    /// The published list, saved to `dir`; None when `known` is still the current one.
    /// The signature is small and changes with the list, so usually only it is downloaded.
    pub async fn fetch(
        client: &reqwest::Client,
        url: &str,
        dir: &Path,
        public_key: &str,
        known: Option<u64>,
    ) -> Result<Option<Self>, String> {
        let wait = Duration::from_secs(30);
        let signature = download(client, &format!("{url}/{SIGNATURE}"), wait).await?;
        let signature = String::from_utf8(signature).map_err(|e| e.to_string())?;
        let saved = std::fs::read_to_string(dir.join(SIGNATURE)).unwrap_or_default();
        if known.is_some() && saved == signature {
            return Ok(None);
        }
        let list = download(client, &format!("{url}/{LIST}"), wait).await?;
        let catalog = Self::open(&list, &signature, public_key)?;
        // An old list has a valid signature too
        if known.is_some_and(|known| catalog.revision < known) {
            return Err("the published list of presets is older than the known one".into());
        }
        // The signature goes last: without it an unfinished list is downloaded again
        let save = |name: &str, bytes: &[u8]| {
            let part = dir.join(format!("{name}.part"));
            std::fs::write(&part, bytes).and_then(|_| std::fs::rename(&part, dir.join(name)))
        };
        save(LIST, &list).and_then(|_| save(SIGNATURE, signature.as_bytes())).map_err(|e| e.to_string())?;
        Ok(Some(catalog))
    }

    pub fn ready_file(&self, name: &str) -> Option<&ReadyFile> {
        self.ready.iter().find(|r| r.file == name)
    }
}

impl ReadyFile {
    pub async fn fetch(&self, client: &reqwest::Client, url: &str) -> Result<Vec<u8>, String> {
        let bytes = download(client, &format!("{url}/{}", self.file), Duration::from_secs(300)).await?;
        let sum: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        if sum != self.sha256 {
            return Err(format!("{}: wrong checksum", self.file));
        }
        Ok(bytes)
    }
}

async fn download(client: &reqwest::Client, url: &str, wait: Duration) -> Result<Vec<u8>, String> {
    let answer = async { client.get(url).timeout(wait).send().await?.error_for_status()?.bytes().await };
    Ok(answer.await.map_err(|e| e.to_string())?.to_vec())
}

/// Key and signature as the Tauri command line writes them: minisign files in base64
fn verify(data: &[u8], signature: &str, public_key: &str) -> Result<(), String> {
    let text = |encoded: &str| -> Result<String, String> {
        let bytes = STANDARD.decode(encoded.trim()).map_err(|e| e.to_string())?;
        String::from_utf8(bytes).map_err(|e| e.to_string())
    };
    let key = PublicKey::decode(&text(public_key)?).map_err(|e| e.to_string())?;
    let signature = Signature::decode(&text(signature)?).map_err(|e| e.to_string())?;
    key.verify(data, &signature, true).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    // Signed with a key made for this test only
    const KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDEzNkM3MjZGMDY0RTAyMkIKUldRckFrNEdiM0pzRXkxZ040MjVEWmlnTXVhMHpvZFpYRU5BWE5mMVFSZE9DL0pNQlBFcnYwM3oK";
    const LIST_7: &str = r#"{"format":1,"revision":7,"packs":[]}"#;
    const SIGNATURE_7: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVRckFrNEdiM0pzRTlINFYvT09KYXBjMXFKd2VzS2grcDUzWjJnZlRGTFAyUVJPbTdRb0xUeXZZTVFiR3NjbEJmaXVkeGVKdGtyOUVvK3RVRFRiL1FScDh2enN5WnZnVUFRPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4NTY3MDA2CWZpbGU6cjcuanNvbgpSWkRQanp5QU80Z3FTcXJEVGd4emIwaWpCcnFuT2FIaXIrYWo5cGxUKzBKVGpOSlQxWUcvRk1KZWRTcEYyL1ZqSEk0VktFN0loSWc4dy9tREQ4TDdCdz09Cg==";
    const LIST_6: &str = r#"{"format":1,"revision":6,"packs":[]}"#;
    const SIGNATURE_6: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVRckFrNEdiM0pzRXhHUVNES3dTYW42UXVEMTBSSmZXODJjTHdWM1poVWhwV1lRMWt1VEV1WlRCaTRCQUVWUzV0MHJLNVUvai8vM0F4aDJjT3RVcFBnbzFURmFmUE5ZN0FzPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4NTY3MDA2CWZpbGU6cjYuanNvbgp2QlZBSXUwbThSLy8zc3p6aUJUTnlUNFBldDVkNEFnQUJPM2twQUV2bnBWdkFlWHNTMVdqWWNUR2RwMXFDbDV5ZWRLTkIrNG5PMFVtWmlVOHRFZWdBQT09Cg==";

    #[test]
    fn only_a_list_signed_with_our_key_is_read() {
        assert_eq!(Catalog::open(LIST_7.as_bytes(), SIGNATURE_7, KEY).unwrap().revision, 7);
        assert!(Catalog::open(LIST_6.as_bytes(), SIGNATURE_7, KEY).is_err());
        assert!(Catalog::open(LIST_7.as_bytes(), "", KEY).is_err());
        assert!(Catalog::open(LIST_7.as_bytes(), SIGNATURE_7, "").is_err());
    }

    /// Serves one list; answers as many requests as the test makes
    fn site(list: &'static str, signature: &'static str) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut request = [0; 2048];
                let n = stream.read(&mut request).unwrap();
                let wants_signature = String::from_utf8_lossy(&request[..n]).contains(".sig ");
                let body = if wants_signature { signature } else { list };
                let head = format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len());
                stream.write_all((head + body).as_bytes()).unwrap();
            }
        });
        url
    }

    #[tokio::test]
    async fn a_new_list_is_saved_and_an_old_one_is_refused() {
        let dir = std::env::temp_dir().join(format!("likardesk-catalog-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let client = reqwest::Client::new();
        let (new, old) = (site(LIST_7, SIGNATURE_7), site(LIST_6, SIGNATURE_6));

        let first = Catalog::fetch(&client, &new, &dir, KEY, None).await.unwrap();
        assert_eq!(first.unwrap().revision, 7);
        assert_eq!(Catalog::load(&dir, KEY).unwrap().revision, 7);
        assert!(Catalog::fetch(&client, &new, &dir, KEY, Some(7)).await.unwrap().is_none(), "nothing new");
        assert!(Catalog::fetch(&client, &old, &dir, KEY, Some(7)).await.is_err(), "a rollback");
        assert_eq!(Catalog::load(&dir, KEY).unwrap().revision, 7);

        std::fs::write(dir.join(LIST), LIST_6).unwrap();
        assert!(Catalog::load(&dir, KEY).is_none(), "the saved file was changed");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
