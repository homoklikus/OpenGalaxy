//! Tabele wyników (leaderboards) gier – REST `gameplay.gog.com` z tokenem gry, jak w GalaxyCommunication.exe:
//!
//! * `GET  clients/{client_id}/leaderboards[?keys=a,b]` – definicje tablic,
//! * `POST clients/{client_id}/leaderboards` – nowa tablica (`key`, `name`, `sort_method`, `display_type`),
//! * `GET  clients/{client_id}/leaderboards/{id}/entries` z `range_start`/`range_end`,
//!   `user`/`count_before`/`count_after` albo `users` – wpisy,
//! * `POST clients/{client_id}/users/{uid}/leaderboards/{id}` – wynik gracza (`score`, `force`, `details`).

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use crate::{Klient, stale};

const GAMEPLAY: &str = "https://gameplay.gog.com";

/// Połączenie z usługami gry: token gry i id użytkownika.
#[derive(Clone)]
pub struct Gra {
    pub client_id: String,
    pub token: String,
    pub uid: String,
}

/// Token gry z refresh tokenu użytkownika (`without_new_session=1`, jak SDK i zapisy w chmurze).
pub async fn polacz(k: &Klient, client_id: &str, client_secret: &str) -> Result<Gra> {
    let t = k.tokeny().await?;
    let url = format!(
        "{}/token?client_id={client_id}&client_secret={client_secret}&grant_type=refresh_token&refresh_token={}&without_new_session=1",
        stale::AUTH,
        t.refresh_token
    );
    let r = k.http().get(&url).send().await?;
    if !r.status().is_success() {
        let s = r.status();
        let opis: Value = r.json().await.unwrap_or(Value::Null);
        bail!("token gry {client_id}: HTTP {s} {}", opis["error_description"].as_str().or(opis["error"].as_str()).unwrap_or_default());
    }
    let v: Value = r.json().await?;
    Ok(Gra {
        client_id: client_id.into(),
        token: v["access_token"].as_str().context("brak access_token")?.into(),
        uid: v["user_id"].as_str().map(String::from).unwrap_or(t.user_id),
    })
}

#[derive(Clone, Debug)]
pub struct Tablica {
    pub id: u64,
    pub klucz: String,
    pub nazwa: String,
    /// 1 rosnąco (mniej = lepiej), 2 malejąco
    pub sortowanie: i32,
    /// 1 liczba, 2 sekundy, 3 milisekundy
    pub wyswietlanie: i32,
}

#[derive(Clone, Debug)]
pub struct Wpis {
    pub miejsce: u32,
    pub wynik: i64,
    pub uid: u64,
    pub szczegoly: Vec<u8>,
}

/// Wynik zapisu: (wynik, stare miejsce, nowe miejsce, liczba wpisów).
pub type Zapis = (i64, u32, u32, u32);

fn liczba(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))
}

fn sortowanie(v: &Value) -> i32 {
    match v.as_str().unwrap_or_default() {
        "asc" | "ascending" => 1,
        "desc" | "descending" => 2,
        _ => v.as_i64().map(|x| x as i32).unwrap_or(0),
    }
}

