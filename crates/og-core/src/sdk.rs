//! Usługa komunikacyjna dla SDK GOG Galaxy w grach (TCP 127.0.0.1:9977) – odpowiednik GalaxyCommunication.exe.
//!
//! Gra (Galaxy.dll / GalaxyPeer) łączy się z portem 9977 i rozmawia ramkami:
//! `u16 BE rozmiar nagłówka`, nagłówek `gog.protocols.pb.Header` {1 sort, 2 type, 3 size, 4 oseq,
//! rozszerzenia 100 rseq, 101 code, 102 description}, potem `size` bajtów treści protobuf.
//! Definicje wiadomości: `proto/gog_protocols` (Yepoleb/gog_protocols, CC0), zgodne z tablicami nazw
//! w GalaxyCommunication.exe i z nagraniem Prison Architect ↔ GOG Galaxy (2026-12-10).
//!
//! Przebieg nagrany w GOG Galaxy: LIBRARY_INFO (gdzie leży GalaxyPeer), AUTH_INFO (gra podaje
//! client_id/secret, usługa wymienia refresh_token użytkownika na token gry i oddaje nowy refresh_token,
//! id i nazwę użytkownika), subskrypcje tematów (sort 2), GET_USER_STATS, GET_USER_ACHIEVEMENTS.
//! Za REST odpowiada `gameplay.gog.com/clients/{client_id}/users/{uid}/…` z tokenem gry.

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use prost::Message;
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;

use crate::{Klient, stale};

pub const PORT: u16 = 9977;
const GAMEPLAY: &str = "https://gameplay.gog.com";
/// Największa treść wiadomości od gry (prawdziwe mają kilka–kilkaset KB).
const MAX_TRESC: u32 = 16 << 20;

// ---------------------------------------------------------------- nagłówek (proto2 z rozszerzeniami – ręcznie)

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Naglowek {
    pub sort: u32,
    pub typ: u32,
    pub rozmiar: u32,
    pub oseq: Option<u32>,
    pub rseq: Option<u32>,
    pub kod: Option<u32>,
    pub opis: Option<String>,
}

fn varint(b: &[u8], i: &mut usize) -> Result<u64> {
    let (mut w, mut s) = (0u64, 0);
    loop {
        let x = *b.get(*i).context("ucięty varint")?;
        *i += 1;
        w |= ((x & 0x7f) as u64) << s;
        if x < 0x80 {
            return Ok(w);
        }
        s += 7;
        if s > 63 {
            bail!("za długi varint");
        }
    }
}

fn zapisz_varint(v: &mut Vec<u8>, mut x: u64) {
    while x >= 0x80 {
        v.push((x as u8) | 0x80);
        x >>= 7;
    }
    v.push(x as u8);
}

impl Naglowek {
    pub fn dekoduj(b: &[u8]) -> Result<Self> {
        let mut h = Naglowek::default();
        let mut i = 0;
        while i < b.len() {
            let k = varint(b, &mut i)?;
            let (n, t) = (k >> 3, k & 7);
            match t {
                0 => {
                    let v = varint(b, &mut i)? as u32;
                    match n {
                        1 => h.sort = v,
                        2 => h.typ = v,
                        3 => h.rozmiar = v,
                        4 => h.oseq = Some(v),
                        100 => h.rseq = Some(v),
                        101 => h.kod = Some(v),
                        _ => {}
                    }
                }
                2 => {
                    let l = varint(b, &mut i)? as usize;
                    let s = b.get(i..i + l).context("ucięte pole")?;
                    if n == 102 {
                        h.opis = Some(String::from_utf8_lossy(s).into());
                    }
                    i += l;
                }
                1 => i += 8,
                5 => i += 4,
                _ => bail!("nieznany typ przewodu {t}"),
            }
        }
        Ok(h)
    }

    pub fn koduj(&self) -> Vec<u8> {
        let mut v = Vec::new();
        let mut pole = |n: u64, x: u64| {
            zapisz_varint(&mut v, n << 3);
            zapisz_varint(&mut v, x);
        };
        pole(1, self.sort as u64);
        pole(2, self.typ as u64);
        pole(3, self.rozmiar as u64);
        if let Some(x) = self.oseq {
            pole(4, x as u64);
        }
        if let Some(x) = self.rseq {
            pole(100, x as u64);
        }
        if let Some(x) = self.kod {
            pole(101, x as u64);
        }
        if let Some(s) = &self.opis {
            zapisz_varint(&mut v, (102 << 3) | 2);
            zapisz_varint(&mut v, s.len() as u64);
            v.extend_from_slice(s.as_bytes());
        }
        v
    }
}

/// Ramka: nagłówek + treść.
pub fn ramka(h: &Naglowek, tresc: &[u8]) -> Vec<u8> {
    let mut h = h.clone();
    h.rozmiar = tresc.len() as u32;
    let hb = h.koduj();
    let mut v = Vec::with_capacity(2 + hb.len() + tresc.len());
    v.extend_from_slice(&(hb.len() as u16).to_be_bytes());
    v.extend_from_slice(&hb);
    v.extend_from_slice(tresc);
    v
}

// ---------------------------------------------------------------- wiadomości (galaxy.protocols.communication_service)

