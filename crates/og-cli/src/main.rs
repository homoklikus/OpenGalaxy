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
    /// Na jakie systemy gra jest dostępna (content-system i instalatory).
    Systemy {
        /// Id produktu, klucz (gog_…) albo fragment tytułu.
        gra: String,
        /// Pokaż wszystkie buildy (id do `og zainstaluj --build`).
        #[arg(long)]
        buildy: bool,
    },
    /// Zainstaluj grę.
    Zainstaluj {
        /// Id produktu, klucz (gog_…) albo fragment tytułu.
        gra: String,
        /// windows | linux | osx (domyślnie linux, jeśli dostępny, inaczej windows).
        #[arg(long)]
        system: Option<String>,
        /// Język (np. en-US, pl-PL).
        #[arg(long, default_value = "en-US")]
        jezyk: String,
        /// Katalog bazowy (domyślnie ~/Games/OpenGalaxy).
        #[arg(long)]
        katalog: Option<std::path::PathBuf>,
        /// Konkretny build (id z `og systemy --buildy`), np. starsza wersja; tylko windows/osx.
        #[arg(long)]
        build: Option<String>,
    },
    /// Pobierz oficjalny instalator offline (bez instalowania), ze sprawdzeniem MD5.
    Instalator {
        /// Id produktu, klucz (gog_…) albo fragment tytułu.
        gra: String,
        /// windows | linux | osx (domyślnie windows).
        #[arg(long, default_value = "windows")]
        system: String,
        /// Język (np. en-US, pl-PL).
        #[arg(long, default_value = "en-US")]
        jezyk: String,
        /// Katalog bazowy (domyślnie ~/Games/OpenGalaxy/Installers); pliki trafiają do podkatalogu z tytułem gry.
        #[arg(long)]
        katalog: Option<std::path::PathBuf>,
    },
    /// Kopia zapasowa instalatorów offline gier z biblioteki (bez argumentów: stan kopii wszystkich gier).
    Kopia {
        /// Gra do pobrania (id, klucz albo fragment tytułu).
        gra: Option<String>,
        /// Pobierz albo uzupełnij kopię wszystkich gier.
        #[arg(long)]
        wszystkie: bool,
        /// Sprawdź pliki kopii (rozmiar i MD5) zamiast pobierać.
        #[arg(long)]
        weryfikuj: bool,
        /// Katalog kopii (domyślnie z ustawień, inaczej katalog instalatorów offline).
        #[arg(long)]
        katalog: Option<std::path::PathBuf>,
        /// Systemy, np. windows,linux,osx (domyślnie z ustawień).
        #[arg(long, value_delimiter = ',')]
        systemy: Option<Vec<String>>,
        /// Preferowany język instalatorów (kod GOG, np. pl).
        #[arg(long)]
        jezyk: Option<String>,
        /// Bez posiadanych DLC.
        #[arg(long)]
        bez_dlc: bool,
        /// Bez dodatków (podręczniki, muzyka, grafiki).
        #[arg(long)]
        bez_dodatkow: bool,
    },
    /// Sprawdź, które zainstalowane gry mają nowszą wersję.
    Aktualizacje {
        /// Automatyczne aktualizacje w interfejsie graficznym: tak | nie.
        #[arg(long)]
        auto: Option<String>,
    },
    /// Zaktualizuj grę (pobiera tylko zmienione pliki).
    Aktualizuj {
        /// Gra; bez niej – wszystkie z dostępną aktualizacją.
        gra: Option<String>,
        #[arg(long)]
        system: Option<String>,
    },
    /// Sprawdź pliki gry (MD5) i pobierz ponownie uszkodzone lub brakujące.
    Sprawdz {
        gra: String,
        #[arg(long)]
        system: Option<String>,
    },
    /// Odinstaluj grę (pliki z instalacji; zapisy i pliki gry zostają, chyba że --wszystko).
    Odinstaluj {
        gra: String,
        #[arg(long)]
        system: Option<String>,
        /// Usuń cały katalog gry, także zapisy i konfigurację.
        #[arg(long)]
        wszystko: bool,
    },
    /// Zainstalowane gry.
    Zainstalowane,
    /// Wykryte runnery Wine/Proton (systemowe, Lutris, Steam).
    Runnery,
    /// Uruchom zainstalowaną grę.
    Graj {
        /// Id produktu, klucz (gog_…) albo fragment tytułu zainstalowanej gry.
        gra: String,
        /// Która wersja, gdy zainstalowano kilka: linux | windows.
        #[arg(long)]
        system: Option<String>,
        /// Runner dla wersji Windows (nazwa z `og runnery`, wystarczy fragment).
        #[arg(long)]
        runner: Option<String>,
        /// Inne zadanie z goggame-*.info (np. „Graphic Mode Setup”).
        #[arg(long)]
        zadanie: Option<String>,
        /// Uruchom przez gamemoderun.
        #[arg(long)]
        gamemode: bool,
        /// Nakładka MangoHud.
        #[arg(long)]
        mangohud: bool,
        /// Zapamiętaj podane opcje jako ustawienia tej gry.
        #[arg(long)]
        zapamietaj: bool,
        /// Gry DOS w wersji linux: systemowy | wbudowany.
        #[arg(long)]
        dosbox: Option<String>,
        /// Tylko pokaż, co zostałoby uruchomione.
        #[arg(long)]
        sucho: bool,
    },
    /// Zapisy w chmurze GOG: synchronizacja zainstalowanej gry (wersja Windows).
    Chmura {
        /// Id produktu, klucz albo fragment tytułu zainstalowanej gry.
        gra: String,
        /// Tylko pobierz z chmury.
        #[arg(long, conflicts_with = "wyslij")]
        pobierz: bool,
        /// Tylko wyślij do chmury.
        #[arg(long)]
        wyslij: bool,
        /// Pokaż plan bez zmian.
        #[arg(long)]
        sucho: bool,
    },
    /// Osiągnięcia gry (zdobyte i do zdobycia).
    Osiagniecia {
        /// Id produktu, klucz albo fragment tytułu.
        gra: String,
    },
    /// Tabele wyników gry (leaderboards); z --tablica najlepsze wpisy i Twoje miejsce.
    Wyniki {
        /// Id produktu, klucz albo fragment tytułu.
        gra: String,
        /// Klucz albo fragment nazwy tablicy.
        #[arg(long)]
        tablica: Option<String>,
        /// Ile najlepszych wpisów pokazać.
        #[arg(long, default_value_t = 10)]
        ile: u32,
        /// Surowa odpowiedź API (JSON).
        #[arg(long)]
        surowe: bool,
    },
    /// Znajomi ze statusem (online, w grze).
    Znajomi,
    /// Sklep GOG: gry na czasie albo wyniki wyszukiwania z cenami.
    Sklep {
        /// Szukana fraza.
        fraza: Option<String>,
        /// Tylko promocje.
        #[arg(long)]
        promocje: bool,
    },
    /// Czat: bez argumentów lista rozmów; z nazwą znajomego ostatnie wiadomości.
    Czat {
        /// Nazwa (lub jej fragment) znajomego.
        znajomy: Option<String>,
        /// Wyślij tę wiadomość.
        #[arg(long)]
        wyslij: Option<String>,
    },
    /// Powiadomienia konta i zaproszenia do znajomych.
    Powiadomienia,
    /// Słuchaj powiadomień na żywo (notifications-pusher) – Ctrl+C kończy.
    Nasluchuj {
        /// Pokaż surowy JSON zdarzeń.
        #[arg(long)]
        surowe: bool,
    },
    /// Wersja OpenGalaxy; z --aktualizuj pobiera najnowsze wydanie z GitHuba.
    Wersja {
        #[arg(long)]
        aktualizuj: bool,
    },
    /// Strona gry: opis, tagi, DLC, zrzuty, dziennik zmian.
    Gra {
        gra: String,
        /// Pokaż cały dziennik zmian.
        #[arg(long)]
        dziennik: bool,
    },
    /// Limit prędkości pobierania w MB/s (0 = bez limitu); bez argumentu pokazuje obecny.
    Limit {
        mb: Option<u64>,
        /// Limit tylko w tych godzinach, np. 8-22 albo 22-6; „zawsze” = przez całą dobę.
        #[arg(long)]
        godziny: Option<String>,
    },
    /// Ustawienia prywatności: obecność („gra w…” u znajomych) i zgłaszanie czasu gry.
    Prywatnosc {
        /// Pokazywać znajomym, w co grasz: tak | nie.
        #[arg(long)]
        obecnosc: Option<String>,
        /// Zgłaszać czas gry do GOG: tak | nie.
        #[arg(long)]
        czas_gry: Option<String>,
        /// Synchronizować zapisy w chmurze przy grze: tak | nie.
        #[arg(long)]
        chmura: Option<String>,
    },
    /// Diagnostyka: GET z autoryzacją, wypisuje JSON.
    Api { url: String },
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
    // `og … | head`: zamknięty potok to normalny koniec, nie awaria z komunikatem „panicked”
    let domyslny = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        if p.payload().downcast_ref::<String>().is_some_and(|s| s.contains("Broken pipe")) {
            std::process::exit(0);
        }
        domyslny(p);
    }));
    let cli = Cli::parse();
    og_core::instalacja::stosuj_limit_z_ustawien();
    match cli.polecenie {
        Polecenie::Limit { mb, godziny } => {
            let mut u = og_core::sciezki::UstawieniaOgolne::wczytaj();
            if let Some(mb) = mb {
                u.limit_pobierania_mb = mb;
            }
            if let Some(g) = godziny {
                if g == "zawsze" {
                    (u.limit_od, u.limit_do) = (None, None);
                } else {
                    let (a, b) = g.split_once('-').ok_or_else(|| anyhow::anyhow!("podaj godziny jako OD-DO, np. 8-22"))?;
                    let (a, b): (u8, u8) = (a.trim().parse()?, b.trim().parse()?);
                    if a > 23 || b > 23 {
                        anyhow::bail!("godziny 0–23");
                    }
                    (u.limit_od, u.limit_do) = (Some(a), Some(b));
                }
            }
            u.zapisz()?;
            match u.limit_pobierania_mb {
                0 => println!("Limit prędkości pobierania: brak."),
                n => match (u.limit_od, u.limit_do) {
                    (Some(a), Some(b)) if a != b => println!("Limit prędkości pobierania: {n} MB/s w godzinach {a:02}:00–{b:02}:00 (teraz: {}).", match u.limit_teraz() { 0 => "bez limitu".to_string(), x => format!("{x} MB/s") }),
                    _ => println!("Limit prędkości pobierania: {n} MB/s (całą dobę)."),
                },
            }
            Ok(())
        }
        Polecenie::Login { kod } => login(kod).await,
        Polecenie::Status => status(),
        Polecenie::Odswiez => {
            let n = Klient::z_dysku()?.wymus_odswiezenie().await?;
            println!("Token odświeżony, ważny {} min.", n.sekundy_do_wygasniecia() / 60);
            Ok(())
        }
        Polecenie::Wyloguj => {
            Tokeny::usun()?;
            println!("Usunięto lokalne tokeny.");
            Ok(())
        }
        Polecenie::Ja => ja().await,
        Polecenie::Systemy { gra, buildy } => systemy(&gra, buildy).await,
        Polecenie::Zainstaluj { gra, system, jezyk, katalog, build } => zainstaluj(&gra, system, &jezyk, katalog, build).await,
        Polecenie::Instalator { gra, system, jezyk, katalog } => instalator(&gra, &system, &jezyk, katalog).await,
        Polecenie::Zainstalowane => zainstalowane(),
        Polecenie::Kopia { gra, wszystkie, weryfikuj, katalog, systemy, jezyk, bez_dlc, bez_dodatkow } => {
            let mut ust = og_core::kopia::UstawieniaKopii::z_ustawien()?;
            if let Some(k) = katalog {
                ust.katalog = k;
            }
            if let Some(s) = systemy {
                ust.systemy = s;
            }
            if let Some(j) = jezyk {
                ust.jezyk = j;
            }
            ust.dlc &= !bez_dlc;
            ust.dodatki &= !bez_dodatkow;
            kopia(gra, wszystkie, weryfikuj, ust).await
        }
        Polecenie::Aktualizacje { auto: Some(a) } => {
            let mut u = og_core::sciezki::UstawieniaOgolne::wczytaj();
            u.auto_aktualizacje = tak_nie(&a)?;
            u.zapisz()?;
            println!("Automatyczne aktualizacje gier: {}.", if u.auto_aktualizacje { "włączone" } else { "wyłączone" });
            Ok(())
        }
        Polecenie::Aktualizacje { auto: None } => aktualizacje().await,
        Polecenie::Aktualizuj { gra, system } => aktualizuj(gra, system.as_deref()).await,
        Polecenie::Sprawdz { gra, system } => {
            let g = og_core::uruchamianie::znajdz(&gra, system.as_deref())?;
            wykonaj_na_grze(&Klient::z_dysku()?, &g, og_core::instalacja::Tryb::Naprawa).await
        }
        Polecenie::Odinstaluj { gra, system, wszystko } => {
            let g = og_core::uruchamianie::znajdz_jednoznacznie(&gra, system.as_deref())?;
            let (n, zostalo) = og_core::instalacja::odinstaluj(&g, wszystko)?;
            if wszystko {
                println!("Usunięto {} ({}) w całości: {}", g.znacznik.tytul, g.znacznik.system, g.katalog.display());
            } else {
                println!("Odinstalowano {} ({}): usunięto {n} plików.", g.znacznik.tytul, g.znacznik.system);
                if !zostalo.is_empty() {
                    println!("Zostały pliki utworzone przez grę ({}), np. zapisy – w {}:", zostalo.len(), g.katalog.display());
                    for p in zostalo.iter().take(10) {
                        println!("  {}", p.strip_prefix(&g.katalog).unwrap_or(p).display());
                    }
                    println!("Usuń je ręcznie albo: og odinstaluj … --wszystko (przed odinstalowaniem).");
                }
            }
            Ok(())
        }
        Polecenie::Runnery => runnery(),
        Polecenie::Graj { gra, system, runner, zadanie, gamemode, mangohud, dosbox, zapamietaj, sucho } => {
            graj(&gra, system.as_deref(), runner, dosbox, zadanie.as_deref(), gamemode, mangohud, zapamietaj, sucho).await
        }
        Polecenie::Prywatnosc { obecnosc, czas_gry, chmura } => prywatnosc(obecnosc, czas_gry, chmura),
        Polecenie::Osiagniecia { gra } => osiagniecia(&gra).await,
        Polecenie::Wyniki { gra, tablica, ile, surowe } => wyniki(&gra, tablica, ile, surowe).await,
        Polecenie::Znajomi => znajomi().await,
        Polecenie::Czat { znajomy, wyslij } => czat(znajomy, wyslij).await,
        Polecenie::Sklep { fraza, promocje } => {
            use og_core::sklep;
            let k = Klient::z_dysku()?;
            let (kraj, waluta) = sklep::kraj_i_waluta(&k).await.unwrap_or_else(|_| ("US".into(), "USD".into()));
            let z = sklep::ZapytanieKatalogu {
                fraza: fraza.unwrap_or_default(),
                kolejnosc: if promocje { sklep::Kolejnosc::Promocje } else { sklep::Kolejnosc::NaCzasie },
                gatunek: String::new(),
                strona: 1,
                kraj,
                waluta,
                jezyk: "pl-PL".into(),
            };
            let w = sklep::katalog(&k, &z).await?;
            let posiadane = sklep::posiadane(&k).await.unwrap_or_default();
            println!("{} gier w katalogu, strona 1/{}", w.wszystkich, w.stron);
            for p in w.produkty.iter().take(20) {
                println!(
                    "{:<12} {:<50} {:>12} {:>5}{}",
                    p.id,
                    p.tytul.chars().take(50).collect::<String>(),
                    p.cena,
                    p.znizka,
                    if posiadane.contains(&p.id) { "  (w bibliotece)" } else { "" }
                );
            }
            Ok(())
        }
        Polecenie::Gra { gra, dziennik } => {
            let k = Klient::z_dysku()?;
            let (id, _) = id_gry(&k, &gra).await?;
            let s = og_core::sklep::szczegoly(&k, &id, "pl-PL").await?;
            println!("{} ({id})", s.tytul);
            println!("Premiera: {} • {} • wydawca: {}", s.data_wydania.unwrap_or_default(), s.producenci.join(", "), s.wydawca.unwrap_or_default());
            println!("Tagi: {}", s.tagi.join(", "));
            println!("\n{}\n", s.opis.chars().take(600).collect::<String>());
            println!("Zrzuty ekranu: {}", s.zrzuty.len());
            println!("DLC: {}", s.dlc.len());
            for d in &s.dlc {
                println!("  {} {}", if d.posiadane { "✔" } else { "·" }, d.tytul);
            }
            let dz: String = if dziennik { s.dziennik.clone() } else { s.dziennik.lines().take(12).collect::<Vec<_>>().join("\n") };
            println!("\nDziennik zmian:\n{dz}");
            Ok(())
        }
        Polecenie::Wersja { aktualizuj } => {
            use og_core::samoaktualizacja as s;
            let http = Klient::nowy_http()?;
            println!("OpenGalaxy {}", s::wersja_biezaca());
            match s::sprawdz(&http).await? {
                None => println!("To najnowsza wersja ({}).", s::REPOZYTORIUM),
                Some(w) if aktualizuj => {
                    let p = s::zainstaluj(&http, &w, None).await?;
                    println!("Zainstalowano {}: {}", w.wersja, p.iter().map(|x| x.display().to_string()).collect::<Vec<_>>().join(", "));
                }
                Some(w) => println!("Dostępna wersja {} – og wersja --aktualizuj ({})", w.wersja, w.strona),
            }
            Ok(())
        }
        Polecenie::Powiadomienia => powiadomienia().await,
        Polecenie::Nasluchuj { surowe } => nasluchuj(surowe).await,
        Polecenie::Chmura { gra, pobierz, wyslij, sucho } => {
            use og_core::chmura::Tryb;
            let tryb = if pobierz { Tryb::TylkoPobierz } else if wyslij { Tryb::TylkoWyslij } else { Tryb::Obie };
            let g = og_core::uruchamianie::znajdz(&gra, Some("windows"))?;
            synchronizuj_chmure(&Klient::z_dysku()?, &g, tryb, sucho, true).await
        }
        Polecenie::Api { url } => {
            let v: Value = Klient::z_dysku()?.get_json(&url).await?;
            println!("{}", serde_json::to_string_pretty(&v)?);
            Ok(())
        }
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

/// Id produktu z argumentu: liczba, klucz `gog_…` albo fragment tytułu z biblioteki.
async fn id_gry(k: &Klient, gra: &str) -> Result<(String, String)> {
    let g = gra.trim();
    if let Some(id) = g.strip_prefix("gog_").or(Some(g)).filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())) {
        return Ok((id.to_string(), id.to_string()));
    }
    let (gry, _) = biblioteka::biblioteka(k).await?;
    let mut traf: Vec<_> = biblioteka::posiadane_gry(&gry)
        .into_iter()
        .filter(|x| x.wydanie.platform_id == "gog")
        .filter(|x| x.opis.as_ref().is_some_and(|o| o.tytul.to_lowercase().contains(&g.to_lowercase())))
        .collect();
    traf.sort_by_key(|x| x.opis.as_ref().map(|o| o.tytul.len()).unwrap_or(usize::MAX));
    match traf.as_slice() {
        [] => anyhow::bail!("nie znaleziono gry GOG pasującej do „{g}” w bibliotece"),
        [x, ..] => {
            if traf.len() > 1 {
                eprintln!(
                    "Pasuje {} gier, wybieram najkrótszy tytuł (inne: {}).",
                    traf.len(),
                    traf[1..].iter().filter_map(|t| t.opis.as_ref().map(|o| o.tytul.as_str())).collect::<Vec<_>>().join(", ")
                );
            }
            Ok((x.wydanie.external_id.clone(), x.opis.as_ref().map(|o| o.tytul.clone()).unwrap_or_default()))
        }
    }
}

