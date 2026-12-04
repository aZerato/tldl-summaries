//! `tldl-manifest`: checks / injects the "Common-Controls v6" manifest
//! (PE resource `RT_MANIFEST`, type 24 / ID 1) of a Windows binary.
//!
//! Why: on the GNU target (MinGW), the CRT's default manifest *does not*
//! declare `Microsoft.Windows.Common-Controls` 6.0.0.0. Without this
//! manifest, Windows loads `comctl32` v5, which does not contain
//! `TaskDialogIndirect` (imported by the `rfd` dialog crate) → the process
//! dies at load with `STATUS_ENTRYPOINT_NOT_FOUND` (0xC0000139). The GNU
//! linker here cannot merge a home-made manifest with the CRT's (broken
//! `.rsrc` merge, and no `--no-default-manifest`): so the PE is fixed
//! *after* linking, by replacing the `RT_MANIFEST` resource with a v6
//! manifest.
//!
//! Usage:
//!   tldl-manifest verify <exe>
//!   tldl-manifest patch  <exe>
//!
//! Standalone tool (`std` only), no network dependency.

use std::env;
use std::fs;
use std::process::exit;

const RT_MANIFEST: u16 = 24;
const MANIFEST_ID: u16 = 1;

/// Minimal manifest that enables `comctl32` v6 (`TaskDialogIndirect`).
const V6_MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="TL.Summaries" version="0.1.0.0" processorArchitecture="amd64"/>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="amd64" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
</assembly>"#;

