use super::api::{Il2CppApi, Il2CppArray, Il2CppClass, Il2CppField, Il2CppObject, Il2CppType};
use crate::pipeline::RawTrainedChara;
use crate::pipeline::transform::SeenTrainedCharaFilter;
use serde_json::{Map, Number, Value};
use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, c_void};
use std::sync::{Mutex, OnceLock};
use std::{ptr, slice};

const FIELD_ATTRIBUTE_STATIC: u32 = 0x0010;
const FIELD_ATTRIBUTE_LITERAL: u32 = 0x0040;

const MAX_OBJECT_DEPTH: usize = 50;
const MAX_ARRAY_LENGTH: u32 = 2000;
const MAX_STRING_LEN: usize = 1_000_000;

type EnumEntryMap = HashMap<String, Vec<(i32, String)>>;

static ENUM_CACHE: OnceLock<Mutex<EnumEntryMap>> = OnceLock::new();

fn enum_cache() -> &'static Mutex<EnumEntryMap> {
    ENUM_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

struct ReadCtx<'a> {
    visited: HashSet<usize>,
    blacklist: &'a [String],
    keep_fields: &'a [&'a str],
}

fn is_field_skipped(name: &str, blacklist: &[String], keep_fields: &[&str]) -> bool {
    if keep_fields.contains(&name) {
        return false;
    }
    blacklist.iter().any(|b| b == name)
}

/// # Safety
///
/// `api` and `obj` must be valid pointers for a live IL2CPP object on an attached thread.
pub unsafe fn convert_object_to_value(
    api: &Il2CppApi,
    obj: *mut Il2CppObject,
    blacklist: &[String],
    keep_fields: &[&str],
) -> Value {
    let mut ctx = ReadCtx {
        visited: HashSet::new(),
        blacklist,
        keep_fields,
    };
    unsafe { convert_object_inner(api, obj, 0, &mut ctx) }
}

pub struct BatchReadResult {
    pub entries: Vec<RawTrainedChara>,
    pub skipped: usize,
}

/// # Safety
///
/// `api` and `array_obj` must be valid pointers for a live `TrainedChara[]` array on an attached thread.
pub unsafe fn read_trained_chara_batch(
    api: &Il2CppApi,
    array_obj: *mut Il2CppObject,
    blacklist: &[String],
    seen_filter: Option<&Mutex<SeenTrainedCharaFilter>>,
) -> BatchReadResult {
    if array_obj.is_null() {
        return BatchReadResult {
            entries: Vec::new(),
            skipped: 0,
        };
    }

    let len = unsafe { (api.array_length)(array_obj as *mut Il2CppArray) }.min(MAX_ARRAY_LENGTH);
    let data_start = unsafe { (array_obj as *const u8).add(0x20) as *const *mut Il2CppObject };
    let mut entries = Vec::with_capacity(len as usize);
    let mut skipped = 0usize;

    for idx in 0..len as usize {
        let item = unsafe { *data_start.add(idx) };
        if item.is_null() {
            continue;
        }
        let Some(trained_chara_id) = (unsafe { read_i32_field(api, item, "trained_chara_id") })
        else {
            continue;
        };
        let viewer_id = unsafe { read_i64_field(api, item, "viewer_id") }.unwrap_or(0);

        if let Some(filter_lock) = seen_filter
            && let Ok(guard) = filter_lock.lock()
            && guard.should_skip(viewer_id, trained_chara_id)
        {
            skipped += 1;
            continue;
        }

        let value =
            unsafe { convert_object_to_value(api, item, blacklist, &["succession_history_array"]) };

        if let Some(filter_lock) = seen_filter
            && let Ok(mut guard) = filter_lock.lock()
        {
            guard.mark_seen(viewer_id, trained_chara_id);
        }

        entries.push(RawTrainedChara {
            viewer_id,
            trained_chara_id,
            value,
        });
    }

    BatchReadResult { entries, skipped }
}

unsafe fn find_instance_field(
    api: &Il2CppApi,
    mut klass: *mut Il2CppClass,
    field_name: &str,
) -> *mut Il2CppField {
    while !klass.is_null() {
        let mut iter: *mut c_void = ptr::null_mut();
        loop {
            let field = unsafe { (api.class_get_fields)(klass, &mut iter) };
            if field.is_null() {
                break;
            }
            if unsafe { (api.field_get_flags)(field) } & FIELD_ATTRIBUTE_STATIC != 0 {
                continue;
            }
            let name_ptr = unsafe { (api.field_get_name)(field) };
            if !name_ptr.is_null()
                && unsafe { CStr::from_ptr(name_ptr) }.to_bytes() == field_name.as_bytes()
            {
                return field;
            }
        }
        klass = unsafe { (api.class_get_parent)(klass) };
    }
    ptr::null_mut()
}

