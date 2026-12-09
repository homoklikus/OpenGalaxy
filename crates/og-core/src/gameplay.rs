//! Czas gry i ostatnie uruchomienia – `gameplay.gog.com`.
//!
//! GOG Galaxy: `GET /users/{uid}/external_game_time_stats?_version=2` →
//! `{limit, page_token, next_page_token?, items[{release_per_platform_id, last_played_date, game_time{time_sum}}]}`,
//! `time_sum` w minutach, stronicowanie po 200 przez `page_token`.

use std::collections::{HashMap, HashSet};

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use crate::{Klient, stale};

#[derive(Clone, Debug, Default, Serialize)]
pub struct CzasGry {
    pub minuty: u64,
    /// Ostatnie uruchomienie (sekundy uniksowe), jeśli serwer je zna.
    pub ostatnio: Option<i64>,
}

#[derive(Deserialize)]
struct Strona {
    #[serde(default)]
    items: Vec<Element>,
    #[serde(default)]
    next_page_token: Option<String>,
}

#[derive(Deserialize)]
struct Element {
    release_per_platform_id: String,
    #[serde(default)]
    last_played_date: Option<i64>,
    #[serde(default)]
    game_time: Option<GameTime>,
}

#[derive(Deserialize)]
struct GameTime {
    #[serde(default)]
    time_sum: u64,
}

/// Czas gry dla wszystkich wydań użytkownika, klucz = GRK (`gog_…`, `steam_…`).
pub async fn czasy_gry(k: &Klient) -> Result<HashMap<String, CzasGry>> {
    let uid = k.tokeny().await?.user_id;
    let baza = format!("{}/users/{uid}/external_game_time_stats?_version=2", stale::GAMEPLAY);
    let mut wynik = HashMap::new();
    let mut odwiedzone = HashSet::new();
    let mut url = baza.clone();
    for _ in 0..100 {
        let s: Strona = k.get_json(&url).await?;
        for e in s.items {
            wynik.insert(
                e.release_per_platform_id,
                CzasGry { minuty: e.game_time.map(|g| g.time_sum).unwrap_or(0), ostatnio: e.last_played_date },
            );
        }
        match s.next_page_token {
            Some(t) if !t.is_empty() => {
                // Galaxy pilnuje pętli tokenów („Loop detected - next_page_token … has already been visited”).
                if !odwiedzone.insert(t.clone()) {
                    break;
                }
                url = format!("{baza}&page_token={}", url::form_urlencoded::byte_serialize(t.as_bytes()).collect::<String>());
            }
            _ => return Ok(wynik),
        }
    }
    if wynik.is_empty() {
        bail!("gameplay: brak danych");
    }
    Ok(wynik)
}
