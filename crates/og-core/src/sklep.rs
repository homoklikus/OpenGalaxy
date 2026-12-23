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

/// Encje HTML (nazwane spotykane w opisach GOG i liczbowe) → znaki; nieznane zostają.
fn encje(s: &str) -> String {
    let mut w = String::with_capacity(s.len());
    let mut r = s;
    while let Some(i) = r.find('&') {
        w.push_str(&r[..i]);
        r = &r[i..];
        let znak = r.find(';').filter(|k| *k <= 10).and_then(|k| {
            let e = &r[1..k];
            let z = match e {
                "amp" => '&',
                "quot" => '"',
                "apos" => '\'',
                "nbsp" => ' ',
                "lt" => '<',
                "gt" => '>',
                "ndash" => '–',
                "mdash" => '—',
                "hellip" => '…',
                "lsquo" => '‘',
                "rsquo" => '’',
                "ldquo" => '“',
                "rdquo" => '”',
                "bdquo" => '„',
                "bull" => '•',
                "middot" => '·',
                "copy" => '©',
                "reg" => '®',
                "trade" => '™',
                "times" => '×',
                "eacute" => 'é',
                _ => {
                    let n = e.strip_prefix('#')?;
                    let kod = match n.strip_prefix(['x', 'X']) {
                        Some(h) => u32::from_str_radix(h, 16).ok()?,
                        None => n.parse().ok()?,
                    };
                    char::from_u32(kod).filter(|c| !c.is_control())?
                }
            };
            Some((z, k + 1))
        });
        let (z, ile) = znak.unwrap_or(('&', 1));
        w.push(z);
        r = &r[ile..];
    }
    w.push_str(r);
    w
}

/// Prosty HTML → tekst: akapity, nagłówki i punkty listy jako nowe wiersze, encje podstawowe.
pub fn html_na_tekst(h: &str) -> String {
    let mut s = String::with_capacity(h.len());
    let mut i = 0;
    let b = h.as_bytes();
    while i < b.len() {
        if b[i] == b'<' {
            // niedomknięty znacznik na końcu: reszta tekstu odpada
            let Some(koniec) = h[i..].find('>').map(|k| i + k) else { break };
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
    let s = encje(&s);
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
    Ok(v["owned"].as_array().into_iter().flatten().map(|x| x.as_u64().map(|n| n.to_string()).or_else(|| x.as_str().map(String::from)).unwrap_or_default()).filter(|x| !x.is_empty()).collect())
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
        // niedomknięty znacznik i encje
        assert_eq!(super::html_na_tekst("Gra<"), "Gra");
        assert_eq!(super::html_na_tekst("Zażółć <b gęś"), "Zażółć");
        assert_eq!(super::html_na_tekst("It&rsquo;s &#8211; &#x2122; &amp;lt; AT&T &nieznana;"), "It’s – ™ &lt; AT&T &nieznana;");
    }
}

// ---------------------------------------------------------------- katalog sklepu
//
// Publiczny katalog (jak strona sklepu GOG): `GET catalog.gog.com/v1/catalog?limit&page&order&productType
// &countryCode&locale&currencyCode[&query=like:…][&genres=in:…][&discounted=eq:true]`.
// Lista życzeń: `GET embed.gog.com/user/wishlist.json` → `{"wishlist": {id: true}}`,
// `GET embed.gog.com/user/wishlist/add/{id}` i `…/remove/{id}`.

/// Sortowanie katalogu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kolejnosc {
    NaCzasie,
    Bestsellery,
    Promocje,
    Nowosci,
}

impl Kolejnosc {
    fn parametr(self) -> &'static str {
        match self {
            Kolejnosc::NaCzasie => "desc:trending",
            Kolejnosc::Bestsellery => "desc:bestselling",
            Kolejnosc::Promocje => "desc:discount",
            Kolejnosc::Nowosci => "desc:releaseDate",
        }
    }
}