unsafe fn field_addr(api: &Il2CppApi, obj: *mut Il2CppObject, field_name: &str) -> *const u8 {
    if obj.is_null() {
        return ptr::null();
    }
    let klass = unsafe { (api.object_get_class)(obj) };
    if klass.is_null() {
        return ptr::null();
    }
    let field = unsafe { find_instance_field(api, klass, field_name) };
    if field.is_null() {
        return ptr::null();
    }
    let offset = unsafe { (api.field_get_offset)(field) };
    unsafe { (obj as *const u8).add(offset) }
}

/// # Safety
///
/// `api` and `obj` must be valid pointers for a live IL2CPP object on an attached thread.
pub unsafe fn read_i32_field(
    api: &Il2CppApi,
    obj: *mut Il2CppObject,
    field_name: &str,
) -> Option<i32> {
    let addr = unsafe { field_addr(api, obj, field_name) };
    (!addr.is_null()).then(|| unsafe { *(addr as *const i32) })
}

/// # Safety
///
/// `api` and `obj` must be valid pointers for a live IL2CPP object on an attached thread.
pub unsafe fn read_i64_field(
    api: &Il2CppApi,
    obj: *mut Il2CppObject,
    field_name: &str,
) -> Option<i64> {
    let addr = unsafe { field_addr(api, obj, field_name) };
    (!addr.is_null()).then(|| unsafe { *(addr as *const i64) })
}

unsafe fn try_decrypt_obscured(
    api: &Il2CppApi,
    struct_ptr: *const u8,
    klass: *mut Il2CppClass,
    class_name: &str,
) -> Option<Value> {
    let mut hidden_off: Option<usize> = None;
    let mut key_off: Option<usize> = None;

    let mut iter: *mut c_void = ptr::null_mut();
    loop {
        let field = unsafe { (api.class_get_fields)(klass, &mut iter) };
        if field.is_null() {
            break;
        }
        if unsafe { (api.field_get_flags)(field) } & FIELD_ATTRIBUTE_STATIC != 0 {
            continue;
        }
        let name_ptr = unsafe { (api.field_get_name)(field) };
        if name_ptr.is_null() {
            continue;
        }
        let name = unsafe { CStr::from_ptr(name_ptr) }.to_string_lossy();
        let offset = unsafe { (api.field_get_offset)(field) };
        if offset < 0x10 {
            continue;
        }
        let raw_offset = offset - 0x10;
        match name.as_ref() {
            "hiddenValue" => hidden_off = Some(raw_offset),
            "currentCryptoKey" => key_off = Some(raw_offset),
            _ => {}
        }
    }

    let (h_off, k_off) = (hidden_off?, key_off?);
    match class_name {
        "ObscuredInt" => {
            let hidden = unsafe { *(struct_ptr.add(h_off) as *const i32) };
            let key = unsafe { *(struct_ptr.add(k_off) as *const i32) };
            Some(Value::Number(Number::from(hidden ^ key)))
        }
        "ObscuredLong" => {
            let hidden = unsafe { *(struct_ptr.add(h_off) as *const i64) };
            let key = unsafe { *(struct_ptr.add(k_off) as *const i64) };
            Some(Value::Number(Number::from(hidden ^ key)))
        }
        "ObscuredBool" => {
            let hidden = unsafe { *(struct_ptr.add(h_off) as *const i32) };
            let key = unsafe { *(struct_ptr.add(k_off) as *const i32) };
            Some(Value::Bool((hidden ^ key) != 0))
        }
        "ObscuredFloat" => {
            let hidden = unsafe { *(struct_ptr.add(h_off) as *const i32) };
            let key = unsafe { *(struct_ptr.add(k_off) as *const i32) };
            let real = f32::from_bits((hidden as u32) ^ (key as u32));
            Number::from_f64(real as f64).map(Value::Number)
        }
        "ObscuredDouble" => {
            let hidden = unsafe { *(struct_ptr.add(h_off) as *const i64) };
            let key = unsafe { *(struct_ptr.add(k_off) as *const i64) };
            let real = f64::from_bits((hidden as u64) ^ (key as u64));
            Number::from_f64(real).map(Value::Number)
        }
        _ => None,
    }
}

