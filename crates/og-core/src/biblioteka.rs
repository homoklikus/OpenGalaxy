//! Biblioteka gier – algorytm jak w GOG Galaxy 2.1:
//! 1. `galaxy-library.gog.com/users/{uid}/releases` – posiadane wydania ze wszystkich platform,
//! 2. `gamesdb.gog.com/platforms/{platforma}/external_releases/{id}` – opis wydania (typ gra/DLC, tytuł, obrazy),
//! 3. widok „Posiadane gry” = wydania posiadane, nieukryte, typu `game`.

use std::collections::HashMap;

use anyhow::Result;
use futures::stream::{self, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Klient, stale};

/// Element `galaxy-library` (`items[]`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Wydanie {
    pub platform_id: String,
    pub external_id: String,
    #[serde(default)]
    pub owned: bool,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub owned_since: Option<i64>,
    #[serde(default)]
    pub date_created: Option<i64>,
    #[serde(default)]
    pub origin: Option<String>,
    /// JWT poświadczający posiadanie – Galaxy wysyła go do gamesdb w `X-Gog-Library-Cert`.
    /// Bez niego gamesdb zwraca 404 dla części wydań (niepublicznych / wycofanych).
    #[serde(default, skip_serializing)]
    pub certificate: Option<String>,
}

impl Wydanie {
    /// Klucz wydania jak w Galaxy (GRK): `gog_1207658924`, `steam_9900`.
    pub fn klucz(&self) -> String {
        format!("{}_{}", self.platform_id, self.external_id)
    }
}

#[derive(Deserialize)]
struct OdpowiedzBiblioteki {
    #[serde(default)]
    total_count: Option<u64>,
    items: Vec<Wydanie>,
    /// Następna strona (GOG oddaje po 500 wydań).
    #[serde(default)]
    next_page_token: Option<String>,
}

/// Opis wydania z gamesdb (wybrane pola).
#[derive(Clone, Debug, Serialize)]
pub struct OpisWydania {
    pub typ: String,
    pub tytul: String,
    pub tytul_sortowania: String,
    pub widoczne_w_bibliotece: bool,
    pub okladka: Option<String>,
    pub ikona: Option<String>,
    pub systemy: Vec<String>,
    /// Krótki opis z gamesdb (summary).
    pub opis: String,
    /// Gatunki: (slug, nazwa angielska).
    pub gatunki: Vec<(String, String)>,
    /// Grafika tła (JPG 1600×650).
    pub tlo: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Gra {
    pub klucz: String,
    pub wydanie: Wydanie,
    pub opis: Option<OpisWydania>,
    pub blad_opisu: Option<String>,
    /// Czas gry z gameplay.gog.com (brak = nigdy nie grano lub usługa niedostępna).
    pub czas: Option<crate::gameplay::CzasGry>,
}

fn tekst_lokalizowany(v: &Value) -> String {
    v.get("*").or_else(|| v.get("en-US")).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn obraz(v: &Value, formatter: &str) -> Option<String> {
    v.get("url_format")
        .and_then(Value::as_str)
        .map(|f| f.replace("{formatter}", formatter).replace("{ext}", "webp"))
}

fn opis_z_gamesdb(v: &Value) -> OpisWydania {
    let gra = v.get("game").cloned().unwrap_or(Value::Null);
    OpisWydania {
        typ: v.get("type").and_then(Value::as_str).unwrap_or("?").to_string(),
        tytul: tekst_lokalizowany(v.get("title").unwrap_or(&Value::Null)),
        tytul_sortowania: tekst_lokalizowany(v.get("sorting_title").unwrap_or(&Value::Null)),
        widoczne_w_bibliotece: gra.get("visible_in_library").and_then(Value::as_bool).unwrap_or(true),
        okladka: gra.get("vertical_cover").and_then(|o| obraz(o, "_glx_vertical_cover")),
        ikona: gra.get("square_icon").or(v.get("icon")).and_then(|o| obraz(o, "_glx_square_icon_v2")),
        systemy: v
            .get("supported_operating_systems")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|s| s.get("slug").and_then(Value::as_str).map(String::from)).collect())
            .unwrap_or_default(),
        opis: tekst_lokalizowany(gra.get("summary").or(v.get("summary")).unwrap_or(&Value::Null)),
        gatunki: gra
            .get("genres")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|g| Some((g.get("slug")?.as_str()?.to_string(), tekst_lokalizowany(g.get("name")?))))
                    .collect()
            })
            .unwrap_or_default(),
        tlo: gra
            .get("background")
            .and_then(|o| o.get("url_format"))
            .and_then(Value::as_str)
            .map(|f| f.replace("{formatter}", "_glx_bg_top_padding_7").replace("{ext}", "jpg")),
    }
}

