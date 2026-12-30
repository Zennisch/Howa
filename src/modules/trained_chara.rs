use super::{CaptureModule, ModuleStatus, runtime};
use crate::config::HowaConfig;
use crate::hook::engine::{install_hook, safe_capture_guard};
use crate::il2cpp::api::{Il2CppApi, Il2CppImage, Il2CppMethod, Il2CppObject};
use crate::il2cpp::metadata::{
    find_class, find_method_by_name, find_methods_by_param_type, method_address, method_is_static,
};
use crate::il2cpp::reader::read_trained_chara_batch;
use crate::logging;
use crate::pipeline::CaptureEvent;
use crate::pipeline::transform::SeenTrainedCharaFilter;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

static ORIG_UPDATE_ALL: AtomicUsize = AtomicUsize::new(0);
static ORIG_SET_TRAINED_CHARA_DATA: AtomicUsize = AtomicUsize::new(0);
static SEEN_UPDATE_ALL_IDS: OnceLock<Mutex<SeenTrainedCharaFilter>> = OnceLock::new();

fn seen_update_all_filter() -> &'static Mutex<SeenTrainedCharaFilter> {
    SEEN_UPDATE_ALL_IDS.get_or_init(|| Mutex::new(SeenTrainedCharaFilter::default()))
}

type InstanceArrayFn =
    unsafe extern "C" fn(*mut Il2CppObject, *mut Il2CppObject, *const Il2CppMethod);
type StaticArrayFn = unsafe extern "C" fn(*mut Il2CppObject, *const Il2CppMethod);

pub struct TrainedCharaCacheModule;

impl CaptureModule for TrainedCharaCacheModule {
    fn id(&self) -> &'static str {
        "trained_chara_cache"
    }

    fn is_enabled(&self, config: &HowaConfig) -> bool {
        config.modules.team_trials && config.modules.enrich_trained_chara
    }

    unsafe fn install(&self, api: &Il2CppApi, image: *const Il2CppImage) -> ModuleStatus {
        let mut active_count = 0usize;

        // 1. Hook WorkTrainedCharaData.UpdateAll(TrainedChara[])
        let candidates = unsafe { find_methods_by_param_type(api, image, "TrainedChara[]") };
        let update_all = candidates.iter().find(|c| {
            c.class_name.contains("WorkTrainedCharaData") && c.method_name.contains("UpdateAll")
        });

        if let Some(cand) = update_all {
            if let Some(addr) = unsafe { method_address(cand.method) } {
                let detour = if cand.is_static {
                    update_all_static_hook as *const () as usize
                } else {
                    update_all_instance_hook as *const () as usize
                };
                match unsafe { install_hook(addr, detour) } {
                    Ok(orig) => {
                        ORIG_UPDATE_ALL.store(orig, Ordering::Release);
                        active_count += 1;
                        logging::info(
                            "trained_chara",
                            format!(
                                "Hooked {}.{} (static={})",
                                cand.class_name, cand.method_name, cand.is_static
                            ),
                        );
                    }
                    Err(e) => {
                        logging::warn(
                            "trained_chara",
                            format!(
                                "Failed hooking {}.{}: {e}",
                                cand.class_name, cand.method_name
                            ),
                        );
                    }
                }
            }
        } else {
            logging::warn(
                "trained_chara",
                "No WorkTrainedCharaData.UpdateAll candidate found",
            );
        }

        // 2. Hook Gallop.RaceUtil.SetTrainedCharaData(TrainedChara[])
        let race_util = unsafe { find_class(api, image, c"Gallop", c"RaceUtil") };
        let set_method = unsafe { find_method_by_name(api, race_util, c"SetTrainedCharaData", 1) };
        if let Some(addr) = unsafe { method_address(set_method) } {
            let is_static = unsafe { method_is_static(api, set_method) };
            let detour = if is_static {
                set_trained_chara_static_hook as *const () as usize
            } else {
                set_trained_chara_instance_hook as *const () as usize
            };
            match unsafe { install_hook(addr, detour) } {
                Ok(orig) => {
                    ORIG_SET_TRAINED_CHARA_DATA.store(orig, Ordering::Release);
                    active_count += 1;
                    logging::info(
                        "trained_chara",
                        format!("Hooked Gallop.RaceUtil.SetTrainedCharaData (static={is_static})"),
                    );
                }
                Err(e) => {
                    logging::warn(
                        "trained_chara",
                        format!("Failed hooking RaceUtil.SetTrainedCharaData: {e}"),
                    );
                }
            }
        } else {
            logging::warn(
                "trained_chara",
                "Gallop.RaceUtil.SetTrainedCharaData not found",
            );
        }

        match active_count {
            2 => ModuleStatus::Active,
            1 => ModuleStatus::Degraded,
            _ => ModuleStatus::Missing,
        }
    }
}