unsafe fn resolve_enum_to_string(
    api: &Il2CppApi,
    enum_ptr: *const u8,
    klass: *mut Il2CppClass,
) -> Value {
    let current_val = unsafe { *(enum_ptr as *const i32) };
    let class_name_ptr = unsafe { (api.class_get_name)(klass) };
    if class_name_ptr.is_null() {
        return Value::Number(Number::from(current_val));
    }
    let class_name = unsafe { CStr::from_ptr(class_name_ptr) }
        .to_string_lossy()
        .into_owned();

    if let Ok(mut guard) = enum_cache().lock() {
        let entries = guard.entry(class_name).or_insert_with(|| {
            let mut list = Vec::new();
            let mut iter: *mut c_void = ptr::null_mut();
            loop {
                let field = unsafe { (api.class_get_fields)(klass, &mut iter) };
                if field.is_null() {
                    break;
                }
                let flags = unsafe { (api.field_get_flags)(field) };
                if (flags & FIELD_ATTRIBUTE_STATIC) != 0 && (flags & FIELD_ATTRIBUTE_LITERAL) != 0 {
                    let mut static_val: i32 = 0;
                    unsafe {
                        (api.field_static_get_value)(
                            field,
                            &mut static_val as *mut i32 as *mut c_void,
                        );
                    }
                    let fname_ptr = unsafe { (api.field_get_name)(field) };
                    if !fname_ptr.is_null() {
                        let fname = unsafe { CStr::from_ptr(fname_ptr) }
                            .to_string_lossy()
                            .into_owned();
                        list.push((static_val, fname));
                    }
                }
            }
            list
        });

        if let Some((_, name)) = entries.iter().find(|(v, _)| *v == current_val) {
            return Value::String(name.clone());
        }
    }

    Value::Number(Number::from(current_val))
}

unsafe fn read_value_from_addr(
    api: &Il2CppApi,
    addr: *const u8,
    type_enum: i32,
    ftype: *const Il2CppType,
    depth: usize,
    ctx: &mut ReadCtx<'_>,
) -> Value {
    match type_enum {
        0x2 => Value::Bool(unsafe { *(addr as *const bool) }),
        0x3 => Value::Number(Number::from(unsafe { *(addr as *const u16) })),
        0x4 => Value::Number(Number::from(unsafe { *(addr as *const i8) })),
        0x5 => Value::Number(Number::from(unsafe { *addr })),
        0x6 => Value::Number(Number::from(unsafe { *(addr as *const i16) })),
        0x7 => Value::Number(Number::from(unsafe { *(addr as *const u16) })),
        0x8 => Value::Number(Number::from(unsafe { *(addr as *const i32) })),
        0x9 => Value::Number(Number::from(unsafe { *(addr as *const u32) })),
        0xA => Value::Number(Number::from(unsafe { *(addr as *const i64) })),
        0xB => Value::Number(Number::from(unsafe { *(addr as *const u64) })),
        0xC => Number::from_f64(unsafe { *(addr as *const f32) } as f64)
            .map(Value::Number)
            .unwrap_or(Value::Null),
        0xD => Number::from_f64(unsafe { *(addr as *const f64) })
            .map(Value::Number)
            .unwrap_or(Value::Null),
        0xE | 0x12 | 0x1D | 0x15 => {
            let ptr = unsafe { *(addr as *const *mut Il2CppObject) };
            unsafe { convert_object_inner(api, ptr, depth + 1, ctx) }
        }
        0x11 => {
            if !ftype.is_null() {
                let klass = unsafe { (api.class_from_type)(ftype) };
                if !klass.is_null() {
                    let name_ptr = unsafe { (api.class_get_name)(klass) };
                    let name = if name_ptr.is_null() {
                        String::new()
                    } else {
                        unsafe { CStr::from_ptr(name_ptr) }
                            .to_string_lossy()
                            .into_owned()
                    };

                    if name.starts_with("Obscured")
                        && let Some(val) = unsafe { try_decrypt_obscured(api, addr, klass, &name) }
                    {
                        return val;
                    }
                    if unsafe { (api.class_is_enum)(klass) } {
                        return unsafe { resolve_enum_to_string(api, addr, klass) };
                    }
                    return unsafe { convert_struct_inner(api, addr, klass, depth + 1, ctx) };
                }
            }
            Value::String("UnknownStruct".to_string())
        }
        _ => Value::Number(Number::from(unsafe { *(addr as *const i32) })),
    }
}

