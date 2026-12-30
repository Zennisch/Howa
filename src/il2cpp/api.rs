use super::symbol_resolver::ResolvedSymbols;
use std::ffi::{CStr, c_char, c_void};
use std::fmt;
use std::ptr::NonNull;

pub const MAX_ASSEMBLIES: usize = 4_096;
pub const MAX_CLASSES_PER_IMAGE: usize = 1_000_000;

#[repr(C)]
pub struct Il2CppDomain {
    _private: [u8; 0],
}
#[repr(C)]
pub struct Il2CppAssembly {
    _private: [u8; 0],
}
#[repr(C)]
pub struct Il2CppImage {
    _private: [u8; 0],
}
#[repr(C)]
pub struct Il2CppClass {
    _private: [u8; 0],
}
#[repr(C)]
pub struct Il2CppMethod {
    _private: [u8; 0],
}
#[repr(C)]
pub struct Il2CppField {
    _private: [u8; 0],
}
#[repr(C)]
pub struct Il2CppType {
    _private: [u8; 0],
}
#[repr(C)]
pub struct Il2CppObject {
    _private: [u8; 0],
}
#[repr(C)]
pub struct Il2CppArray {
    _private: [u8; 0],
}
#[repr(C)]
pub struct Il2CppThread {
    _private: [u8; 0],
}

pub type DomainGetFn = unsafe extern "C" fn() -> *mut Il2CppDomain;
pub type DomainGetAssembliesFn =
    unsafe extern "C" fn(*const Il2CppDomain, *mut usize) -> *mut *const Il2CppAssembly;
pub type AssemblyGetImageFn = unsafe extern "C" fn(*const Il2CppAssembly) -> *const Il2CppImage;
pub type ImageGetNameFn = unsafe extern "C" fn(*const Il2CppImage) -> *const c_char;
pub type ImageGetClassCountFn = unsafe extern "C" fn(*const Il2CppImage) -> usize;
pub type ImageGetClassFn = unsafe extern "C" fn(*const Il2CppImage, usize) -> *const Il2CppClass;
pub type ClassFromNameFn =
    unsafe extern "C" fn(*const Il2CppImage, *const c_char, *const c_char) -> *mut Il2CppClass;
pub type ClassGetNameFn = unsafe extern "C" fn(*mut Il2CppClass) -> *const c_char;
pub type ClassGetNamespaceFn = unsafe extern "C" fn(*mut Il2CppClass) -> *const c_char;
pub type ClassGetParentFn = unsafe extern "C" fn(*mut Il2CppClass) -> *mut Il2CppClass;
pub type ClassGetDeclaringTypeFn = unsafe extern "C" fn(*mut Il2CppClass) -> *mut Il2CppClass;
pub type ClassGetMethodsFn =
    unsafe extern "C" fn(*mut Il2CppClass, *mut *mut c_void) -> *const Il2CppMethod;
pub type ClassGetMethodFromNameFn =
    unsafe extern "C" fn(*mut Il2CppClass, *const c_char, i32) -> *const Il2CppMethod;
pub type ClassGetFieldsFn =
    unsafe extern "C" fn(*mut Il2CppClass, *mut *mut c_void) -> *mut Il2CppField;
