//! GalaxyPeer – biblioteki SDK ładowane przez gry z katalogu wskazanego w LIBRARY_INFO_RESPONSE.
//!
//! GOG Galaxy (GalaxyUpdater) pobiera je z `cfg.gog.com/desktop-galaxy-peer/8/master/files-windows.json`
//! (`{baseURI, version, timestamp, files[{path: "peer/msvc-18/GalaxyPeer64.dll", resource, hash, sha256, size}]}`),
//! plik = `{baseURI}/{resource}` (ZIP z jednym plikiem) i kładzie w `ProgramData\GOG.com\Galaxy\redists\peer\msvc-*`.
//! OpenGalaxy trzyma je w `~/.cache/opengalaxy/peer` i podaje grze ścieżkę `Z:\…` (dysk Z: = `/` w Wine i Protonie).

use std::fs;
use std::io::Read;
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use crate::sciezki;

const LISTA: &str = "https://cfg.gog.com/desktop-galaxy-peer/8/master/files-windows.json";

#[derive(Deserialize)]
struct Lista {
    #[serde(rename = "baseURI")]
    base_uri: String,
    version: String,
    files: Vec<Plik>,
}

#[derive(Deserialize)]
struct Plik {
    path: String,
    resource: String,
    /// Rozmiar archiwum ZIP.
    size: u64,
    /// SHA-256 rozpakowanego pliku.
    sha256: String,
}

fn sha256(b: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

/// Katalog z `msvc-*/GalaxyPeer*.dll`; pobiera brakujące pliki. Zwraca (katalog, wersja).
pub async fn zapewnij(http: &reqwest::Client) -> Result<(PathBuf, String)> {
    let baza = sciezki::pamiec_podreczna()?.join("peer");
    let lista: Lista = match http.get(LISTA).send().await.and_then(|r| r.error_for_status()) {
        Ok(r) => r.json().await?,
        Err(e) => {
            // bez sieci: użyj tego, co już jest
            if baza.join("msvc-18").is_dir() {
                return Ok((baza, "?".into()));
            }
            return Err(e).context("lista plików GalaxyPeer");
        }
    };
    for f in &lista.files {
        let wzgl = f.path.strip_prefix("peer/").unwrap_or(&f.path);
        let cel = baza.join(crate::instalacja::sciezka_wzgledna(wzgl)?);
        // porównanie sum: uszkodzony plik i nowa wersja od GOG są pobierane ponownie
        if fs::read(&cel).is_ok_and(|b| sha256(&b) == f.sha256) {
            continue;
        }
        let url = format!("{}/{}", lista.base_uri, f.resource);
        let zip = http.get(&url).send().await?.error_for_status()?.bytes().await?;
        if zip.len() as u64 != f.size {
            bail!("{}: rozmiar {} zamiast {}", f.path, zip.len(), f.size);
        }
        let mut a = zip::ZipArchive::new(std::io::Cursor::new(zip.to_vec()))?;
        let mut plik = a.by_index(0)?;
        let mut dane = Vec::new();
        plik.read_to_end(&mut dane)?;
        if sha256(&dane) != f.sha256 {
            bail!("{}: niezgodna suma SHA-256", f.path);
        }
        sciezki::zapisz_atomowo(&cel, &dane)?;
    }
    Ok((baza, lista.version))
}

/// Ścieżka uniksowa jako ścieżka Windows na dysku Z:.
pub fn sciezka_z(p: &std::path::Path) -> String {
    format!("Z:{}", p.to_string_lossy().replace('/', "\\"))
}
