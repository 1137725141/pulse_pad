//! One-time local adapter identification. No device handles, IDs or readings
//! are kept by the sampler or included in the agent protocol.
use slint::ComponentHandle;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

impl From<&str> for crate::GraphicsAdapter {
    fn from(name: &str) -> Self {
        let (brand, model) = name
            .split_once(' ')
            .filter(|(brand, _)| matches!(*brand, "NVIDIA" | "AMD" | "Intel"))
            .unwrap_or(("", name));
        Self {
            brand: brand.into(),
            model: model.into(),
        }
    }
}

pub fn identify(ui: &crate::App) {
    let weak = ui.as_weak();
    let job = std::thread::Builder::new()
        .name("pulse-adapters".into())
        .spawn(move || {
            #[cfg(target_os = "linux")]
            let names = linux::discrete();
            #[cfg(windows)]
            let names = windows::discrete();
            // The supported Apple Silicon machines have integrated graphics.
            #[cfg(target_os = "macos")]
            let names = Vec::<String>::new();
            let _ = weak.upgrade_in_event_loop(move |ui| {
                ui.set_gpu_models(crate::model(
                    names.iter().map(|s| s.as_str().into()).collect(),
                ));
                ui.set_gpu_ready(true);
            });
        });
    if job.is_err() {
        ui.set_gpu_ready(true);
    }
}