fn mb(b: u64) -> String {
    format!("{:.1} MB", b as f64 / 1_048_576.0)
}

async fn systemy(gra: &str, wszystkie_buildy: bool) -> Result<()> {
    use og_core::instalacja;
    let k = Klient::z_dysku()?;
    let (id, _) = id_gry(&k, gra).await?;
    let d = instalacja::dostepnosc(&k, &id).await?;
    println!("{} (id {id})", d.tytul);
    for s in ["windows", "osx", "linux"] {
        let b = &d.buildy[s];
        let g2 = b.iter().filter(|x| x.generacja == 2).count();
        match b.first() {
            Some(n) => println!("  content-system {s:<8} buildów {} (gen. 2: {g2}), najnowszy {} gen. {} z {}", b.len(), n.wersja, n.generacja, n.data.get(..10).unwrap_or("")),
            None => println!("  content-system {s:<8} brak"),
        }
    }
    if wszystkie_buildy {
        for s in ["windows", "osx"] {
            for b in &d.buildy[s] {
                println!("    {s:<8} build {:<20} {:<24} gen. {} {}{}", b.build_id, b.wersja, b.generacja, b.data.get(..10).unwrap_or(""), if b.publiczny { "" } else { " (niepubliczny)" });
            }
        }
    }
    for i in &d.instalatory {
        println!("  instalator {:<8} {:<3} {:<22} {}", i.system, i.jezyk, i.wersja, mb(i.rozmiar));
    }
    println!(
        "Do zainstalowania przez OpenGalaxy: {:?}; domyślnie: {:?}",
        d.systemy().iter().map(|s| s.cs()).collect::<Vec<_>>(),
        d.domyslny().map(|s| s.cs())
    );
    Ok(())
}