pub mod typ {
    pub const LIBRARY_INFO_REQUEST: u32 = 1;
    pub const LIBRARY_INFO_RESPONSE: u32 = 2;
    pub const AUTH_INFO_REQUEST: u32 = 3;
    pub const AUTH_INFO_RESPONSE: u32 = 4;
    pub const GET_USER_STATS_REQUEST: u32 = 15;
    pub const GET_USER_STATS_RESPONSE: u32 = 16;
    pub const UPDATE_USER_STAT_REQUEST: u32 = 17;
    pub const UPDATE_USER_STAT_RESPONSE: u32 = 18;
    pub const DELETE_USER_STATS_REQUEST: u32 = 19;
    pub const DELETE_USER_STATS_RESPONSE: u32 = 20;
    pub const GET_USER_ACHIEVEMENTS_REQUEST: u32 = 23;
    pub const GET_USER_ACHIEVEMENTS_RESPONSE: u32 = 24;
    pub const UNLOCK_USER_ACHIEVEMENT_REQUEST: u32 = 25;
    pub const UNLOCK_USER_ACHIEVEMENT_RESPONSE: u32 = 26;
    pub const CLEAR_USER_ACHIEVEMENT_REQUEST: u32 = 27;
    pub const CLEAR_USER_ACHIEVEMENT_RESPONSE: u32 = 28;
    pub const DELETE_USER_ACHIEVEMENTS_REQUEST: u32 = 29;
    pub const DELETE_USER_ACHIEVEMENTS_RESPONSE: u32 = 30;
    pub const GET_LEADERBOARDS_REQUEST: u32 = 31;
    pub const GET_LEADERBOARDS_RESPONSE: u32 = 32;
    pub const GET_LEADERBOARD_ENTRIES_GLOBAL_REQUEST: u32 = 33;
    pub const GET_LEADERBOARD_ENTRIES_AROUND_USER_REQUEST: u32 = 34;
    pub const GET_LEADERBOARD_ENTRIES_FOR_USERS_REQUEST: u32 = 35;
    pub const GET_LEADERBOARD_ENTRIES_RESPONSE: u32 = 36;
    pub const SET_LEADERBOARD_SCORE_REQUEST: u32 = 37;
    pub const SET_LEADERBOARD_SCORE_RESPONSE: u32 = 38;
    pub const GET_LEADERBOARDS_BY_KEY_REQUEST: u32 = 40;
    pub const CREATE_LEADERBOARD_REQUEST: u32 = 41;
    pub const CREATE_LEADERBOARD_RESPONSE: u32 = 42;
    pub const GET_USER_TIME_PLAYED_REQUEST: u32 = 43;
    pub const GET_USER_TIME_PLAYED_RESPONSE: u32 = 44;
    pub const START_GAME_SESSION_REQUEST: u32 = 49;
    pub const START_GAME_SESSION_RESPONSE: u32 = 50;
    pub const CONFIGURE_ENVIRONMENT_REQUEST: u32 = 59;
    pub const CONFIGURE_ENVIRONMENT_RESPONSE: u32 = 60;
    // webbroker_service (sort 2)
    pub const SUBSCRIBE_TOPIC_REQUEST: u32 = 3;
    pub const SUBSCRIBE_TOPIC_RESPONSE: u32 = 4;
}

const KOD_NIEZAIMPLEMENTOWANE: u32 = 501;
const KOD_BRAK_AUTORYZACJI: u32 = 401;
const KOD_BLAD: u32 = 500;
const KOD_KONFLIKT: u32 = 409;
const KOD_ODMOWA: u32 = 403;
const KOD_NIEDOSTEPNE: u32 = 503;

#[derive(Clone, PartialEq, Message)]
pub struct LibraryInfoRequest {
    #[prost(int32, optional, tag = "1")]
    pub bitness: Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub compiler_type: Option<i32>,
    #[prost(string, optional, tag = "3")]
    pub compiler_version: Option<String>,
}
#[derive(Clone, PartialEq, Message)]
pub struct LibraryInfoResponse {
    #[prost(string, optional, tag = "1")]
    pub location: Option<String>,
    #[prost(int32, optional, tag = "2")]
    pub update_status: Option<i32>,
}
#[derive(Clone, PartialEq, Message)]
pub struct AuthInfoRequest {
    #[prost(string, optional, tag = "1")]
    pub client_id: Option<String>,
    #[prost(string, optional, tag = "2")]
    pub client_secret: Option<String>,
    #[prost(int32, optional, tag = "3")]
    pub platform_type: Option<i32>,
    #[prost(string, optional, tag = "4")]
    pub steam_ticket: Option<String>,
    #[prost(uint32, optional, tag = "5")]
    pub game_pid: Option<u32>,
    #[prost(bool, optional, tag = "6")]
    pub openid: Option<bool>,
}
#[derive(Clone, PartialEq, Message)]
pub struct AuthInfoResponse {
    #[prost(string, optional, tag = "1")]
    pub refresh_token: Option<String>,
    #[prost(int32, optional, tag = "2")]
    pub environment_type: Option<i32>,
    #[prost(fixed64, optional, tag = "3")]
    pub user_id: Option<u64>,
    #[prost(string, optional, tag = "4")]
    pub user_name: Option<String>,
    #[prost(int32, optional, tag = "5")]
    pub region: Option<i32>,
}
#[derive(Clone, PartialEq, Message)]
pub struct UserAchievement {
    #[prost(fixed64, optional, tag = "1")]
    pub achievement_id: Option<u64>,
    #[prost(string, optional, tag = "2")]
    pub key: Option<String>,
    #[prost(string, optional, tag = "3")]
    pub name: Option<String>,
    #[prost(string, optional, tag = "4")]
    pub description: Option<String>,
    #[prost(string, optional, tag = "5")]
    pub image_url_locked: Option<String>,
    #[prost(string, optional, tag = "6")]
    pub image_url_unlocked: Option<String>,
    #[prost(bool, optional, tag = "7")]
    pub visible_while_locked: Option<bool>,
    #[prost(fixed32, optional, tag = "8")]
    pub unlock_time: Option<u32>,
    #[prost(float, optional, tag = "9")]
    pub rarity: Option<f32>,
    #[prost(string, optional, tag = "10")]
    pub rarity_level_description: Option<String>,
    #[prost(string, optional, tag = "11")]
    pub rarity_level_slug: Option<String>,
}
#[derive(Clone, PartialEq, Message)]
pub struct GetUserAchievementsResponse {
    #[prost(message, repeated, tag = "1")]
    pub user_achievements: Vec<UserAchievement>,
    #[prost(string, optional, tag = "2")]
    pub language: Option<String>,
    #[prost(string, optional, tag = "3")]
    pub achievements_mode: Option<String>,
}
#[derive(Clone, PartialEq, Message)]
pub struct IdAchievementu {
    #[prost(fixed64, optional, tag = "1")]
    pub achievement_id: Option<u64>,
    #[prost(fixed32, optional, tag = "2")]
    pub time: Option<u32>,
}
#[derive(Clone, PartialEq, Message)]
pub struct UserStat {
    #[prost(fixed64, optional, tag = "1")]
    pub stat_id: Option<u64>,
    #[prost(string, optional, tag = "2")]
    pub key: Option<String>,
    #[prost(int32, optional, tag = "3")]
    pub value_type: Option<i32>,
    #[prost(float, optional, tag = "4")]
    pub float_value: Option<f32>,
    #[prost(int32, optional, tag = "5")]
    pub int_value: Option<i32>,
    #[prost(double, optional, tag = "6")]
    pub window_size: Option<f64>,
    #[prost(float, optional, tag = "7")]
    pub float_default_value: Option<f32>,
    #[prost(int32, optional, tag = "8")]
    pub int_default_value: Option<i32>,
    #[prost(float, optional, tag = "9")]
    pub float_min_value: Option<f32>,
    #[prost(int32, optional, tag = "10")]
    pub int_min_value: Option<i32>,
    #[prost(float, optional, tag = "11")]
    pub float_max_value: Option<f32>,
    #[prost(int32, optional, tag = "12")]
    pub int_max_value: Option<i32>,
    #[prost(float, optional, tag = "13")]
    pub float_max_change: Option<f32>,
    #[prost(int32, optional, tag = "14")]
    pub int_max_change: Option<i32>,
    #[prost(bool, optional, tag = "15")]
    pub increment_only: Option<bool>,
}
#[derive(Clone, PartialEq, Message)]
pub struct GetUserStatsResponse {
    #[prost(message, repeated, tag = "1")]
    pub user_stats: Vec<UserStat>,
}
#[derive(Clone, PartialEq, Message)]
pub struct UpdateUserStatRequest {
    #[prost(fixed64, optional, tag = "1")]
    pub stat_id: Option<u64>,
    #[prost(int32, optional, tag = "2")]
    pub value_type: Option<i32>,
    #[prost(float, optional, tag = "3")]
    pub float_value: Option<f32>,
    #[prost(int32, optional, tag = "4")]
    pub int_value: Option<i32>,
}
#[derive(Clone, PartialEq, Message)]
pub struct GetUserTimePlayedResponse {
    #[prost(uint32, optional, tag = "1")]
    pub time_played: Option<u32>,
}
#[derive(Clone, PartialEq, Message)]
pub struct Temat {
    #[prost(string, optional, tag = "1")]
    pub topic: Option<String>,
}

