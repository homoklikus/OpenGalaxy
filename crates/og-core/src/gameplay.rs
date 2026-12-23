//! Czas gry i ostatnie uruchomienia – `gameplay.gog.com`.
//!
//! GOG Galaxy: `GET /users/{uid}/external_game_time_stats?_version=2` →
//! `{limit, page_token, next_page_token?, items[{release_per_platform_id, last_played_date, game_time{time_sum}}]}`,
//! `time_sum` w minutach, stronicowanie po 200 przez `page_token`.

use std::collections::{HashMap, HashSet};

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use crate::{Klient, sciezki, stale};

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

// ---------------------------------------------------------------- zgłaszanie sesji gry

/// Minuty zgłaszane za sesję – pełne minuty, jak Galaxy (nagrania: 127 s → `time: 2`, ~108 s → `time: 1`).
/// Serwer sumuje zgłoszenia (`time_sum` 2 → 4 → 5), więc to przyrost, nie suma.
pub fn minuty_sesji(sekundy: u64) -> u64 {
    sekundy / 60
}

/// Zgłasza sesję gry tak jak GOG Galaxy po zamknięciu gry:
/// `POST gameplay.gog.com/games/{product_id}/users/{uid}/sessions`
/// `{"session_date": <koniec sesji, unix>, "time": <minuty>}` → 201.
pub async fn zglos_sesje(k: &Klient, product_id: &str, koniec: u64, minuty: u64) -> Result<()> {
    let uid = k.tokeny().await?.user_id;
    let url = format!("{}/games/{product_id}/users/{uid}/sessions", stale::GAMEPLAY);
    k.post_json(&url, &serde_json::json!({ "session_date": koniec, "time": minuty })).await?;
    Ok(())
}

/// Obecność „gra w …” widoczna dla znajomych:
/// `POST presence.gog.com/users/{uid}/status`; start: `{application_type, force_update: false, game_id, version}`,
/// koniec: bez `game_id`, `force_update: true` → 204. OpenGalaxy wysyła ją tylko gdy włączono `og obecnosc tak`.
pub async fn ustaw_obecnosc(k: &Klient, gra: Option<&str>) -> Result<()> {
    let uid = k.tokeny().await?.user_id;
    let mut v = serde_json::json!({
        "application_type": "OpenGalaxy",
        "force_update": gra.is_none(),
        "version": env!("CARGO_PKG_VERSION"),
    });
    if let Some(g) = gra {
        v["game_id"] = g.into();
    }
    k.post_json(&format!("{}/users/{uid}/status", stale::PRESENCE), &v).await?;
    Ok(())
}

/// Sesja zapisana lokalnie przez `uruchamianie::uruchom`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WpisSesji {
    pub product_id: String,
    pub start: u64,
    pub koniec: u64,
    pub sekundy: u64,
    #[serde(default)]
    pub kod_wyjscia: Option<i32>,
    /// `wyslana`, `za_krotka` albo brak (czeka na wysłanie).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zgloszenie: Option<String>,
}

pub fn plik_sesji() -> Result<std::path::PathBuf> {
    Ok(sciezki::dane()?.join("sesje.jsonl"))
}

/// Dopisuje sesję do dziennika.
pub fn dopisz_sesje(s: &WpisSesji) -> Result<()> {
    use std::io::Write;
    let _b = sciezki::blokada("sesje")?;
    let p = plik_sesji()?;
    if let Some(k) = p.parent() {
        std::fs::create_dir_all(k)?;
    }
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(p)?;
    writeln!(f, "{}", serde_json::to_string(s)?)?;
    Ok(())
}

/// Ustawia zgłoszenie sesji w dzienniku. Czyta plik od nowa, bo w międzyczasie mogła dopisać się inna gra;
/// wierszy, których nie rozumie, nie rusza.
fn oznacz(w: &WpisSesji, stan: &str) -> Result<()> {
    let _b = sciezki::blokada("sesje")?;
    let p = plik_sesji()?;
    let out = oznacz_w_tekscie(&std::fs::read_to_string(&p)?, w, stan)?;
    sciezki::zapisz_atomowo(&p, out.as_bytes())
}

fn oznacz_w_tekscie(tekst: &str, w: &WpisSesji, stan: &str) -> Result<String> {
    let mut out = String::with_capacity(tekst.len() + 32);
    for l in tekst.lines() {
        match serde_json::from_str::<WpisSesji>(l) {
            Ok(mut x) if x.product_id == w.product_id && x.start == w.start && x.zgloszenie.is_none() => {
                x.zgloszenie = Some(stan.into());
                out.push_str(&serde_json::to_string(&x)?);
            }
            _ => out.push_str(l),
        }
        out.push('\n');
    }
    Ok(out)
}

/// Wysyła wszystkie niezgłoszone sesje (np. z gry bez sieci). Zwraca (wysłane, nieudane).
pub async fn wyslij_zalegle(k: &Klient) -> Result<(usize, usize)> {
    // jeden proces naraz – inaczej dwie kończące się gry zgłosiłyby te same sesje podwójnie
    let _b = tokio::task::spawn_blocking(|| sciezki::blokada("zgloszenia")).await??;
    let Ok(tekst) = std::fs::read_to_string(plik_sesji()?) else { return Ok((0, 0)) };
    let (mut ok, mut zle) = (0, 0);
    for w in tekst.lines().filter_map(|l| serde_json::from_str::<WpisSesji>(l).ok()).filter(|w| w.zgloszenie.is_none()) {
        let m = minuty_sesji(w.sekundy);
        if m == 0 {
            oznacz(&w, "za_krotka")?;
            continue;
        }
        match zglos_sesje(k, &w.product_id, w.koniec, m).await {
            Ok(()) => {
                // od razu na dysk: przerwanie programu nie może spowodować ponownego zgłoszenia
                oznacz(&w, "wyslana")?;
                ok += 1;
            }
            Err(e) => {
                eprintln!("Nie wysłano sesji {} ({} min): {e:#}", w.product_id, m);
                zle += 1;
            }
        }
    }
    Ok((ok, zle))
}

#[cfg(test)]
mod testy {
    #[test]
    fn oznaczanie_sesji() {
        let t = "{\"product_id\":\"1\",\"start\":5,\"koniec\":9,\"sekundy\":4}\nnieznany wiersz\n{\"product_id\":\"1\",\"start\":6,\"koniec\":9,\"sekundy\":3}\n";
        let w: super::WpisSesji = serde_json::from_str(t.lines().next().unwrap()).unwrap();
        let o = super::oznacz_w_tekscie(t, &w, "wyslana").unwrap();
        let l: Vec<&str> = o.lines().collect();
        assert!(l[0].contains("wyslana") && l[1] == "nieznany wiersz" && !l[2].contains("wyslana"));
    }

    #[test]
    fn minuty() {
        assert_eq!(super::minuty_sesji(127), 2); // nagranie Galaxy
        assert_eq!(super::minuty_sesji(108), 1); // nagranie Galaxy
        assert_eq!(super::minuty_sesji(59), 0);
    }
}