async fn instalator(gra: &str, system: &str, jezyk: &str, katalog: Option<std::path::PathBuf>) -> Result<()> {
    use og_core::instalacja::{self, Postep};
    let k = Klient::z_dysku()?;
    let (id, _) = id_gry(&k, gra).await?;
    let postep = Postep::default();
    let calosc = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let (p2, c2) = (postep.clone(), calosc.clone());
    let raport = tokio::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            let c = c2.load(std::sync::atomic::Ordering::Relaxed);
            if c > 0 {
                eprint!("\r  pobrano {} / {} ({:.0}%)   ", mb(p2.bajty()), mb(c), p2.bajty() as f64 * 100.0 / c as f64);
            }
        }
    });
    let wynik = instalacja::pobierz_instalator(&k, &id, system, jezyk, katalog.as_deref(), postep, |tytul, r, kat| {
        calosc.store(r, std::sync::atomic::Ordering::Relaxed);
        println!("Pobieram instalator offline {tytul} ({system}, {}) do {}", mb(r), kat.display());
    })
    .await;
    raport.abort();
    eprintln!();
    for p in wynik? {
        match &p.md5 {
            Some(m) => println!("  ✔ {}  (MD5 {m} zgodne z GOG)", p.sciezka.display()),
            None => println!("  · {}  (GOG nie podaje sumy MD5)", p.sciezka.display()),
        }
    }
    Ok(())
}