const VALUE_TYPE_INT: i32 = 1;
const VALUE_TYPE_FLOAT: i32 = 2;
const VALUE_TYPE_AVGRATE: i32 = 3;

/// Identyfikator użytkownika w SDK: typ 2 w najwyższym bajcie (nagranie: 0x02b82c8e3f58acd1).
// tabele wyników (communication_service.proto)
#[derive(Clone, PartialEq, Message)]
pub struct LeaderboardDefinition {
    #[prost(fixed64, optional, tag = "1")]
    pub leaderboard_id: Option<u64>,
    #[prost(string, optional, tag = "2")]
    pub key: Option<String>,
    #[prost(string, optional, tag = "3")]
    pub name: Option<String>,
    #[prost(int32, optional, tag = "4")]
    pub sort_method: Option<i32>,
    #[prost(int32, optional, tag = "5")]
    pub display_type: Option<i32>,
}
#[derive(Clone, PartialEq, Message)]
pub struct GetLeaderboardsResponse {
    #[prost(message, repeated, tag = "1")]
    pub leaderboard_definitions: Vec<LeaderboardDefinition>,
}
#[derive(Clone, PartialEq, Message)]
pub struct GetLeaderboardsByKeyRequest {
    #[prost(string, repeated, tag = "1")]
    pub key: Vec<String>,
}
#[derive(Clone, PartialEq, Message)]
pub struct GetLeaderboardEntriesGlobalRequest {
    #[prost(fixed64, optional, tag = "1")]
    pub leaderboard_id: Option<u64>,
    #[prost(uint32, optional, tag = "2")]
    pub range_start: Option<u32>,
    #[prost(uint32, optional, tag = "3")]
    pub range_end: Option<u32>,
}
#[derive(Clone, PartialEq, Message)]
pub struct GetLeaderboardEntriesAroundUserRequest {
    #[prost(fixed64, optional, tag = "1")]
    pub leaderboard_id: Option<u64>,
    #[prost(fixed64, optional, tag = "2")]
    pub user_id: Option<u64>,
    #[prost(uint32, optional, tag = "3")]
    pub count_before: Option<u32>,
    #[prost(uint32, optional, tag = "4")]
    pub count_after: Option<u32>,
}
#[derive(Clone, PartialEq, Message)]
pub struct GetLeaderboardEntriesForUsersRequest {
    #[prost(fixed64, optional, tag = "1")]
    pub leaderboard_id: Option<u64>,
    #[prost(fixed64, repeated, packed = "false", tag = "2")]
    pub user_ids: Vec<u64>,
}
#[derive(Clone, PartialEq, Message)]
pub struct LeaderboardEntry {
    #[prost(uint32, optional, tag = "1")]
    pub rank: Option<u32>,
    #[prost(uint32, optional, tag = "2")]
    pub score: Option<u32>,
    #[prost(fixed64, optional, tag = "3")]
    pub user_id: Option<u64>,
    #[prost(bytes = "vec", optional, tag = "4")]
    pub details: Option<Vec<u8>>,
}
#[derive(Clone, PartialEq, Message)]
pub struct GetLeaderboardEntriesResponse {
    #[prost(message, repeated, tag = "1")]
    pub leaderboard_entries: Vec<LeaderboardEntry>,
    #[prost(uint32, optional, tag = "2")]
    pub leaderboard_entry_total_count: Option<u32>,
}
#[derive(Clone, PartialEq, Message)]
pub struct SetLeaderboardScoreRequest {
    #[prost(fixed64, required, tag = "1")]
    pub leaderboard_id: u64,
    #[prost(int32, required, tag = "2")]
    pub score: i32,
    #[prost(bool, required, tag = "3")]
    pub force_update: bool,
    #[prost(bytes = "vec", optional, tag = "4")]
    pub details: Option<Vec<u8>>,
}
#[derive(Clone, PartialEq, Message)]
pub struct SetLeaderboardScoreResponse {
    #[prost(int32, required, tag = "1")]
    pub score: i32,
    #[prost(uint32, required, tag = "2")]
    pub old_rank: u32,
    #[prost(uint32, required, tag = "3")]
    pub new_rank: u32,
    #[prost(uint32, optional, tag = "4")]
    pub leaderboard_entry_total_count: Option<u32>,
}
#[derive(Clone, PartialEq, Message)]
pub struct CreateLeaderboardRequest {
    #[prost(string, optional, tag = "1")]
    pub key: Option<String>,
    #[prost(string, optional, tag = "2")]
    pub name: Option<String>,
    #[prost(int32, optional, tag = "3")]
    pub sort_method: Option<i32>,
    #[prost(int32, optional, tag = "4")]
    pub display_type: Option<i32>,
}
#[derive(Clone, PartialEq, Message)]
pub struct CreateLeaderboardResponse {
    #[prost(fixed64, optional, tag = "1")]
    pub leaderboard_id: Option<u64>,
}

