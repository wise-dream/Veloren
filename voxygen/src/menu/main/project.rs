//! The project this client is built for: its web site and its game servers. The
//! login screen offers these servers as presets, so players never have to type
//! an address (docs/design/SCREEN_STANDARDS.md, "Login screen").

/// Project web site (news, downloads, rules)
/// The project's name, shown as the title of the login screen. Not translated.
pub const NAME: &str = "Veldria";

pub const SITE: &str = "https://veloren.wise-dream.site/";
/// Where to get the current client
pub const DOWNLOAD: &str = "https://veloren.wise-dream.site/#download";

/// A game server of the project. Its name and description are localized under
/// `main-server-<id>-name` and `main-server-<id>-description`.
pub struct ServerPreset {
    pub id: &'static str,
    /// Address as typed in the connection settings (`host` or `host:port`)
    pub address: &'static str,
    /// Public status of the server (written by `vdist status`,
    /// distribution/README.md): no connection to the game server is made to
    /// show it.
    pub status_url: &'static str,
    /// Login servers this game server may announce. The client sends passwords
    /// to them without asking, as it does for the default server of the
    /// official client; any other login server still needs the player's
    /// approval.
    pub auth_servers: &'static [&'static str],
    /// A test world: its characters and the world itself may be reset. The
    /// login screen marks it with a tag and says so.
    pub test: bool,
}

/// The persistent world
pub const MAIN: ServerPreset = ServerPreset {
    id: "main",
    address: "95.216.13.167",
    status_url: "https://veloren.wise-dream.site/status.json",
    // Both names of the main login server are trusted, so the server can move to the project
    // domain independently of the client (docs/design/LOGIN_SCREEN.md, "Перенос сервера входа").
    auth_servers: &[
        "https://95-216-13-167.sslip.io:14010",
        "https://veloren.wise-dream.site:14010",
    ],
    test: false,
};

/// The test world: new versions are checked here before a release; it may be
/// reset.
pub const TEST: ServerPreset = ServerPreset {
    id: "test",
    address: "95.216.13.167:14104",
    status_url: "https://veloren.wise-dream.site/status-test.json",
    auth_servers: &[
        "https://veloren.wise-dream.site:14110",
        "https://95-216-13-167.sslip.io:14010",
    ],
    test: true,
};

pub const PRESETS: [&ServerPreset; 2] = [&MAIN, &TEST];

/// Stable releases connect to the main world by default, test builds (release
/// candidates and development builds) to the test world.
pub fn is_stable_build() -> bool {
    let tag = *common::util::GIT_TAG;
    !tag.is_empty() && !tag.contains('-')
}

pub fn default_preset() -> &'static ServerPreset { if is_stable_build() { &MAIN } else { &TEST } }

fn normalize(address: &str) -> String {
    let address = address.trim().to_ascii_lowercase();
    address
        .strip_suffix(":14004")
        .map(str::to_owned)
        .unwrap_or(address)
}

/// The preset with this address, if any
pub fn preset_for(address: &str) -> Option<&'static ServerPreset> {
    let address = normalize(address);
    PRESETS
        .into_iter()
        .find(|p| normalize(p.address) == address)
}

/// Is this login server one of the project's own?
pub fn is_project_auth(auth_server: &str) -> bool {
    PRESETS
        .iter()
        .any(|p| p.auth_servers.contains(&auth_server))
}

/// Version of this client as shown to players
pub fn client_version() -> String {
    let tag = *common::util::GIT_TAG;
    match tag.strip_prefix("wd-v") {
        Some(version) => version.to_owned(),
        None if tag.is_empty() => format!("dev {:08x}", *common::util::GIT_HASH),
        None => tag.to_owned(),
    }
}

/// The version with its build date, for the corner labels, the crash report and
/// the version messages: "0.1.1 [2026-12-08]", "dev a2f42178 [2026-12-08]".
/// Upstream's DISPLAY_VERSION shows the raw tag ("wd-v0.1.1"), which players do
/// not need to see.
pub fn display_version() -> String {
    match chrono::DateTime::from_timestamp_secs(*common::util::GIT_TIMESTAMP) {
        Some(date) => format!("{} [{}]", client_version(), date.format("%F")),
        None => client_version(),
    }
}

/// Short commit hash of this client, as status.json reports the server's
pub fn client_hash() -> String { format!("{:08x}", *common::util::GIT_HASH) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_by_address() {
        assert_eq!(preset_for("95.216.13.167").map(|p| p.id), Some("main"));
        assert_eq!(
            preset_for(" 95.216.13.167:14004 ").map(|p| p.id),
            Some("main")
        );
        assert_eq!(
            preset_for("95.216.13.167:14104").map(|p| p.id),
            Some("test")
        );
        assert!(preset_for("example.org").is_none());
        assert!(is_project_auth("https://95-216-13-167.sslip.io:14010"));
        assert!(!is_project_auth("https://auth.example.org"));
    }
}
