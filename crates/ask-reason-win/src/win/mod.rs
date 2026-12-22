//! The Windows side: the windows and toasts (Direct2D and DirectWrite), the process of a window and how it is started
//! and answered, the process list, and `run`'s command.

pub mod child;
pub mod console;
pub mod events;
pub mod icon;
pub mod procs;
pub mod screen;
pub mod settings;
pub mod sound;
pub mod spawn;
pub mod stack;
pub mod toast;
pub mod win_notify;
pub mod window;
pub mod windowproc;
pub mod wintheme;