fn wpisy_sdk(w: Vec<crate::wyniki::Wpis>, razem: u32) -> Vec<u8> {
    GetLeaderboardEntriesResponse {
        leaderboard_entries: w
            .into_iter()
            .map(|e| LeaderboardEntry {
                rank: Some(e.miejsce),
                score: Some(e.wynik as u32),
                user_id: Some(id_uzytkownika_sdk(e.uid)),
                details: (!e.szczegoly.is_empty()).then_some(e.szczegoly),
            })
            .collect(),
        leaderboard_entry_total_count: Some(razem),
    }
    .encode_to_vec()
}

fn tablice_sdk(t: Vec<crate::wyniki::Tablica>) -> Vec<u8> {
    GetLeaderboardsResponse {
        leaderboard_definitions: t
            .into_iter()
            .map(|t| LeaderboardDefinition {
                leaderboard_id: Some(t.id),
                key: Some(t.klucz),
                name: Some(t.nazwa),
                sort_method: Some(t.sortowanie),
                display_type: Some(t.wyswietlanie),
            })
            .collect(),
    }
    .encode_to_vec()
}

/// Id konta z id użytkownika SDK (bez bajtu typu).
fn uid_z_sdk(id: u64) -> u64 {
    id & 0x00ff_ffff_ffff_ffff
}

/// Czy po drugiej stronie połączenia z pętli zwrotnej jest program tego samego użytkownika.
/// Właściciela gniazda klienta podaje tablica `/proc/net/tcp`.
fn ten_sam_uzytkownik(s: &TcpStream) -> bool {
    use std::os::unix::fs::MetadataExt;
    let (Ok(std::net::SocketAddr::V4(nasz)), Ok(std::net::SocketAddr::V4(ich))) = (s.local_addr(), s.peer_addr()) else { return false };
    let Ok(ja) = std::fs::metadata("/proc/self").map(|m| m.uid()) else { return false };
    let Ok(tablica) = std::fs::read_to_string("/proc/net/tcp") else { return false };
    wlasciciel_gniazda(&tablica, ich, nasz) == Some(ja)
}

/// Adres w zapisie `/proc/net/tcp`: bajty IPv4 w kolejności pamięci (na x86 odwrócone) i port szesnastkowo.
fn adres_tablicy(a: std::net::SocketAddrV4) -> String {
    format!("{:08X}:{:04X}", u32::from_ne_bytes(a.ip().octets()), a.port())
}

/// Uid właściciela gniazda `lokalny` połączonego z `zdalny` (kolumny: sl local rem st … uid).
fn wlasciciel_gniazda(tablica: &str, lokalny: std::net::SocketAddrV4, zdalny: std::net::SocketAddrV4) -> Option<u32> {
    let (l, r) = (adres_tablicy(lokalny), adres_tablicy(zdalny));
    tablica.lines().skip(1).find_map(|w| {
        let k: Vec<&str> = w.split_whitespace().collect();
        (k.len() > 7 && k[1].eq_ignore_ascii_case(&l) && k[2].eq_ignore_ascii_case(&r)).then(|| k[7].parse().ok()).flatten()
    })
}

pub fn id_uzytkownika_sdk(uid: u64) -> u64 {
    (2u64 << 56) | (uid & 0x00ff_ffff_ffff_ffff)
}

// ---------------------------------------------------------------- stan połączenia

/// Zdarzenia dla interfejsu (np. powiadomienie o osiągnięciu).
#[derive(Clone, Debug)]
pub enum Zdarzenie {
    Polaczono { client_id: String, pid: Option<u32> },
    Osiagniecie { nazwa: String, opis: String },
    Blad(String),
}

struct Gra {
    client_id: String,
    sekret: String,
    /// Żyje godzinę, a gra – dłużej; odnawia go [`Usluga::swiezy_token`].
    token: crate::konto::TokenGry,
    uid: String,
    /// id osiągnięcia → (klucz, nazwa, opis)
    osiagniecia: HashMap<u64, (String, String, String)>,
    /// id statystyki → (klucz, typ)
    statystyki: HashMap<u64, (String, i32)>,
}

/// Wspólny stan usługi.
pub struct Usluga {
    klient: Arc<Klient>,
    /// `client_id` gier uruchomionych przez OpenGalaxy – tylko one dostają token (zob. [`Usluga::zezwol`]).
    dozwolone: std::sync::Mutex<std::collections::HashSet<String>>,
    /// Ścieżka Windows do katalogu GalaxyPeer (`C:\ProgramData\GOG.com\Galaxy\redists\peer`), bez `msvc-…`.
    pub katalog_peer: String,
    pub zdarzenia: tokio::sync::mpsc::UnboundedSender<Zdarzenie>,
}