pub type ClassFromTypeFn = unsafe extern "C" fn(*const Il2CppType) -> *mut Il2CppClass;
pub type ClassIsEnumFn = unsafe extern "C" fn(*mut Il2CppClass) -> bool;
pub type ClassIsValueTypeFn = unsafe extern "C" fn(*mut Il2CppClass) -> bool;
pub type ClassValueSizeFn = unsafe extern "C" fn(*mut Il2CppClass, *mut u32) -> i32;
pub type ClassGetElementClassFn = unsafe extern "C" fn(*mut Il2CppClass) -> *mut Il2CppClass;
pub type MethodGetNameFn = unsafe extern "C" fn(*const Il2CppMethod) -> *const c_char;
pub type MethodGetParamCountFn = unsafe extern "C" fn(*const Il2CppMethod) -> u32;
pub type MethodGetParamFn = unsafe extern "C" fn(*const Il2CppMethod, u32) -> *const Il2CppType;
pub type MethodGetReturnTypeFn = unsafe extern "C" fn(*const Il2CppMethod) -> *const Il2CppType;
pub type MethodGetFlagsFn = unsafe extern "C" fn(*const Il2CppMethod, *mut u32) -> u32;
pub type TypeGetTypeFn = unsafe extern "C" fn(*const Il2CppType) -> i32;
pub type FieldGetNameFn = unsafe extern "C" fn(*mut Il2CppField) -> *const c_char;
pub type FieldGetTypeFn = unsafe extern "C" fn(*mut Il2CppField) -> *const Il2CppType;
pub type FieldGetOffsetFn = unsafe extern "C" fn(*mut Il2CppField) -> usize;
pub type FieldGetFlagsFn = unsafe extern "C" fn(*mut Il2CppField) -> u32;
pub type FieldStaticGetValueFn = unsafe extern "C" fn(*mut Il2CppField, *mut c_void);
pub type ObjectGetClassFn = unsafe extern "C" fn(*mut Il2CppObject) -> *mut Il2CppClass;
pub type ArrayLengthFn = unsafe extern "C" fn(*mut Il2CppArray) -> u32;
pub type ThreadCurrentFn = unsafe extern "C" fn() -> *mut Il2CppThread;
pub type ThreadAttachFn = unsafe extern "C" fn(*mut Il2CppDomain) -> *mut Il2CppThread;
pub type ThreadDetachFn = unsafe extern "C" fn(*mut Il2CppThread);

#[derive(Clone, Copy)]
pub struct Il2CppApi {
    pub domain_get: DomainGetFn,
    pub domain_get_assemblies: DomainGetAssembliesFn,
    pub assembly_get_image: AssemblyGetImageFn,
    pub image_get_name: ImageGetNameFn,
    pub image_get_class_count: ImageGetClassCountFn,
    pub image_get_class: ImageGetClassFn,
    pub class_from_name: ClassFromNameFn,
    pub class_get_name: ClassGetNameFn,
    pub class_get_namespace: ClassGetNamespaceFn,
    pub class_get_parent: ClassGetParentFn,
    pub class_get_declaring_type: ClassGetDeclaringTypeFn,
    pub class_get_methods: ClassGetMethodsFn,
    pub class_get_method_from_name: ClassGetMethodFromNameFn,
    pub class_get_fields: ClassGetFieldsFn,
    pub class_from_type: ClassFromTypeFn,
    pub class_is_enum: ClassIsEnumFn,
    pub class_is_valuetype: ClassIsValueTypeFn,
    pub class_value_size: ClassValueSizeFn,
    pub class_get_element_class: ClassGetElementClassFn,
    pub method_get_name: MethodGetNameFn,
    pub method_get_param_count: MethodGetParamCountFn,
    pub method_get_param: MethodGetParamFn,
    pub method_get_return_type: MethodGetReturnTypeFn,
    pub method_get_flags: MethodGetFlagsFn,
    pub type_get_type: TypeGetTypeFn,
    pub field_get_name: FieldGetNameFn,
    pub field_get_type: FieldGetTypeFn,
    pub field_get_offset: FieldGetOffsetFn,
    pub field_get_flags: FieldGetFlagsFn,
    pub field_static_get_value: FieldStaticGetValueFn,
    pub object_get_class: ObjectGetClassFn,
    pub array_length: ArrayLengthFn,
    pub thread_current: ThreadCurrentFn,
    pub thread_attach: ThreadAttachFn,
    pub thread_detach: ThreadDetachFn,
}

