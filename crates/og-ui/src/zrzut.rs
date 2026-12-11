//! Headless screenshots for development: the window is rendered with Slint's software renderer
//! into a PNG file instead of being shown on screen.
//!
//! `OPENGALAXY_ZRZUT=out.png opengalaxy` – optional: `OPENGALAXY_ZRZUT_ROZMIAR=1586x992`,
//! `OPENGALAXY_ZRZUT_CZAS=12` (seconds to wait for data and images), `OPENGALAXY_ZRZUT_STRONA=0..5`,
//! `OPENGALAXY_ZRZUT_GRA=<index>` (selected game).

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use slint::Rgb8Pixel;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{EventLoopProxy, Platform, WindowAdapter};
use slint::{EventLoopError, PlatformError};

#[derive(Clone)]
pub struct Ustawienia {
    pub plik: PathBuf,
    pub szer: u32,
    pub wys: u32,
    pub czas: Duration,
    pub strona: Option<i32>,
    pub gra: Option<i32>,
}

pub fn z_otoczenia() -> Option<Ustawienia> {
    let plik = PathBuf::from(std::env::var("OPENGALAXY_ZRZUT").ok().filter(|s| !s.is_empty())?);
    let (szer, wys) = std::env::var("OPENGALAXY_ZRZUT_ROZMIAR")
        .ok()
        .and_then(|r| r.split_once('x').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))))
        .unwrap_or((1586, 992));
    let czas = Duration::from_secs(std::env::var("OPENGALAXY_ZRZUT_CZAS").ok().and_then(|s| s.parse().ok()).unwrap_or(12));
    let liczba = |n: &str| std::env::var(n).ok().and_then(|s| s.parse().ok());
    Some(Ustawienia { plik, szer, wys, czas, strona: liczba("OPENGALAXY_ZRZUT_STRONA"), gra: liczba("OPENGALAXY_ZRZUT_GRA") })
}

type Zadania = Arc<Mutex<(Vec<Box<dyn FnOnce() + Send>>, bool)>>;

struct Posrednik(Zadania);

impl EventLoopProxy for Posrednik {
    fn quit_event_loop(&self) -> Result<(), EventLoopError> {
        self.0.lock().unwrap().1 = true;
        Ok(())
    }
    fn invoke_from_event_loop(&self, f: Box<dyn FnOnce() + Send>) -> Result<(), EventLoopError> {
        self.0.lock().unwrap().0.push(f);
        Ok(())
    }
}

pub struct Platforma {
    okno: Rc<MinimalSoftwareWindow>,
    start: Instant,
    zadania: Zadania,
    plik: PathBuf,
    szer: u32,
    wys: u32,
    czas: Duration,
}

impl Platforma {
    pub fn nowa(u: &Ustawienia) -> Self {
        Platforma {
            okno: MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer),
            start: Instant::now(),
            zadania: Arc::default(),
            plik: u.plik.clone(),
            szer: u.szer,
            wys: u.wys,
            czas: u.czas,
        }
    }
}

impl Platform for Platforma {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.okno.clone())
    }
    fn duration_since_start(&self) -> Duration {
        self.start.elapsed()
    }
    fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> {
        Some(Box::new(Posrednik(self.zadania.clone())))
    }
    fn run_event_loop(&self) -> Result<(), PlatformError> {
        self.okno.set_size(slint::PhysicalSize::new(self.szer, self.wys));
        let koniec = Instant::now() + self.czas;
        loop {
            slint::platform::update_timers_and_animations();
            let teraz: Vec<_> = std::mem::take(&mut self.zadania.lock().unwrap().0);
            for f in teraz {
                f();
            }
            if self.zadania.lock().unwrap().1 || Instant::now() >= koniec {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        let (w, h) = (self.szer as usize, self.wys as usize);
        let mut bufor = vec![Rgb8Pixel::new(0, 0, 0); w * h];
        self.okno.request_redraw();
        self.okno.draw_if_needed(|r| {
            r.render(&mut bufor, w);
        });
        let dane: Vec<u8> = bufor.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
        let plik = std::fs::File::create(&self.plik).map_err(|e| PlatformError::Other(e.to_string()))?;
        let mut enk = png::Encoder::new(std::io::BufWriter::new(plik), self.szer, self.wys);
        enk.set_color(png::ColorType::Rgb);
        enk.set_depth(png::BitDepth::Eight);
        enk.write_header()
            .and_then(|mut z| z.write_image_data(&dane))
            .map_err(|e| PlatformError::Other(e.to_string()))?;
        eprintln!("zrzut: {}", self.plik.display());
        Ok(())
    }
}
