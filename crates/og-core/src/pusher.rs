//! Powiadomienia na żywo – `wss://notifications-pusher.gog.com` (webbroker_service, sort 2).
//!
//! Te same ramki co w usłudze SDK (u16 BE rozmiar nagłówka, `gog.protocols.pb.Header`, treść), po jednej na
//! binarną wiadomość WebSocket. Przebieg (frontend GOG Galaxy, potwierdzony połączeniem OpenGalaxy 2026-12-10):
//! AUTH_REQUEST `{1: "Bearer <access_token>"}` → AUTH_RESPONSE (kod 200), potem SUBSCRIBE_TOPIC_REQUEST
//! dla każdego tematu → SUBSCRIBE_TOPIC_RESPONSE `{1: temat}`; zdarzenia przychodzą jako MESSAGE_FROM_TOPIC
//! `{1: temat, 2: JSON, 3: id}`, np. `gameplay`: `{"data":{"scores":[…]},"key":"userScoresChanged"}`.
//! Tematy z frontendu Galaxy (PusherTopic): friends, friends:removed, friends:consumed, presence, own_presence,
//! chat, chat:removed, chat:consumed, user_notification(:consumed/:removed), activity_feed(…), external_accounts,
//! external_users, announcement(…), dreamlist(…), gameplay.

use anyhow::{Context, Result, bail};
use futures::{SinkExt, StreamExt};
use prost::Message as _;
use serde_json::Value;
use tokio_tungstenite::tungstenite::Message;

use crate::Klient;
use crate::sdk::{Naglowek, Temat, ramka};

pub const ADRES: &str = "wss://notifications-pusher.gog.com/";

/// Tematy subskrybowane przez OpenGalaxy.
pub const TEMATY: &[&str] = &[
    "friends",
    "friends:removed",
    "presence",
    "own_presence",
    "chat",
    "chat:removed",
    "user_notification",
    "user_notification:removed",
    "activity_feed",
    "external_accounts",
    "external_users",
    "gameplay",
    "dreamlist",
];

const SORT: u32 = 2;
const AUTH_REQUEST: u32 = 1;
const AUTH_RESPONSE: u32 = 2;
const SUBSCRIBE_TOPIC_REQUEST: u32 = 3;
const MESSAGE_FROM_TOPIC: u32 = 5;

#[derive(Clone, PartialEq, prost::Message)]
struct AuthRequest {
    #[prost(string, optional, tag = "1")]
    auth_token: Option<String>,
}

#[derive(Clone, PartialEq, prost::Message)]
struct WiadomoscZTematu {
    #[prost(string, optional, tag = "1")]
    topic: Option<String>,
    #[prost(string, optional, tag = "2")]
    content: Option<String>,
    #[prost(uint64, optional, tag = "3")]
    id: Option<u64>,
}

/// Zdarzenie z pushera.
#[derive(Clone, Debug)]
pub struct Zdarzenie {
    pub temat: String,
    /// Treść JSON (zwykle `{"key": …, "data": …}`).
    pub tresc: Value,
    pub id: Option<u64>,
}

fn rozbierz(b: &[u8]) -> Result<(Naglowek, &[u8])> {
    if b.len() < 2 {
        bail!("za krótka ramka");
    }
    let hl = u16::from_be_bytes([b[0], b[1]]) as usize;
    let h = Naglowek::dekoduj(b.get(2..2 + hl).context("ucięty nagłówek")?)?;
    let tresc = b.get(2 + hl..2 + hl + h.rozmiar as usize).context("ucięta treść")?;
    Ok((h, tresc))
}

/// Łączy się, loguje i subskrybuje tematy; każde zdarzenie przekazuje do `na_zdarzenie`.
/// Kończy się, gdy serwer zamknie połączenie (wywołujący może połączyć się ponownie).
pub async fn sluchaj(k: &Klient, tematy: &[&str], mut na_zdarzenie: impl FnMut(Zdarzenie)) -> Result<()> {
    let t = k.tokeny().await?;
    let mut zad = ADRES.into_client_request()?;
    zad.headers_mut().insert("Origin", "https://embed.gog.com".parse()?);
    let (mut ws, _) = tokio_tungstenite::connect_async(zad).await.context("połączenie z notifications-pusher")?;
    let mut oseq = 1;
    let auth = AuthRequest { auth_token: Some(format!("Bearer {}", t.access_token)) }.encode_to_vec();
    ws.send(Message::Binary(ramka(&Naglowek { sort: SORT, typ: AUTH_REQUEST, oseq: Some(oseq), ..Default::default() }, &auth).into()))
        .await?;
    for tm in tematy {
        oseq += 1;
        let b = Temat { topic: Some(tm.to_string()) }.encode_to_vec();
        ws.send(Message::Binary(
            ramka(&Naglowek { sort: SORT, typ: SUBSCRIBE_TOPIC_REQUEST, oseq: Some(oseq), ..Default::default() }, &b).into(),
        ))
        .await?;
    }
    // zerwane bez pożegnania połączenie (uśpienie komputera, zmiana sieci) wyglądałoby na ciszę bez końca:
    // po minucie ciszy pytamy (ping), po trzech uznajemy połączenie za martwe
    let mut cisza = 0;
    loop {
        let m = match tokio::time::timeout(std::time::Duration::from_secs(60), ws.next()).await {
            Ok(Some(m)) => {
                cisza = 0;
                m?
            }
            Ok(None) => break,
            Err(_) if cisza < 2 => {
                cisza += 1;
                ws.send(Message::Ping(Default::default())).await?;
                continue;
            }
            Err(_) => bail!("serwer powiadomień nie odpowiada"),
        };
        let b = match m {
            Message::Binary(b) => b,
            Message::Close(_) => return Ok(()),
            _ => continue,
        };
        let (h, tresc) = rozbierz(&b)?;
        match h.typ {
            AUTH_RESPONSE if h.kod.unwrap_or(200) != 200 => bail!("pusher odrzucił logowanie (kod {:?})", h.kod),
            MESSAGE_FROM_TOPIC => {
                let w = WiadomoscZTematu::decode(tresc)?;
                let tekst = w.content.unwrap_or_default();
                na_zdarzenie(Zdarzenie {
                    temat: w.topic.unwrap_or_default(),
                    tresc: serde_json::from_str(&tekst).unwrap_or(Value::String(tekst)),
                    id: w.id,
                });
            }
            _ => {}
        }
    }
    Ok(())
}

use tokio_tungstenite::tungstenite::client::IntoClientRequest;

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn ramka_z_tematu() {
        let w = WiadomoscZTematu { topic: Some("gameplay".into()), content: Some("{\"key\":\"x\"}".into()), id: Some(7) };
        let r = ramka(&Naglowek { sort: 2, typ: MESSAGE_FROM_TOPIC, ..Default::default() }, &w.encode_to_vec());
        let (h, t) = rozbierz(&r).unwrap();
        assert_eq!((h.sort, h.typ), (2, 5));
        assert_eq!(WiadomoscZTematu::decode(t).unwrap(), w);
    }
}