/// Posiadane wydania ze wszystkich platform.
pub async fn wydania(k: &Klient) -> Result<(Vec<Wydanie>, Option<u64>)> {
    let uid = k.tokeny().await?.user_id;
    let baza = format!("{}/users/{uid}/releases", stale::LIBRARY);
    let mut url = baza.clone();
    let mut odwiedzone = std::collections::HashSet::new();
    let (mut wszystkie, mut razem) = (Vec::new(), None);
    loop {
        let o: OdpowiedzBiblioteki = k.get_json(&url).await?;
        wszystkie.extend(o.items);
        razem = o.total_count.or(razem);
        match o.next_page_token.filter(|t| !t.is_empty()) {
            // jak Galaxy: powtórzony token strony kończy pobieranie
            Some(t) if odwiedzone.insert(t.clone()) => {
                url = format!("{baza}?page_token={}", url::form_urlencoded::byte_serialize(t.as_bytes()).collect::<String>());
            }
            _ => return Ok((wszystkie, razem)),
        }
    }
}

/// Opis jednego wydania z gamesdb.
pub async fn opis(k: &Klient, w: &Wydanie) -> Result<OpisWydania> {
    let url = format!("{}/platforms/{}/external_releases/{}", stale::GAMESDB, w.platform_id, w.external_id);
    let mut naglowki = Vec::new();
    if let Some(c) = &w.certificate {
        naglowki.push(("X-Gog-Library-Cert", c.as_str()));
    }
    let v: Value = k.get_json_z(&url, &naglowki).await?;
    Ok(opis_z_gamesdb(&v))
}

/// Cała biblioteka z opisami (zapytania do gamesdb równolegle, jak w Galaxy).
pub async fn biblioteka(k: &Klient) -> Result<(Vec<Gra>, Option<u64>)> {
    let ((ws, total), czasy) = tokio::try_join!(wydania(k), async {
        // czas gry jest dodatkiem – jego brak nie blokuje biblioteki
        Ok(crate::gameplay::czasy_gry(k).await.unwrap_or_default())
    })?;
    let czasy = &czasy;
    let mut gry: Vec<Gra> = stream::iter(ws.into_iter().map(|w| async move {
        // przejściowy błąd jednego z kilkuset zapytań ukryłby grę w bibliotece
        let mut r = opis(k, &w).await;
        for s in [1, 3] {
            match &r {
                Err(e) if !format!("{e:#}").contains("HTTP 4") => {
                    tokio::time::sleep(std::time::Duration::from_secs(s)).await;
                    r = opis(k, &w).await;
                }
                _ => break,
            }
        }
        Gra {
            klucz: w.klucz(),
            opis: r.as_ref().ok().cloned(),
            blad_opisu: r.err().map(|e| format!("{e:#}")),
            czas: czasy.get(&w.klucz()).cloned(),
            wydanie: w,
        }
    }))
    .buffer_unordered(16)
    .collect()
    .await;
    gry.sort_by(|a, b| {
        let ta = a.opis.as_ref().map(|o| o.tytul_sortowania.to_lowercase()).unwrap_or_default();
        let tb = b.opis.as_ref().map(|o| o.tytul_sortowania.to_lowercase()).unwrap_or_default();
        ta.cmp(&tb).then(a.klucz.cmp(&b.klucz))
    });
    Ok((gry, total))
}

/// Czy typ wydania z gamesdb jest pozycją biblioteki (Galaxy pokazuje gry i mody; DLC i pakiety „spam” nie).
pub fn typ_w_bibliotece(typ: &str) -> bool {
    matches!(typ, "game" | "mod")
}

/// Gry jak licznik „Posiadane gry” w GOG Galaxy: posiadane wydania typu gra/mod, widoczne w bibliotece,
/// razem z ukrytymi przez użytkownika (licznik Galaxy je wlicza, siatka ich nie pokazuje).
pub fn posiadane_gry(gry: &[Gra]) -> Vec<&Gra> {
    gry.iter()
        .filter(|g| g.wydanie.owned)
        .filter(|g| g.opis.as_ref().map(|o| typ_w_bibliotece(&o.typ) && o.widoczne_w_bibliotece).unwrap_or(false))
        .collect()
}

/// Gry widoczne w siatce biblioteki (bez ukrytych przez użytkownika).
pub fn widoczne_gry(gry: &[Gra]) -> Vec<&Gra> {
    posiadane_gry(gry).into_iter().filter(|g| !g.wydanie.hidden).collect()
}

/// Liczba wydań według typu (gra, dlc, …) – do raportów.
pub fn wg_typu(gry: &[Gra]) -> HashMap<String, usize> {
    let mut m = HashMap::new();
    for g in gry {
        let t = g.opis.as_ref().map(|o| o.typ.clone()).unwrap_or_else(|| "brak opisu".into());
        *m.entry(t).or_default() += 1;
    }
    m
}
