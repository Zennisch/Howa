use super::symbols_list::SYMBOL_LIST;
use pelite::pe64::{Pe, PeFile};
use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, CString};
use std::path::{Path, PathBuf};

pub const KNOWN_START_RVA: u32 = 0x782c92;
const FIRST_STRIDE: u32 = 0x28;
const NEXT_STRIDE: u32 = 0x26;
const MIN_ORIG_UNITY_PLAYER_BYTES: u64 = 10 * 1024 * 1024;
const ANCHOR_SYMBOLS: &[&str] = &[
    "il2cpp_init",
    "il2cpp_domain_get",
    "il2cpp_class_from_name",
    "il2cpp_class_get_methods",
    "il2cpp_thread_attach",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolutionTier {
    DirectExport,
    KnownRva,
    PatternScan,
}

impl ResolutionTier {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DirectExport => "DirectExport",
            Self::KnownRva => "KnownRva",
            Self::PatternScan => "PatternScan",
        }
    }
}

pub struct ResolvedSymbols {
    tier: ResolutionTier,
    map: HashMap<&'static str, CString>,
}

impl ResolvedSymbols {
    pub fn direct_export() -> Self {
        Self {
            tier: ResolutionTier::DirectExport,
            map: HashMap::new(),
        }
    }

    pub fn from_map(tier: ResolutionTier, map: HashMap<&'static str, CString>) -> Self {
        Self { tier, map }
    }

    pub const fn tier(&self) -> ResolutionTier {
        self.tier
    }

    pub fn resolve_export_name(&self, canonical_name: &str) -> Option<CString> {
        match self.tier {
            ResolutionTier::DirectExport => CString::new(canonical_name).ok(),
            ResolutionTier::KnownRva | ResolutionTier::PatternScan => {
                self.map.get(canonical_name).cloned()
            }
        }
    }
}

/// Prefers `hachimi/UnityPlayer_orig.dll` if Hachimi was installed in UnityPlayer proxy mode.
pub fn select_unity_player_path(game_dir: &Path) -> PathBuf {
    let orig = game_dir.join("hachimi").join("UnityPlayer_orig.dll");
    if let Ok(meta) = std::fs::metadata(&orig)
        && meta.len() >= MIN_ORIG_UNITY_PLAYER_BYTES
    {
        return orig;
    }
    game_dir.join("UnityPlayer.dll")
}

pub fn extract_exports_from_pe(pe_bytes: &[u8]) -> Result<HashSet<String>, String> {
    let pe = PeFile::from_bytes(pe_bytes).map_err(|e| format!("PE parse failed: {e}"))?;
    let exports = pe
        .exports()
        .map_err(|e| format!("PE exports missing: {e}"))?;
    let by = exports
        .by()
        .map_err(|e| format!("PE export directory invalid: {e}"))?;

    let mut set = HashSet::new();
    for item in by.iter_names() {
        if let (Ok(name), _) = item
            && let Ok(s) = name.to_str()
        {
            set.insert(s.to_owned());
        }
    }
    Ok(set)
}

fn read_rip_string<'a>(pe: &PeFile<'a>, image: &'a [u8], disp_rva: u32) -> Option<String> {
    let offset = pe.rva_to_file_offset(disp_rva).ok()?;
    if offset + 4 > image.len() {
        return None;
    }
    let disp = i32::from_le_bytes(image[offset..offset + 4].try_into().ok()?);
    let target_rva = disp_rva.checked_add(4)?.checked_add_signed(disp)?;
    let str_offset = pe.rva_to_file_offset(target_rva).ok()?;
    if str_offset >= image.len() {
        return None;
    }
    let cstr = CStr::from_bytes_until_nul(&image[str_offset..]).ok()?;
    let text = cstr.to_str().ok()?;
    if text.is_empty() || !text.is_ascii() {
        return None;
    }
    Some(text.to_owned())
}

/// Tier 2: Fast-path extraction at `KNOWN_START_RVA` (`0x782c92`), validated against anchor exports.
pub fn extract_table_known_rva(
    unity_bytes: &[u8],
    game_exports: &HashSet<String>,
    start_rva: u32,
) -> Result<HashMap<&'static str, CString>, String> {
    let pe = PeFile::from_bytes(unity_bytes).map_err(|e| format!("UnityPlayer PE error: {e}"))?;
    let mut map = HashMap::with_capacity(SYMBOL_LIST.len());

    let mut rva = start_rva;
    for (idx, &symbol) in SYMBOL_LIST.iter().enumerate() {
        let exported = read_rip_string(&pe, unity_bytes, rva)
            .ok_or_else(|| format!("Tier 2 failed reading string at RVA {rva:#x}"))?;
        if ANCHOR_SYMBOLS.contains(&symbol) && !game_exports.contains(&exported) {
            return Err(format!(
                "Tier 2 anchor '{symbol}' resolved to '{exported}', which is not in GameAssembly exports"
            ));
        }
        let cstr = CString::new(exported).map_err(|e| format!("invalid export CString: {e}"))?;
        map.insert(symbol, cstr);
        rva = rva
            .checked_add(if idx == 0 { FIRST_STRIDE } else { NEXT_STRIDE })
            .ok_or_else(|| "Tier 2 RVA overflow".to_string())?;
    }

    Ok(map)
}