unsafe fn convert_struct_inner(
    api: &Il2CppApi,
    struct_ptr: *const u8,
    klass: *mut Il2CppClass,
    depth: usize,
    ctx: &mut ReadCtx<'_>,
) -> Value {
    if depth > MAX_OBJECT_DEPTH {
        return Value::String("<Max Depth>".to_string());
    }

    let mut map = Map::new();
    let mut iter: *mut c_void = ptr::null_mut();
    loop {
        let field = unsafe { (api.class_get_fields)(klass, &mut iter) };
        if field.is_null() {
            break;
        }
        if unsafe { (api.field_get_flags)(field) } & FIELD_ATTRIBUTE_STATIC != 0 {
            continue;
        }
        let name_ptr = unsafe { (api.field_get_name)(field) };
        if name_ptr.is_null() {
            continue;
        }
        let name = unsafe { CStr::from_ptr(name_ptr) }
            .to_string_lossy()
            .into_owned();
        if is_field_skipped(&name, ctx.blacklist, ctx.keep_fields) {
            continue;
        }

        let offset = unsafe { (api.field_get_offset)(field) };
        if offset < 0x10 {
            map.insert(name, Value::String("<Invalid Offset>".to_string()));
            continue;
        }
        let raw_offset = offset - 0x10;
        let field_addr = unsafe { struct_ptr.add(raw_offset) };
        let ftype = unsafe { (api.field_get_type)(field) };
        if ftype.is_null() {
            continue;
        }
        let type_enum = unsafe { (api.type_get_type)(ftype) };

        let val = unsafe { read_value_from_addr(api, field_addr, type_enum, ftype, depth, ctx) };
        map.insert(name, val);
    }

    Value::Object(map)
}