#[derive(Debug)]
pub enum ApiError {
    MissingSymbol(&'static str),
    Unavailable(&'static str),
    InvalidCount {
        what: &'static str,
        count: usize,
        maximum: usize,
    },
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingSymbol(s) => write!(f, "missing IL2CPP symbol: {s}"),
            Self::Unavailable(w) => write!(f, "IL2CPP unavailable: {w}"),
            Self::InvalidCount {
                what,
                count,
                maximum,
            } => write!(f, "invalid {what} count {count} (max {maximum})"),
        }
    }
}

#[must_use = "ThreadAttachment must remain alive while calling IL2CPP"]
pub struct ThreadAttachment {
    thread: NonNull<Il2CppThread>,
    detach: Option<ThreadDetachFn>,
}

impl Drop for ThreadAttachment {
    fn drop(&mut self) {
        if let Some(detach) = self.detach {
            unsafe { detach(self.thread.as_ptr()) };
        }
    }
}

impl Il2CppApi {
    #[cfg(windows)]
    pub fn from_module(
        game_assembly_handle: usize,
        symbols: &ResolvedSymbols,
    ) -> Result<Self, ApiError> {
        use windows::Win32::Foundation::HMODULE;
        use windows::Win32::System::LibraryLoader::GetProcAddress;
        use windows::core::PCSTR;

        let h_mod = HMODULE(game_assembly_handle as *mut _);
        Self::resolve_with(|canonical| {
            let export_name = symbols.resolve_export_name(canonical)?;
            unsafe { GetProcAddress(h_mod, PCSTR(export_name.as_ptr().cast())) }
                .map(|f| f as *mut c_void)
        })
    }

