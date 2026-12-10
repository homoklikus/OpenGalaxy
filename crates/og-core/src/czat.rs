//! Czat ze znajomymi (chat.gog.com, API w wersji 2 – jak okno czatu GOG Galaxy).
//!
//! Pokoje: `GET /users/{uid}/rooms?_version=2`; nowy pokój: `POST` tamże z `participants`;
//! wiadomości: `GET|POST /users/{uid}/rooms/{room}/messages?_version=2` (`before_message`, `after_message`);
//! przeczytane: `DELETE /users/{uid}/rooms/{room}/unread_messages/{message}?_version=2`.
//! Nowe wiadomości przychodzą przez serwer powiadomień (temat `chat`).

use anyhow::{Context, Result};
use reqwest::Method;
use serde::Serialize;
use serde_json::{Value, json};

use crate::Klient;

const CZAT: &str = "https://chat.gog.com";

#[derive(Clone, Debug, Serialize)]
pub struct Pokoj {
    pub id: String,
    /// Nazwa rozmówcy.
    pub nazwa: String,
    pub rozmowca: String,
    pub nieprzeczytane: u64,
    pub ostatnia_aktywnosc: String,
    pub awatar: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Wiadomosc {
    pub id: String,
    pub tresc: String,
    /// Czas wysłania (sekundy od epoki).
    pub data: i64,
    pub od_id: String,
    pub od_nazwa: String,
    /// np. `message`, `game_invitation`
    pub typ: String,
}

fn tekst(v: &Value) -> String {
    v.as_str().map(String::from).or_else(|| v.as_u64().map(|x| x.to_string())).unwrap_or_default()
}

fn wiadomosc(v: &Value) -> Wiadomosc {
    Wiadomosc {
        id: tekst(&v["id"]),
        tresc: v["content"].as_str().unwrap_or_default().to_string(),
        data: v["date"].as_i64().or_else(|| v["date"].as_str().and_then(|d| d.parse().ok())).unwrap_or(0),
        od_id: tekst(&v["from"]["user_id"]),
        od_nazwa: v["from"]["username"].as_str().unwrap_or_default().to_string(),
        typ: v["type"].as_str().unwrap_or("message").to_string(),
    }
}

async fn uid(k: &Klient) -> Result<String> {
    Ok(k.tokeny().await?.user_id)
}

/// Pokoje czatu (rozmowy).
pub async fn pokoje(k: &Klient) -> Result<Vec<Pokoj>> {
    let u = uid(k).await?;
    let v: Value = k.get_json(&format!("{CZAT}/users/{u}/rooms?_version=2")).await?;
    Ok(v["items"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| Pokoj {
            id: tekst(&p["id"]),
            nazwa: p["name"].as_str().unwrap_or_default().to_string(),
            rozmowca: tekst(&p["second_participant"]),
            nieprzeczytane: p["unread_messages_count"].as_u64().unwrap_or(0),
            ostatnia_aktywnosc: p["last_active"].as_str().unwrap_or_default().to_string(),
            awatar: p["images"]["medium"].as_str().map(String::from),
        })
        .collect())
}

/// Wiadomości pokoju, od najstarszej; `przed` – starsze niż podana wiadomość (przewijanie wstecz).
pub async fn wiadomosci(k: &Klient, pokoj: &str, przed: Option<&str>) -> Result<Vec<Wiadomosc>> {
    let u = uid(k).await?;
    let mut url = format!("{CZAT}/users/{u}/rooms/{pokoj}/messages?_version=2");
    if let Some(p) = przed {
        url.push_str(&format!("&before_message={p}"));
    }
    let v: Value = k.get_json(&url).await?;
    let mut l: Vec<Wiadomosc> = v["items"].as_array().into_iter().flatten().map(wiadomosc).collect();
    l.sort_by(|a, b| a.data.cmp(&b.data));
    Ok(l)
}

/// Wysyła wiadomość; zwraca ją w postaci zapisanej przez serwer.
pub async fn wyslij(k: &Klient, pokoj: &str, tresc: &str) -> Result<Wiadomosc> {
    let u = uid(k).await?;
    let v = k
        .zapytanie_json(Method::POST, &format!("{CZAT}/users/{u}/rooms/{pokoj}/messages?_version=2"), Some(&json!({ "content": tresc })))
        .await?;
    Ok(wiadomosc(&v))
}

/// Pokój rozmowy ze znajomym (tworzy go, jeśli jeszcze nie istnieje) – jak „Napisz” w GOG Galaxy.
pub async fn pokoj_ze_znajomym(k: &Klient, znajomy_id: &str, nazwa: &str) -> Result<String> {
    let u = uid(k).await?;
    let cialo = json!({ "participants": [{ "id": znajomy_id, "platform": "gog", "username": nazwa }] });
    let v = k.zapytanie_json(Method::POST, &format!("{CZAT}/users/{u}/rooms?_version=2"), Some(&cialo)).await?;
    let id = tekst(&v["id"]);
    if id.is_empty() {
        // starsze odpowiedzi: pokój w polu `room`
        let id = tekst(&v["room"]["id"]);
        anyhow::ensure!(!id.is_empty(), "chat.gog.com nie zwrócił pokoju");
        return Ok(id);
    }
    Ok(id)
}

/// Oznacza wiadomości pokoju jako przeczytane (do podanej włącznie).
pub async fn przeczytane(k: &Klient, pokoj: &str, wiadomosc: &str) -> Result<()> {
    let u = uid(k).await?;
    k.zapytanie_json(Method::DELETE, &format!("{CZAT}/users/{u}/rooms/{pokoj}/unread_messages/{wiadomosc}?_version=2"), None)
        .await
        .context("oznaczanie jako przeczytane")?;
    Ok(())
}
