use howa::il2cpp::symbol_resolver::{
    extract_exports_from_pe, extract_table_known_rva, extract_table_pattern_scan,
    select_unity_player_path, KNOWN_START_RVA,
};
use howa::il2cpp::symbols_list::SYMBOL_LIST;
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// Builds a minimal valid PE64 image with `.text` (at RVA 0x1000) and `.rdata` (at RVA 0x10000)
/// containing 242 `lea rdx, [rip + disp32]` entries with configurable strides.
fn build_synthetic_unity_player_pe(
    text_offset_in_section: usize,
    first_stride: usize,
    next_stride: usize,
) -> (Vec<u8>, HashSet<String>) {
    let text_rva: u32 = 0x1000;
    let text_raw_ptr: usize = 0x400;
    let text_raw_size: usize = 0x4000;

    let rdata_rva: u32 = 0x10000;
    let rdata_raw_ptr: usize = 0x4400;
    let rdata_raw_size: usize = 0x4000;

    let total_size = rdata_raw_ptr + rdata_raw_size;
    let mut pe = vec![0u8; total_size];

    // DOS Header
    pe[0..2].copy_from_slice(b"MZ");
    let e_lfanew: usize = 0x80;
    pe[0x3C..0x40].copy_from_slice(&(e_lfanew as u32).to_le_bytes());

    // PE Signature + COFF Header (20 bytes)
    pe[e_lfanew..e_lfanew + 4].copy_from_slice(b"PE\0\0");
    let coff = e_lfanew + 4;
    pe[coff..coff + 2].copy_from_slice(&0x8664u16.to_le_bytes()); // IMAGE_FILE_MACHINE_AMD64
    pe[coff + 2..coff + 4].copy_from_slice(&2u16.to_le_bytes()); // NumberOfSections
    pe[coff + 16..coff + 18].copy_from_slice(&0xF0u16.to_le_bytes()); // SizeOfOptionalHeader
    pe[coff + 18..coff + 20].copy_from_slice(&0x2022u16.to_le_bytes()); // Characteristics (DLL)

    // Optional Header PE32+ (240 bytes)
    let opt = coff + 20;
    pe[opt..opt + 2].copy_from_slice(&0x020Bu16.to_le_bytes()); // Magic PE32+
    pe[opt + 24..opt + 32].copy_from_slice(&0x180000000u64.to_le_bytes()); // ImageBase
    pe[opt + 32..opt + 36].copy_from_slice(&0x1000u32.to_le_bytes()); // SectionAlignment
    pe[opt + 36..opt + 40].copy_from_slice(&0x200u32.to_le_bytes()); // FileAlignment
    pe[opt + 56..opt + 60].copy_from_slice(&0x20000u32.to_le_bytes()); // SizeOfImage
    pe[opt + 60..opt + 64].copy_from_slice(&0x400u32.to_le_bytes()); // SizeOfHeaders
    pe[opt + 108..opt + 112].copy_from_slice(&16u32.to_le_bytes()); // NumberOfRvaAndSizes

    // Section 1: .text
    let sec1 = opt + 0xF0;
    pe[sec1..sec1 + 5].copy_from_slice(b".text");
    pe[sec1 + 8..sec1 + 12].copy_from_slice(&(text_raw_size as u32).to_le_bytes());
    pe[sec1 + 12..sec1 + 16].copy_from_slice(&text_rva.to_le_bytes());
    pe[sec1 + 16..sec1 + 20].copy_from_slice(&(text_raw_size as u32).to_le_bytes());
    pe[sec1 + 20..sec1 + 24].copy_from_slice(&(text_raw_ptr as u32).to_le_bytes());
    pe[sec1 + 36..sec1 + 40].copy_from_slice(&0x60000020u32.to_le_bytes());

    // Section 2: .rdata
    let sec2 = sec1 + 40;
    pe[sec2..sec2 + 6].copy_from_slice(b".rdata");
    pe[sec2 + 8..sec2 + 12].copy_from_slice(&(rdata_raw_size as u32).to_le_bytes());
    pe[sec2 + 12..sec2 + 16].copy_from_slice(&rdata_rva.to_le_bytes());
    pe[sec2 + 16..sec2 + 20].copy_from_slice(&(rdata_raw_size as u32).to_le_bytes());
    pe[sec2 + 20..sec2 + 24].copy_from_slice(&(rdata_raw_ptr as u32).to_le_bytes());
    pe[sec2 + 36..sec2 + 40].copy_from_slice(&0x40000040u32.to_le_bytes());

    // Populate obfuscated export strings in .rdata and `lea rdx, [rip + disp32]` in .text
    let mut exports = HashSet::new();
    let mut rdata_cursor = 0usize;
    let mut instr_off = text_offset_in_section;

    for idx in 0..SYMBOL_LIST.len() {
        let obf_name = format!("obf_{idx:03}_sym");
        let name_bytes = obf_name.as_bytes();
        let str_rva = rdata_rva + (rdata_cursor as u32);

        let write_pos = rdata_raw_ptr + rdata_cursor;
        pe[write_pos..write_pos + name_bytes.len()].copy_from_slice(name_bytes);
        pe[write_pos + name_bytes.len()] = 0;
        rdata_cursor += name_bytes.len() + 1;
        exports.insert(obf_name);

        let instr_rva = text_rva + (instr_off as u32);
        let disp_rva = instr_rva + 3;
        let disp = (str_rva as i64 - (disp_rva as i64 + 4)) as i32;

        let tpos = text_raw_ptr + instr_off;
        pe[tpos..tpos + 3].copy_from_slice(&[0x48, 0x8D, 0x15]);
        pe[tpos + 3..tpos + 7].copy_from_slice(&disp.to_le_bytes());

        instr_off += if idx == 0 { first_stride } else { next_stride };
    }

    (pe, exports)
}