fn wyswietlanie(v: &Value) -> i32 {
    match v.as_str().unwrap_or_default() {
        "numeric" => 1,
        "seconds" | "time_seconds" => 2,
        "milliseconds" | "time_milliseconds" => 3,
        _ => v.as_i64().map(|x| x as i32).unwrap_or(0),
    }
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn b64_koduj(d: &[u8]) -> String {
    let mut s = String::new();
    for c in d.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                s.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

fn b64_dekoduj(s: &str) -> Option<Vec<u8>> {
    let mut w = Vec::new();
    let (mut bufor, mut bity) = (0u32, 0);
    for ch in s.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
        let v = B64.iter().position(|&x| x == ch)? as u32;
        bufor = bufor << 6 | v;
        bity += 6;
        if bity >= 8 {
            bity -= 8;
            w.push((bufor >> bity) as u8);
        }
    }
    Some(w)
}

fn szczegoly(v: &Value) -> Vec<u8> {
    match v.as_str() {
        Some(s) => b64_dekoduj(s).unwrap_or_else(|| s.as_bytes().to_vec()),
        None => Vec::new(),
    }
}

impl Gra {
    pub async fn zapytanie(&self, k: &Klient, m: reqwest::Method, sciezka: &str, cialo: Option<Value>) -> Result<(u16, Value)> {
        let url = format!("{GAMEPLAY}/clients/{}/{sciezka}", self.client_id);
        let mut z = k.http().request(m.clone(), &url).bearer_auth(&self.token);
        if let Some(c) = cialo {
            z = z.json(&c);
        }
        let r = z.send().await.with_context(|| format!("{m} {sciezka}"))?;
        let s = r.status().as_u16();
        let t = r.text().await.unwrap_or_default();
        Ok((s, serde_json::from_str(&t).unwrap_or(Value::Null)))
    }

    /// Surowa odpowiedź GET (diagnostyka).
    pub async fn surowe(&self, k: &Klient, sciezka: &str) -> Result<(u16, Value)> {
        self.zapytanie(k, reqwest::Method::GET, sciezka, None).await
    }

    /// Definicje tablic gry; `klucze` – tylko te (puste = wszystkie).
    pub async fn tablice(&self, k: &Klient, klucze: &[String]) -> Result<Vec<Tablica>> {
        let sciezka = if klucze.is_empty() { "leaderboards".to_string() } else { format!("leaderboards?keys={}", klucze.join(",")) };
        let (s, v) = self.zapytanie(k, reqwest::Method::GET, &sciezka, None).await?;
        if !(200..300).contains(&s) {
            bail!("tabele wyników: HTTP {s}");
        }
        Ok(v["items"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|t| Tablica {
                id: liczba(&t["id"]).unwrap_or(0),
                klucz: t["key"].as_str().unwrap_or_default().into(),
                nazwa: t["name"].as_str().unwrap_or_default().into(),
                sortowanie: sortowanie(&t["sort_method"]),
                wyswietlanie: wyswietlanie(&t["display_type"]),
            })
            .collect())
    }

    /// Wpisy tablicy; `zapytanie` – np. `range_start=0&range_end=10`. Zwraca wpisy i łączną liczbę.
    pub async fn wpisy(&self, k: &Klient, tablica: u64, zapytanie: &str) -> Result<(Vec<Wpis>, u32)> {
        let (s, v) = self.zapytanie(k, reqwest::Method::GET, &format!("leaderboards/{tablica}/entries?{zapytanie}"), None).await?;
        if s == 404 {
            return Ok((Vec::new(), 0));
        }
        if !(200..300).contains(&s) {
            bail!("wpisy tablicy {tablica}: HTTP {s}");
        }
        let wpisy = v["items"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|e| Wpis {
                miejsce: liczba(&e["rank"]).unwrap_or(0) as u32,
                wynik: e["score"].as_i64().or_else(|| e["score"].as_str().and_then(|s| s.parse().ok())).unwrap_or(0),
                uid: liczba(&e["user_id"]).unwrap_or(0),
                szczegoly: szczegoly(&e["details"]),
            })
            .collect();
        let razem = liczba(&v["leaderboard_entry_total_count"]).or_else(|| liczba(&v["total_count"])).unwrap_or(0) as u32;
        Ok((wpisy, razem))
    }

    /// Zapis wyniku gracza. Brak poprawy (HTTP 409) bez `force` to nie błąd – zwraca dotychczasowe miejsce.
    pub async fn zapisz_wynik(&self, k: &Klient, tablica: u64, wynik: i32, wymus: bool, szczeg: &[u8]) -> Result<Zapis> {
        let mut cialo = json!({ "score": wynik, "force": wymus });
        if !szczeg.is_empty() {
            cialo["details"] = json!(b64_koduj(szczeg));
        }
        let sciezka = format!("users/{}/leaderboards/{tablica}", self.uid);
        let (s, v) = self.zapytanie(k, reqwest::Method::POST, &sciezka, Some(cialo)).await?;
        if s == 409 {
            bail!("bez poprawy wyniku");
        }
        if !(200..300).contains(&s) {
            bail!("zapis wyniku w tablicy {tablica}: HTTP {s}");
        }
        Ok((
            wynik as i64,
            liczba(&v["old_rank"]).unwrap_or(0) as u32,
            liczba(&v["new_rank"]).unwrap_or(0) as u32,
            liczba(&v["leaderboard_entry_total_count"]).unwrap_or(0) as u32,
        ))
    }

    /// Nowa tablica (gry tworzące tablice w locie). Zwraca jej id.
    pub async fn utworz(&self, k: &Klient, klucz: &str, nazwa: &str, sortowanie: i32, wyswietlanie: i32) -> Result<u64> {
        let sort = if sortowanie == 1 { "asc" } else { "desc" };
        let disp = match wyswietlanie {
            2 => "seconds",
            3 => "milliseconds",
            _ => "numeric",
        };
        let (s, v) = self
            .zapytanie(k, reqwest::Method::POST, "leaderboards", Some(json!({ "key": klucz, "name": nazwa, "sort_method": sort, "display_type": disp })))
            .await?;
        if !(200..300).contains(&s) {
            bail!("nowa tablica {klucz}: HTTP {s}");
        }
        liczba(&v["id"]).or_else(|| liczba(&v["leaderboard_id"])).context("odpowiedź bez id tablicy")
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn base64() {
        for t in [&b""[..], b"a", b"ab", b"abc", b"hello world"] {
            assert_eq!(b64_dekoduj(&b64_koduj(t)).unwrap(), t);
        }
        assert_eq!(b64_koduj(b"hello"), "aGVsbG8=");
    }
}