unsafe fn convert_object_inner(
    api: &Il2CppApi,
    obj: *mut Il2CppObject,
    depth: usize,
    ctx: &mut ReadCtx<'_>,
) -> Value {
    if obj.is_null() {
        return Value::Null;
    }

    let obj_addr = obj as usize;
    if ctx.visited.contains(&obj_addr) {
        return Value::String(format!("<Cycle: {obj_addr:#x}>"));
    }
    if depth > MAX_OBJECT_DEPTH {
        return Value::String("<Max Depth>".to_string());
    }
    ctx.visited.insert(obj_addr);

    let klass = unsafe { (api.object_get_class)(obj) };
    if klass.is_null() {
        ctx.visited.remove(&obj_addr);
        return Value::Null;
    }

    let class_name_ptr = unsafe { (api.class_get_name)(klass) };
    let class_name = if class_name_ptr.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(class_name_ptr) }
            .to_string_lossy()
            .into_owned()
    };

    if class_name.ends_with("[]") {
        let len = unsafe { (api.array_length)(obj as *mut Il2CppArray) };
        let data_start = unsafe { (obj as *const u8).add(0x20) };

        if len > MAX_ARRAY_LENGTH {
            ctx.visited.remove(&obj_addr);
            return Value::String(format!("<Array len={len} (Truncated)>"));
        }

        if class_name == "Int32[]" || class_name == "System.Int32[]" {
            let items = unsafe { slice::from_raw_parts(data_start as *const i32, len as usize) };
            ctx.visited.remove(&obj_addr);
            return Value::Array(
                items
                    .iter()
                    .map(|v| Value::Number(Number::from(*v)))
                    .collect(),
            );
        }
        if class_name == "Single[]" || class_name == "System.Single[]" {
            let items = unsafe { slice::from_raw_parts(data_start as *const f32, len as usize) };
            ctx.visited.remove(&obj_addr);
            return Value::Array(
                items
                    .iter()
                    .map(|v| {
                        Number::from_f64(*v as f64)
                            .map(Value::Number)
                            .unwrap_or(Value::Null)
                    })
                    .collect(),
            );
        }
        if class_name == "Byte[]" || class_name == "System.Byte[]" {
            let items = unsafe { slice::from_raw_parts(data_start, len as usize) };
            ctx.visited.remove(&obj_addr);
            return Value::Array(
                items
                    .iter()
                    .map(|v| Value::Number(Number::from(*v)))
                    .collect(),
            );
        }
        if class_name == "Boolean[]" || class_name == "System.Boolean[]" {
            let items = unsafe { slice::from_raw_parts(data_start as *const bool, len as usize) };
            ctx.visited.remove(&obj_addr);
            return Value::Array(items.iter().map(|v| Value::Bool(*v)).collect());
        }

        let elem_class = unsafe { (api.class_get_element_class)(klass) };
        if !elem_class.is_null() {
            let is_value_type = unsafe { (api.class_is_valuetype)(elem_class) };
            if !is_value_type {
                let mut vec = Vec::with_capacity(len as usize);
                for i in 0..len as usize {
                    let elem_ptr = unsafe { *(data_start as *const *mut Il2CppObject).add(i) };
                    vec.push(unsafe { convert_object_inner(api, elem_ptr, depth + 1, ctx) });
                }
                ctx.visited.remove(&obj_addr);
                return Value::Array(vec);
            } else {
                let mut align = 0u32;
                let stride = unsafe { (api.class_value_size)(elem_class, &mut align) };
                if stride > 0 {
                    let elem_name_ptr = unsafe { (api.class_get_name)(elem_class) };
                    let elem_name = if elem_name_ptr.is_null() {
                        String::new()
                    } else {
                        unsafe { CStr::from_ptr(elem_name_ptr) }
                            .to_string_lossy()
                            .into_owned()
                    };
                    let is_enum = unsafe { (api.class_is_enum)(elem_class) };
                    let mut vec = Vec::with_capacity(len as usize);
                    for i in 0..len as usize {
                        let elem_ptr = unsafe { data_start.add(i * (stride as usize)) };
                        let val = if is_enum {
                            unsafe { resolve_enum_to_string(api, elem_ptr, elem_class) }
                        } else if elem_name.starts_with("Obscured") {
                            unsafe { try_decrypt_obscured(api, elem_ptr, elem_class, &elem_name) }
                                .unwrap_or_else(|| unsafe {
                                    convert_struct_inner(api, elem_ptr, elem_class, depth + 1, ctx)
                                })
                        } else {
                            unsafe {
                                convert_struct_inner(api, elem_ptr, elem_class, depth + 1, ctx)
                            }
                        };
                        vec.push(val);
                    }
                    ctx.visited.remove(&obj_addr);
                    return Value::Array(vec);
                }
            }
        }
    }

    if class_name == "String" {
        let len_raw = unsafe { *((obj as *const u8).add(0x10) as *const i32) };
        ctx.visited.remove(&obj_addr);
        if len_raw > 0 && (len_raw as usize) <= MAX_STRING_LEN {
            let chars_ptr = unsafe { (obj as *const u8).add(0x14) as *const u16 };
            let slice = unsafe { slice::from_raw_parts(chars_ptr, len_raw as usize) };
            return Value::String(String::from_utf16_lossy(slice));
        }
        return Value::String(String::new());
    }

    let mut map = Map::new();
    let mut current_class = klass;
    while !current_class.is_null() {
        let mut iter: *mut c_void = ptr::null_mut();
        loop {
            let field = unsafe { (api.class_get_fields)(current_class, &mut iter) };
            if field.is_null() {
                break;
            }
            if unsafe { (api.field_get_flags)(field) } & FIELD_ATTRIBUTE_STATIC != 0 {
                continue;
            }
            let name_ptr = unsafe { (api.field_get_name)(field) };
            if name_ptr.is_null() {
                continue;
            }
            let name = unsafe { CStr::from_ptr(name_ptr) }
                .to_string_lossy()
                .into_owned();
            if is_field_skipped(&name, ctx.blacklist, ctx.keep_fields) {
                continue;
            }

            let offset = unsafe { (api.field_get_offset)(field) };
            let ftype = unsafe { (api.field_get_type)(field) };
            if ftype.is_null() {
                continue;
            }
            let type_enum = unsafe { (api.type_get_type)(ftype) };
            let field_addr = unsafe { (obj as *const u8).add(offset) };
            let val =
                unsafe { read_value_from_addr(api, field_addr, type_enum, ftype, depth, ctx) };
            map.insert(name, val);
        }

        current_class = unsafe { (api.class_get_parent)(current_class) };
        if !current_class.is_null() {
            let p_ptr = unsafe { (api.class_get_name)(current_class) };
            if !p_ptr.is_null() {
                let p_name = unsafe { CStr::from_ptr(p_ptr) }.to_string_lossy();
                if p_name == "Object" || p_name == "ValueType" {
                    break;
                }
            }
        }
    }

    ctx.visited.remove(&obj_addr);
    Value::Object(map)
}