#[test]
fn tier2_known_rva_extracts_all_242_symbols() {
    let (pe, exports) = build_synthetic_unity_player_pe(0x100, 0x28, 0x26);
    let start_disp_rva = 0x1000 + 0x100 + 3;
    let map = extract_table_known_rva(&pe, &exports, start_disp_rva).unwrap();

    assert_eq!(map.len(), SYMBOL_LIST.len());
    assert_eq!(map["il2cpp_init"].to_str().unwrap(), "obf_000_sym");
    assert_eq!(map["il2cpp_domain_get"].to_str().unwrap(), "obf_077_sym");
}

#[test]
fn tier3_pattern_scan_recovers_when_rva_shifts() {
    let (pe, exports) = build_synthetic_unity_player_pe(0x240, 0x28, 0x26);

    // Tier 2 at wrong RVA must fail
    assert!(extract_table_known_rva(&pe, &exports, KNOWN_START_RVA).is_err());

    // Tier 3 dynamic scan must succeed and match all 242 symbols
    let map = extract_table_pattern_scan(&pe, &exports).unwrap();
    assert_eq!(map.len(), SYMBOL_LIST.len());
    assert_eq!(map["il2cpp_init"].to_str().unwrap(), "obf_000_sym");
    let last_idx = SYMBOL_LIST.len() - 1;
    let last_expected = format!("obf_{last_idx:03}_sym");
    assert_eq!(
        map[SYMBOL_LIST[last_idx]].to_str().unwrap(),
        last_expected
    );
}

#[test]
fn select_unity_player_prefers_hachimi_backup_only_when_large_enough() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir: PathBuf = std::env::temp_dir().join(format!("howa_unity_sel_{nanos}"));
    fs::create_dir_all(dir.join("hachimi")).unwrap();

    // Small file in hachimi/UnityPlayer_orig.dll is ignored
    fs::write(dir.join("hachimi").join("UnityPlayer_orig.dll"), b"tiny").unwrap();
    assert_eq!(select_unity_player_path(&dir), dir.join("UnityPlayer.dll"));

    // Invalid PE bytes return error cleanly
    assert!(extract_exports_from_pe(b"not a pe").is_err());

    let _ = fs::remove_dir_all(&dir);
}
