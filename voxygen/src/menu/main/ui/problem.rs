//! What went wrong at login, in the player's terms
//! (docs/design/UI_DESIGN_SYSTEM.md, "Errors"). Raw errors go to the log only;
//! the screen says what happened and what to do next.

use crate::ui::ice::design::Tone;
use i18n::{Localization, fluent_args};

/// A field of the login form
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Name,
    Password,
    /// "Repeat password" of a new account
    Repeat,
}

/// A problem with one of the form's fields: shown under that field
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldError {
    NameEmpty,
    NameShort(usize),
    NameLong(usize),
    NameChars,
    NameReserved,
    NameRejected,
    /// Another player has an account with this name
    NameTaken,
    /// No account with this name (to log in, create it first)
    NoAccount,
    PasswordEmpty,
    PasswordShort(usize),
    PasswordWrong,
    RepeatEmpty,
    RepeatMismatch,
}

impl FieldError {
    pub fn field(&self) -> Field {
        match self {
            FieldError::PasswordEmpty
            | FieldError::PasswordShort(_)
            | FieldError::PasswordWrong => Field::Password,
            FieldError::RepeatEmpty | FieldError::RepeatMismatch => Field::Repeat,
            _ => Field::Name,
        }
    }

    pub fn text(&self, i18n: &Localization) -> String {
        match self {
            FieldError::NameEmpty => i18n.get_msg("login-error-name-empty"),
            FieldError::NameShort(min) => {
                i18n.get_msg_ctx("login-error-name-short", &fluent_args! { "min" => *min })
            },
            FieldError::NameLong(max) => {
                i18n.get_msg_ctx("login-error-name-long", &fluent_args! { "max" => *max })
            },
            FieldError::NameChars => i18n.get_msg("login-error-name-chars"),
            FieldError::NameReserved => i18n.get_msg("login-error-name-reserved"),
            FieldError::NameRejected => i18n.get_msg("login-error-name-rejected"),
            FieldError::NameTaken => i18n.get_msg("login-error-name-taken"),
            FieldError::NoAccount => i18n.get_msg("login-error-no-account"),
            FieldError::PasswordEmpty => i18n.get_msg("login-error-password-empty"),
            FieldError::PasswordShort(min) => i18n.get_msg_ctx(
                "login-error-password-short",
                &fluent_args! { "min" => *min },
            ),
            FieldError::PasswordWrong => i18n.get_msg("login-error-password-wrong"),
            FieldError::RepeatEmpty => i18n.get_msg("login-error-repeat-empty"),
            FieldError::RepeatMismatch => i18n.get_msg("login-error-repeat-mismatch"),
        }
        .into_owned()
    }
}

/// What the player can do about a problem
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProblemAction {
    Retry,
    Download,
    ChangeServer,
}

impl ProblemAction {
    pub fn label_key(self) -> &'static str {
        match self {
            ProblemAction::Retry => "login-problem-retry",
            ProblemAction::Download => "login-problem-download",
            ProblemAction::ChangeServer => "login-problem-change-server",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    Field(FieldError),
    /// Too many login attempts; minutes to wait if the login server said
    RateLimited(Option<u32>),
    AuthDown,
    Unreachable,
    NotFound,
    Timeout,
    /// Client and server versions do not fit; the server's version if known
    Version(Option<String>),
    Full,
    Whitelist,
    Banned {
        reason: String,
        until: Option<String>,
    },
    Kicked(String),
    Shutdown,
    Lost,
    Untrusted,
    /// The login server does not create accounts (a server with one shared
    /// password, or registration elsewhere)
    NoRegistration,
    Other,
    /// An already localized message from another part of the game (e.g. why the
    /// session ended)
    Message(String),
}

impl Problem {
    pub fn tone(&self) -> Tone {
        match self {
            Problem::RateLimited(_)
            | Problem::Message(_)
            | Problem::Untrusted
            | Problem::NoRegistration => Tone::Warning,
            _ => Tone::Error,
        }
    }

    pub fn actions(&self) -> &'static [ProblemAction] {
        use ProblemAction::*;
        match self {
            Problem::AuthDown
            | Problem::Unreachable
            | Problem::Timeout
            | Problem::Full
            | Problem::Shutdown
            | Problem::Lost
            | Problem::Other => &[Retry],
            Problem::NotFound => &[ChangeServer],
            Problem::Version(_) => &[Download],
            _ => &[],
        }
    }

