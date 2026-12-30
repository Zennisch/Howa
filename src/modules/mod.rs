#[cfg(windows)]
pub mod team_trials;
#[cfg(windows)]
pub mod trained_chara;

use crate::config::HowaConfig;
use crate::il2cpp::api::Il2CppApi;
use crate::logging;
use crate::pipeline::CaptureEvent;
use crossbeam_channel::Sender;
use std::collections::BTreeMap;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModuleStatus {
    Active,
    Disabled,
    Missing,
    HookRejected,
    Degraded,
}

impl ModuleStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "Active",
            Self::Disabled => "Disabled",
            Self::Missing => "Missing",
            Self::HookRejected => "HookRejected",
            Self::Degraded => "Degraded",
        }
    }

    pub const fn as_lower_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Disabled => "disabled",
            Self::Missing => "missing",
            Self::HookRejected => "hook_rejected",
            Self::Degraded => "degraded",
        }
    }
}

pub struct CaptureRuntime {
    pub api: Il2CppApi,
    pub field_blacklist: Vec<String>,
    pub tx: Sender<CaptureEvent>,
}

static CAPTURE_RUNTIME: OnceLock<CaptureRuntime> = OnceLock::new();

pub fn init_runtime(api: Il2CppApi, field_blacklist: Vec<String>, tx: Sender<CaptureEvent>) {
    let _ = CAPTURE_RUNTIME.set(CaptureRuntime {
        api,
        field_blacklist,
        tx,
    });
}

pub fn runtime() -> Option<&'static CaptureRuntime> {
    CAPTURE_RUNTIME.get()
}

pub trait CaptureModule {
    fn id(&self) -> &'static str;
    fn is_enabled(&self, config: &HowaConfig) -> bool;
    /// Installs hooks for this module against the live `umamusume.dll` image.
    /// Must fail-closed per module and never panic.
    ///
    /// # Safety
    ///
    /// `api` and `image` must be valid handles for the live IL2CPP domain.
    unsafe fn install(
        &self,
        api: &Il2CppApi,
        image: *const crate::il2cpp::api::Il2CppImage,
    ) -> ModuleStatus;
}

#[cfg(windows)]
pub fn install_default_modules(
    api: &Il2CppApi,
    config: &HowaConfig,
) -> BTreeMap<String, ModuleStatus> {
    let mut statuses = BTreeMap::new();

    let _attachment = match api.attach_current_thread() {
        Ok(att) => att,
        Err(e) => {
            logging::error(
                "modules",
                format!("Failed to attach thread before module installation: {e}"),
            );
            return statuses;
        }
    };

    let Some(image) = (unsafe { crate::il2cpp::metadata::find_target_image(api) }) else {
        logging::error(
            "modules",
            "Could not locate target assembly image; all modules skipped",
        );
        return statuses;
    };

    let modules: [&dyn CaptureModule; 2] = [
        &trained_chara::TrainedCharaCacheModule,
        &team_trials::TeamTrialsModule,
    ];

    for module in modules {
        if !module.is_enabled(config) {
            statuses.insert(module.id().to_string(), ModuleStatus::Disabled);
            logging::info(
                "modules",
                format!(
                    "Module '{}' status={}",
                    module.id(),
                    ModuleStatus::Disabled.as_str()
                ),
            );
            continue;
        }
        let status = unsafe { module.install(api, image) };
        statuses.insert(module.id().to_string(), status);
        logging::info(
            "modules",
            format!("Module '{}' status={}", module.id(), status.as_str()),
        );
    }

    statuses
}