impl Usluga {
    pub fn nowa(klient: Arc<Klient>, katalog_peer: String) -> (Arc<Self>, tokio::sync::mpsc::UnboundedReceiver<Zdarzenie>) {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        (Arc::new(Self { klient, katalog_peer, zdarzenia: tx, dozwolone: Default::default() }), rx)
    }

    /// Pozwala grze o tym `client_id` pobrać token. Port 9977 jest dostępny dla każdego lokalnego programu,
    /// więc usługa obsługuje wyłącznie gry, które OpenGalaxy samo uruchomiło.
    pub fn zezwol(&self, client_id: &str) {
        if !client_id.is_empty() {
            self.dozwolone.lock().unwrap().insert(client_id.to_string());
        }
    }

    /// Nasłuch na 127.0.0.1:9977. Kończy się błędem, gdy port jest zajęty (np. działa GOG Galaxy).
    pub async fn sluchaj(self: Arc<Self>) -> Result<()> {
        let l = TcpListener::bind(("127.0.0.1", PORT))
            .await
            .with_context(|| format!("port {PORT} zajęty – czy działa GOG Galaxy albo comet?"))?;
        loop {
            let s = match l.accept().await {
                Ok((s, _)) => s,
                // chwilowy błąd (np. zerwane połączenie, limit plików) nie może wyłączyć usługi do końca gry
                Err(e) => {
                    let _ = self.zdarzenia.send(Zdarzenie::Blad(format!("połączenie: {e}")));
                    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                    continue;
                }
            };
            // tylko programy tego samego użytkownika (gra pod Wine działa jako on); w razie wątpliwości – odmowa
            if !ten_sam_uzytkownik(&s) {
                let _ = self.zdarzenia.send(Zdarzenie::Blad("odrzucono połączenie z programu innego użytkownika".into()));
                drop(s);
                continue;
            }
            let u = self.clone();
            tokio::spawn(async move {
                if let Err(e) = u.clone().obsluz(s).await {
                    let _ = u.zdarzenia.send(Zdarzenie::Blad(format!("{e:#}")));
                }
            });
        }
    }

    async fn obsluz(self: Arc<Self>, mut s: TcpStream) -> Result<()> {
        let gra: Arc<Mutex<Option<Gra>>> = Arc::new(Mutex::new(None));
        loop {
            let hl = match s.read_u16().await {
                Ok(x) => x as usize,
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(()),
                Err(e) => return Err(e.into()),
            };
            let mut hb = vec![0; hl];
            s.read_exact(&mut hb).await?;
            let h = Naglowek::dekoduj(&hb)?;
            if h.rozmiar > MAX_TRESC {
                bail!("wiadomość {}/{} ma {} B – za dużo", h.sort, h.typ, h.rozmiar);
            }
            let mut tresc = vec![0; h.rozmiar as usize];
            s.read_exact(&mut tresc).await?;
            if std::env::var_os("OPENGALAXY_SDK_DEBUG").is_some() {
                eprintln!("SDK ← {}/{} oseq {:?} ({} B)", h.sort, h.typ, h.oseq, tresc.len());
            }
            let odp = match self.odpowiedz(&gra, &h, &tresc).await {
                Ok(o) => o,
                Err(e) => {
                    let _ = self.zdarzenia.send(Zdarzenie::Blad(format!("typ {}/{}: {e:#}", h.sort, h.typ)));
                    Some((h.typ + 1, Vec::new(), Some(KOD_BLAD)))
                }
            };
            if let Some((t, b, kod)) = odp {
                if std::env::var_os("OPENGALAXY_SDK_DEBUG").is_some() {
                    eprintln!("SDK → {}/{} kod {:?} ({} B)", h.sort, t, kod, b.len());
                }
                let n = Naglowek { sort: h.sort, typ: t, rseq: h.oseq, kod, ..Default::default() };
                s.write_all(&ramka(&n, &b)).await?;
            }
        }
    }

