pub mod credentials;
pub mod event;
pub mod platform;
pub(crate) mod reconnect;
pub mod service;
pub mod supervisor;
pub mod twitch;
pub mod twitch_auth;
pub mod vk_video_live;
pub mod vk_video_live_auth;

pub use platform::PlatformService;
pub use service::{EventIngress, spawn_logging_handler};