fn capture_trained_chara_array(
    source: &'static str,
    arr: *mut Il2CppObject,
    use_seen_filter: bool,
) {
    if arr.is_null() {
        return;
    }
    safe_capture_guard(source, || {
        let Some(rt) = runtime() else { return };
        let Ok(_att) = rt.api.attach_current_thread() else {
            return;
        };
        let filter = use_seen_filter.then(seen_update_all_filter);
        let batch = unsafe { read_trained_chara_batch(&rt.api, arr, &rt.field_blacklist, filter) };
        if !batch.entries.is_empty() || batch.skipped > 0 {
            let new_keys: Vec<(i64, i32)> = if use_seen_filter {
                batch
                    .entries
                    .iter()
                    .map(|e| (e.viewer_id, e.trained_chara_id))
                    .collect()
            } else {
                Vec::new()
            };

            match rt.tx.try_send(CaptureEvent::TrainedCharaBatch {
                source,
                entries: batch.entries,
                skipped: batch.skipped,
            }) {
                Ok(()) => {
                    if let Some(filter_lock) = filter
                        && !new_keys.is_empty()
                        && let Ok(mut guard) = filter_lock.lock()
                    {
                        for (viewer_id, trained_chara_id) in new_keys {
                            guard.mark_seen(viewer_id, trained_chara_id);
                        }
                    }
                }
                Err(e) => {
                    logging::warn(
                        "trained_chara",
                        format!("Failed to enqueue {source} batch: {e}"),
                    );
                }
            }
        }
    });
}

unsafe extern "C" fn update_all_instance_hook(
    this: *mut Il2CppObject,
    arr: *mut Il2CppObject,
    method: *const Il2CppMethod,
) {
    let orig = ORIG_UPDATE_ALL.load(Ordering::Acquire);
    if orig != 0 {
        let orig_fn: InstanceArrayFn = unsafe { std::mem::transmute(orig) };
        unsafe { orig_fn(this, arr, method) };
    }
    capture_trained_chara_array("WorkTrainedCharaData.UpdateAll", arr, true);
}

unsafe extern "C" fn update_all_static_hook(arr: *mut Il2CppObject, method: *const Il2CppMethod) {
    let orig = ORIG_UPDATE_ALL.load(Ordering::Acquire);
    if orig != 0 {
        let orig_fn: StaticArrayFn = unsafe { std::mem::transmute(orig) };
        unsafe { orig_fn(arr, method) };
    }
    capture_trained_chara_array("WorkTrainedCharaData.UpdateAll", arr, true);
}

unsafe extern "C" fn set_trained_chara_static_hook(
    arr: *mut Il2CppObject,
    method: *const Il2CppMethod,
) {
    let orig = ORIG_SET_TRAINED_CHARA_DATA.load(Ordering::Acquire);
    if orig != 0 {
        let orig_fn: StaticArrayFn = unsafe { std::mem::transmute(orig) };
        unsafe { orig_fn(arr, method) };
    }
    capture_trained_chara_array("RaceUtil.SetTrainedCharaData", arr, false);
}

unsafe extern "C" fn set_trained_chara_instance_hook(
    this: *mut Il2CppObject,
    arr: *mut Il2CppObject,
    method: *const Il2CppMethod,
) {
    let orig = ORIG_SET_TRAINED_CHARA_DATA.load(Ordering::Acquire);
    if orig != 0 {
        let orig_fn: InstanceArrayFn = unsafe { std::mem::transmute(orig) };
        unsafe { orig_fn(this, arr, method) };
    }
    capture_trained_chara_array("RaceUtil.SetTrainedCharaData", arr, false);
}