async fn zainstaluj(gra: &str, system: Option<String>, jezyk: &str, katalog: Option<std::path::PathBuf>, build: Option<String>) -> Result<()> {
    use og_core::instalacja::{self, Postep, System};
    let k = Klient::z_dysku()?;
    let (id, _) = id_gry(&k, gra).await?;
    let d = instalacja::dostepnosc(&k, &id).await?;
    let s = match system {
        Some(s) => System::z_tekstu(&s)?,
        None => d.domyslny().ok_or_else(|| anyhow::anyhow!("gra nie ma wersji, którą OpenGalaxy umie zainstalować"))?,
    };
    if !d.systemy().contains(&s) {
        anyhow::bail!(
            "{} nie ma wersji {} do zainstalowania; dostępne: {:?}",
            d.tytul,
            s.cs(),
            d.systemy().iter().map(|x| x.cs()).collect::<Vec<_>>()
        );
    }
    let baza = match katalog {
        Some(k) => k,
        None => instalacja::katalog_domyslny()?,
    };
    let postep = Postep::default();
    let calosc = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let (p2, c2) = (postep.clone(), calosc.clone());
    let raport = tokio::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            let c = c2.load(std::sync::atomic::Ordering::Relaxed);
            if c > 0 {
                eprint!("\r  pobrano {} / {} ({:.0}%)   ", mb(p2.bajty()), mb(c), p2.bajty() as f64 * 100.0 / c as f64);
            }
        }
    });
    let plan = |p: &instalacja::Plan| {
        calosc.store(p.do_pobrania, std::sync::atomic::Ordering::Relaxed);
        println!(
            "Instaluję {} {} ({}): {} plików, do pobrania {}, po instalacji {}\n  do {}",
            p.tytul,
            p.wersja,
            s.cs(),
            p.plikow,
            mb(p.do_pobrania),
            mb(p.rozmiar),
            p.katalog.display()
        );
        if !p.pominiete_zaleznosci.is_empty() {
            println!("  pomijam zależności: {}", p.pominiete_zaleznosci.join(", "));
        }
    };
    let t0 = std::time::Instant::now();
    let z = match s {
        System::Linux => instalacja::instaluj_linux(&k, &id, jezyk, &baza, postep.clone(), plan).await,
        _ => match &build {
            Some(b) => instalacja::instaluj_v2_build(&k, &id, s, jezyk, &baza, b, postep.clone(), plan).await,
            None => instalacja::instaluj_v2(&k, &id, s, jezyk, &baza, postep.clone(), plan).await,
        },
    };
    raport.abort();
    let z = z?;
    eprintln!();
    println!(
        "Gotowe w {:.0} s: {} plików, {} ({}, {}, język {}).",
        t0.elapsed().as_secs_f64(),
        z.pliki,
        mb(z.bajty),
        z.system,
        z.metoda,
        z.jezyk
    );
    Ok(())
}

fn zainstalowane() -> Result<()> {
    use og_core::uruchamianie as u;
    let gry = u::zainstalowane();
    if gry.is_empty() {
        println!("Brak zainstalowanych gier (og zainstaluj <gra>).");
    }
    for g in &gry {
        let z = &g.znacznik;
        let ust = u::Ustawienia::wczytaj(&z.product_id);
        println!(
            "{:<12} {:<8} {:>9}  {}{}\n             {}",
            z.product_id,
            z.system,
            mb(z.bajty),
            z.tytul,
            ust.runner.map(|r| format!("  [runner: {r}]")).unwrap_or_default(),
            g.katalog.display()
        );
    }
    Ok(())
}

