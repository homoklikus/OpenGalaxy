//! Stałe usług GOG (z `galaxyInitData.endpoints` i nagrań ruchu klienta).

/// Identyfikator i sekret klienta OAuth GOG Galaxy. GOG nie wydaje własnych danych OAuth
/// zewnętrznym klientom; tej samej pary używają m.in. Heroic, gogdl i lgogdownloader.
pub const CLIENT_ID: &str = "46899977096215655";
pub const CLIENT_SECRET: &str = "9d85c43b1482497dbbce61f6e4aa173a433796eeae2ca8c5f6129f2dc4de46d9";

/// Adres przekierowania po zalogowaniu (taki jak w oficjalnym kliencie).
pub const REDIRECT_URI: &str = "https://embed.gog.com/on_login_success?origin=client";

pub const AUTH: &str = "https://auth.gog.com";
pub const USERS: &str = "https://users.gog.com";
pub const LIBRARY: &str = "https://galaxy-library.gog.com";
pub const GAMESDB: &str = "https://gamesdb.gog.com";
pub const GAMEPLAY: &str = "https://gameplay.gog.com";
pub const EMBED: &str = "https://embed.gog.com";
pub const PRESENCE: &str = "https://presence.gog.com";

pub const USER_AGENT: &str = concat!("OpenGalaxy/", env!("CARGO_PKG_VERSION"), " (Linux)");