fn u16le(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn u32le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
fn w32le(b: &mut [u8], o: usize, v: u32) {
    b[o..o + 4].copy_from_slice(&v.to_le_bytes());
}

struct Section {
    name: String,
    va: u32,
    vsize: u32,
    raw: u32,
    raw_size: u32,
}

/// (pe_sig, rsrc_rva, rsrc_size, sections)
fn parse(b: &[u8]) -> Result<(usize, u32, u32, Vec<Section>), String> {
    if b.len() < 0x40 || &b[0..2] != b"MZ" {
        return Err("pas un PE (en-tête MZ manquant)".into());
    }
    let pe = u32le(b, 0x3C) as usize;
    if b.len() < pe + 24 || &b[pe..pe + 2] != b"PE" {
        return Err("signature PE introuvable".into());
    }
    let num_sections = u16le(b, pe + 6) as usize;
    // Optional header: starts at pe+24 (magic @ opt).
    let opt = pe + 24;
    let magic = u16le(b, opt);
    // Optional header size: 0xF0 (PE32+, magic 0x20b) / 0xE0 (PE32, 0x10b).
    let opt_size: usize = if magic == 0x20b { 0xF0 } else { 0xE0 };
    // DataDirectory: table of 16 entries (8 bytes each). Resources is
    // index 2. The table starts at opt+0x70 (PE32+) / opt+0x58 (PE32).
    let dd_base: usize = if magic == 0x20b { 0x70 } else { 0x58 };
    let rsrc_rva = u32le(b, opt + dd_base + 16);
    let rsrc_size = u32le(b, opt + dd_base + 20);
    let sections_start = opt + opt_size;
    let mut sections = Vec::new();
    for i in 0..num_sections {
        let s = sections_start + i * 40;
        let name = String::from_utf8_lossy(&b[s..s + 8])
            .trim_matches('\0')
            .to_string();
        // Section header: Name(8), VirtualSize(4) @+8, VirtualAddress(4)
        // @+0xC, SizeOfRawData(4) @+0x10, PointerToRawData(4) @+0x14.
        let vsize = u32le(b, s + 8);
        let va = u32le(b, s + 12);
        let raw_size = u32le(b, s + 16);
        let raw = u32le(b, s + 20);
        sections.push(Section { name, va, vsize, raw, raw_size });
    }
    Ok((pe, rsrc_rva, rsrc_size, sections))
}

/// File position of an RVA (first section whose [va, va+vsize) covers it).
fn rva_to_file(b: &[u8], sections: &[Section], rva: u32) -> Option<usize> {
    for s in sections {
        let end = s.va.wrapping_add(s.vsize.max(s.raw_size));
        if rva >= s.va && rva < end {
            let pos = (s.raw as usize) + (rva.wrapping_sub(s.va) as usize);
            return (pos < b.len()).then_some(pos);
        }
    }
    None
}

/// Finds the `RT_MANIFEST`/ID 1 data entry.
/// Returns (offset_to_data, size, file position of the data entry).
fn find_manifest_data(
    b: &[u8],
    sections: &[Section],
    rsrc_rva: u32,
) -> Option<(u32, u32, usize)> {
    // No resource (empty DataDirectory) or tree out of the file.
    if rsrc_rva == 0 {
        return None;
    }
    let base = rva_to_file(b, sections, rsrc_rva)?;
    if base + 16 > b.len() {
        return None;
    }
    // Root: NumberOfNamedEntries @ +12, NumberOfIdEntries @ +14; entries @ +16.
    let (num_named, num_id) = (u16le(b, base + 12), u16le(b, base + 14));
    if num_named > 0x100 || num_id > 0x100 {
        return None;
    }
    let mut sub24: Option<usize> = None;
    for i in 0..num_id {
        let e = base + 16 + 8 * (num_named as usize + i as usize);
        if e + 8 > b.len() {
            return None;
        }
        if (u32le(b, e) & 0xFFFF) == RT_MANIFEST as u32 {
            sub24 = Some(base + u32le(b, e + 4) as usize);
            break;
        }
    }
    let sub24 = sub24?;
    if sub24 + 16 > b.len() {
        return None;
    }
    // Type 24 subdirectory: look for ID 1 (leaf → 16-byte data entry).
    let (nn24, nid24) = (u16le(b, sub24 + 12), u16le(b, sub24 + 14));
    if nn24 > 0x100 || nid24 > 0x100 {
        return None;
    }
    for i in 0..nid24 {
        let e = sub24 + 16 + 8 * (nn24 as usize + i as usize);
        if e + 8 > b.len() {
            return None;
        }
        if (u32le(b, e) & 0xFFFF) == MANIFEST_ID as u32 {
            let data_entry = base + u32le(b, e + 4) as usize;
            if data_entry + 8 > b.len() {
                return None;
            }
            let offset_to_data = u32le(b, data_entry);
            let size = u32le(b, data_entry + 4);
            return Some((offset_to_data, size, data_entry));
        }
    }
    None
}

fn read_manifest_bytes(b: &[u8], sections: &[Section], rsrc_rva: u32) -> Option<String> {
    let (off, size, _) = find_manifest_data(b, sections, rsrc_rva)?;
    let start = rva_to_file(b, sections, rsrc_rva.wrapping_add(off))?;
    let end = (start + size as usize).min(b.len());
    let raw = &b[start..end];
    // The manifest is usually UTF-8 (or UTF-16); we look for the
    // characteristic tokens in both encodings.
    let ascii = String::from_utf8_lossy(raw);
    if !ascii.is_empty() && ascii.chars().all(|c| (c as u32) >= 0x20 || c == '\n' || c == '\r' || c == '\t') {
        return Some(ascii.into_owned());
    }
    // Fallback: UTF-16LE.
    let mut wide = String::new();
    for i in (0..raw.len() / 2 * 2).step_by(2) {
        wide.push(char::from_u32(u16le(raw, i) as u32).unwrap_or('\0'));
    }
    Some(wide)
}

fn verify(data: &[u8]) {
    let (pe, rsrc_rva, _rsrc_size, sections) = match parse(data) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("ERREUR : {}", e);
            exit(4);
        }
    };
    let _ = pe;
    let manifest = match read_manifest_bytes(data, &sections, rsrc_rva) {
        Some(m) => m,
        None => {
            println!("MANIFEST_ABSENT");
            return;
        }
    };
    let has_v6 = manifest.contains("Microsoft.Windows.Common-Controls")
        && manifest.contains("6.0.0.0");
    if has_v6 {
        println!("MANIFEST_V6_OK ({} octets de manifest détectés)", manifest.len());
    } else {
        println!("MANIFEST_SANS_V6 ({} octets, pas de Common-Controls 6.0.0.0)", manifest.len());
    }
}