fn runnery() -> Result<()> {
    use og_core::uruchamianie as u;
    let r = u::wykryj_runnery();
    let dom = u::runner_domyslny(&r).map(|x| x.nazwa.clone());
    for x in &r {
        println!(
            "{} {:<32} {:<7} {:<14} {}",
            if Some(&x.nazwa) == dom.as_ref() { "*" } else { " " },
            x.nazwa,
            format!("{:?}", x.rodzaj).to_lowercase(),
            x.zrodlo,
            x.plik.display()
        );
    }
    println!("\n* domyślny dla gier Windows (zmiana dla gry: og graj <gra> --runner <nazwa> --zapamietaj)");
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn graj(gra: &str, system: Option<&str>, runner: Option<String>, dosbox: Option<String>, zadanie: Option<&str>, gamemode: bool, mangohud: bool, zapamietaj: bool, sucho: bool) -> Result<()> {
    use og_core::uruchamianie as u;
    let g = u::znajdz(gra, system)?;
    let id = g.znacznik.product_id.clone();
    let mut ust = u::Ustawienia::wczytaj(&id);
    if runner.is_some() {
        ust.runner = runner;
    }
    if let Some(d) = dosbox {
        anyhow::ensure!(d == "systemowy" || d == "wbudowany", "--dosbox: systemowy albo wbudowany");
        ust.dosbox = Some(d);
    }
    ust.gamemode |= gamemode;
    ust.mangohud |= mangohud;
    let r = u::wykryj_runnery();
    if let Some(n) = &ust.runner {
        // zapisujemy pełną nazwę, nie fragment
        ust.runner = Some(u::runner_po_nazwie(&r, n)?.nazwa.clone());
    }
    if zapamietaj {
        ust.zapisz(&id)?;
        println!("Zapisano ustawienia gry {}.", g.znacznik.tytul);
    }
    let plan = u::zaplanuj(&g, &ust, &r, zadanie)?;
    println!("Uruchamiam {}: {}", g.znacznik.tytul, plan.opis);
    if sucho {
        println!("  katalog: {}", plan.katalog_roboczy.display());
        for (k, v) in &plan.srodowisko {
            println!("  {k}={v}");
        }
        println!("  {} {} {:?}", plan.nakladki.join(" "), plan.program.display(), plan.argumenty);
        return Ok(());
    }
    let og = og_core::sciezki::UstawieniaOgolne::wczytaj();
    // na czas gry (i synchronizacji zapisów) nikt nie może jej aktualizować ani odinstalować
    let _blokada = og_core::instalacja::zablokuj(&g.katalog, false)?;
    // bez zalogowania gramy lokalnie, zamiast próbować i pokazywać błędy
    let k = matches!(Tokeny::wczytaj(), Ok(Some(_))).then(Klient::z_dysku).and_then(|k| k.ok());
    let chmura = og.chmura() && g.znacznik.system == "windows";
    if chmura
        && let Some(k) = &k
            && let Err(e) = synchronizuj_chmure(k, &g, og_core::chmura::Tryb::Obie, false, false).await {
                eprintln!("Chmura przed grą: {e:#}");
            }
    if og.obecnosc
        && let Some(k) = &k
            && let Err(e) = og_core::gameplay::ustaw_obecnosc(k, Some(&id)).await {
                eprintln!("Obecność: {e:#}");
            }
    if g.znacznik.system == "windows" && og.sdk()
        && let Some(k) = &k {
            uruchom_sdk(k, &g, &ust, &r).await;
        }
    let s = tokio::task::block_in_place(|| u::uruchom(&plan, &id));
    if og.obecnosc
        && let Some(k) = &k {
            let _ = og_core::gameplay::ustaw_obecnosc(k, None).await;
        }
    // dopiero teraz: nieudany start też musi cofnąć status „gra w…”
    let s = s?;
    if s.sekundy < 5 {
        eprintln!("Uwaga: gra zakończyła się po {} s – sprawdź komunikaty powyżej.", s.sekundy);
    }
    println!(
        "Koniec gry po {} min {} s (kod wyjścia {}).",
        s.sekundy / 60,
        s.sekundy % 60,
        s.kod_wyjscia.map(|k| k.to_string()).unwrap_or("-".into())
    );
    if chmura
        && let Some(k) = &k
            && let Err(e) = synchronizuj_chmure(k, &g, og_core::chmura::Tryb::Obie, false, false).await {
                eprintln!("Chmura po grze: {e:#} – zapisy zostały na dysku, `og chmura` spróbuje ponownie.");
            }
    if og.czas_gry() {
        match &k {
            Some(k) => match og_core::gameplay::wyslij_zalegle(k).await {
                Ok((0, 0)) => {}
                Ok((w, 0)) => println!("Czas gry zgłoszony do GOG (sesji: {w})."),
                Ok((w, z)) => println!("Czas gry: wysłano {w}, nie udało się {z} – spróbuję przy następnym uruchomieniu."),
                Err(e) => eprintln!("Czas gry: {e:#}"),
            },
            None => eprintln!("Nie zalogowano – sesja zostanie zgłoszona po `og login`."),
        }
    }
    Ok(())
}

fn tak_nie(s: &str) -> Result<bool> {
    match s {
        "tak" | "on" | "1" => Ok(true),
        "nie" | "off" | "0" => Ok(false),
        _ => anyhow::bail!("podaj tak albo nie"),
    }
}

fn prywatnosc(obecnosc: Option<String>, czas_gry: Option<String>, chmura: Option<String>) -> Result<()> {
    let mut u = og_core::sciezki::UstawieniaOgolne::wczytaj();
    if let Some(o) = obecnosc {
        u.obecnosc = tak_nie(&o)?;
    }
    if let Some(c) = czas_gry {
        u.czas_gry = Some(tak_nie(&c)?);
    }
    if let Some(c) = chmura {
        u.chmura = Some(tak_nie(&c)?);
    }
    u.zapisz()?;
    println!(
        "Obecność dla znajomych: {}\nZgłaszanie czasu gry do GOG: {}\nZapisy w chmurze przy grze: {}\nTelemetria: nigdy (OpenGalaxy jej nie wysyła).",
        if u.obecnosc { "tak" } else { "nie" },
        if u.czas_gry() { "tak" } else { "nie" },
        if u.chmura() { "tak" } else { "nie" }
    );
    Ok(())
}

async fn synchronizuj_chmure(
    k: &Klient,
    g: &og_core::uruchamianie::Zainstalowana,
    tryb: og_core::chmura::Tryb,
    sucho: bool,
    gadatliwie: bool,
) -> Result<()> {
    use og_core::chmura;
    let (c, lok) = chmura::dla_gry(k, g).await?;
    if lok.is_empty() {
        if gadatliwie {
            println!("{} nie ma zapisów w chmurze GOG.", g.znacznik.tytul);
        }
        return Ok(());
    }
    if gadatliwie {
        for l in &lok {
            println!(
                "Lokalizacja „{}”: {} → {}",
                l.nazwa,
                l.wzor,
                l.katalog.as_ref().map(|p| p.display().to_string()).unwrap_or("(prefiks gry jeszcze nie istnieje – uruchom grę raz)".into())
            );
        }
    }
    let r = chmura::synchronizuj(&c, &g.znacznik.product_id, &lok, tryb, sucho).await?;
    // przy grze (bez opisu na ekranie) powiadomienie pulpitu, jeśli użytkownik je włączył
    if !gadatliwie && !r.konflikty.is_empty() && og_core::sciezki::UstawieniaOgolne::wczytaj().powiadomienia_chmura() {
        let (tytul, ile) = (g.znacznik.tytul.clone(), r.konflikty.len());
        tokio::task::spawn_blocking(move || {
            powiadom_pulpit(&tytul, &format!("Zapisy w chmurze: konfliktów {ile}. Nowszy plik został użyty, starszy leży obok jako .og-konflikt-…"))
        });
    }
    let pref = if sucho { "Do zrobienia" } else { "Chmura" };
    if gadatliwie || !r.wyslane.is_empty() || !r.pobrane.is_empty() || !r.konflikty.is_empty() {
        println!(
            "{pref}: wysłane {}, pobrane {}, konflikty {}, bez zmian {}.",
            r.wyslane.len(),
            r.pobrane.len(),
            r.konflikty.len(),
            r.bez_zmian
        );
    }
    for (co, v) in [("↑", &r.wyslane), ("↓", &r.pobrane), ("⚠ konflikt (przegrany plik zostaje obok jako .og-konflikt-…)", &r.konflikty)] {
        for n in v.iter() {
            println!("  {co} {n}");
        }
    }
    for p in &r.pominiete_lokalizacje {
        println!("  pominięto lokalizację {p}");
    }
    Ok(())
}

/// Usługa SDK (port 9977) w tle na czas gry: osiągnięcia i statystyki jak w GOG Galaxy.
async fn uruchom_sdk(
    k: &Klient,
    g: &og_core::uruchamianie::Zainstalowana,
    ust: &og_core::uruchamianie::Ustawienia,
    runnery: &[og_core::uruchamianie::Runner],
) {
    use og_core::{peer, sdk, uruchamianie as u};
    let kat = match peer::zapewnij(k.http()).await {
        Ok((kat, _)) => kat,
        Err(e) => {
            eprintln!("SDK: nie ma bibliotek GalaxyPeer ({e:#}) – osiągnięcia nie zadziałają.");
            return;
        }
    };
    if let Err(e) = tokio::task::block_in_place(|| u::przygotuj_sdk(g, ust, runnery, &kat)) {
        eprintln!("SDK: przygotowanie prefiksu: {e:#}");
        return;
    }
    let Ok(klient) = Klient::z_dysku() else { return };
    let (u, mut rx) = sdk::Usluga::nowa(std::sync::Arc::new(klient), u::KATALOG_PEER_WINDOWS.to_string());
    // token dostaje tylko ta gra: client_id z jej buildu i z plików goggame-*.info w katalogu gry
    let system = match g.znacznik.system.as_str() {
        "osx" => og_core::instalacja::System::Osx,
        _ => og_core::instalacja::System::Windows,
    };
    if let Ok((cid, _)) = og_core::instalacja::dane_klienta(k, &g.znacznik.product_id, system, g.znacznik.build_id.as_deref()).await {
        u.zezwol(&cid);
    }
    for e in std::fs::read_dir(&g.katalog).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if n.starts_with("goggame-") && n.ends_with(".info")
            && let Some(cid) = std::fs::read(e.path()).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).and_then(|v| v["clientId"].as_str().map(String::from)) {
                u.zezwol(&cid);
            }
    }
    tokio::spawn(async move {
        if let Err(e) = u.sluchaj().await {
            eprintln!("SDK: {e:#}");
        }
    });
    tokio::spawn(async move {
        while let Some(z) = rx.recv().await {
            match z {
                sdk::Zdarzenie::Polaczono { client_id, .. } => println!("SDK: gra połączona (klient {client_id})."),
                sdk::Zdarzenie::Osiagniecie { nazwa, opis } => {
                    println!("🏆 Osiągnięcie: {nazwa} – {opis}");
                    let tytul = format!("🏆 {nazwa}");
                    tokio::task::spawn_blocking(move || powiadom_pulpit(&tytul, &opis));
                }
                sdk::Zdarzenie::Blad(e) => eprintln!("SDK: {e}"),
            }
        }
    });
}