    /// Odpowiedź: (typ, treść, kod) albo None (powiadomienie bez odpowiedzi).
    async fn odpowiedz(&self, gra: &Mutex<Option<Gra>>, h: &Naglowek, b: &[u8]) -> Result<Option<(u32, Vec<u8>, Option<u32>)>> {
        use typ::*;
        if h.sort == 2 {
            // webbroker: subskrypcje tematów (friends, presence, chat) – potwierdzamy, wiadomości nie wysyłamy
            return Ok(match h.typ {
                SUBSCRIBE_TOPIC_REQUEST => Some((SUBSCRIBE_TOPIC_RESPONSE, Temat::decode(b)?.encode_to_vec(), None)),
                _ => None,
            });
        }
        if h.sort != 1 {
            return Ok(Some((h.typ + 1, vec![], Some(KOD_NIEZAIMPLEMENTOWANE))));
        }
        let ok = |t: u32, v: Vec<u8>| Ok(Some((t, v, None)));
        match h.typ {
            LIBRARY_INFO_REQUEST => {
                let r = LibraryInfoRequest::decode(b)?;
                let wersja = r.compiler_version.filter(|v| ["15", "16", "17", "18"].contains(&v.as_str())).unwrap_or("18".into());
                ok(
                    LIBRARY_INFO_RESPONSE,
                    LibraryInfoResponse { location: Some(format!("{}\\msvc-{wersja}", self.katalog_peer)), update_status: Some(3) }
                        .encode_to_vec(),
                )
            }
            AUTH_INFO_REQUEST => {
                let r = AuthInfoRequest::decode(b)?;
                let cid = r.client_id.context("AUTH_INFO bez client_id")?;
                if !self.dozwolone.lock().unwrap().contains(&cid) {
                    let _ = self.zdarzenia.send(Zdarzenie::Blad(format!("odmowa tokenu dla klienta {cid}: to nie jest gra uruchomiona przez OpenGalaxy")));
                    return Ok(Some((AUTH_INFO_RESPONSE, vec![], Some(KOD_ODMOWA))));
                }
                let sek = r.client_secret.unwrap_or_default();
                let t = match crate::konto::token_gry(&self.klient, &cid, &sek).await {
                    Ok(t) => t,
                    Err(e) => {
                        let _ = self.zdarzenia.send(Zdarzenie::Blad(format!("{e:#}")));
                        return Ok(Some((AUTH_INFO_RESPONSE, vec![], Some(KOD_BRAK_AUTORYZACJI))));
                    }
                };
                let nazwa = self.nazwa_uzytkownika(&t.user_id).await.unwrap_or_default();
                let uid: u64 = t.user_id.parse().context("user_id")?;
                *gra.lock().await = Some(Gra {
                    client_id: cid.clone(),
                    sekret: sek,
                    uid: t.user_id.clone(),
                    token: t.clone(),
                    osiagniecia: HashMap::new(),
                    statystyki: HashMap::new(),
                });
                let _ = self.zdarzenia.send(Zdarzenie::Polaczono { client_id: cid, pid: r.game_pid });
                ok(
                    AUTH_INFO_RESPONSE,
                    AuthInfoResponse {
                        refresh_token: t.refresh_token,
                        environment_type: Some(0),
                        user_id: Some(id_uzytkownika_sdk(uid)),
                        user_name: Some(nazwa),
                        region: Some(0),
                    }
                    .encode_to_vec(),
                )
            }
            GET_USER_ACHIEVEMENTS_REQUEST => {
                let mut g = gra.lock().await;
                let g = g.as_mut().context("brak AUTH_INFO")?;
                let v = self.rest(g, reqwest::Method::GET, "achievements", None).await?;
                let mut lista = Vec::new();
                for a in v["items"].as_array().into_iter().flatten() {
                    let id: u64 = a["achievement_id"].as_str().and_then(|s| s.parse().ok()).unwrap_or_default();
                    let s = |k: &str| a[k].as_str().map(String::from);
                    g.osiagniecia.insert(id, (s("achievement_key").unwrap_or_default(), s("name").unwrap_or_default(), s("description").unwrap_or_default()));
                    lista.push(UserAchievement {
                        achievement_id: Some(id),
                        key: s("achievement_key"),
                        name: s("name"),
                        description: s("description"),
                        image_url_locked: s("image_url_locked"),
                        image_url_unlocked: s("image_url_unlocked"),
                        visible_while_locked: a["visible"].as_bool(),
                        unlock_time: a["date_unlocked"].as_str().and_then(crate::chmura::czas_iso).map(|t| t as u32),
                        rarity: a["rarity"].as_f64().map(|r| r as f32),
                        rarity_level_description: s("rarity_level_description"),
                        rarity_level_slug: s("rarity_level_slug"),
                    });
                }
                ok(
                    GET_USER_ACHIEVEMENTS_RESPONSE,
                    GetUserAchievementsResponse {
                        user_achievements: lista,
                        language: Some("en-US".into()),
                        achievements_mode: v["achievements_mode"].as_str().map(String::from),
                    }
                    .encode_to_vec(),
                )
            }
            UNLOCK_USER_ACHIEVEMENT_REQUEST => {
                let r = IdAchievementu::decode(b)?;
                let id = r.achievement_id.context("brak achievement_id")?;
                let czas = r.time.map(|t| t as i64).unwrap_or_else(chrono_teraz);
                let mut g = gra.lock().await;
                let g = g.as_mut().context("brak AUTH_INFO")?;
                let cialo = serde_json::json!({ "date_unlocked": crate::chmura::iso_z_czasu(czas) });
                self.rest(g, reqwest::Method::POST, &format!("achievements/{id}"), Some(cialo)).await?;
                if let Some((_, nazwa, opis)) = g.osiagniecia.get(&id) {
                    let _ = self.zdarzenia.send(Zdarzenie::Osiagniecie { nazwa: nazwa.clone(), opis: opis.clone() });
                }
                ok(UNLOCK_USER_ACHIEVEMENT_RESPONSE, vec![])
            }
            CLEAR_USER_ACHIEVEMENT_REQUEST => {
                let r = IdAchievementu::decode(b)?;
                let id = r.achievement_id.context("brak achievement_id")?;
                let mut g = gra.lock().await;
                let g = g.as_mut().context("brak AUTH_INFO")?;
                self.rest(g, reqwest::Method::POST, &format!("achievements/{id}"), Some(serde_json::json!({ "date_unlocked": null })))
                    .await?;
                ok(CLEAR_USER_ACHIEVEMENT_RESPONSE, vec![])
            }
            DELETE_USER_ACHIEVEMENTS_REQUEST => {
                let mut g = gra.lock().await;
                let g = g.as_mut().context("brak AUTH_INFO")?;
                self.rest(g, reqwest::Method::DELETE, "achievements", None).await?;
                ok(DELETE_USER_ACHIEVEMENTS_RESPONSE, vec![])
            }
            GET_USER_STATS_REQUEST => {
                let mut g = gra.lock().await;
                let g = g.as_mut().context("brak AUTH_INFO")?;
                let v = self.rest(g, reqwest::Method::GET, "stats", None).await?;
                let mut lista = Vec::new();
                for s in v["items"].as_array().into_iter().flatten() {
                    let id: u64 = s["stat_id"].as_str().and_then(|x| x.parse().ok()).unwrap_or_default();
                    let typ = match s["type"].as_str() {
                        Some("int") => VALUE_TYPE_INT,
                        Some("float") => VALUE_TYPE_FLOAT,
                        Some("avgrate") => VALUE_TYPE_AVGRATE,
                        _ => 0,
                    };
                    let key = s["stat_key"].as_str().unwrap_or_default().to_string();
                    g.statystyki.insert(id, (key.clone(), typ));
                    let f = |k: &str| s[k].as_f64().map(|x| x as f32);
                    let i = |k: &str| s[k].as_i64().map(|x| x as i32);
                    let mut st = UserStat {
                        stat_id: Some(id),
                        key: Some(key),
                        value_type: Some(typ),
                        window_size: s["window"].as_f64(),
                        increment_only: s["increment_only"].as_bool(),
                        ..Default::default()
                    };
                    if typ == VALUE_TYPE_INT {
                        st.int_value = i("value");
                        st.int_default_value = i("default_value");
                        st.int_min_value = i("min_value");
                        st.int_max_value = i("max_value");
                        st.int_max_change = i("max_change");
                    } else {
                        st.float_value = f("value");
                        st.float_default_value = f("default_value");
                        st.float_min_value = f("min_value");
                        st.float_max_value = f("max_value");
                        st.float_max_change = f("max_change");
                    }
                    lista.push(st);
                }
                ok(GET_USER_STATS_RESPONSE, GetUserStatsResponse { user_stats: lista }.encode_to_vec())
            }
            UPDATE_USER_STAT_REQUEST => {
                let r = UpdateUserStatRequest::decode(b)?;
                let id = r.stat_id.context("brak stat_id")?;
                let wartosc = match r.value_type {
                    Some(VALUE_TYPE_INT) => serde_json::json!(r.int_value.unwrap_or(0)),
                    _ => serde_json::json!(r.float_value.unwrap_or(0.0)),
                };
                let mut g = gra.lock().await;
                let g = g.as_mut().context("brak AUTH_INFO")?;
                self.rest(g, reqwest::Method::POST, &format!("stats/{id}"), Some(serde_json::json!({ "value": wartosc }))).await?;
                ok(UPDATE_USER_STAT_RESPONSE, vec![])
            }
            DELETE_USER_STATS_REQUEST => {
                let mut g = gra.lock().await;
                let g = g.as_mut().context("brak AUTH_INFO")?;
                self.rest(g, reqwest::Method::DELETE, "stats", None).await?;
                ok(DELETE_USER_STATS_RESPONSE, vec![])
            }
            GET_USER_TIME_PLAYED_REQUEST => {
                let mut g = gra.lock().await;
                let g = g.as_mut().context("brak AUTH_INFO")?;
                let v = self.rest(g, reqwest::Method::GET, "sessions", None).await.unwrap_or(Value::Null);
                let minuty = v["time_sum"].as_u64().unwrap_or(0) as u32;
                ok(GET_USER_TIME_PLAYED_RESPONSE, GetUserTimePlayedResponse { time_played: Some(minuty) }.encode_to_vec())
            }
            GET_LEADERBOARDS_REQUEST | GET_LEADERBOARDS_BY_KEY_REQUEST => {
                let klucze = if h.typ == GET_LEADERBOARDS_BY_KEY_REQUEST { GetLeaderboardsByKeyRequest::decode(b)?.key } else { vec![] };
                let w = self.wyniki(gra).await?;
                ok(GET_LEADERBOARDS_RESPONSE, tablice_sdk(w.tablice(&self.klient, &klucze).await?))
            }
            GET_LEADERBOARD_ENTRIES_GLOBAL_REQUEST => {
                let r = GetLeaderboardEntriesGlobalRequest::decode(b)?;
                let w = self.wyniki(gra).await?;
                let z = format!("range_start={}&range_end={}", r.range_start.unwrap_or(0), r.range_end.unwrap_or(9));
                let (e, n) = w.wpisy(&self.klient, r.leaderboard_id.context("brak leaderboard_id")?, &z).await?;
                ok(GET_LEADERBOARD_ENTRIES_RESPONSE, wpisy_sdk(e, n))
            }
            GET_LEADERBOARD_ENTRIES_AROUND_USER_REQUEST => {
                let r = GetLeaderboardEntriesAroundUserRequest::decode(b)?;
                let w = self.wyniki(gra).await?;
                let uid = r.user_id.map(uid_z_sdk).map(|u| u.to_string()).unwrap_or_else(|| w.uid.clone());
                let z = format!("user={uid}&count_before={}&count_after={}", r.count_before.unwrap_or(0), r.count_after.unwrap_or(0));
                let (e, n) = w.wpisy(&self.klient, r.leaderboard_id.context("brak leaderboard_id")?, &z).await?;
                ok(GET_LEADERBOARD_ENTRIES_RESPONSE, wpisy_sdk(e, n))
            }
            GET_LEADERBOARD_ENTRIES_FOR_USERS_REQUEST => {
                let r = GetLeaderboardEntriesForUsersRequest::decode(b)?;
                let w = self.wyniki(gra).await?;
                let ids: Vec<String> = r.user_ids.iter().map(|u| uid_z_sdk(*u).to_string()).collect();
                let (e, n) = w.wpisy(&self.klient, r.leaderboard_id.context("brak leaderboard_id")?, &format!("users={}", ids.join(","))).await?;
                ok(GET_LEADERBOARD_ENTRIES_RESPONSE, wpisy_sdk(e, n))
            }
            SET_LEADERBOARD_SCORE_REQUEST => {
                let r = SetLeaderboardScoreRequest::decode(b)?;
                let w = self.wyniki(gra).await?;
                match w.zapisz_wynik(&self.klient, r.leaderboard_id, r.score, r.force_update, r.details.as_deref().unwrap_or(&[])).await {
                    Ok((wynik, stare, nowe, razem)) => ok(
                        SET_LEADERBOARD_SCORE_RESPONSE,
                        SetLeaderboardScoreResponse { score: wynik as i32, old_rank: stare, new_rank: nowe, leaderboard_entry_total_count: Some(razem) }
                            .encode_to_vec(),
                    ),
                    // brak poprawy wyniku (HTTP 409 w gameplay) – błąd jak w Galaxy, gra zostaje przy starym wyniku
                    Err(e) if e.is::<crate::wyniki::BezPoprawy>() => Ok(Some((SET_LEADERBOARD_SCORE_RESPONSE, vec![], Some(KOD_KONFLIKT)))),
                    Err(e) => Err(e),
                }
            }
            CREATE_LEADERBOARD_REQUEST => {
                let r = CreateLeaderboardRequest::decode(b)?;
                let w = self.wyniki(gra).await?;
                let id = w
                    .utworz(&self.klient, r.key.as_deref().unwrap_or_default(), r.name.as_deref().unwrap_or_default(), r.sort_method.unwrap_or(2), r.display_type.unwrap_or(1))
                    .await?;
                ok(CREATE_LEADERBOARD_RESPONSE, CreateLeaderboardResponse { leaderboard_id: Some(id) }.encode_to_vec())
            }
            START_GAME_SESSION_REQUEST => ok(START_GAME_SESSION_RESPONSE, vec![]),
            CONFIGURE_ENVIRONMENT_REQUEST => ok(CONFIGURE_ENVIRONMENT_RESPONSE, vec![]),
            t if t % 2 == 1 => Ok(Some((t + 1, vec![], Some(KOD_NIEZAIMPLEMENTOWANE)))),
            _ => Ok(None), // powiadomienia (np. stan nakładki)
        }
    }

