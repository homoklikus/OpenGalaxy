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
