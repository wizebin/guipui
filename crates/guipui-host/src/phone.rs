#[cfg_attr(target_os = "ios", path = "phone/ios.rs")]
#[cfg_attr(target_os = "android", path = "phone/android.rs")]
pub(crate) mod clipboard;
#[cfg(target_os = "android")]
pub mod java;