    /// Klient tabel wyników z tokenem gry z AUTH_INFO.
    async fn wyniki(&self, gra: &Mutex<Option<Gra>>) -> Result<crate::wyniki::Gra> {
        let mut g = gra.lock().await;
        let g = g.as_mut().context("brak AUTH_INFO")?;
        self.swiezy_token(g, None).await?;
        Ok(crate::wyniki::Gra { client_id: g.client_id.clone(), token: g.token.access_token.clone(), uid: g.uid.clone() })
    }

    /// Odnawia token gry, gdy wygasa albo gdy serwer go `odrzucil`.
    async fn swiezy_token(&self, g: &mut Gra, odrzucil: Option<&str>) -> Result<()> {
        if !g.token.wazny() || odrzucil == Some(g.token.access_token.as_str()) {
            g.token = crate::konto::token_gry(&self.klient, &g.client_id, &g.sekret).await?;
        }
        Ok(())
    }

    async fn nazwa_uzytkownika(&self, uid: &str) -> Result<String> {
        let v: Value = self.klient.get_json(&format!("{}/users/{uid}", stale::USERS)).await?;
        Ok(v["username"].as_str().unwrap_or_default().to_string())
    }

    /// REST `gameplay.gog.com/clients/{client_id}/users/{uid}/{sciezka}` z tokenem gry.
    /// Chwilowy brak sieci i błędy serwera są ponawiane – inaczej odblokowane osiągnięcie by przepadło.
    async fn rest(&self, g: &mut Gra, m: reqwest::Method, sciezka: &str, cialo: Option<Value>) -> Result<Value> {
        let url = format!("{GAMEPLAY}/clients/{}/users/{}/{sciezka}", g.client_id, g.uid);
        let mut proba = 0;
        let r = loop {
            self.swiezy_token(g, None).await?;
            let mut z = self.klient.http().request(m.clone(), &url).bearer_auth(&g.token.access_token);
            if let Some(c) = &cialo {
                z = z.json(c);
            }
            let r = z.send().await.with_context(|| format!("{m} {url}"));
            proba += 1;
            match r {
                Ok(r) if r.status() == reqwest::StatusCode::UNAUTHORIZED && proba == 1 => {
                    let stary = g.token.access_token.clone();
                    self.swiezy_token(g, Some(&stary)).await?;
                }
                Ok(r) if r.status().is_server_error() && proba < 4 => tokio::time::sleep(std::time::Duration::from_secs(proba)).await,
                Err(_) if proba < 4 => tokio::time::sleep(std::time::Duration::from_secs(proba)).await,
                r => break r?,
            }
        };
        let s = r.status();
        if !s.is_success() {
            if s.is_server_error() {
                bail!("{m} {sciezka}: HTTP {s} (kod {KOD_NIEDOSTEPNE})");
            }
            bail!("{m} {sciezka}: HTTP {s}");
        }
        let t = r.text().await?;
        Ok(if t.trim().is_empty() { Value::Null } else { serde_json::from_str(&t).unwrap_or(Value::Null) })
    }
}

