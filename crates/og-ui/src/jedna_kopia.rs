//! Only one running copy of the graphical client: a later start connects to the running one
//! through a Unix socket (in `$XDG_RUNTIME_DIR`), asks it to show its window and exits.

use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::Duration;

pub enum Wynik {
    /// Another copy is running and has been asked to show its window.
    Dziala,
    /// This is the first copy; the socket (if it could be created) is for `nasluchuj`.
    Pierwsza(Option<UnixListener>),
}

fn sciezka() -> PathBuf {
    let kat = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    // osobne gniazdo dla każdego użytkownika także wtedy, gdy brak XDG_RUNTIME_DIR
    let uid = std::fs::metadata("/proc/self").map(|m| std::os::unix::fs::MetadataExt::uid(&m)).unwrap_or(0);
    kat.join(format!("opengalaxy-{uid}.sock"))
}

pub fn zajmij() -> Wynik {
    let p = sciezka();
    if let Ok(mut s) = UnixStream::connect(&p) {
        let _ = s.set_write_timeout(Some(Duration::from_secs(2)));
        if s.write_all(b"pokaz\n").is_ok() {
            return Wynik::Dziala;
        }
    }
    // nikt nie słucha – stare gniazdo po awarii
    let _ = std::fs::remove_file(&p);
    Wynik::Pierwsza(UnixListener::bind(&p).ok())
}

/// Wątek przyjmujący prośby kolejnych uruchomień.
pub fn nasluchuj(g: UnixListener, pokaz: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        for s in g.incoming().flatten() {
            let mut s = s;
            let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
            let mut b = [0u8; 16];
            if let Ok(n) = s.read(&mut b) {
                if b[..n].starts_with(b"pokaz") {
                    pokaz();
                }
            }
        }
    });
}
