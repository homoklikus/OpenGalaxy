//! Konto GOG: logowanie OAuth 2 (kod autoryzacji), odświeżanie tokenu, zapis na dysku.
//!
//! Przepływ jak w GOG Galaxy: strona `auth.gog.com/auth` → przekierowanie na
//! `embed.gog.com/on_login_success?origin=client&code=…` → wymiana kodu na tokeny
//! (`GET auth.gog.com/token`). Odświeżanie: `grant_type=refresh_token`.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};

use crate::{sciezki, stale};

/// Tokeny zalogowanego użytkownika.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Tokeny {
    pub access_token: String,
    pub refresh_token: String,
    pub user_id: String,
    /// Czas wygaśnięcia access_token (sekundy uniksowe).
    pub wygasa: u64,
    #[serde(default)]
    pub session_id: Option<String>,
}

/// Odpowiedź `auth.gog.com/token`.
#[derive(Deserialize)]
struct OdpowiedzTokenu {
    access_token: String,
    expires_in: u64,
    refresh_token: String,
    user_id: String,
    #[serde(default)]
    session_id: Option<String>,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    error_description: Option<String>,
}

fn teraz() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

impl Tokeny {
    /// Czy access_token jest jeszcze ważny (z zapasem 2 minut).
    pub fn wazny(&self) -> bool {
        self.wygasa > teraz() + 120
    }

    pub fn sekundy_do_wygasniecia(&self) -> i64 {
        self.wygasa as i64 - teraz() as i64
    }

    pub fn wczytaj() -> Result<Option<Self>> {
        let p = sciezki::plik_konta()?;
        if !p.exists() {
            return Ok(None);
        }
        let t = fs::read_to_string(&p).with_context(|| format!("odczyt {}", p.display()))?;
        Ok(Some(serde_json::from_str(&t).context("uszkodzony plik konta")?))
    }

    pub fn zapisz(&self) -> Result<()> {
        let p = sciezki::plik_konta()?;
        zapisz_prywatnie(&p, &serde_json::to_vec_pretty(self)?)
    }

    pub fn usun() -> Result<()> {
        let p = sciezki::plik_konta()?;
        if p.exists() {
            fs::remove_file(p)?;
        }
        Ok(())
    }
}

fn zapisz_prywatnie(p: &Path, dane: &[u8]) -> Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    if let Some(k) = p.parent() {
        fs::create_dir_all(k)?;
    }
    let tmp = p.with_extension("tmp");
    let mut f = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
    f.write_all(dane)?;
    f.sync_all()?;
    fs::rename(&tmp, p)?;
    Ok(())
}

/// Adres strony logowania GOG do otwarcia w przeglądarce.
pub fn url_logowania() -> String {
    let mut u = url::Url::parse(&format!("{}/auth", stale::AUTH)).expect("stały adres");
    u.query_pairs_mut()
        .append_pair("client_id", stale::CLIENT_ID)
        .append_pair("redirect_uri", stale::REDIRECT_URI)
        .append_pair("response_type", "code")
        .append_pair("layout", "galaxy");
    u.into()
}

/// Wyciąga kod autoryzacji z wklejonego adresu przekierowania albo przyjmuje sam kod.
pub fn kod_z_wejscia(wejscie: &str) -> Result<String> {
    let w = wejscie.trim();
    if w.is_empty() {
        bail!("pusty kod");
    }
    if w.contains("code=") || w.starts_with("http://") || w.starts_with("https://") {
        let u = url::Url::parse(w).context("niepoprawny adres przekierowania")?;
        return u
            .query_pairs()
            .find(|(k, _)| k == "code")
            .map(|(_, v)| v.into_owned())
            .ok_or_else(|| anyhow!("w adresie nie ma parametru code"));
    }
    Ok(w.to_string())
}

async fn zadanie_tokenu(http: &reqwest::Client, parametry: &[(&str, &str)]) -> Result<Tokeny> {
    let mut u = url::Url::parse(&format!("{}/token", stale::AUTH))?;
    u.query_pairs_mut()
        .append_pair("client_id", stale::CLIENT_ID)
        .append_pair("client_secret", stale::CLIENT_SECRET)
        .extend_pairs(parametry);
    let r = http.get(u).send().await.context("połączenie z auth.gog.com")?;
    let status = r.status();
    let o: OdpowiedzTokenu = r
        .json()
        .await
        .with_context(|| format!("niezrozumiała odpowiedź auth.gog.com (HTTP {status})"))?;
    if let Some(e) = o.error {
        bail!("auth.gog.com odrzucił żądanie: {e} {}", o.error_description.unwrap_or_default());
    }
    Ok(Tokeny {
        access_token: o.access_token,
        refresh_token: o.refresh_token,
        user_id: o.user_id,
        wygasa: teraz() + o.expires_in,
        session_id: o.session_id,
    })
}

/// Wymiana kodu autoryzacji na tokeny.
pub async fn wymien_kod(http: &reqwest::Client, kod: &str) -> Result<Tokeny> {
    zadanie_tokenu(
        http,
        &[("grant_type", "authorization_code"), ("code", kod), ("redirect_uri", stale::REDIRECT_URI)],
    )
    .await
}

/// Odświeżenie tokenu (GOG wydaje przy tym nowy refresh_token).
pub async fn odswiez(http: &reqwest::Client, t: &Tokeny) -> Result<Tokeny> {
    zadanie_tokenu(http, &[("grant_type", "refresh_token"), ("refresh_token", &t.refresh_token)]).await
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn kod_z_adresu() {
        let k = kod_z_wejscia("https://embed.gog.com/on_login_success?origin=client&code=ABC-123_x").unwrap();
        assert_eq!(k, "ABC-123_x");
        assert_eq!(kod_z_wejscia("  XYZ ").unwrap(), "XYZ");
        assert!(kod_z_wejscia("https://embed.gog.com/on_login_success?origin=client").is_err());
    }

    #[test]
    fn adres_logowania() {
        let u = url_logowania();
        assert!(u.starts_with("https://auth.gog.com/auth?client_id=46899977096215655"));
        assert!(u.contains("redirect_uri=https%3A%2F%2Fembed.gog.com%2Fon_login_success%3Forigin%3Dclient"));
    }
}
