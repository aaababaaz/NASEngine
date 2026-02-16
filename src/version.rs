pub const ENGINE_NAME: &str = env!("CARGO_PKG_NAME");
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

pub const GIT_SHA: &str = env!("NAS_ENGINE_GIT_SHA");
pub const GIT_DESCRIBE: &str = env!("NAS_ENGINE_GIT_DESCRIBE");
pub const GIT_DIRTY: &str = env!("NAS_ENGINE_GIT_DIRTY");

pub const BUILD_ID: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    "+",
    env!("NAS_ENGINE_GIT_DESCRIBE")
);

pub fn git_is_dirty() -> bool {
    matches!(GIT_DIRTY, "true" | "1" | "yes")
}
