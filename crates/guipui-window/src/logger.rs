use log::{LevelFilter, Log, Metadata, Record};

struct Plain;

impl Log for Plain {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.target().starts_with("guipui")
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let told = format!("guipui: {}", record.args());
        #[cfg(target_arch = "wasm32")]
        match record.level() {
            log::Level::Error => web_sys::console::error_1(&told.into()),
            log::Level::Warn => web_sys::console::warn_1(&told.into()),
            _ => web_sys::console::log_1(&told.into()),
        }
        #[cfg(not(target_arch = "wasm32"))]
        eprintln!("{told}");
    }

    fn flush(&self) {}
}

/// Shows guipui's own problems where the application has set up no logger, or they'd never be seen.
pub fn stand_in() {
    let asked = std::env::var("GUIPUI_LOG").ok().and_then(|level| level.parse().ok());
    if log::set_logger(&Plain).is_ok() {
        log::set_max_level(asked.unwrap_or(LevelFilter::Warn));
    }
}
