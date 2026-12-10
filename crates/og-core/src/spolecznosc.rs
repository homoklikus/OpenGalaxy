//! Znajomi, obecność, zaproszenia i powiadomienia (I5).
//!
//! - znajomi: `GET chat.gog.com/users/{uid}/friends_main` → `items[{user_id, username, images{medium}, friend_status,
//!   room{id, unread_messages_count, last_active, …}}]`;
//! - obecność: `GET presence.gog.com/statuses?user_id=a,b,…` → `items[{user_id, presence: online|away|invisible|offline,
//!   game_id?, client_id?, data{status, metadata, connect}}]` – użytkownicy offline nie występują (frontend Galaxy,
//!   PresenceFetcherService i PresenceData);
//! - zaproszenia: `GET chat.gog.com/users/{uid}/invitations`;
//! - powiadomienia: `GET notifications.gog.com/clients/46899977096215655/users/{uid}/notifications?types=chat,friends,announcement,dreamlist,user_notification`
//!   (te same typy co Galaxy; `types` jest wymagane).

use std::collections::HashMap;

use anyhow::Result;
use serde::Serialize;
use serde_json::Value;

use crate::{Klient, stale};

#[derive(Clone, Debug, Serialize)]
pub struct Znajomy {
    pub id: String,
    pub nazwa: String,
    pub awatar: Option<String>,
    pub nieprzeczytane: u64,
    /// Pokój czatu z tym znajomym (brak, jeśli jeszcze nie rozmawialiście).
    pub pokoj: Option<String>,
    pub obecnosc: Obecnosc,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Obecnosc {
    /// online, away, invisible, offline (brak w odpowiedzi = offline)
    pub stan: String,
    /// Id produktu gry, w którą gra.
    pub gra: Option<String>,
    /// Tekst statusu ustawiony przez grę (`data.status`).
    pub opis: Option<String>,
}

pub async fn statusy(k: &Klient, ids: &[String]) -> Result<HashMap<String, Obecnosc>> {
    let mut wynik = HashMap::new();
    for kawalek in ids.chunks(100) {
        let v: Value = k.get_json(&format!("https://presence.gog.com/statuses?user_id={}", kawalek.join(","))).await?;
        for it in v["items"].as_array().into_iter().flatten() {
            let id = it["user_id"].as_str().map(String::from).or(it["user_id"].as_u64().map(|x| x.to_string()));
            if let Some(id) = id {
                wynik.insert(
                    id,
                    Obecnosc {
                        stan: it["presence"].as_str().unwrap_or("online").into(),
                        gra: it["game_id"].as_str().map(String::from).or(it["game_id"].as_u64().map(|x| x.to_string())),
                        opis: it["data"]["status"].as_str().filter(|s| !s.is_empty()).map(String::from),
                    },
                );
            }
        }
    }
    Ok(wynik)
}

pub async fn znajomi(k: &Klient) -> Result<Vec<Znajomy>> {
    let uid = k.tokeny().await?.user_id;
    let v: Value = k.get_json(&format!("https://chat.gog.com/users/{uid}/friends_main")).await?;
    let mut lista: Vec<Znajomy> = v["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| f["friend_status"].as_str().unwrap_or("friend") == "friend")
        .map(|f| Znajomy {
            id: f["user_id"].as_str().map(String::from).unwrap_or_else(|| f["user_id"].to_string()),
            nazwa: f["username"].as_str().unwrap_or("?").into(),
            awatar: f["images"]["medium"].as_str().map(String::from),
            nieprzeczytane: f["room"]["unread_messages_count"].as_u64().unwrap_or(0),
            pokoj: f["room"]["id"].as_str().map(String::from).or_else(|| f["room"]["id"].as_u64().map(|x| x.to_string())),
            obecnosc: Obecnosc { stan: "offline".into(), ..Default::default() },
        })
        .collect();
    let ids: Vec<String> = lista.iter().map(|z| z.id.clone()).collect();
    if !ids.is_empty() {
        let st = statusy(k, &ids).await.unwrap_or_default();
        for z in &mut lista {
            if let Some(o) = st.get(&z.id) {
                z.obecnosc = o.clone();
            }
        }
    }
    lista.sort_by_key(|z| (z.obecnosc.stan == "offline", z.nazwa.to_lowercase()));
    Ok(lista)
}

/// Zaproszenia do znajomych (surowe dane).
pub async fn zaproszenia(k: &Klient) -> Result<Vec<Value>> {
    let uid = k.tokeny().await?.user_id;
    let v: Value = k.get_json(&format!("https://chat.gog.com/users/{uid}/invitations")).await?;
    Ok(v["items"].as_array().cloned().unwrap_or_default())
}

/// Powiadomienia konta (zaproszenia przyjęte, wiadomości, promocje z listy życzeń…).
pub async fn powiadomienia(k: &Klient) -> Result<Vec<Value>> {
    let uid = k.tokeny().await?.user_id;
    let v: Value = k
        .get_json(&format!(
            "https://notifications.gog.com/clients/{}/users/{uid}/notifications?types=chat,friends,announcement,dreamlist,user_notification",
            stale::CLIENT_ID
        ))
        .await?;
    Ok(v["items"].as_array().cloned().unwrap_or_default())
}

/// Tytuł gry po id produktu (publiczne api.gog.com), do opisu „gra w …”.
pub async fn tytul_gry(k: &Klient, id: &str) -> Option<String> {
    if let Ok(v) = k.get_json_publiczny::<Value>(&format!("https://api.gog.com/products/{id}")).await {
        if let Some(t) = v["title"].as_str() {
            return Some(t.to_string());
        }
    }
    // identyfikatory gier spoza sklepu (np. wydania GOTY) – nazwa z gamesdb
    let v: Value = k.get_json_publiczny(&format!("https://gamesdb.gog.com/platforms/gog/external_releases/{id}")).await.ok()?;
    v["title"]["*"].as_str().or(v["title"]["en-US"].as_str()).map(String::from)
}

/// Opis zdarzenia z pushera dla człowieka (do powiadomień w interfejsie i `og nasluchuj`).
pub fn opisz(z: &crate::pusher::Zdarzenie) -> String {
    let klucz = z.tresc["key"].as_str().unwrap_or("");
    let d = &z.tresc["data"];
    match (z.temat.as_str(), klucz) {
        ("presence", _) | ("own_presence", _) => format!(
            "obecność: {} → {}{}",
            d["user_id"].as_str().map(String::from).unwrap_or_else(|| d["user_id"].to_string()),
            d["presence"].as_str().unwrap_or("?"),
            d["game_id"].as_str().map(|g| format!(" (gra {g})")).unwrap_or_default()
        ),
        ("gameplay", "userScoresChanged") => {
            let s: Vec<String> = d["scores"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|s| format!("{} {} = {}", s["api_key"].as_str().unwrap_or("?"), s["period"].as_str().unwrap_or(""), s["score"]))
                .collect();
            format!("statystyki konta: {}", s.join(", "))
        }
        ("chat", k) if !d["message_content"].is_null() => format!(
            "czat{}: {}: {}",
            if k.contains("ForSender") { " (wysłana)" } else { "" },
            d["sender"]["username"].as_str().or(d["sender_username"].as_str()).unwrap_or("?"),
            d["message_content"].as_str().unwrap_or("")
        ),
        ("chat", _) => format!("czat: {}", z.tresc),
        ("friends", _) => format!("znajomi: {}", z.tresc),
        (t, k) => format!("{t}{}: {}", if k.is_empty() { String::new() } else { format!(" ({k})") }, z.tresc),
    }
}