/// Powiadomienie pulpitu (freedesktop Notifications) – zamiast nakładki Galaxy w grze.
/// `notify-send` (libnotify), a bez niego `gdbus` (GLib); brak obu albo sesji D-Bus nie jest błędem.
fn powiadom_pulpit(tytul: &str, tresc: &str) {
    use std::process::{Command, Stdio};
    // serwery z „body-markup” (np. KDE Plasma) czytają treść jako znaczniki
    let tresc = &tresc.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let cicho = |c: &mut Command| c.stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
    if cicho(Command::new("notify-send").args(["--app-name=OpenGalaxy", "--icon=opengalaxy", tytul, tresc])) {
        return;
    }
    let tekst = |t: &str| format!("\"{}\"", t.replace('\\', "\\\\").replace('"', "\\\""));
    cicho(Command::new("gdbus").args([
        "call", "--session", "--dest", "org.freedesktop.Notifications", "--object-path", "/org/freedesktop/Notifications",
        "--method", "org.freedesktop.Notifications.Notify", "\"OpenGalaxy\"", "0", "\"opengalaxy\"", &tekst(tytul), &tekst(tresc),
        "[]", "{}", "5000",
    ]));
}

async fn osiagniecia(gra: &str) -> Result<()> {
    use og_core::instalacja::{self, System};
    let k = Klient::z_dysku()?;
    let (id, _) = id_gry(&k, gra).await?;
    let (cid, _) = instalacja::dane_klienta(&k, &id, System::Windows, None).await?;
    let uid = k.tokeny().await?.user_id;
    let v: Value = k.get_json(&format!("{}/clients/{cid}/users/{uid}/achievements", stale::GAMEPLAY)).await?;
    let lista = v["items"].as_array().cloned().unwrap_or_default();
    let zdobyte = lista.iter().filter(|a| a["date_unlocked"].is_string()).count();
    println!("Osiągnięcia: {zdobyte}/{}", lista.len());
    for a in &lista {
        let data = a["date_unlocked"].as_str().map(|d| d.get(..10).unwrap_or(d).to_string());
        println!(
            "  {} {:<40} {:>5.1}%  {}",
            if data.is_some() { "✔" } else { "·" },
            a["name"].as_str().unwrap_or("?"),
            a["rarity"].as_f64().unwrap_or(0.0),
            data.unwrap_or_else(|| a["description"].as_str().unwrap_or("").to_string())
        );
    }
    Ok(())
}

async fn aktualizacje() -> Result<()> {
    let k = Klient::z_dysku()?;
    let gry = og_core::uruchamianie::zainstalowane();
    let mut ile = 0;
    for g in &gry {
        match og_core::instalacja::dostepna_aktualizacja(&k, g).await {
            Ok(Some(w)) => {
                ile += 1;
                println!("↑ {} ({}): {} → {}", g.znacznik.tytul, g.znacznik.system, g.znacznik.wersja, w);
            }
            Ok(None) => println!("  {} ({}): {} – aktualna", g.znacznik.tytul, g.znacznik.system, g.znacznik.wersja),
            Err(e) => println!("? {} ({}): {e:#}", g.znacznik.tytul, g.znacznik.system),
        }
    }
    println!("Aktualizacji: {ile} (og aktualizuj).");
    Ok(())
}

async fn aktualizuj(gra: Option<String>, system: Option<&str>) -> Result<()> {
    use og_core::{instalacja, uruchamianie as u};
    let k = Klient::z_dysku()?;
    let gry: Vec<u::Zainstalowana> = match gra {
        Some(g) => vec![u::znajdz(&g, system)?],
        None => u::zainstalowane(),
    };
    let mut bledy = 0;
    for g in &gry {
        let wynik = match instalacja::dostepna_aktualizacja(&k, g).await {
            Ok(Some(w)) => {
                println!("{} ({}): {} → {w}", g.znacznik.tytul, g.znacznik.system, g.znacznik.wersja);
                wykonaj_na_grze(&k, g, instalacja::Tryb::Aktualizacja).await
            }
            Ok(None) => {
                println!("{} ({}): aktualna ({}).", g.znacznik.tytul, g.znacznik.system, g.znacznik.wersja);
                Ok(())
            }
            Err(e) => Err(e),
        };
        // błąd jednej gry nie zatrzymuje pozostałych
        if let Err(e) = wynik {
            bledy += 1;
            eprintln!("✘ {} ({}): {e:#}", g.znacznik.tytul, g.znacznik.system);
        }
    }
    if bledy > 0 {
        anyhow::bail!("nie udało się zaktualizować gier: {bledy}");
    }
    Ok(())
}

