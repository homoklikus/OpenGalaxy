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
}

#[derive(Clone, Debug, Serialize)]
pub struct Gra {
    pub klucz: String,
    pub wydanie: Wydanie,
    pub opis: Option<OpisWydania>,
    pub blad_opisu: Option<String>,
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
    }
}

/// Posiadane wydania ze wszystkich platform.
pub async fn wydania(k: &Klient) -> Result<(Vec<Wydanie>, Option<u64>)> {
    let uid = k.tokeny().await?.user_id;
    let o: OdpowiedzBiblioteki = k.get_json(&format!("{}/users/{uid}/releases", stale::LIBRARY)).await?;
    Ok((o.items, o.total_count))
}

/// Opis jednego wydania z gamesdb.
pub async fn opis(k: &Klient, w: &Wydanie) -> Result<OpisWydania> {
    let url = format!("{}/platforms/{}/external_releases/{}", stale::GAMESDB, w.platform_id, w.external_id);
    let v: Value = k.get_json_publiczny(&url).await?;
    Ok(opis_z_gamesdb(&v))
}

/// Cała biblioteka z opisami (zapytania do gamesdb równolegle, jak w Galaxy).
pub async fn biblioteka(k: &Klient) -> Result<(Vec<Gra>, Option<u64>)> {
    let (ws, total) = wydania(k).await?;
    let mut gry: Vec<Gra> = stream::iter(ws.into_iter().map(|w| async move {
        let r = opis(k, &w).await;
        Gra {
            klucz: w.klucz(),
            opis: r.as_ref().ok().cloned(),
            blad_opisu: r.err().map(|e| format!("{e:#}")),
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

/// Widok „Posiadane gry” z GOG Galaxy.
pub fn posiadane_gry(gry: &[Gra]) -> Vec<&Gra> {
    gry.iter()
        .filter(|g| g.wydanie.owned && !g.wydanie.hidden)
        .filter(|g| g.opis.as_ref().map(|o| o.typ == "game" && o.widoczne_w_bibliotece).unwrap_or(false))
        .collect()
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
