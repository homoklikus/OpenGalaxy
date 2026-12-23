//! Klient HTTP usług GOG z automatycznym odświeżaniem tokenu.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde::de::DeserializeOwned;
use tokio::sync::Mutex;

use crate::konto::{self, Tokeny};
use crate::stale;

pub struct Klient {
    http: reqwest::Client,
    tokeny: Mutex<Option<Tokeny>>,
    /// Czy zapisywać odświeżone tokeny na dysk.
    trwaly: bool,
    zamkniety: AtomicBool,
}

impl Klient {
    pub fn nowy_http() -> Result<reqwest::Client> {
        Ok(reqwest::Client::builder()
            .user_agent(stale::USER_AGENT)
            // gamesdb potrafi przekierować przez sso.gog.com/session/relogin – ciasteczka muszą przetrwać łańcuch
            .cookie_store(true)
            // limit ciszy, nie całego zapytania: duży instalator może pobierać się godzinami
            .read_timeout(Duration::from_secs(30))
            .connect_timeout(Duration::from_secs(10))
            .build()?)
    }

    /// Klient z tokenami z dysku (`~/.config/opengalaxy/konto.json`).
    pub fn z_dysku() -> Result<Self> {
        Ok(Self { http: Self::nowy_http()?, tokeny: Mutex::new(Tokeny::wczytaj()?), trwaly: true, zamkniety: AtomicBool::new(false) })
    }