/// Aktualizacja albo naprawa z paskiem postępu.
async fn wykonaj_na_grze(k: &Klient, g: &og_core::uruchamianie::Zainstalowana, tryb: og_core::instalacja::Tryb) -> Result<()> {
    use og_core::instalacja::{self, Postep, Tryb};
    let postep = Postep::default();
    let calosc = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let (p2, c2) = (postep.clone(), calosc.clone());
    let raport = tokio::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            let c = c2.load(std::sync::atomic::Ordering::Relaxed);
            if c > 0 {
                eprint!("\r  pobrano {} / {} ({:.0}%)   ", mb(p2.bajty()), mb(c), p2.bajty() as f64 * 100.0 / c as f64);
            }
        }
    });
    if tryb == Tryb::Naprawa {
        println!("Sprawdzam pliki {} ({})…", g.znacznik.tytul, g.znacznik.system);
    }
    let plan = |p: &instalacja::Plan| {
        calosc.store(p.do_pobrania, std::sync::atomic::Ordering::Relaxed);
        println!(
            "  {} {}: plików {}, do zapisania {} (z łatek {}), do usunięcia {}, do pobrania {}",
            p.tytul,
            p.wersja,
            p.plikow,
            p.do_zapisania,
            p.z_latek,
            p.do_usuniecia,
            mb(p.do_pobrania)
        );
    };
    let t0 = std::time::Instant::now();
    let z = instalacja::aktualizuj(k, g, tryb, postep.clone(), plan).await;
    raport.abort();
    let z = z?;
    eprintln!();
    println!(
        "Gotowe w {:.0} s: {} {} – {} plików, {}.",
        t0.elapsed().as_secs_f64(),
        z.tytul,
        z.wersja,
        z.pliki,
        mb(z.bajty)
    );
    Ok(())
}

async fn znajomi() -> Result<()> {
    use og_core::spolecznosc as s;
    let k = Klient::z_dysku()?;
    let lista = s::znajomi(&k).await?;
    if lista.is_empty() {
        println!("Brak znajomych na GOG.");
    }
    let mut tytuly = std::collections::HashMap::new();
    for z in &lista {
        let gra = match &z.obecnosc.gra {
            Some(g) => {
                if !tytuly.contains_key(g) {
                    tytuly.insert(g.clone(), s::tytul_gry(&k, g).await.unwrap_or_else(|| g.clone()));
                }
                format!(" – gra w {}", tytuly[g])
            }
            None => String::new(),
        };
        let znak = match z.obecnosc.stan.as_str() {
            "online" => "●",
            "away" => "◐",
            _ => "○",
        };
        println!(
            "{znak} {:<24} {:<8}{gra}{}{}",
            z.nazwa,
            z.obecnosc.stan,
            z.obecnosc.opis.as_ref().map(|o| format!(" ({o})")).unwrap_or_default(),
            if z.nieprzeczytane > 0 { format!("  ✉ {}", z.nieprzeczytane) } else { String::new() }
        );
    }
    let online = lista.iter().filter(|z| z.obecnosc.stan != "offline").count();
    println!("Znajomych: {}, dostępnych: {online}.", lista.len());
    Ok(())
}

async fn powiadomienia() -> Result<()> {
    use og_core::spolecznosc as s;
    let k = Klient::z_dysku()?;
    let zapr = s::zaproszenia(&k).await?;
    let pow = s::powiadomienia(&k).await?;
    println!("Zaproszenia do znajomych: {}", zapr.len());
    for z in &zapr {
        println!("  {}", z);
    }
    println!("Powiadomienia: {}", pow.len());
    for p in &pow {
        println!("  {}", p);
    }
    Ok(())
}

async fn nasluchuj(surowe: bool) -> Result<()> {
    use og_core::{pusher, spolecznosc};
    let k = Klient::z_dysku()?;
    println!("Słucham powiadomień GOG na żywo (tematy: {}). Ctrl+C kończy.", pusher::TEMATY.join(", "));
    loop {
        let wynik = pusher::sluchaj(&k, pusher::TEMATY, |z| {
            if surowe {
                println!("[{}] {}", z.temat, z.tresc);
            } else {
                println!("• {}", spolecznosc::opisz(&z));
            }
        })
        .await;
        match wynik {
            Ok(()) => eprintln!("Serwer zamknął połączenie – łączę ponownie…"),
            Err(e) => eprintln!("Pusher: {e:#} – ponowna próba za 10 s"),
        }
        tokio::time::sleep(std::time::Duration::from_secs(10)).await;
    }
}

async fn czat(znajomy: Option<String>, wyslij: Option<String>) -> Result<()> {
    use og_core::{czat, spolecznosc};
    let k = Klient::z_dysku()?;
    let Some(nazwa) = znajomy else {
        let p = czat::pokoje(&k).await?;
        if p.is_empty() {
            println!("Brak rozmów.");
        }
        for r in p {
            println!("{:<24} nieprzeczytane: {:<3} ostatnio: {}", r.nazwa, r.nieprzeczytane, r.ostatnia_aktywnosc.get(..16).unwrap_or(""));
        }
        return Ok(());
    };
    let l = spolecznosc::znajomi(&k).await?;
    let szukane = nazwa.to_lowercase();
    let z = l
        .iter()
        .find(|z| z.nazwa.to_lowercase() == szukane)
        .or_else(|| l.iter().find(|z| z.nazwa.to_lowercase().contains(&szukane)))
        .ok_or_else(|| anyhow::anyhow!("nie ma znajomego „{nazwa}”"))?;
    let pokoj = match &z.pokoj {
        Some(p) => p.clone(),
        None => czat::pokoj_ze_znajomym(&k, &z.id, &z.nazwa).await?,
    };
    if let Some(t) = wyslij {
        czat::wyslij(&k, &pokoj, &t).await?;
    }
    let moj = k.tokeny().await?.user_id;
    for w in czat::wiadomosci(&k, &pokoj, None).await? {
        let kto = if w.od_id == moj { "ja" } else { w.od_nazwa.as_str() };
        let kiedy = chrono::DateTime::from_timestamp(w.data, 0).map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string()).unwrap_or_default();
        println!("[{kiedy}] {kto}: {}", w.tresc);
    }
    Ok(())
}

/// Gry GOG z biblioteki: (id, tytuł).
async fn gry_gog(k: &Klient) -> Result<Vec<(String, String)>> {
    let (gry, _) = biblioteka::biblioteka(k).await?;
    let mut v: Vec<(String, String)> = biblioteka::posiadane_gry(&gry)
        .into_iter()
        .filter(|g| g.wydanie.platform_id == "gog")
        .filter_map(|g| Some((g.wydanie.external_id.clone(), g.opis.as_ref()?.tytul.clone())))
        .collect();
    v.sort_by_key(|a| a.1.to_lowercase());
    Ok(v)
}

