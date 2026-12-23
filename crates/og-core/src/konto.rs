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
use serde_json::Value;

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
    let tmp = p.with_extension(format!("{}.tmp", std::process::id()));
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

/// GET do auth.gog.com. Adres zawiera refresh token, więc błędy połączenia są pokazywane bez adresu.
async fn odpowiedz_auth(http: &reqwest::Client, u: url::Url) -> Result<Value> {
    let r = http.get(u).send().await.map_err(reqwest::Error::without_url).context("połączenie z auth.gog.com")?;
    let status = r.status();
    let tekst = r.text().await.map_err(reqwest::Error::without_url).context("odpowiedź auth.gog.com")?;
    let v: Value = serde_json::from_str(&tekst).unwrap_or(Value::Null);
    if let Some(e) = blad_auth(&v) {
        bail!("auth.gog.com odrzucił żądanie (HTTP {status}): {e}");
    }
    if !status.is_success() {
        bail!("auth.gog.com: HTTP {status}");
    }
    Ok(v)
}

/// Opis błędu OAuth: `{"error": "invalid_grant", "error_description": "…"}`.
fn blad_auth(v: &Value) -> Option<String> {
    let e = v["error"].as_str()?;
    Some(match v["error_description"].as_str() {
        Some(o) => format!("{e} – {o}"),
        None => e.to_string(),
    })
}

/// Token gry (zapisy w chmurze, osiągnięcia, tabele wyników).
#[derive(Clone, Debug)]
pub struct TokenGry {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub user_id: String,
    /// Czas wygaśnięcia (sekundy uniksowe).
    pub wygasa: u64,
}

impl TokenGry {
    pub fn wazny(&self) -> bool {
        self.wygasa > teraz() + 120
    }
}

/// Wymienia refresh token użytkownika na token gry (`without_new_session=1` – sesja użytkownika bez zmian).
pub async fn token_gry(k: &crate::Klient, client_id: &str, client_secret: &str) -> Result<TokenGry> {
    let t = k.tokeny().await?;
    let mut u = url::Url::parse(&format!("{}/token", stale::AUTH))?;
    u.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("client_secret", client_secret)
        .append_pair("grant_type", "refresh_token")
        .append_pair("refresh_token", &t.refresh_token)
        .append_pair("without_new_session", "1");
    let v = odpowiedz_auth(k.http(), u).await.with_context(|| format!("token gry {client_id}"))?;
    Ok(TokenGry {
        access_token: v["access_token"].as_str().context("token gry: brak access_token")?.into(),
        refresh_token: v["refresh_token"].as_str().map(String::from),
        user_id: v["user_id"].as_str().map(String::from).unwrap_or(t.user_id),
        wygasa: teraz() + v["expires_in"].as_u64().unwrap_or(3600),
    })
}

async fn zadanie_tokenu(http: &reqwest::Client, parametry: &[(&str, &str)]) -> Result<Tokeny> {
    let mut u = url::Url::parse(&format!("{}/token", stale::AUTH))?;
    u.query_pairs_mut()
        .append_pair("client_id", stale::CLIENT_ID)
        .append_pair("client_secret", stale::CLIENT_SECRET)
        .extend_pairs(parametry);
    let v = odpowiedz_auth(http, u).await?;
    let o: OdpowiedzTokenu = serde_json::from_value(v).context("niezrozumiała odpowiedź auth.gog.com")?;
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
    fn blad_oauth() {
        let v = serde_json::json!({"error": "invalid_grant", "error_description": "The refresh token is invalid."});
        assert_eq!(blad_auth(&v).unwrap(), "invalid_grant – The refresh token is invalid.");
        assert!(blad_auth(&serde_json::json!({"access_token": "x"})).is_none());
    }

    #[test]
    fn adres_logowania() {
        let u = url_logowania();
        assert!(u.starts_with("https://auth.gog.com/auth?client_id=46899977096215655"));
        assert!(u.contains("redirect_uri=https%3A%2F%2Fembed.gog.com%2Fon_login_success%3Forigin%3Dclient"));
    }
}