    /// Title and explanation
    pub fn text(&self, i18n: &Localization, client_version: &str) -> (String, Option<String>) {
        let msg = |key: &str| i18n.get_msg(key).into_owned();
        let pair = |key: &str| {
            (
                msg(&format!("{key}-title")),
                Some(msg(&format!("{key}-body"))),
            )
        };
        match self {
            Problem::Field(field) => (field.text(i18n), None),
            Problem::RateLimited(minutes) => (
                msg("login-problem-rate-title"),
                Some(match minutes {
                    Some(minutes) => i18n
                        .get_msg_ctx("login-problem-rate-body", &fluent_args! {
                            "minutes" => *minutes
                        })
                        .into_owned(),
                    None => msg("login-problem-rate-body-soon"),
                }),
            ),
            Problem::AuthDown => pair("login-problem-auth-down"),
            Problem::Unreachable => pair("login-problem-unreachable"),
            Problem::NotFound => pair("login-problem-not-found"),
            Problem::Timeout => pair("login-problem-timeout"),
            Problem::Version(server) => (
                msg("login-problem-version-title"),
                Some(match server {
                    Some(server) => i18n
                        .get_msg_ctx("login-problem-version-body", &fluent_args! {
                            "server" => server.as_str(),
                            "client" => client_version,
                        })
                        .into_owned(),
                    None => msg("login-problem-version-body-unknown"),
                }),
            ),
            Problem::Full => pair("login-problem-full"),
            Problem::Whitelist => pair("login-problem-whitelist"),
            Problem::Banned { reason, until } => {
                let mut body = reason.trim().to_owned();
                if let Some(until) = until {
                    let until = i18n
                        .get_msg_ctx("login-problem-banned-until", &fluent_args! {
                            "date" => until.as_str()
                        })
                        .into_owned();
                    body = if body.is_empty() {
                        until
                    } else {
                        format!("{body} {until}")
                    };
                }
                (
                    msg("login-problem-banned-title"),
                    (!body.is_empty()).then_some(body),
                )
            },
            Problem::Kicked(reason) => (
                msg("login-problem-kicked-title"),
                (!reason.trim().is_empty()).then(|| reason.trim().to_owned()),
            ),
            Problem::Shutdown => pair("login-problem-shutdown"),
            Problem::Lost => pair("login-problem-lost"),
            Problem::Untrusted => pair("login-problem-untrusted"),
            Problem::NoRegistration => pair("login-problem-no-registration"),
            Problem::Other => pair("login-problem-other"),
            Problem::Message(text) => (msg("login-problem-message-title"), Some(text.clone())),
        }
    }
}

/// Minutes in a rate limit answer of the login server ("... Try again in 5
/// min.")
/// The first "in " followed by a number counts: "login" also contains "in ".
pub fn wait_minutes(body: &str) -> Option<u32> {
    body.match_indices("in ").find_map(|(i, m)| {
        let digits: String = body[i + m.len()..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        digits.parse().ok()
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn rate_limit_minutes() {
        assert_eq!(
            super::wait_minutes("Too many attempts. Try again in 12 min."),
            Some(12)
        );
        // The answers of authd.py, word for word
        assert_eq!(
            super::wait_minutes("Too many login attempts from your IP. Try again in 15 min."),
            Some(15)
        );
        assert_eq!(
            super::wait_minutes("Too many failed logins for this nickname. Try again in 3 min."),
            Some(3)
        );
        assert_eq!(
            super::wait_minutes("Too many login attempts. Try again in 2 min."),
            Some(2)
        );
        // Creating accounts
        assert_eq!(
            super::wait_minutes("Too many attempts to create an account. Try again in 15 min."),
            Some(15)
        );
        assert_eq!(
            super::wait_minutes("Too many new accounts from your IP. Try again in 60 min."),
            Some(60)
        );
        assert_eq!(
            super::wait_minutes(
                "The server is temporarily refusing new logins (too many failed attempts). Try \
                 again later."
            ),
            None
        );
        assert_eq!(super::wait_minutes("Too many attempts."), None);
    }
}