async fn kopia(gra: Option<String>, wszystkie: bool, weryfikuj: bool, ust: og_core::kopia::UstawieniaKopii) -> Result<()> {
    use og_core::instalacja::Postep;
    use og_core::kopia::{self as kp, StanKopii};
    let k = Klient::z_dysku()?;
    println!("Katalog kopii: {} (systemy: {}, język: {}{}{})", ust.katalog.display(), ust.systemy.join(", "), ust.jezyk,
        if ust.dlc { ", DLC" } else { "" }, if ust.dodatki { ", dodatki" } else { "" });
    let lista: Vec<(String, String)> = match &gra {
        Some(g) => vec![id_gry(&k, g).await?],
        None => gry_gog(&k).await?,
    };
    let kopie = kp::skanuj(&ust.katalog);
    if weryfikuj {
        let mut zle = 0;
        for (id, tytul) in &lista {
            let Some((kat, _)) = kopie.get(id) else {
                if gra.is_some() {
                    println!("{tytul}: brak kopii");
                }
                continue;
            };
            println!("{tytul}");
            for w in kp::weryfikuj(kat, |_| {})? {
                if w.ok {
                    println!("  ✔ {}", w.sciezka);
                } else {
                    zle += 1;
                    println!("  ✘ {}: {}", w.sciezka, w.powod);
                }
            }
        }
        if zle > 0 {
            anyhow::bail!("{zle} plików kopii jest uszkodzonych lub brakuje");
        }
        return Ok(());
    }
    // bez listy posiadanych produktów kopia po cichu pominęłaby DLC
    let posiadane = og_core::sklep::posiadane(&k).await?;
    if gra.is_none() && !wszystkie {
        // sam stan kopii
        let (mut akt, mut do_pobrania) = (0, 0u64);
        for (id, tytul) in &lista {
            let plan = match kp::plan(&k, id, &ust, &posiadane).await {
                Ok(p) => p,
                Err(e) => {
                    println!("  ?  {tytul}: {e:#}");
                    continue;
                }
            };
            let kat = kp::katalog_gry(&ust, &plan.id, &plan.tytul);
            let (stan, ile) = kp::ocen(&kat, kopie.get(id).map(|(_, o)| o), &plan);
            let znak = match stan {
                StanKopii::Aktualna => { akt += 1; "✔ aktualna   " }
                StanKopii::Nieaktualna => "↻ nieaktualna",
                StanKopii::Niepelna => "◐ niepełna   ",
                StanKopii::Brak => "· brak       ",
                StanKopii::NiedostepnaOffline => "– bez instalatorów",
            };
            do_pobrania += ile;
            println!("  {znak}  {tytul}{}", if ile > 0 { format!("  (do pobrania {})", mb(ile)) } else { String::new() });
        }
        println!("Aktualne kopie: {akt}/{}; do pobrania razem {}. Pobranie wszystkich: og kopia --wszystkie", lista.len(), mb(do_pobrania));
        return Ok(());
    }
    let mut bledy = 0;
    for (id, tytul) in &lista {
        let plan = match kp::plan(&k, id, &ust, &posiadane).await {
            Ok(p) => p,
            Err(e) => {
                bledy += 1;
                println!("✘ {tytul}: {e:#}");
                continue;
            }
        };
        let kat = kp::katalog_gry(&ust, &plan.id, &plan.tytul);
        let (stan, ile) = kp::ocen(&kat, kopie.get(id).map(|(_, o)| o), &plan);
        match stan {
            StanKopii::Aktualna => {
                println!("✔ {tytul}: kopia aktualna");
                continue;
            }
            StanKopii::NiedostepnaOffline => {
                println!("– {tytul}: brak instalatorów offline dla wybranych systemów");
                continue;
            }
            _ => println!("↓ {tytul}: pobieram {} do {}", mb(ile), kat.display()),
        }
        let postep = Postep::default();
        let p2 = postep.clone();
        let raport = tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                eprint!("\r  pobrano {}   ", mb(p2.bajty()));
            }
        });
        let w = kp::wykonaj(&k, &plan, &ust, postep, |e| {
            let opis = if e.system.is_empty() { e.nazwa.clone() } else { format!("{} {} {} {}", e.nazwa, e.system, e.jezyk, e.wersja) };
            eprintln!("\r  · {opis} ({})", mb(e.rozmiar));
        })
        .await;
        raport.abort();
        eprintln!();
        match w {
            Ok(o) => println!("  ✔ gotowe: {} plików, {}", o.elementy.iter().map(|e| e.pliki.len()).sum::<usize>(), mb(o.rozmiar())),
            Err(e) => {
                bledy += 1;
                println!("  ✘ {e:#}");
            }
        }
    }
    if bledy > 0 {
        anyhow::bail!("{bledy} gier nie udało się pobrać");
    }
    Ok(())
}

fn wynik_tekst(w: i64, wyswietlanie: i32) -> String {
    match wyswietlanie {
        2 => format!("{}:{:02}", w / 60, w % 60),
        3 => format!("{}:{:02}.{:03}", w / 60000, (w / 1000) % 60, w % 1000),
        _ => w.to_string(),
    }
}

async fn wyniki(gra: &str, tablica: Option<String>, ile: u32, surowe: bool) -> Result<()> {
    use anyhow::Context as _;
    use og_core::instalacja::{self, System};
    let k = Klient::z_dysku()?;
    let (id, tytul) = id_gry(&k, gra).await?;
    let (cid, sek) = instalacja::dane_klienta(&k, &id, System::Windows, None).await?;
    let g = og_core::wyniki::polacz(&k, &cid, &sek).await?;
    if surowe {
        let (s, v) = g.surowe(&k, "leaderboards").await?;
        println!("HTTP {s}\n{}", serde_json::to_string_pretty(&v)?);
    }
    let tablice = g.tablice(&k, &[]).await?;
    if tablice.is_empty() {
        println!("{tytul}: gra nie ma tabel wyników.");
        return Ok(());
    }
    let Some(f) = tablica else {
        println!("{tytul}: {} tabel wyników", tablice.len());
        for t in &tablice {
            let sort = if t.sortowanie == 1 { "mniej = lepiej" } else { "więcej = lepiej" };
            println!("  {:<40} {}  ({sort})", t.nazwa, t.klucz);
        }
        println!("Wpisy: og wyniki \"{gra}\" --tablica <klucz>");
        return Ok(());
    };
    let f2 = f.to_lowercase();
    let t = tablice
        .iter()
        .find(|t| t.klucz.to_lowercase() == f2)
        .or_else(|| tablice.iter().find(|t| t.nazwa.to_lowercase().contains(&f2) || t.klucz.to_lowercase().contains(&f2)))
        .with_context(|| format!("brak tablicy „{f}”"))?;
    if surowe {
        let (s, v) = g.surowe(&k, &format!("leaderboards/{}/entries?range_start=0&range_end={}", t.id, ile.max(1) - 1)).await?;
        println!("HTTP {s}\n{}", serde_json::to_string_pretty(&v)?);
    }
    let (wpisy, razem) = g.wpisy(&k, t.id, &format!("range_start=0&range_end={}", ile.max(1) - 1)).await?;
    println!("{} – {} ({} wpisów)", tytul, t.nazwa, razem);
    let moje: u64 = g.uid.parse().unwrap_or(0);
    for w in &wpisy {
        println!("  {:>6}. {:>12}  {}", w.miejsce, wynik_tekst(w.wynik, t.wyswietlanie), if w.uid == moje { "← Ty" } else { "" });
    }
    let (ja, _) = g.wpisy(&k, t.id, &format!("user={}&count_before=0&count_after=0", g.uid)).await.unwrap_or_default();
    match ja.iter().find(|w| w.uid == moje) {
        Some(w) => println!("Twoje miejsce: {} (wynik {})", w.miejsce, wynik_tekst(w.wynik, t.wyswietlanie)),
        None => println!("Nie masz jeszcze wyniku w tej tablicy."),
    }
    Ok(())
}