fn chrono_teraz() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

#[cfg(test)]
mod testy {
    #[tokio::test]
    async fn ten_sam_uzytkownik_na_prawdziwym_gniezdzie() {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let adres = l.local_addr().unwrap();
        let _klient = tokio::net::TcpStream::connect(adres).await.unwrap();
        let (s, _) = l.accept().await.unwrap();
        assert!(super::ten_sam_uzytkownik(&s));
    }

    #[test]
    fn wlasciciel_gniazda_z_tablicy() {
        use std::net::{Ipv4Addr, SocketAddrV4};
        let lo = |p| SocketAddrV4::new(Ipv4Addr::LOCALHOST, p);
        let (klient, usluga) = (lo(40000), lo(9977));
        let w = |a| super::adres_tablicy(a);
        let t = format!(
            "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n   0: {}:{} 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 1\n   1: {} {} 01 00000000:00000000 00:00000000 00000000  1001        0 2\n   2: {} {} 01 00000000:00000000 00:00000000 00000000  1000        0 3\n",
            &w(usluga)[..8], &w(usluga)[9..], w(klient), w(usluga), w(usluga), w(klient)
        );
        assert_eq!(super::wlasciciel_gniazda(&t, klient, usluga), Some(1001));
        assert_eq!(super::wlasciciel_gniazda(&t, usluga, klient), Some(1000));
        assert_eq!(super::wlasciciel_gniazda(&t, lo(1), usluga), None);
    }

    use super::*;

    #[test]
    fn naglowek_z_nagrania() {
        // odpowiedź GOG Galaxy: sort 1, typ 24, rozmiar 4943, rseq 6
        let h = Naglowek { sort: 1, typ: 24, rozmiar: 4943, rseq: Some(6), ..Default::default() };
        let b = h.koduj();
        assert_eq!(Naglowek::dekoduj(&b).unwrap(), h);
        let r = ramka(&Naglowek { sort: 1, typ: 2, ..Default::default() }, b"ab");
        assert_eq!(&r[..2], &(r.len() as u16 - 4).to_be_bytes());
    }

    #[test]
    fn id_uzytkownika() {
        // nagranie: user_id w SDK = id konta z bajtem typu 0x02 na górze (fixed64 LE)
        assert_eq!(id_uzytkownika_sdk(0x0011_2233_4455_6677).to_le_bytes(), [0x77, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11, 0x02]);
    }
}
