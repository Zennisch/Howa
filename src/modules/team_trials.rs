use super::{CaptureModule, ModuleStatus, runtime};
use crate::config::HowaConfig;
use crate::hook::engine::{install_hook, safe_capture_guard};
use crate::il2cpp::api::{Il2CppApi, Il2CppImage, Il2CppMethod, Il2CppObject};
use crate::il2cpp::metadata::{find_methods_by_param_type, method_address};
use crate::il2cpp::reader::convert_object_to_value;
use crate::logging;
use crate::pipeline::CaptureEvent;
use chrono::Local;
use std::sync::atomic::{AtomicUsize, Ordering};

static ORIG_TEAM_STADIUM_RESULT: AtomicUsize = AtomicUsize::new(0);

type TeamStadiumResultCtorFn =
    unsafe extern "C" fn(*mut Il2CppObject, *mut Il2CppObject, *const Il2CppMethod);
type StaticTeamStadiumResultFn = unsafe extern "C" fn(*mut Il2CppObject, *const Il2CppMethod);

pub struct TeamTrialsModule;

impl CaptureModule for TeamTrialsModule {
    fn id(&self) -> &'static str {
        "team_trials"
    }

    fn is_enabled(&self, config: &HowaConfig) -> bool {
        config.modules.team_trials
    }

    unsafe fn install(&self, api: &Il2CppApi, image: *const Il2CppImage) -> ModuleStatus {
        let candidates = unsafe { find_methods_by_param_type(api, image, "CommonResponse") };
        let best = candidates
            .iter()
            .find(|c| c.class_name.contains("TeamStadiumResult") && c.method_name == ".ctor");

        let Some(cand) = best else {
            logging::warn(
                "team_trials",
                "No method found taking CommonResponse parameter",
            );
            return ModuleStatus::Missing;
        };

        let Some(addr) = (unsafe { method_address(cand.method) }) else {
            logging::warn(
                "team_trials",
                format!(
                    "{}.{} methodPointer is null",
                    cand.class_name, cand.method_name
                ),
            );
            return ModuleStatus::Missing;
        };

        let detour = if cand.is_static {
            team_stadium_result_static_hook as *const () as usize
        } else {
            team_stadium_result_instance_hook as *const () as usize
        };

        match unsafe { install_hook(addr, detour) } {
            Ok(orig) => {
                ORIG_TEAM_STADIUM_RESULT.store(orig, Ordering::Release);
                logging::info(
                    "team_trials",
                    format!(
                        "Hooked {}.{} (static={})",
                        cand.class_name, cand.method_name, cand.is_static
                    ),
                );
                ModuleStatus::Active
            }
            Err(e) => {
                logging::error(
                    "team_trials",
                    format!(
                        "Failed hooking {}.{}: {e}",
                        cand.class_name, cand.method_name
                    ),
                );
                ModuleStatus::HookRejected
            }
        }
    }
}

fn capture_common_response(response: *mut Il2CppObject) {
    if response.is_null() {
        return;
    }

    safe_capture_guard("TeamTrials", || {
        let Some(rt) = runtime() else { return };
        let Ok(_att) = rt.api.attach_current_thread() else {
            return;
        };

        // Temporarily keep `viewer_id` in memory for TrainedCharaCache matching;
        // the background worker redacts all PII before writing JSON to disk.
        let payload = unsafe {
            convert_object_to_value(&rt.api, response, &rt.field_blacklist, &["viewer_id"])
        };

        if let Err(e) = rt.tx.try_send(CaptureEvent::TeamTrials {
            captured_at: Local::now(),
            payload,
        }) {
            logging::warn(
                "team_trials",
                format!("Failed to enqueue TeamTrials event: {e}"),
            );
        }
    });
}

unsafe extern "C" fn team_stadium_result_instance_hook(
    this: *mut Il2CppObject,
    response: *mut Il2CppObject,
    method: *const Il2CppMethod,
) {
    let orig = ORIG_TEAM_STADIUM_RESULT.load(Ordering::Acquire);
    if orig != 0 {
        let orig_fn: TeamStadiumResultCtorFn = unsafe { std::mem::transmute(orig) };
        unsafe { orig_fn(this, response, method) };
    }
    capture_common_response(response);
}

unsafe extern "C" fn team_stadium_result_static_hook(
    response: *mut Il2CppObject,
    method: *const Il2CppMethod,
) {
    let orig = ORIG_TEAM_STADIUM_RESULT.load(Ordering::Acquire);
    if orig != 0 {
        let orig_fn: StaticTeamStadiumResultFn = unsafe { std::mem::transmute(orig) };
        unsafe { orig_fn(response, method) };
    }
    capture_common_response(response);
}
