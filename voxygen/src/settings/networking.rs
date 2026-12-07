use hashbrown::HashSet;
use serde::{Deserialize, Serialize};

/// `NetworkingSettings` stores server and networking settings.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct NetworkingSettings {
    pub username: String,
    pub servers: Vec<String>,
    pub default_server: String,
    pub trusted_auth_servers: HashSet<String>,
    pub use_srv: bool,
    pub use_quic: bool,
    pub validate_tls: bool,
    pub player_physics_behavior: bool,
    pub lossy_terrain_compression: bool,
    pub enable_discord_integration: bool,
}

/// Game server prefilled in the multiplayer menu of this fork's client
/// (distribution/README.md). Players can still type any other address.
const DEFAULT_SERVER: &str = "95.216.13.167";
/// Auth server announced by that game server; trusted by default like the
/// official client trusts auth.veloren.net, so players are not asked about it.
const DEFAULT_SERVER_AUTH: &str = "https://95-216-13-167.sslip.io:14010";

impl Default for NetworkingSettings {
    fn default() -> Self {
        Self {
            username: "".to_string(),
            servers: vec![DEFAULT_SERVER.to_string()],
            default_server: DEFAULT_SERVER.to_string(),
            trusted_auth_servers: [DEFAULT_SERVER_AUTH, "https://auth.veloren.net"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
            use_srv: true,
            use_quic: false,
            validate_tls: true,
            player_physics_behavior: false,
            lossy_terrain_compression: false,
            enable_discord_integration: true,
        }
    }
}