    pub fn resolve_with<F>(mut resolve: F) -> Result<Self, ApiError>
    where
        F: FnMut(&'static str) -> Option<*mut c_void>,
    {
        macro_rules! sym {
            ($name:literal, $ty:ty) => {{
                let ptr = resolve($name).ok_or(ApiError::MissingSymbol($name))?;
                if ptr.is_null() {
                    return Err(ApiError::MissingSymbol($name));
                }
                unsafe { std::mem::transmute::<*mut c_void, $ty>(ptr) }
            }};
        }

        Ok(Self {
            domain_get: sym!("il2cpp_domain_get", DomainGetFn),
            domain_get_assemblies: sym!("il2cpp_domain_get_assemblies", DomainGetAssembliesFn),
            assembly_get_image: sym!("il2cpp_assembly_get_image", AssemblyGetImageFn),
            image_get_name: sym!("il2cpp_image_get_name", ImageGetNameFn),
            image_get_class_count: sym!("il2cpp_image_get_class_count", ImageGetClassCountFn),
            image_get_class: sym!("il2cpp_image_get_class", ImageGetClassFn),
            class_from_name: sym!("il2cpp_class_from_name", ClassFromNameFn),
            class_get_name: sym!("il2cpp_class_get_name", ClassGetNameFn),
            class_get_namespace: sym!("il2cpp_class_get_namespace", ClassGetNamespaceFn),
            class_get_parent: sym!("il2cpp_class_get_parent", ClassGetParentFn),
            class_get_declaring_type: sym!(
                "il2cpp_class_get_declaring_type",
                ClassGetDeclaringTypeFn
            ),
            class_get_methods: sym!("il2cpp_class_get_methods", ClassGetMethodsFn),
            class_get_method_from_name: sym!(
                "il2cpp_class_get_method_from_name",
                ClassGetMethodFromNameFn
            ),
            class_get_fields: sym!("il2cpp_class_get_fields", ClassGetFieldsFn),
            class_from_type: sym!("il2cpp_class_from_type", ClassFromTypeFn),
            class_is_enum: sym!("il2cpp_class_is_enum", ClassIsEnumFn),
            class_is_valuetype: sym!("il2cpp_class_is_valuetype", ClassIsValueTypeFn),
            class_value_size: sym!("il2cpp_class_value_size", ClassValueSizeFn),
            class_get_element_class: sym!("il2cpp_class_get_element_class", ClassGetElementClassFn),
            method_get_name: sym!("il2cpp_method_get_name", MethodGetNameFn),
            method_get_param_count: sym!("il2cpp_method_get_param_count", MethodGetParamCountFn),
            method_get_param: sym!("il2cpp_method_get_param", MethodGetParamFn),
            method_get_return_type: sym!("il2cpp_method_get_return_type", MethodGetReturnTypeFn),
            method_get_flags: sym!("il2cpp_method_get_flags", MethodGetFlagsFn),
            type_get_type: sym!("il2cpp_type_get_type", TypeGetTypeFn),
            field_get_name: sym!("il2cpp_field_get_name", FieldGetNameFn),
            field_get_type: sym!("il2cpp_field_get_type", FieldGetTypeFn),
            field_get_offset: sym!("il2cpp_field_get_offset", FieldGetOffsetFn),
            field_get_flags: sym!("il2cpp_field_get_flags", FieldGetFlagsFn),
            field_static_get_value: sym!("il2cpp_field_static_get_value", FieldStaticGetValueFn),
            object_get_class: sym!("il2cpp_object_get_class", ObjectGetClassFn),
            array_length: sym!("il2cpp_array_length", ArrayLengthFn),
            thread_current: sym!("il2cpp_thread_current", ThreadCurrentFn),
            thread_attach: sym!("il2cpp_thread_attach", ThreadAttachFn),
            thread_detach: sym!("il2cpp_thread_detach", ThreadDetachFn),
        })
    }

    pub fn attach_current_thread(&self) -> Result<ThreadAttachment, ApiError> {
        let current = unsafe { (self.thread_current)() };
        if let Some(thread) = NonNull::new(current) {
            return Ok(ThreadAttachment {
                thread,
                detach: None,
            });
        }

        let domain = unsafe { (self.domain_get)() };
        let domain = NonNull::new(domain).ok_or(ApiError::Unavailable("domain"))?;
        let thread = unsafe { (self.thread_attach)(domain.as_ptr()) };
        let thread = NonNull::new(thread).ok_or(ApiError::Unavailable("thread_attach"))?;
        Ok(ThreadAttachment {
            thread,
            detach: Some(self.thread_detach),
        })
    }

    pub fn enumerate_assemblies(&self) -> Result<Vec<(String, usize)>, ApiError> {
        let domain = unsafe { (self.domain_get)() };
        if domain.is_null() {
            return Err(ApiError::Unavailable("domain"));
        }

        let mut count = 0usize;
        let assemblies = unsafe { (self.domain_get_assemblies)(domain, &mut count) };
        if count > MAX_ASSEMBLIES {
            return Err(ApiError::InvalidCount {
                what: "assembly",
                count,
                maximum: MAX_ASSEMBLIES,
            });
        }
        if count > 0 && assemblies.is_null() {
            return Err(ApiError::Unavailable("assembly_list"));
        }

        let mut result = Vec::with_capacity(count);
        for i in 0..count {
            let assembly = unsafe { *assemblies.add(i) };
            if assembly.is_null() {
                continue;
            }
            let image = unsafe { (self.assembly_get_image)(assembly) };
            if image.is_null() {
                continue;
            }
            let name_ptr = unsafe { (self.image_get_name)(image) };
            if name_ptr.is_null() {
                continue;
            }
            let name = unsafe { CStr::from_ptr(name_ptr) }
                .to_string_lossy()
                .into_owned();
            let class_count = unsafe { (self.image_get_class_count)(image) };
            if class_count > MAX_CLASSES_PER_IMAGE {
                return Err(ApiError::InvalidCount {
                    what: "class",
                    count: class_count,
                    maximum: MAX_CLASSES_PER_IMAGE,
                });
            }
            result.push((name, class_count));
        }

        Ok(result)
    }
}
