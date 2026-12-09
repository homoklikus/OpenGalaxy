//! `og` – narzędzie wiersza poleceń OpenGalaxy.

use std::io::{self, BufRead, Write};

use anyhow::Result;
use clap::{Parser, Subcommand};
use og_core::{Klient, Tokeny, biblioteka, konto, stale};
use serde_json::Value;

#[derive(Parser)]
#[command(name = "og", version, about = "OpenGalaxy – natywny klient GOG (wiersz poleceń)")]
struct Cli {
    #[command(subcommand)]
    polecenie: Polecenie,
}

#[derive(Subcommand)]
enum Polecenie {
    /// Zaloguj się na konto GOG (przez przeglądarkę).
    Login {
        /// Adres przekierowania z `code=` albo sam kod (pomija pytanie).
        #[arg(long)]
        kod: Option<String>,
    },
    /// Stan zalogowania.
    Status,
    /// Wymuś odświeżenie tokenu.
    Odswiez,
    /// Wyloguj (usuwa lokalne tokeny).
    Wyloguj,
    /// Profil użytkownika (users.gog.com).
    Ja,
    /// Biblioteka gier (galaxy-library + gamesdb).
    Biblioteka {
        /// Pokaż wszystkie wydania (również DLC i ukryte).
        #[arg(long)]
        wszystko: bool,
        /// Wypisz JSON.
        #[arg(long)]
        json: bool,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.polecenie {
        Polecenie::Login { kod } => login(kod).await,
        Polecenie::Status => status(),
        Polecenie::Odswiez => {
            let k = Klient::z_dysku()?;
            let t = k.tokeny().await?;
            let n = konto::odswiez(k.http(), &t).await?;
            n.zapisz()?;
            println!("Token odświeżony, ważny {} min.", n.sekundy_do_wygasniecia() / 60);
            Ok(())
        }
        Polecenie::Wyloguj => {
            Tokeny::usun()?;
            println!("Usunięto lokalne tokeny.");
            Ok(())
        }
        Polecenie::Ja => ja().await,
        Polecenie::Biblioteka { wszystko, json } => lista(wszystko, json).await,
    }
}

async fn login(kod: Option<String>) -> Result<()> {
    let kod = match kod {
        Some(k) => k,
        None => {
            println!("1. Otwórz w przeglądarce i zaloguj się:\n\n   {}\n", konto::url_logowania());
            println!("2. Po zalogowaniu przeglądarka przejdzie na adres embed.gog.com/on_login_success?…&code=…");
            print!("3. Wklej tutaj cały ten adres (albo sam kod): ");
            io::stdout().flush()?;
            let mut l = String::new();
            io::stdin().lock().read_line(&mut l)?;
            l
        }
    };
    let kod = konto::kod_z_wejscia(&kod)?;
    let t = konto::wymien_kod(&Klient::nowy_http()?, &kod).await?;
    t.zapisz()?;
    println!("Zalogowano (użytkownik {}). Token ważny {} min.", t.user_id, t.sekundy_do_wygasniecia() / 60);
    Ok(())
}

fn status() -> Result<()> {
    match Tokeny::wczytaj()? {
        None => println!("Nie zalogowano."),
        Some(t) => println!(
            "Zalogowano: użytkownik {}; access_token {} ({} s); plik {}",
            t.user_id,
            if t.wazny() { "ważny" } else { "wygasły – zostanie odświeżony" },
            t.sekundy_do_wygasniecia(),
            og_core::sciezki::plik_konta()?.display()
        ),
    }
    Ok(())
}

async fn ja() -> Result<()> {
    let k = Klient::z_dysku()?;
    let uid = k.tokeny().await?.user_id;
    let v: Value = k.get_json(&format!("{}/users/{uid}", stale::USERS)).await?;
    println!(
        "{} (id {}), konto od {}, 2FA: {}",
        v["username"].as_str().unwrap_or("?"),
        v["id"].as_str().unwrap_or("?"),
        v["created_date"].as_str().unwrap_or("?"),
        v["settings"]["use_two_factor_authentication"]
    );
    Ok(())
}

async fn lista(wszystko: bool, json: bool) -> Result<()> {
    let k = Klient::z_dysku()?;
    let (gry, total) = biblioteka::biblioteka(&k).await?;
    let posiadane = biblioteka::posiadane_gry(&gry);
    if json {
        let wybor: Vec<_> = if wszystko { gry.iter().collect() } else { posiadane.clone() };
        println!("{}", serde_json::to_string_pretty(&wybor)?);
        return Ok(());
    }
    let wybor: Vec<_> = if wszystko { gry.iter().collect() } else { posiadane.clone() };
    for g in &wybor {
        let o = g.opis.as_ref();
        let czas = match &g.czas {
            Some(c) if c.minuty > 0 => format!("{}h{:02}", c.minuty / 60, c.minuty % 60),
            _ => "-".into(),
        };
        println!(
            "{:<24} {:<6} {:>8}  {}{}",
            g.klucz,
            o.map(|o| o.typ.as_str()).unwrap_or("?"),
            czas,
            o.map(|o| o.tytul.as_str()).unwrap_or("<brak opisu>"),
            if g.wydanie.hidden { "  [ukryta]" } else { "" }
        );
    }
    let bledy = gry.iter().filter(|g| g.blad_opisu.is_some()).count();
    eprintln!(
        "\nWydań: {} (serwer: {}), wg typu: {:?}, bez opisu: {bledy}\nPosiadane gry (licznik jak w GOG Galaxy): {}, w tym ukrytych: {}",
        gry.len(),
        total.map(|t| t.to_string()).unwrap_or("?".into()),
        biblioteka::wg_typu(&gry),
        posiadane.len(),
        posiadane.len() - biblioteka::widoczne_gry(&gry).len()
    );
    let z_czasem = posiadane.iter().filter(|g| g.czas.as_ref().is_some_and(|c| c.minuty > 0)).count();
    let suma: u64 = gry.iter().filter_map(|g| g.czas.as_ref()).map(|c| c.minuty).sum();
    eprintln!("Czas gry: {z_czasem} gier z czasem > 0, łącznie {} h (wszystkie wydania)", suma / 60);
    for g in gry.iter().filter(|g| g.blad_opisu.is_some()).take(5) {
        eprintln!("  brak opisu {}: {}", g.klucz, g.blad_opisu.as_deref().unwrap_or(""));
    }
    Ok(())
}