    pub fn z_tokenami(t: Tokeny) -> Result<Self> {
        Ok(Self { http: Self::nowy_http()?, tokeny: Mutex::new(Some(t)), trwaly: false, zamkniety: AtomicBool::new(false) })
    }

    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }

    /// Kończy pracę klienta po wylogowaniu: nie wyda już tokenów i niczego nie zapisze na dysku.
    pub fn zamknij(&self) {
        self.zamkniety.store(true, Ordering::Relaxed);
    }

    pub fn zamkniety(&self) -> bool {
        self.zamkniety.load(Ordering::Relaxed)
    }

    /// Ważne tokeny – odświeża je, gdy wygasają.
    pub async fn tokeny(&self) -> Result<Tokeny> {
        self.wazne_tokeny(None).await
    }

    /// `odrzucony` – access token, na który serwer odpowiedział 401 (odświeżamy, nawet jeśli wygląda na ważny).
    async fn wazne_tokeny(&self, odrzucony: Option<&str>) -> Result<Tokeny> {
        let mut g = self.tokeny.lock().await;
        if self.zamkniety() {
            bail!("wylogowano");
        }
        let mut t = g.clone().context("nie zalogowano – uruchom `og login`")?;
        let dobry = |t: &Tokeny| t.wazny() && odrzucony != Some(t.access_token.as_str());
        if dobry(&t) {
            return Ok(t);
        }
        // GOG wydaje przy odświeżeniu nowy refresh token, a z konta korzysta kilka procesów (interfejs, `og graj`):
        // odświeża jeden naraz, pozostałe biorą wynik z dysku
        let mut _blokada = None;
        if self.trwaly {
            _blokada = Some(tokio::task::spawn_blocking(|| crate::sciezki::blokada("konto")).await??);
            t = match Tokeny::wczytaj()? {
                Some(d) if d.user_id == t.user_id => d,
                _ => bail!("wylogowano albo zmieniono konto – zaloguj się ponownie"),
            };
            if dobry(&t) {
                *g = Some(t.clone());
                return Ok(t);
            }
        }
        let n = konto::odswiez(&self.http, &t).await.context("odświeżenie tokenu")?;
        if self.zamkniety() {
            bail!("wylogowano");
        }
        if self.trwaly {
            n.zapisz()?;
        }
        *g = Some(n.clone());
        Ok(n)
    }

    /// Odświeża tokeny niezależnie od ich ważności.
    pub async fn wymus_odswiezenie(&self) -> Result<Tokeny> {
        let t = self.tokeny().await?;
        self.wazne_tokeny(Some(&t.access_token)).await
    }

    /// GET z autoryzacją; przy 401 jedno odświeżenie tokenu i ponowienie.
    pub async fn get_json<T: DeserializeOwned>(&self, url: &str) -> Result<T> {
        self.get_json_z(url, &[]).await
    }

    /// GET z autoryzacją i dodatkowymi nagłówkami.
    pub async fn get_json_z<T: DeserializeOwned>(&self, url: &str, naglowki: &[(&str, &str)]) -> Result<T> {
        let mut t = self.tokeny().await?;
        for proba in 0..2 {
            let mut z = self.http.get(url).bearer_auth(&t.access_token);
            for (n, v) in naglowki {
                z = z.header(*n, *v);
            }
            let r = z.send().await.with_context(|| format!("GET {url}"))?;
            let s = r.status();
            if s == reqwest::StatusCode::UNAUTHORIZED && proba == 0 {
                t = self.wazne_tokeny(Some(&t.access_token)).await?;
                continue;
            }
            if !s.is_success() {
                let tekst = r.text().await.unwrap_or_default();
                bail!("GET {url}: HTTP {s} {}", tekst.chars().take(200).collect::<String>());
            }
            return r.json().await.with_context(|| format!("JSON z {url}"));
        }
        bail!("GET {url}: autoryzacja nieudana")
    }

    /// POST JSON z autoryzacją; przy 401 jedno odświeżenie tokenu. Zwraca status (sukces 2xx).
    pub async fn post_json(&self, url: &str, cialo: &serde_json::Value) -> Result<reqwest::StatusCode> {
        let mut t = self.tokeny().await?;
        for proba in 0..2 {
            let r = self.http.post(url).bearer_auth(&t.access_token).json(cialo).send().await.with_context(|| format!("POST {url}"))?;
            let s = r.status();
            if s == reqwest::StatusCode::UNAUTHORIZED && proba == 0 {
                t = self.wazne_tokeny(Some(&t.access_token)).await?;
                continue;
            }
            if !s.is_success() {
                let tekst = r.text().await.unwrap_or_default();
                bail!("POST {url}: HTTP {s} {}", tekst.chars().take(200).collect::<String>());
            }
            return Ok(s);
        }
        bail!("POST {url}: autoryzacja nieudana")
    }

    /// Dowolne zapytanie z autoryzacją (POST/DELETE…) z opcjonalnym ciałem JSON; zwraca odpowiedź JSON
    /// (pustą wartość, gdy odpowiedź nie ma treści). Przy 401 jedno odświeżenie tokenu.
    pub async fn zapytanie_json(&self, metoda: reqwest::Method, url: &str, cialo: Option<&serde_json::Value>) -> Result<serde_json::Value> {
        let mut t = self.tokeny().await?;
        for proba in 0..2 {
            let mut z = self.http.request(metoda.clone(), url).bearer_auth(&t.access_token);
            if let Some(c) = cialo {
                z = z.json(c);
            }
            let r = z.send().await.with_context(|| format!("{metoda} {url}"))?;
            let s = r.status();
            if s == reqwest::StatusCode::UNAUTHORIZED && proba == 0 {
                t = self.wazne_tokeny(Some(&t.access_token)).await?;
                continue;
            }
            let tekst = r.text().await.unwrap_or_default();
            if !s.is_success() {
                bail!("{metoda} {url}: HTTP {s} {}", tekst.chars().take(200).collect::<String>());
            }
            return Ok(serde_json::from_str(&tekst).unwrap_or(serde_json::Value::Null));
        }
        bail!("{metoda} {url}: autoryzacja nieudana")
    }

    /// GET bez autoryzacji (usługi publiczne, np. gamesdb).
    pub async fn get_json_publiczny<T: DeserializeOwned>(&self, url: &str) -> Result<T> {
        let r = self.http.get(url).send().await.with_context(|| format!("GET {url}"))?;
        let s = r.status();
        if !s.is_success() {
            bail!("GET {url}: HTTP {s}");
        }
        r.json().await.with_context(|| format!("JSON z {url}"))
    }
}
