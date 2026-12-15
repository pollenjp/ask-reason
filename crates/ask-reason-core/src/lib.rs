//! The core of ask-reason, the same on Linux, WSL and Windows: the rules ([`rules`]), the shell lexers ([`shell`]), the
//! reasons ([`reason`]), the facts handed to a window ([`request`]) and its texts, the log ([`log`]) and the masking of
//! secrets in commands ([`mask`]).

pub mod app;
pub mod color;
pub mod hook;
pub mod invisible;
pub mod json;
pub mod lang;
pub mod log;
pub mod logview;
pub mod mask;
pub mod messages;
pub mod place;
pub mod reason;
pub mod request;
pub mod retry;
pub mod rules;
pub mod settings;
pub mod shell;
pub mod sound;
pub mod text;
pub mod time;
pub mod view;