/// Tier 3: Dynamic byte-pattern scan in `.text` for `lea rdx, [rip + disp32]` (`48 8D 15 ?? ?? ?? ??`)
/// repeated for all `SYMBOL_LIST.len()` symbols with consistent stride in `0x20..=0x38`.
pub fn extract_table_pattern_scan(
    unity_bytes: &[u8],
    game_exports: &HashSet<String>,
) -> Result<HashMap<&'static str, CString>, String> {
    let pe = PeFile::from_bytes(unity_bytes).map_err(|e| format!("UnityPlayer PE error: {e}"))?;
    let text_section = pe
        .section_headers()
        .iter()
        .find(|s| s.name().is_ok_and(|n| n == ".text"))
        .ok_or_else(|| "UnityPlayer.dll has no .text section".to_string())?;

    let start_off = text_section.PointerToRawData as usize;
    let raw_size = text_section.SizeOfRawData as usize;
    let end_off = start_off.saturating_add(raw_size).min(unity_bytes.len());
    if end_off <= start_off + 7 {
        return Err("UnityPlayer .text section too small".to_string());
    }

    let text = &unity_bytes[start_off..end_off];
    let text_va = text_section.VirtualAddress;

    for pos in 0..text.len().saturating_sub(7) {
        if text[pos] != 0x48 || text[pos + 1] != 0x8D || text[pos + 2] != 0x15 {
            continue;
        }
        let disp0_rva = text_va + (pos as u32) + 3;
        let Some(sym0) = read_rip_string(&pe, unity_bytes, disp0_rva) else {
            continue;
        };
        if !game_exports.contains(&sym0) {
            continue;
        }

        // Probe stride between entry 0 and entry 1 in [0x20..=0x38]
        for first_stride in 0x20u32..=0x38u32 {
            let Some(disp1_rva) = disp0_rva.checked_add(first_stride) else {
                continue;
            };
            if !has_lea_rdx(&pe, unity_bytes, disp1_rva) {
                continue;
            }
            let Some(sym1) = read_rip_string(&pe, unity_bytes, disp1_rva) else {
                continue;
            };
            if !game_exports.contains(&sym1) || sym1 == sym0 {
                continue;
            }

            // Entry 1 -> Entry 2 stride is typically `first_stride` or `first_stride - 2`
            let candidate_next = [first_stride, first_stride.saturating_sub(2)];
            for next_stride in candidate_next {
                if next_stride < 0x20 {
                    continue;
                }
                if let Some(map) = try_collect_sequence(
                    &pe,
                    unity_bytes,
                    game_exports,
                    disp0_rva,
                    first_stride,
                    next_stride,
                ) {
                    return Ok(map);
                }
            }
        }
    }

    Err(format!(
        "Tier 3 pattern scan could not locate {}-entry IL2CPP symbol table",
        SYMBOL_LIST.len()
    ))
}

fn has_lea_rdx(pe: &PeFile<'_>, image: &[u8], disp_rva: u32) -> bool {
    let Some(instr_rva) = disp_rva.checked_sub(3) else {
        return false;
    };
    let Ok(off) = pe.rva_to_file_offset(instr_rva) else {
        return false;
    };
    off + 7 <= image.len() && image[off] == 0x48 && image[off + 1] == 0x8D && image[off + 2] == 0x15
}

fn try_collect_sequence(
    pe: &PeFile<'_>,
    image: &[u8],
    game_exports: &HashSet<String>,
    start_disp_rva: u32,
    first_stride: u32,
    next_stride: u32,
) -> Option<HashMap<&'static str, CString>> {
    let mut map = HashMap::with_capacity(SYMBOL_LIST.len());
    let mut rva = start_disp_rva;

    for (idx, &symbol) in SYMBOL_LIST.iter().enumerate() {
        if idx >= 2 && !has_lea_rdx(pe, image, rva) {
            return None;
        }
        let exported = read_rip_string(pe, image, rva)?;
        if !game_exports.contains(&exported) {
            return None;
        }
        let cstr = CString::new(exported).ok()?;
        map.insert(symbol, cstr);
        rva = rva.checked_add(if idx == 0 { first_stride } else { next_stride })?;
    }

    Some(map)
}

#[cfg(windows)]
fn extract_exports_from_loaded_module(module_base: usize) -> Result<HashSet<String>, String> {
    use pelite::pe64::PeView;

    let pe = unsafe { PeView::module(module_base as *const u8) };
    let exports = pe
        .exports()
        .map_err(|e| format!("loaded GameAssembly exports missing: {e}"))?;
    let by = exports
        .by()
        .map_err(|e| format!("loaded GameAssembly export directory invalid: {e}"))?;

    let mut set = HashSet::new();
    for item in by.iter_names() {
        if let (Ok(name), _) = item
            && let Ok(s) = name.to_str()
        {
            set.insert(s.to_owned());
        }
    }
    Ok(set)
}

#[cfg(windows)]
pub fn resolve_for_game(
    game_dir: &Path,
    game_assembly_handle: usize,
) -> Result<ResolvedSymbols, String> {
    use pelite::FileMap;
    use windows::Win32::Foundation::HMODULE;
    use windows::Win32::System::LibraryLoader::GetProcAddress;
    use windows::core::PCSTR;

    let h_mod = HMODULE(game_assembly_handle as *mut _);
    if unsafe { GetProcAddress(h_mod, PCSTR(c"il2cpp_domain_get".as_ptr().cast())) }.is_some() {
        return Ok(ResolvedSymbols::direct_export());
    }

    let game_exports = extract_exports_from_loaded_module(game_assembly_handle)?;

    let unity_path = select_unity_player_path(game_dir);
    let unity_map = FileMap::open(&unity_path)
        .map_err(|e| format!("failed to map {}: {e}", unity_path.display()))?;
    let unity_bytes = unity_map.as_ref();

    if let Ok(map) = extract_table_known_rva(unity_bytes, &game_exports, KNOWN_START_RVA) {
        return Ok(ResolvedSymbols::from_map(ResolutionTier::KnownRva, map));
    }

    let map = extract_table_pattern_scan(unity_bytes, &game_exports)?;
    Ok(ResolvedSymbols::from_map(ResolutionTier::PatternScan, map))
}