#[derive(Clone, Debug)]
pub struct ZapytanieKatalogu {
    pub fraza: String,
    pub kolejnosc: Kolejnosc,
    /// slug gatunku (`rpg`, `strategy`, …) lub pusty
    pub gatunek: String,
    pub strona: u32,
    pub kraj: String,
    pub waluta: String,
    pub jezyk: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct ProduktSklepu {
    pub id: String,
    pub tytul: String,
    pub okladka: Option<String>,
    pub okladka_pozioma: Option<String>,
    pub tlo: Option<String>,
    pub cena: String,
    pub cena_bazowa: String,
    pub znizka: String,
    pub darmowa: bool,
    pub gatunki: Vec<String>,
    pub tagi: Vec<String>,
    pub producenci: Vec<String>,
    pub wydawcy: Vec<String>,
    pub data_wydania: String,
    pub systemy: Vec<String>,
    pub cechy: Vec<String>,
    pub ocena: Option<f64>,
    pub ocen: u64,
    pub link: String,
    pub wkrotce: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct WynikKatalogu {
    pub produkty: Vec<ProduktSklepu>,
    pub stron: u32,
    pub wszystkich: u64,
    /// (slug, nazwa) gatunków do filtrów
    pub gatunki: Vec<(String, String)>,
}

fn nazwy(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(|x| x["name"].as_str().or(x.as_str()).map(String::from)).collect()
}

pub async fn katalog(k: &Klient, z: &ZapytanieKatalogu) -> Result<WynikKatalogu> {
    let mut url = url::Url::parse("https://catalog.gog.com/v1/catalog")?;
    {
        let mut q = url.query_pairs_mut();
        q.append_pair("limit", "48")
            .append_pair("page", &z.strona.max(1).to_string())
            .append_pair("order", z.kolejnosc.parametr())
            .append_pair("productType", "in:game,pack")
            .append_pair("countryCode", &z.kraj)
            .append_pair("locale", &z.jezyk)
            .append_pair("currencyCode", &z.waluta);
        if !z.fraza.trim().is_empty() {
            q.append_pair("query", &format!("like:{}", z.fraza.trim()));
        }
        if !z.gatunek.is_empty() {
            q.append_pair("genres", &format!("in:{}", z.gatunek));
        }
        if z.kolejnosc == Kolejnosc::Promocje {
            q.append_pair("discounted", "eq:true");
        }
    }
    let v: Value = k.get_json_publiczny(url.as_str()).await?;
    let produkty = v["products"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| {
            let cena = &p["price"];
            let ocena = p["reviewsRating"].as_f64().filter(|r| *r > 0.0).map(|r| r / 10.0);
            ProduktSklepu {
                id: p["id"].as_str().map(String::from).unwrap_or_else(|| p["id"].to_string()),
                tytul: p["title"].as_str().unwrap_or_default().to_string(),
                okladka: p["coverVertical"].as_str().map(String::from),
                okladka_pozioma: p["coverHorizontal"].as_str().map(String::from),
                tlo: p["galaxyBackgroundImage"].as_str().or(p["coverHorizontal"].as_str()).map(String::from),
                cena: cena["final"].as_str().unwrap_or_default().replace('\u{a0}', " "),
                cena_bazowa: cena["base"].as_str().unwrap_or_default().replace('\u{a0}', " "),
                znizka: cena["discount"].as_str().unwrap_or_default().to_string(),
                darmowa: cena["finalMoney"]["amount"].as_str().is_some_and(|a| a.parse::<f64>().unwrap_or(1.0) == 0.0),
                gatunki: nazwy(&p["genres"]),
                tagi: nazwy(&p["tags"]),
                producenci: nazwy(&p["developers"]),
                wydawcy: nazwy(&p["publishers"]),
                data_wydania: p["releaseDate"].as_str().unwrap_or_default().replace('.', "-"),
                systemy: nazwy(&p["operatingSystems"]),
                cechy: nazwy(&p["features"]),
                ocena,
                ocen: p["reviewsCount"].as_u64().unwrap_or(0),
                link: p["storeLink"].as_str().unwrap_or_default().to_string(),
                wkrotce: p["productState"].as_str() == Some("coming-soon"),
            }
        })
        .collect();
    let gatunki = v["filters"]["genres"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|g| Some((g["slug"].as_str()?.to_string(), g["name"].as_str()?.to_string())))
        .collect();
    Ok(WynikKatalogu {
        produkty,
        stron: v["pages"].as_u64().unwrap_or(1) as u32,
        wszystkich: v["productCount"].as_u64().unwrap_or(0),
        gatunki,
    })
}

/// Kraj i waluta konta (do cen w katalogu): (np. "PL", "PLN").
pub async fn kraj_i_waluta(k: &Klient) -> Result<(String, String)> {
    let v: Value = k.get_json("https://embed.gog.com/userData.json").await?;
    Ok((
        v["country"].as_str().unwrap_or("US").to_string(),
        v["selectedCurrency"]["code"].as_str().unwrap_or("USD").to_string(),
    ))
}

pub async fn lista_zyczen(k: &Klient) -> Result<HashSet<String>> {
    let v: Value = k.get_json("https://embed.gog.com/user/wishlist.json").await?;
    Ok(v["wishlist"].as_object().map(|m| m.iter().filter(|(_, b)| b.as_bool() != Some(false)).map(|(id, _)| id.clone()).collect()).unwrap_or_default())
}

/// Dodaje (`true`) albo usuwa grę z listy życzeń.
pub async fn ustaw_na_liscie_zyczen(k: &Klient, id: &str, dodaj: bool) -> Result<()> {
    let akcja = if dodaj { "add" } else { "remove" };
    let _: Value = k.get_json(&format!("https://embed.gog.com/user/wishlist/{akcja}/{id}")).await?;
    Ok(())
}
