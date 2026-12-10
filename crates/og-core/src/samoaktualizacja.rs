//! Aktualizacje samego OpenGalaxy z wydań na GitHubie (homoklikus/OpenGalaxy).
//!
//! Wydanie (workflow `.github/workflows/release.yml`, tag `vX.Y.Z`) zawiera `opengalaxy-linux-x86_64.tar.gz`
//! (katalog `opengalaxy/` z programami `og` i `opengalaxy`) oraz `….sha256`. Aktualizacja pobiera archiwum,
//! sprawdza SHA-256 i podmienia programy w katalogu, z którego uruchomiono bieżący program (atomowo: zapis obok + rename).
//! Wersja przenośna (AppImage) pobiera `OpenGalaxy-x86_64.AppImage` i podmienia sam plik AppImage.

use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde_json::Value;

pub const REPOZYTORIUM: &str = "homoklikus/OpenGalaxy";
const ARCHIWUM: &str = "opengalaxy-linux-x86_64.tar.gz";
pub const APPIMAGE: &str = "OpenGalaxy-x86_64.AppImage";

#[derive(Clone, Debug)]
pub struct Wydanie {
    pub wersja: String,
    pub adres_archiwum: String,
    pub adres_sumy: Option<String>,
    pub strona: String,
}

pub fn wersja_biezaca() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// `v1.2.3` / `1.2.3-beta` → (1, 2, 3); porównanie numeryczne.
fn klucz(w: &str) -> Vec<u64> {
    w.trim_start_matches('v').split(['.', '-', '+']).take(3).map(|x| x.parse().unwrap_or(0)).collect()
}

pub fn nowsza(kandydat: &str, biezaca: &str) -> bool {
    klucz(kandydat) > klucz(biezaca)
}

/// Najnowsze wydanie na GitHubie, jeśli jest nowsze niż bieżąca wersja.
pub async fn sprawdz(http: &reqwest::Client) -> Result<Option<Wydanie>> {
    let r = http
        .get(format!("https://api.github.com/repos/{REPOZYTORIUM}/releases/latest"))
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", concat!("OpenGalaxy/", env!("CARGO_PKG_VERSION")))
        .send()
        .await?;
    if r.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None); // brak wydań
    }
    let v: Value = r.error_for_status()?.json().await?;
    let wersja = v["tag_name"].as_str().context("wydanie bez tagu")?.trim_start_matches('v').to_string();
    if !nowsza(&wersja, wersja_biezaca()) {
        return Ok(None);
    }
    let zasob = |nazwa: &str| {
        v["assets"].as_array().into_iter().flatten().find(|a| a["name"] == nazwa).and_then(|a| a["browser_download_url"].as_str()).map(String::from)
    };
    let plik = if crate::sciezki::z_appimage() { APPIMAGE } else { ARCHIWUM };
    Ok(Some(Wydanie {
        adres_archiwum: zasob(plik).with_context(|| format!("wydanie nie zawiera pliku {plik}"))?,
        adres_sumy: zasob(&format!("{plik}.sha256")),
        strona: v["html_url"].as_str().unwrap_or_default().to_string(),
        wersja,
    }))
}

fn sha256_hex(b: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

/// Pobiera i instaluje wydanie do `katalog` (domyślnie katalog bieżącego programu). Zwraca podmienione pliki.
pub async fn zainstaluj(http: &reqwest::Client, w: &Wydanie, katalog: Option<&Path>) -> Result<Vec<PathBuf>> {
    let appimage = katalog.is_none() && crate::sciezki::z_appimage();
    let katalog = match katalog {
        Some(k) => k.to_path_buf(),
        None => crate::sciezki::plik_programu().context("plik programu")?.parent().context("katalog programu")?.to_path_buf(),
    };
    let ua = concat!("OpenGalaxy/", env!("CARGO_PKG_VERSION"));
    let archiwum = http.get(&w.adres_archiwum).header("User-Agent", ua).send().await?.error_for_status()?.bytes().await?;
    match &w.adres_sumy {
        Some(a) => {
            let tekst = http.get(a).header("User-Agent", ua).send().await?.error_for_status()?.text().await?;
            let oczekiwana = tekst.split_whitespace().next().unwrap_or_default().to_lowercase();
            let rzeczywista = sha256_hex(&archiwum);
            if oczekiwana != rzeczywista {
                bail!("suma SHA-256 archiwum się nie zgadza ({rzeczywista} zamiast {oczekiwana})");
            }
        }
        None => bail!("wydanie nie ma pliku z sumą SHA-256 – nie instaluję niesprawdzonego archiwum"),
    }
    if appimage {
        // podmiana pliku AppImage (działająca kopia zostaje zamontowana do końca)
        let cel = crate::sciezki::plik_programu().context("plik AppImage")?;
        let tmp = katalog.join(".OpenGalaxy.AppImage.og-nowy");
        std::fs::write(&tmp, &archiwum)?;
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))?;
        std::fs::rename(&tmp, &cel)?;
        return Ok(vec![cel]);
    }
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(&archiwum[..]));
    let mut podmienione = Vec::new();
    for e in tar.entries()? {
        let mut e = e?;
        let sciezka = e.path()?.to_path_buf();
        let Some(nazwa) = sciezka.file_name().and_then(|n| n.to_str()).map(String::from) else { continue };
        if !matches!(nazwa.as_str(), "og" | "opengalaxy") {
            continue;
        }
        let mut dane = Vec::new();
        e.read_to_end(&mut dane)?;
        let cel = katalog.join(&nazwa);
        let tmp = katalog.join(format!(".{nazwa}.og-nowy"));
        std::fs::write(&tmp, &dane)?;
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))?;
        std::fs::rename(&tmp, &cel)?;
        podmienione.push(cel);
    }
    if podmienione.is_empty() {
        bail!("archiwum nie zawiera programów og/opengalaxy");
    }
    Ok(podmienione)
}

#[cfg(test)]
mod testy {
    #[test]
    fn wersje() {
        assert!(super::nowsza("0.2.0", "0.1.9"));
        assert!(super::nowsza("v1.0.0", "0.9.9"));
        assert!(!super::nowsza("0.1.0", "0.1.0"));
        assert!(!super::nowsza("0.1.0-beta", "0.1.0"));
    }
}
