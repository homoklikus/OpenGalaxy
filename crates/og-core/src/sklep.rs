//! Strona gry: opis, zrzuty, DLC, dziennik zmian, wydawca, tagi (publiczne API sklepu GOG).
//!
//! - `GET api.gog.com/products/{id}?expand=description,screenshots,changelog,expanded_dlcs&locale=pl-PL`
//!   → `description{lead, full, whats_cool_about_it}` (HTML), `screenshots[{formatter_template_url, formatted_images[]}]`,
//!   `changelog` (HTML), `expanded_dlcs[{id, title}]`, `release_date`, `images{background, logo, icon}`;
//! - `GET api.gog.com/v2/games/{id}?locale=pl-PL` → `_embedded{tags[{name}], developers[{name}], publisher{name}}`;
//! - posiadane produkty (także DLC): `GET embed.gog.com/user/data/games` → `{"owned": [id, …]}`.

use std::collections::HashSet;

use anyhow::Result;
use serde::Serialize;
use serde_json::Value;

use crate::Klient;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Dlc {
    pub id: String,
    pub tytul: String,
    pub posiadane: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct SzczegolyGry {
    pub id: String,
    pub tytul: String,
    pub opis: String,
    pub cechy: String,
    pub tlo: Option<String>,
    pub zrzuty: Vec<String>,
    pub dlc: Vec<Dlc>,
    pub dziennik: String,
    pub data_wydania: Option<String>,
    pub wydawca: Option<String>,
    pub producenci: Vec<String>,
    pub tagi: Vec<String>,
}

/// Prosty HTML → tekst: akapity, nagłówki i punkty listy jako nowe wiersze, encje podstawowe.
pub fn html_na_tekst(h: &str) -> String {
    let mut s = String::with_capacity(h.len());
    let mut i = 0;
    let b = h.as_bytes();
    while i < b.len() {
        if b[i] == b'<' {
            let koniec = h[i..].find('>').map(|k| i + k).unwrap_or(b.len() - 1);
            let tag = h[i + 1..koniec].trim_start_matches('/').to_lowercase();
            let nazwa: String = tag.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
            match nazwa.as_str() {
                "br" | "p" | "div" | "h1" | "h2" | "h3" | "h4" | "h5" | "ul" | "ol" | "tr" => s.push('\n'),
                "li" if !h[i + 1..].starts_with('/') => s.push_str("\n• "),
                _ => {}
            }
            i = koniec + 1;
        } else {
            let k = h[i..].find('<').map(|k| i + k).unwrap_or(b.len());
            s.push_str(&h[i..k]);
            i = k;
        }
    }
    let s = s
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">");
    // zwiń puste wiersze
    let mut out = String::new();
    let mut pusty = 0;
    for l in s.lines().map(str::trim) {
        if l.is_empty() {
            pusty += 1;
            if pusty == 1 && !out.is_empty() {
                out.push('\n');
            }
        } else {
            pusty = 0;
            out.push_str(l);
            out.push('\n');
        }
    }
    out.trim().to_string()
}

fn https(u: &str) -> String {
    if let Some(r) = u.strip_prefix("//") { format!("https://{r}") } else { u.to_string() }
}

/// Posiadane produkty konta (gry i DLC).
pub async fn posiadane(k: &Klient) -> Result<HashSet<String>> {
    let v: Value = k.get_json("https://embed.gog.com/user/data/games").await?;
    Ok(v["owned"].as_array().into_iter().flatten().map(|x| x.as_u64().map(|n| n.to_string()).unwrap_or_else(|| x.to_string())).collect())
}

pub async fn szczegoly(k: &Klient, id: &str, jezyk: &str) -> Result<SzczegolyGry> {
    let v: Value = k
        .get_json_publiczny(&format!(
            "https://api.gog.com/products/{id}?expand=description,screenshots,changelog,expanded_dlcs&locale={jezyk}"
        ))
        .await?;
    let v2: Value = k.get_json_publiczny(&format!("https://api.gog.com/v2/games/{id}?locale={jezyk}")).await.unwrap_or(Value::Null);
    let wlasne = posiadane(k).await.unwrap_or_default();
    let e = &v2["_embedded"];
    let s = |x: &Value| x.as_str().map(String::from);
    Ok(SzczegolyGry {
        id: id.to_string(),
        tytul: s(&v["title"]).unwrap_or_default(),
        opis: html_na_tekst(v["description"]["full"].as_str().or(v["description"]["lead"].as_str()).unwrap_or("")),
        cechy: html_na_tekst(v["description"]["whats_cool_about_it"].as_str().unwrap_or("")),
        tlo: v["images"]["background"].as_str().map(https),
        zrzuty: v["screenshots"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|z| {
                z["formatted_images"]
                    .as_array()?
                    .iter()
                    .find(|f| f["formatter_name"] == "ggvgl")
                    .and_then(|f| f["image_url"].as_str())
                    .map(String::from)
                    .or_else(|| z["formatter_template_url"].as_str().map(|t| t.replace("{formatter}", "ggvgl").replace(".png", ".jpg")))
            })
            .collect(),
        dlc: v["expanded_dlcs"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|d| {
                let id = d["id"].as_u64().map(|n| n.to_string()).unwrap_or_default();
                Dlc { posiadane: wlasne.contains(&id), tytul: s(&d["title"]).unwrap_or_default(), id }
            })
            .collect(),
        dziennik: html_na_tekst(v["changelog"].as_str().unwrap_or("")),
        data_wydania: s(&v["release_date"]).map(|d| d.get(..10).unwrap_or(&d).to_string()),
        wydawca: s(&e["publisher"]["name"]),
        producenci: e["developers"].as_array().into_iter().flatten().filter_map(|d| s(&d["name"])).collect(),
        tagi: e["tags"].as_array().into_iter().flatten().filter_map(|t| s(&t["name"])).collect(),
    })
}

#[cfg(test)]
mod testy {
    #[test]
    fn html() {
        let t = super::html_na_tekst("<h4>Update 1.0 &amp; more</h4><ul><li>Fix A</li><li>Fix B</li></ul><p>Koniec</p>");
        assert_eq!(t, "Update 1.0 & more\n\n• Fix A\n• Fix B\n\nKoniec");
    }
}
