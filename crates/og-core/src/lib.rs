//! Rdzeń OpenGalaxy – natywna implementacja usług klienta GOG Galaxy.
//!
//! Zachowanie odtworzone z analizy GOG Galaxy 2.1.13.83 (zob. `analysis/api/SPECYFIKACJA_RDZENIA.md`).
//! OpenGalaxy nie wysyła telemetrii.

pub mod biblioteka;
pub mod chmura;
pub mod czat;
pub mod gameplay;
pub mod http;
pub mod instalacja;
pub mod kopia;
pub mod vcdiff;
pub mod wyniki;
pub mod konto;
pub mod peer;
pub mod pusher;
pub mod samoaktualizacja;
pub mod sdk;
pub mod sklep;
pub mod spolecznosc;
pub mod sciezki;
pub mod stale;
pub mod uruchamianie;

pub use http::Klient;
pub use konto::Tokeny;

/// Mały serwer HTTP do testów: `obsluga(metoda, ścieżka, nagłówki, treść)` → surowa odpowiedź; połączenie zamykane po każdej.
#[cfg(test)]
pub(crate) mod serwer_testowy {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    pub async fn uruchom(obsluga: impl Fn(&str, &str, &str, &[u8]) -> Vec<u8> + Send + Sync + 'static) -> String {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let adres = format!("http://{}", l.local_addr().unwrap());
        let obsluga = std::sync::Arc::new(obsluga);
        tokio::spawn(async move {
            loop {
                let (mut s, _) = l.accept().await.unwrap();
                let obsluga = obsluga.clone();
                tokio::spawn(async move {
                    let mut b = Vec::new();
                    let mut k = [0u8; 4096];
                    let koniec = loop {
                        let n = s.read(&mut k).await.unwrap_or(0);
                        if n == 0 {
                            return;
                        }
                        b.extend_from_slice(&k[..n]);
                        if let Some(i) = b.windows(4).position(|w| w == b"\r\n\r\n") {
                            break i + 4;
                        }
                    };
                    let glowa = String::from_utf8_lossy(&b[..koniec]).to_lowercase();
                    let dl: usize = glowa.lines().find_map(|l| l.strip_prefix("content-length: ")).and_then(|x| x.trim().parse().ok()).unwrap_or(0);
                    while b.len() < koniec + dl {
                        let n = s.read(&mut k).await.unwrap_or(0);
                        b.extend_from_slice(&k[..n]);
                    }
                    let pierwszy = String::from_utf8_lossy(&b[..koniec]).to_string();
                    let mut w = pierwszy.split_whitespace();
                    let (m, p) = (w.next().unwrap_or(""), w.next().unwrap_or(""));
                    let _ = s.write_all(&obsluga(m, p, &glowa, &b[koniec..])).await;
                    let _ = s.shutdown().await;
                });
            }
        });
        adres
    }

    pub fn odpowiedz(status: &str, naglowki: &str, tresc: &[u8]) -> Vec<u8> {
        let mut o = format!("HTTP/1.1 {status}\r\n{naglowki}Content-Length: {}\r\nConnection: close\r\n\r\n", tresc.len()).into_bytes();
        o.extend_from_slice(tresc);
        o
    }

    pub fn klient() -> crate::Klient {
        crate::Klient::z_tokenami(crate::Tokeny {
            access_token: "a".into(),
            refresh_token: "r".into(),
            user_id: "1".into(),
            wygasa: u64::MAX,
            session_id: None,
        })
        .unwrap()
    }
}
