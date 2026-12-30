use super::api::{
    Il2CppApi, Il2CppClass, Il2CppImage, Il2CppMethod, MAX_ASSEMBLIES, MAX_CLASSES_PER_IMAGE,
};
use std::ffi::{CStr, c_void};
use std::ptr;

const METHOD_ATTRIBUTE_STATIC: u32 = 0x0010;

pub struct MethodCandidate {
    pub method: *const Il2CppMethod,
    pub class_name: String,
    pub method_name: String,
    pub is_static: bool,
}

/// # Safety
///
/// `api` must contain valid IL2CPP function pointers for the active domain.
pub unsafe fn find_target_image(api: &Il2CppApi) -> Option<*const Il2CppImage> {
    let domain = unsafe { (api.domain_get)() };
    if domain.is_null() {
        return None;
    }

    let mut count = 0usize;
    let assemblies = unsafe { (api.domain_get_assemblies)(domain, &mut count) };
    if assemblies.is_null() || count > MAX_ASSEMBLIES {
        return None;
    }

    let preferred = [
        "umamusume.dll",
        "umamusume",
        "Assembly-CSharp.dll",
        "Assembly-CSharp",
        "Gallop.dll",
        "Gallop",
    ];
    for target in preferred {
        for i in 0..count {
            let assembly = unsafe { *assemblies.add(i) };
            if assembly.is_null() {
                continue;
            }
            let image = unsafe { (api.assembly_get_image)(assembly) };
            if image.is_null() {
                continue;
            }
            let name_ptr = unsafe { (api.image_get_name)(image) };
            if name_ptr.is_null() {
                continue;
            }
            let name = unsafe { CStr::from_ptr(name_ptr) }.to_string_lossy();
            if name.eq_ignore_ascii_case(target) {
                return Some(image);
            }
        }
    }

    None
}

/// # Safety
///
/// `method` must be null or point to a valid `MethodInfo` whose first field is `methodPointer`.
pub unsafe fn method_address(method: *const Il2CppMethod) -> Option<usize> {
    if method.is_null() {
        return None;
    }
    let addr = unsafe { *(method as *const usize) };
    (addr != 0).then_some(addr)
}

/// # Safety
///
/// `api` and `method` must be valid pointers for the live IL2CPP domain.
pub unsafe fn method_is_static(api: &Il2CppApi, method: *const Il2CppMethod) -> bool {
    if method.is_null() {
        return false;
    }
    let mut impl_flags = 0u32;
    let flags = unsafe { (api.method_get_flags)(method, &mut impl_flags) };
    (flags & METHOD_ATTRIBUTE_STATIC) != 0
}

/// # Safety
///
/// `api` and `image` must be valid pointers for the live IL2CPP domain.
pub unsafe fn find_class(
    api: &Il2CppApi,
    image: *const Il2CppImage,
    namespace: &CStr,
    class_name: &CStr,
) -> *mut Il2CppClass {
    if image.is_null() {
        return ptr::null_mut();
    }
    unsafe { (api.class_from_name)(image, namespace.as_ptr(), class_name.as_ptr()) }
}

/// # Safety
///
/// `api` and `klass` must be valid pointers for the live IL2CPP domain.
pub unsafe fn find_method_by_name(
    api: &Il2CppApi,
    klass: *mut Il2CppClass,
    method_name: &CStr,
    arg_count: i32,
) -> *const Il2CppMethod {
    if klass.is_null() {
        return ptr::null();
    }
    unsafe { (api.class_get_method_from_name)(klass, method_name.as_ptr(), arg_count) }
}

/// # Safety
///
/// `api` and `image` must be valid pointers for the live IL2CPP domain.
pub unsafe fn find_methods_by_param_type(
    api: &Il2CppApi,
    image: *const Il2CppImage,
    param_substr: &str,
) -> Vec<MethodCandidate> {
    let mut results = Vec::new();
    if image.is_null() {
        return results;
    }

    let class_count = unsafe { (api.image_get_class_count)(image) };
    if class_count > MAX_CLASSES_PER_IMAGE {
        return results;
    }

    for i in 0..class_count {
        let klass = unsafe { (api.image_get_class)(image, i) } as *mut Il2CppClass;
        if klass.is_null() {
            continue;
        }
        let class_name_ptr = unsafe { (api.class_get_name)(klass) };
        if class_name_ptr.is_null() {
            continue;
        }
        let class_name = unsafe { CStr::from_ptr(class_name_ptr) }
            .to_string_lossy()
            .into_owned();

        let mut iter: *mut c_void = ptr::null_mut();
        loop {
            let method = unsafe { (api.class_get_methods)(klass, &mut iter) };
            if method.is_null() {
                break;
            }
            let param_count = unsafe { (api.method_get_param_count)(method) };
            let mut matched = false;
            for p_idx in 0..param_count {
                let p_type = unsafe { (api.method_get_param)(method, p_idx) };
                if p_type.is_null() {
                    continue;
                }
                let p_class = unsafe { (api.class_from_type)(p_type) };
                if p_class.is_null() {
                    continue;
                }
                let p_name_ptr = unsafe { (api.class_get_name)(p_class) };
                if p_name_ptr.is_null() {
                    continue;
                }
                let p_name = unsafe { CStr::from_ptr(p_name_ptr) }.to_string_lossy();
                if p_name.contains(param_substr) {
                    matched = true;
                    break;
                }
            }

            if matched {
                let method_name_ptr = unsafe { (api.method_get_name)(method) };
                let method_name = if method_name_ptr.is_null() {
                    String::new()
                } else {
                    unsafe { CStr::from_ptr(method_name_ptr) }
                        .to_string_lossy()
                        .into_owned()
                };
                results.push(MethodCandidate {
                    method,
                    class_name: class_name.clone(),
                    method_name,
                    is_static: unsafe { method_is_static(api, method) },
                });
            }
        }
    }

    results
}