fn patch(data: &[u8], path: &str) {
    let (pe, rsrc_rva, _rsrc_size, sections) = match parse(data) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("ERREUR : {}", e);
            exit(4);
        }
    };
    let _ = pe;
    let (off, _size, data_entry) = match find_manifest_data(data, &sections, rsrc_rva) {
        Some(t) => t,
        None => {
            eprintln!("ERREUR : pas de ressource RT_MANIFEST (24/1) à remplacer dans ce PE.");
            exit(5);
        }
    };
    let _ = off;

    // Section that carries the resource tree (contains rsrc_rva).
    let rsrc_sec = sections
        .iter()
        .find(|s| rsrc_rva >= s.va && rsrc_rva < s.va.wrapping_add(s.vsize.max(s.raw_size)))
        .unwrap();
    let rsrc_raw = rsrc_sec.raw as usize;
    let rsrc_raw_size = rsrc_sec.raw_size as usize;
    let align = 4usize; // conservative file alignment (the lowest common)

    let my: &[u8] = V6_MANIFEST.as_bytes();
    let my_len = my.len();

    // Insertion position = end of the resources section raw data.
    let p = rsrc_raw + rsrc_raw_size;
    // RVA of the new data = end of the section (before the insertion).
    let new_offset_to_data = (p - rsrc_raw) as u32; // == old raw_size (rsrc_rva == s.va)

    let mut buf = data.to_vec();
    // 1) Insert the manifest at the end of the `.rsrc` section.
    buf.splice(p..p, my.iter().copied());
    // 2) Redirect the data entry to the new data.
    w32le(&mut buf, data_entry, new_offset_to_data);
    w32le(&mut buf, data_entry + 4, my_len as u32);
    // 3) `.rsrc` section: grows by my_len (rounded to file alignment).
    let grow = (my_len + align - 1) / align * align;
    let sections_start = pe + 24 + u32le(data, pe + 8) as usize;
    // (We reuse the section's position via its index: we find it back.)
    let idx = sections
        .iter()
        .position(|s| s.raw as usize == rsrc_raw)
        .expect("section ressources");
    let s_off = sections_start + idx * 40;
    w32le(&mut buf, s_off + 16, (rsrc_raw_size + grow) as u32); // SizeOfRawData
    w32le(&mut buf, s_off + 12, (rsrc_sec.vsize + my_len as u32).max(rsrc_sec.vsize) as u32);
    // 4) All sections whose raw data starts at >= p are shifted by grow.
    for i in 0..sections.len() {
        let o = sections_start + i * 40;
        if sections[i].raw as usize >= p {
            let old = sections[i].raw as usize;
            w32le(&mut buf, o + 20, (old + grow) as u32);
        }
    }
    // 5) Write.
    if let Err(e) = fs::write(path, buf) {
        eprintln!("ERREUR : écriture de {} impossible : {}", path, e);
        exit(6);
    }
    println!(
        "PATCH_OK : {} octets de manifest insérés à la fin de la section (offset 0x{:x}), entrée de données 0x{:x} mise à jour.",
        my_len, new_offset_to_data, data_entry
    );
}

/// Diagnostic dump: headers + resource tree.
fn dump(data: &[u8]) {
    let (pe, rsrc_rva, rsrc_size, sections) = match parse(data) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("ERREUR : {}", e);
            exit(4);
        }
    };
    println!(
        "pe={:x} opt={:x} rsrc_rva={:x} rsrc_size={:x} nsec={}",
        pe,
        pe + 24,
        rsrc_rva,
        rsrc_size,
        sections.len()
    );
    for (i, s) in sections.iter().enumerate() {
        println!(
            "  [{}] {:8} va={:x} vsize={:x} raw={:x} rawsize={:x}",
            i, s.name, s.va, s.vsize, s.raw, s.raw_size
        );
    }
    if rsrc_rva == 0 {
        println!("AUCUNE ressource (DataDirectory vide)");
        return;
    }
    let base = match rva_to_file(data, &sections, rsrc_rva) {
        Some(b) => b,
        None => {
            eprintln!("rsrc_rva non résolue");
            return;
        }
    };
    println!("root file-off={:x}", base);
    let (nn, ni) = (u16le(data, base + 12), u16le(data, base + 14));
    println!("root: named={} id={}", nn, ni);
    for i in 0..ni {
        let e = base + 16 + 8 * (nn as usize + i as usize);
        println!(
            "  root-id[{}]: id={} off=0x{:x}",
            i,
            u32le(data, e) & 0xFFFF,
            u32le(data, e + 4)
        );
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        eprintln!("usage : tldl-manifest <verify|patch|dump> <exe>");
        exit(2);
    }
    let cmd = args[1].clone();
    let path = args[2].clone();
    let data = match fs::read(&path) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("lecture de {} impossible : {}", path, e);
            exit(3);
        }
    };
    match cmd.as_str() {
        "verify" => verify(&data),
        "patch" => patch(&data, &path),
        "dump" => dump(&data),
        other => {
            eprintln!("commande inconnue : {} (attendu : verify | patch | dump)", other);
            exit(2);
        }
    }
}
