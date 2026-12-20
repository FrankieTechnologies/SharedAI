use flate2::read::ZlibDecoder;
use serde_json::Value;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const MAX_DOC_OUTPUT_CHARS: usize = 48_000;

fn truncate_chars(s: String, limit: usize) -> String {
    if s.chars().count() <= limit {
        return s;
    }
    let cut: String = s.chars().take(limit).collect();
    format!("{cut}\n... [truncado a {limit} caracteres]")
}

fn xml_unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

// ---------------------------------------------------------------------------
// READ DOCUMENT (PDF / DOCX / XLSX / XLSM)
// ---------------------------------------------------------------------------

pub fn read_document(path: &Path, args: &Value) -> Result<String, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let max_chars = args
        .get("max_chars")
        .and_then(|v| v.as_u64())
        .unwrap_or(MAX_DOC_OUTPUT_CHARS as u64)
        .clamp(500, 120_000) as usize;

    let out = match ext.as_str() {
        "docx" => read_docx(path, args)?,
        "xlsx" | "xlsm" => read_xlsx(path, args)?,
        "pdf" => read_pdf(path, args)?,
        other => {
            return Err(format!(
                "Formato no soportado por read_document: '.{other}'. Usa PDF, DOCX o XLSX/XLSM."
            ));
        }
    };
    Ok(truncate_chars(out, max_chars))
}

fn read_docx(path: &Path, args: &Value) -> Result<String, String> {
    let file = File::open(path).map_err(|e| format!("No se pudo abrir DOCX: {e}"))?;
    let mut zip = ZipArchive::new(file).map_err(|e| format!("DOCX inválido (ZIP): {e}"))?;
    let mut xml = String::new();
    zip.by_name("word/document.xml")
        .map_err(|e| format!("Falta word/document.xml en DOCX: {e}"))?
        .read_to_string(&mut xml)
        .map_err(|e| format!("Error leyendo word/document.xml: {e}"))?;

    let outline_only = args
        .get("mode")
        .and_then(|v| v.as_str())
        .is_some_and(|m| m.eq_ignore_ascii_case("outline"));

    let mut lines: Vec<String> = Vec::new();
    let mut cursor = 0usize;
    while let Some(p_start) = xml[cursor..].find("<w:p") {
        let abs_start = cursor + p_start;
        // Asegurar que es <w:p> o <w:p ...> y no <w:pPr>
        let after = xml.as_bytes().get(abs_start + 4).copied().unwrap_or(b' ');
        if after != b'>' && after != b' ' {
            cursor = abs_start + 4;
            continue;
        }
        let Some(p_end_rel) = xml[abs_start..].find("</w:p>") else {
            break;
        };
        let p_block = &xml[abs_start..abs_start + p_end_rel + 6];
        cursor = abs_start + p_end_rel + 6;

        let heading_level = detect_docx_heading(p_block);
        if outline_only && heading_level.is_none() {
            continue;
        }

        let text = extract_w_t_text(p_block);
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(lvl) = heading_level {
            let hashes = "#".repeat(lvl.clamp(1, 6));
            lines.push(format!("{hashes} {trimmed}"));
        } else {
            lines.push(trimmed.to_string());
        }
    }

    if lines.is_empty() {
        return Ok("(Documento DOCX sin texto extraíble)".to_string());
    }
    Ok(lines.join("\n\n"))
}

fn detect_docx_heading(p_block: &str) -> Option<usize> {
    let idx = p_block.find("w:pStyle")?;
    let slice = &p_block[idx..];
    let val_idx = slice.find("w:val=\"")?;
    let rest = &slice[val_idx + 7..];
    let end = rest.find('"')?;
    let style = &rest[..end];
    let lower = style.to_ascii_lowercase();
    if lower == "title" {
        return Some(1);
    }
    if lower.starts_with("heading") || lower.starts_with("titulo") || lower.starts_with("título")
    {
        let digits: String = style.chars().filter(|c| c.is_ascii_digit()).collect();
        let lvl = digits.parse::<usize>().unwrap_or(1);
        return Some(lvl.clamp(1, 6));
    }
    None
}

fn extract_w_t_text(block: &str) -> String {
    let mut out = String::new();
    let mut pos = 0usize;
    while let Some(rel) = block[pos..].find("<w:t") {
        let abs = pos + rel;
        let next_b = block.as_bytes().get(abs + 4).copied().unwrap_or(b' ');
        if next_b != b'>' && next_b != b' ' {
            pos = abs + 4;
            continue;
        }
        let Some(gt) = block[abs..].find('>') else {
            break;
        };
        let content_start = abs + gt + 1;
        let Some(end_rel) = block[content_start..].find("</w:t>") else {
            break;
        };
        out.push_str(&xml_unescape(&block[content_start..content_start + end_rel]));
        pos = content_start + end_rel + 6;
    }
    out
}

fn col_letters_to_idx(letters: &str) -> usize {
    let mut n = 0usize;
    for ch in letters.chars() {
        if ch.is_ascii_alphabetic() {
            n = n * 26 + ((ch.to_ascii_uppercase() as u8 - b'A') as usize + 1);
        }
    }
    n.saturating_sub(1)
}

fn parse_cell_ref(cell: &str) -> Option<(usize, usize)> {
    let letters: String = cell.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    let digits: String = cell.chars().skip_while(|c| c.is_ascii_alphabetic()).collect();
    if letters.is_empty() || digits.is_empty() {
        return None;
    }
    let row = digits.parse::<usize>().ok()?;
    Some((col_letters_to_idx(&letters), row))
}

fn parse_range_bounds(range: &str) -> Option<(usize, usize, usize, usize)> {
    let parts: Vec<&str> = range.split(':').collect();
    if parts.len() == 1 {
        let (c, r) = parse_cell_ref(parts[0].trim())?;
        return Some((c, r, c, r));
    }
    if parts.len() == 2 {
        let (c1, r1) = parse_cell_ref(parts[0].trim())?;
        let (c2, r2) = parse_cell_ref(parts[1].trim())?;
        return Some((c1.min(c2), r1.min(r2), c1.max(c2), r1.max(r2)));
    }
    None
}

fn read_xlsx(path: &Path, args: &Value) -> Result<String, String> {
    let file = File::open(path).map_err(|e| format!("No se pudo abrir XLSX: {e}"))?;
    let mut zip = ZipArchive::new(file).map_err(|e| format!("XLSX inválido (ZIP): {e}"))?;

    // 1. Shared strings
    let mut shared_strings: Vec<String> = Vec::new();
    if let Ok(mut ss_file) = zip.by_name("xl/sharedStrings.xml") {
        let mut ss_xml = String::new();
        let _ = ss_file.read_to_string(&mut ss_xml);
        let mut pos = 0usize;
        while let Some(si_rel) = ss_xml[pos..].find("<si") {
            let si_start = pos + si_rel;
            let Some(si_end_rel) = ss_xml[si_start..].find("</si>") else {
                break;
            };
            let si_block = &ss_xml[si_start..si_start + si_end_rel + 5];
            pos = si_start + si_end_rel + 5;
            shared_strings.push(extract_tag_text_all(si_block, "t"));
        }
    }

    // 2. Workbook sheets
    let mut wb_xml = String::new();
    zip.by_name("xl/workbook.xml")
        .map_err(|e| format!("Falta xl/workbook.xml: {e}"))?
        .read_to_string(&mut wb_xml)
        .map_err(|e| format!("Error leyendo xl/workbook.xml: {e}"))?;

    let mut rels_map: HashMap<String, String> = HashMap::new();
    if let Ok(mut rels_file) = zip.by_name("xl/_rels/workbook.xml.rels") {
        let mut rels_xml = String::new();
        let _ = rels_file.read_to_string(&mut rels_xml);
        let mut pos = 0usize;
        while let Some(rel) = rels_xml[pos..].find("<Relationship") {
            let start = pos + rel;
            let Some(end) = rels_xml[start..].find('>') else {
                break;
            };
            let tag = &rels_xml[start..start + end + 1];
            pos = start + end + 1;
            if let (Some(id), Some(target)) = (extract_attr(tag, "Id"), extract_attr(tag, "Target"))
            {
                let norm = if target.starts_with("xl/") {
                    target
                } else {
                    format!("xl/{}", target.trim_start_matches('/'))
                };
                rels_map.insert(id, norm);
            }
        }
    }

    let mut sheets: Vec<(String, String)> = Vec::new();
    let mut pos = 0usize;
    while let Some(rel) = wb_xml[pos..].find("<sheet ") {
        let start = pos + rel;
        let Some(end) = wb_xml[start..].find('>') else {
            break;
        };
        let tag = &wb_xml[start..start + end + 1];
        pos = start + end + 1;
        if let Some(name) = extract_attr(tag, "name") {
            let rid = extract_attr(tag, "r:id").unwrap_or_default();
            let target = rels_map
                .get(&rid)
                .cloned()
                .unwrap_or_else(|| format!("xl/worksheets/sheet{}.xml", sheets.len() + 1));
            sheets.push((xml_unescape(&name), target));
        }
    }

    let mode = args.get("mode").and_then(|v| v.as_str()).unwrap_or("");
    if mode.eq_ignore_ascii_case("sheets") {
        let list: Vec<String> = sheets
            .iter()
            .enumerate()
            .map(|(i, (n, _))| format!("{}. {}", i + 1, n))
            .collect();
        return Ok(format!("Hojas ({}):\n{}", sheets.len(), list.join("\n")));
    }

    let query = args
        .get("query")
        .and_then(|v| v.as_str())
        .map(|s| s.to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let range_bounds = args
        .get("range")
        .and_then(|v| v.as_str())
        .and_then(parse_range_bounds);
    let requested_sheet = args.get("sheet").and_then(|v| v.as_str());

    let selected_sheets: Vec<&(String, String)> = if let Some(req) = requested_sheet {
        if let Ok(idx) = req.parse::<usize>() {
            sheets.get(idx.saturating_sub(1)).into_iter().collect()
        } else {
            sheets
                .iter()
                .filter(|(n, _)| n.eq_ignore_ascii_case(req))
                .collect()
        }
    } else if query.is_some() {
        sheets.iter().collect()
    } else {
        sheets.first().into_iter().collect()
    };

    if selected_sheets.is_empty() {
        return Err("Hoja no encontrada en el libro XLSX.".to_string());
    }

    let mut sections: Vec<String> = Vec::new();
    for (sheet_name, target) in selected_sheets {
        let Ok(mut sf) = zip.by_name(target) else {
            continue;
        };
        let mut s_xml = String::new();
        if sf.read_to_string(&mut s_xml).is_err() {
            continue;
        }
        let cells = parse_xlsx_cells(&s_xml, &shared_strings);
        if let Some(ref q) = query {
            let mut hits = Vec::new();
            for (r_ref, val) in &cells {
                if val.to_ascii_lowercase().contains(q) {
                    hits.push(format!("{sheet_name}!{r_ref}: {val}"));
                }
            }
            if !hits.is_empty() {
                sections.push(hits.join("\n"));
            }
            continue;
        }

        // Agrupar por filas y aplicar range_bounds si existe
        let mut rows_map: std::collections::BTreeMap<usize, Vec<(usize, String)>> =
            std::collections::BTreeMap::new();
        let mut max_col = 0usize;
        let mut min_col = usize::MAX;
        for (r_ref, val) in cells {
            if let Some((c, r)) = parse_cell_ref(&r_ref) {
                if let Some((c1, r1, c2, r2)) = range_bounds {
                    if c < c1 || c > c2 || r < r1 || r > r2 {
                        continue;
                    }
                }
                min_col = min_col.min(c);
                max_col = max_col.max(c);
                rows_map.entry(r).or_default().push((c, val));
            }
        }
        if rows_map.is_empty() {
            sections.push(format!("### {sheet_name}\n(Sin celdas en el rango)"));
            continue;
        }
        let col_count = (max_col - min_col + 1).min(40);
        let mut out_lines = vec![format!("### {sheet_name}")];
        for (idx, (_r_num, row_cells)) in rows_map.into_iter().take(200).enumerate() {
            let mut vals = vec![String::new(); col_count];
            for (c, v) in row_cells {
                if c >= min_col && c - min_col < col_count {
                    vals[c - min_col] = v.replace('|', "\\|").replace('\n', " ");
                }
            }
            out_lines.push(format!("| {} |", vals.join(" | ")));
            if idx == 0 {
                let sep = vec!["---"; col_count].join(" | ");
                out_lines.push(format!("| {sep} |"));
            }
        }
        sections.push(out_lines.join("\n"));
    }

    if sections.is_empty() {
        return Ok("(Sin coincidencias en XLSX)".to_string());
    }
    Ok(sections.join("\n\n"))
}

fn parse_xlsx_cells(xml: &str, shared: &[String]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while let Some(rel) = xml[pos..].find("<c ") {
        let start = pos + rel;
        let Some(tag_end) = xml[start..].find('>') else {
            break;
        };
        let open_tag = &xml[start..start + tag_end + 1];
        let self_closing = open_tag.ends_with("/>");
        let block_end = if self_closing {
            start + tag_end + 1
        } else if let Some(c_end) = xml[start + tag_end + 1..].find("</c>") {
            start + tag_end + 1 + c_end + 4
        } else {
            break;
        };
        let block = &xml[start..block_end];
        pos = block_end;

        let Some(r_ref) = extract_attr(open_tag, "r") else {
            continue;
        };
        let cell_type = extract_attr(open_tag, "t").unwrap_or_default();
        let val = if cell_type == "s" {
            let idx_str = extract_tag_text_all(block, "v");
            idx_str
                .trim()
                .parse::<usize>()
                .ok()
                .and_then(|i| shared.get(i))
                .cloned()
                .unwrap_or_default()
        } else if cell_type == "inlineStr" {
            extract_tag_text_all(block, "t")
        } else {
            extract_tag_text_all(block, "v")
        };
        if !val.is_empty() {
            out.push((r_ref, val));
        }
    }
    out
}

fn extract_attr(tag: &str, attr: &str) -> Option<String> {
    let needle = format!("{attr}=\"");
    let idx = tag.find(&needle)?;
    let rest = &tag[idx + needle.len()..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn extract_tag_text_all(block: &str, tag_name: &str) -> String {
    let open_prefix = format!("<{tag_name}");
    let close_tag = format!("</{tag_name}>");
    let mut out = String::new();
    let mut pos = 0usize;
    while let Some(rel) = block[pos..].find(&open_prefix) {
        let abs = pos + rel;
        let next_b = block
            .as_bytes()
            .get(abs + open_prefix.len())
            .copied()
            .unwrap_or(b' ');
        if next_b != b'>' && next_b != b' ' {
            pos = abs + open_prefix.len();
            continue;
        }
        let Some(gt) = block[abs..].find('>') else {
            break;
        };
        let c_start = abs + gt + 1;
        let Some(c_end) = block[c_start..].find(&close_tag) else {
            break;
        };
        out.push_str(&xml_unescape(&block[c_start..c_start + c_end]));
        pos = c_start + c_end + close_tag.len();
    }
    out
}

fn read_pdf(path: &Path, args: &Value) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| format!("No se pudo leer PDF: {e}"))?;
    let mut extracted_chunks: Vec<String> = Vec::new();

    // Buscar cada bloque `stream ... endstream` y descomprimir si es FlateDecode (zlib)
    let mut pos = 0usize;
    while let Some(st_rel) = find_bytes(&bytes[pos..], b"stream") {
        let st_idx = pos + st_rel;
        let mut data_start = st_idx + 6;
        if bytes.get(data_start) == Some(&b'\r') {
            data_start += 1;
        }
        if bytes.get(data_start) == Some(&b'\n') {
            data_start += 1;
        }
        let Some(end_rel) = find_bytes(&bytes[data_start..], b"endstream") else {
            break;
        };
        let raw_stream = &bytes[data_start..data_start + end_rel];
        pos = data_start + end_rel + 9;

        // Intentar descompresión zlib primero; si falla, analizar como texto sin comprimir
        let mut decompressed = Vec::new();
        let content_bytes: &[u8] = {
            let mut dec = ZlibDecoder::new(raw_stream);
            if dec.read_to_end(&mut decompressed).is_ok() && !decompressed.is_empty() {
                &decompressed
            } else {
                raw_stream
            }
        };

        let text = extract_pdf_text_ops(content_bytes);
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            extracted_chunks.push(trimmed.to_string());
        }
    }

    if extracted_chunks.is_empty() {
        return Ok(
            "(No se encontró texto extraíble en el PDF; puede ser un PDF escaneado o con fuentes codificadas sin ToUnicode)."
                .to_string(),
        );
    }

    let page_start = args
        .get("start_page")
        .and_then(|v| v.as_u64())
        .unwrap_or(1)
        .max(1) as usize;
    let page_end = args
        .get("end_page")
        .and_then(|v| v.as_u64())
        .map(|v| v as usize);

    let total = extracted_chunks.len();
    let end_idx = page_end.unwrap_or(total).min(total);
    let start_idx = (page_start - 1).min(end_idx);
    let selected = &extracted_chunks[start_idx..end_idx];

    Ok(format!(
        "PDF ({} bloque(s) de texto, mostrando {}..={}):\n\n{}",
        total,
        start_idx + 1,
        end_idx,
        selected.join("\n\n---\n\n")
    ))
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn extract_pdf_text_ops(data: &[u8]) -> String {
    // Extrae literales (...) seguidos de Tj/TJ o dentro de bloques BT..ET
    let mut out = String::new();
    let mut i = 0usize;
    let len = data.len();
    let mut in_bt = false;
    while i < len {
        if !in_bt {
            if i + 2 <= len && &data[i..i + 2] == b"BT" {
                let prev_ok = i == 0 || data[i - 1].is_ascii_whitespace();
                let next_ok = i + 2 == len || data[i + 2].is_ascii_whitespace();
                if prev_ok && next_ok {
                    in_bt = true;
                    i += 2;
                    continue;
                }
            }
            i += 1;
            continue;
        }
        if i + 2 <= len && &data[i..i + 2] == b"ET" {
            let prev_ok = i == 0 || data[i - 1].is_ascii_whitespace();
            let next_ok = i + 2 == len || data[i + 2].is_ascii_whitespace();
            if prev_ok && next_ok {
                in_bt = false;
                if !out.ends_with('\n') && !out.is_empty() {
                    out.push('\n');
                }
                i += 2;
                continue;
            }
        }
        if data[i] == b'(' {
            i += 1;
            let mut depth = 1i32;
            let mut buf = Vec::new();
            while i < len && depth > 0 {
                let b = data[i];
                if b == b'\\' && i + 1 < len {
                    i += 1;
                    match data[i] {
                        b'n' => buf.push(b'\n'),
                        b'r' => buf.push(b'\r'),
                        b't' => buf.push(b'\t'),
                        b'(' => buf.push(b'('),
                        b')' => buf.push(b')'),
                        b'\\' => buf.push(b'\\'),
                        other => buf.push(other),
                    }
                    i += 1;
                } else if b == b'(' {
                    depth += 1;
                    buf.push(b);
                    i += 1;
                } else if b == b')' {
                    depth -= 1;
                    if depth > 0 {
                        buf.push(b);
                    }
                    i += 1;
                } else {
                    buf.push(b);
                    i += 1;
                }
            }
            let piece: String = buf
                .into_iter()
                .map(|b| if b >= 32 || b == b'\n' || b == b'\t' { b as char } else { ' ' })
                .collect();
            out.push_str(&piece);
            continue;
        }
        if i + 2 <= len && (&data[i..i + 2] == b"Td" || &data[i..i + 2] == b"TD" || &data[i..i + 2] == b"T*") {
            if !out.ends_with('\n') && !out.is_empty() {
                out.push('\n');
            }
            i += 2;
            continue;
        }
        i += 1;
    }
    out
}

// ---------------------------------------------------------------------------
// WRITE DOCUMENT (DOCX / XLSX / PDF)
// ---------------------------------------------------------------------------

pub fn write_document(path: &Path, args: &Value) -> Result<String, String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("No se pudo crear directorio: {e}"))?;
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    match ext.as_str() {
        "docx" => write_docx(path, args),
        "xlsx" => write_xlsx(path, args),
        "pdf" => write_pdf(path, args),
        other => Err(format!(
            "Formato no soportado por write_document: '.{other}'. Usa .docx, .xlsx o .pdf."
        )),
    }
}

fn write_docx(path: &Path, args: &Value) -> Result<String, String> {
    let content = args
        .get("content")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let title = args.get("title").and_then(|v| v.as_str()).unwrap_or("");

    let mut body_xml = String::new();
    if !title.is_empty() {
        body_xml.push_str(&format!(
            "<w:p><w:r><w:rPr><w:b/><w:sz w:val=\"36\"/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
            xml_escape(title)
        ));
    }
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            body_xml.push_str("<w:p/>");
        } else if let Some(h) = trimmed.strip_prefix("### ") {
            body_xml.push_str(&format!(
                "<w:p><w:r><w:rPr><w:b/><w:sz w:val=\"24\"/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
                xml_escape(h)
            ));
        } else if let Some(h) = trimmed.strip_prefix("## ") {
            body_xml.push_str(&format!(
                "<w:p><w:r><w:rPr><w:b/><w:sz w:val=\"28\"/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
                xml_escape(h)
            ));
        } else if let Some(h) = trimmed.strip_prefix("# ") {
            body_xml.push_str(&format!(
                "<w:p><w:r><w:rPr><w:b/><w:sz w:val=\"32\"/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
                xml_escape(h)
            ));
        } else {
            let text = if let Some(b) = trimmed.strip_prefix("- ") {
                format!("• {b}")
            } else {
                line.to_string()
            };
            body_xml.push_str(&format!(
                "<w:p><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
                xml_escape(&text)
            ));
        }
    }

    let doc_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
        <w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
        <w:body>{body_xml}<w:sectPr/></w:body></w:document>"
    );
    let content_types = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
        <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
        <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
        <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
        <Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>\
        </Types>";
    let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
        <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/>\
        </Relationships>";

    let file = File::create(path).map_err(|e| format!("No se pudo crear DOCX: {e}"))?;
    let mut zw = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zw.start_file("[Content_Types].xml", opts).map_err(|e| e.to_string())?;
    zw.write_all(content_types.as_bytes()).map_err(|e| e.to_string())?;
    zw.start_file("_rels/.rels", opts).map_err(|e| e.to_string())?;
    zw.write_all(rels.as_bytes()).map_err(|e| e.to_string())?;
    zw.start_file("word/document.xml", opts).map_err(|e| e.to_string())?;
    zw.write_all(doc_xml.as_bytes()).map_err(|e| e.to_string())?;
    zw.finish().map_err(|e| format!("Error finalizando DOCX: {e}"))?;

    Ok(format!("Documento DOCX creado en {}", path.display()))
}

fn col_idx_to_letters(mut idx: usize) -> String {
    let mut out = String::new();
    loop {
        let rem = idx % 26;
        out.insert(0, (b'A' + rem as u8) as char);
        if idx < 26 {
            break;
        }
        idx = idx / 26 - 1;
    }
    out
}

fn write_xlsx(path: &Path, args: &Value) -> Result<String, String> {
    let mut sheets: Vec<(String, Vec<Vec<Value>>)> = Vec::new();
    if let Some(arr) = args.get("sheets").and_then(|v| v.as_array()) {
        for (i, sh) in arr.iter().enumerate() {
            let name = sh
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("Hoja")
                .to_string();
            let safe_name = if name.is_empty() {
                format!("Sheet{}", i + 1)
            } else {
                name
            };
            let rows = sh
                .get("rows")
                .and_then(|v| v.as_array())
                .map(|rs| {
                    rs.iter()
                        .map(|r| r.as_array().cloned().unwrap_or_else(|| vec![r.clone()]))
                        .collect()
                })
                .unwrap_or_default();
            sheets.push((safe_name, rows));
        }
    } else if let Some(rs) = args.get("rows").and_then(|v| v.as_array()) {
        let rows = rs
            .iter()
            .map(|r| r.as_array().cloned().unwrap_or_else(|| vec![r.clone()]))
            .collect();
        sheets.push(("Sheet1".to_string(), rows));
    } else {
        return Err("Para escribir XLSX proporciona 'sheets' ([{name, rows}]) o 'rows'.".to_string());
    }
    if sheets.is_empty() {
        sheets.push(("Sheet1".to_string(), Vec::new()));
    }

    let file = File::create(path).map_err(|e| format!("No se pudo crear XLSX: {e}"))?;
    let mut zw = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    let mut overrides = String::new();
    let mut wb_sheets = String::new();
    let mut wb_rels = String::new();

    for (i, (name, _)) in sheets.iter().enumerate() {
        let n = i + 1;
        overrides.push_str(&format!(
            "<Override PartName=\"/xl/worksheets/sheet{n}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>"
        ));
        wb_sheets.push_str(&format!(
            "<sheet name=\"{}\" sheetId=\"{n}\" r:id=\"rId{n}\"/>",
            xml_escape(name)
        ));
        wb_rels.push_str(&format!(
            "<Relationship Id=\"rId{n}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{n}.xml\"/>"
        ));
    }

    let content_types = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
        <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
        <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
        <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
        <Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>\
        {overrides}</Types>"
    );
    let root_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
        <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/>\
        </Relationships>";
    let wb_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
        <workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
        <sheets>{wb_sheets}</sheets></workbook>"
    );
    let wb_rels_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
        <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{wb_rels}</Relationships>"
    );

    zw.start_file("[Content_Types].xml", opts).map_err(|e| e.to_string())?;
    zw.write_all(content_types.as_bytes()).map_err(|e| e.to_string())?;
    zw.start_file("_rels/.rels", opts).map_err(|e| e.to_string())?;
    zw.write_all(root_rels.as_bytes()).map_err(|e| e.to_string())?;
    zw.start_file("xl/workbook.xml", opts).map_err(|e| e.to_string())?;
    zw.write_all(wb_xml.as_bytes()).map_err(|e| e.to_string())?;
    zw.start_file("xl/_rels/workbook.xml.rels", opts).map_err(|e| e.to_string())?;
    zw.write_all(wb_rels_xml.as_bytes()).map_err(|e| e.to_string())?;

    for (i, (_name, rows)) in sheets.iter().enumerate() {
        let mut sheet_data = String::new();
        for (r_idx, row) in rows.iter().enumerate() {
            let r_num = r_idx + 1;
            sheet_data.push_str(&format!("<row r=\"{r_num}\">"));
            for (c_idx, val) in row.iter().enumerate() {
                let col = col_idx_to_letters(c_idx);
                let cell_ref = format!("{col}{r_num}");
                match val {
                    Value::Number(num) => {
                        sheet_data.push_str(&format!("<c r=\"{cell_ref}\"><v>{num}</v></c>"));
                    }
                    Value::Bool(b) => {
                        let bnum = if *b { 1 } else { 0 };
                        sheet_data.push_str(&format!(
                            "<c r=\"{cell_ref}\" t=\"b\"><v>{bnum}</v></c>"
                        ));
                    }
                    Value::Null => {}
                    other => {
                        let s = match other {
                            Value::String(st) => st.clone(),
                            _ => other.to_string(),
                        };
                        sheet_data.push_str(&format!(
                            "<c r=\"{cell_ref}\" t=\"inlineStr\"><is><t>{}</t></is></c>",
                            xml_escape(&s)
                        ));
                    }
                }
            }
            sheet_data.push_str("</row>");
        }
        let s_xml = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
            <worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
            <sheetData>{sheet_data}</sheetData></worksheet>"
        );
        zw.start_file(format!("xl/worksheets/sheet{}.xml", i + 1), opts)
            .map_err(|e| e.to_string())?;
        zw.write_all(s_xml.as_bytes()).map_err(|e| e.to_string())?;
    }

    zw.finish().map_err(|e| format!("Error finalizando XLSX: {e}"))?;
    Ok(format!(
        "Libro XLSX creado en {} ({} hoja(s))",
        path.display(),
        sheets.len()
    ))
}

fn pdf_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        let b = ch as u32;
        if b == b'(' as u32 || b == b')' as u32 || b == b'\\' as u32 {
            out.push('\\');
            out.push(ch);
        } else if (32..=126).contains(&b) {
            out.push(ch);
        } else if (160..=255).contains(&b) {
            // WinAnsiEncoding octal escape para tildes y ñ
            out.push_str(&format!("\\{:03o}", b));
        } else {
            out.push('?');
        }
    }
    out
}

fn wrap_pdf_line(line: &str, max_chars: usize) -> Vec<String> {
    if line.is_empty() {
        return vec![String::new()];
    }
    let mut out = Vec::new();
    let mut cur = String::new();
    for word in line.split_whitespace() {
        if cur.is_empty() {
            cur.push_str(word);
        } else if cur.chars().count() + 1 + word.chars().count() <= max_chars {
            cur.push(' ');
            cur.push_str(word);
        } else {
            out.push(cur);
            cur = word.to_string();
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn write_pdf(path: &Path, args: &Value) -> Result<String, String> {
    let content = args.get("content").and_then(|v| v.as_str()).unwrap_or("");
    let title = args.get("title").and_then(|v| v.as_str()).unwrap_or("");

    let mut visual_lines: Vec<(bool, f32, String)> = Vec::new();
    if !title.is_empty() {
        for l in wrap_pdf_line(title, 62) {
            visual_lines.push((true, 16.0, l));
        }
        visual_lines.push((false, 11.0, String::new()));
    }
    for raw in content.lines() {
        let trimmed = raw.trim();
        if let Some(h) = trimmed.strip_prefix("# ") {
            for l in wrap_pdf_line(h, 66) {
                visual_lines.push((true, 14.0, l));
            }
        } else if let Some(h) = trimmed.strip_prefix("## ") {
            for l in wrap_pdf_line(h, 74) {
                visual_lines.push((true, 12.5, l));
            }
        } else {
            for l in wrap_pdf_line(raw, 86) {
                visual_lines.push((false, 11.0, l));
            }
        }
    }
    if visual_lines.is_empty() {
        visual_lines.push((false, 11.0, String::new()));
    }

    // Dividir en páginas A4 (595 x 842 pt), ~48 líneas por página
    const LINES_PER_PAGE: usize = 46;
    let pages: Vec<&[(bool, f32, String)]> = visual_lines.chunks(LINES_PER_PAGE).collect();

    // Objetos PDF:
    // 1: Catalog, 2: Pages, 3: Helvetica, 4: Helvetica-Bold
    // Para cada página k (0..N): page_obj = 5 + 2*k, content_obj = 6 + 2*k
    let mut pdf = Vec::<u8>::new();
    pdf.extend_from_slice(b"%PDF-1.4\n");
    let mut offsets: Vec<usize> = vec![0]; // 1-indexed

    let mut write_obj = |id: usize, body: &[u8]| {
        while offsets.len() <= id {
            offsets.push(0);
        }
        offsets[id] = pdf.len();
        pdf.extend_from_slice(format!("{id} 0 obj\n").as_bytes());
        pdf.extend_from_slice(body);
        pdf.extend_from_slice(b"\nendobj\n");
    };

    write_obj(1, b"<< /Type /Catalog /Pages 2 0 R >>");

    let kids: Vec<String> = (0..pages.len())
        .map(|k| format!("{} 0 R", 5 + 2 * k))
        .collect();
    let pages_body = format!(
        "<< /Type /Pages /Kids [{}] /Count {} >>",
        kids.join(" "),
        pages.len()
    );
    write_obj(2, pages_body.as_bytes());
    write_obj(
        3,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
    );
    write_obj(
        4,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>",
    );

    for (k, chunk) in pages.iter().enumerate() {
        let page_id = 5 + 2 * k;
        let content_id = 6 + 2 * k;
        let page_body = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {content_id} 0 R >>"
        );
        write_obj(page_id, page_body.as_bytes());

        let mut stream = String::from("BT\n54 788 Td\n");
        let mut cur_y = 788.0_f32;
        for (idx, (bold, size, line)) in chunk.iter().enumerate() {
            let font = if *bold { "/F2" } else { "/F1" };
            let lead = size + 4.5;
            if idx > 0 {
                stream.push_str(&format!("0 -{lead:.1} Td\n"));
                cur_y -= lead;
                let _ = cur_y;
            }
            stream.push_str(&format!("{font} {size:.1} Tf ({}) Tj\n", pdf_escape(line)));
        }
        stream.push_str("ET\n");
        let content_body = format!(
            "<< /Length {} >>\nstream\n{}endstream",
            stream.len(),
            stream
        );
        write_obj(content_id, content_body.as_bytes());
    }

    let xref_offset = pdf.len();
    let total_objs = offsets.len();
    pdf.extend_from_slice(format!("xref\n0 {total_objs}\n0000000000 65535 f \n").as_bytes());
    for off in offsets.iter().skip(1) {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {total_objs} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n"
        )
        .as_bytes(),
    );

    fs::write(path, &pdf).map_err(|e| format!("No se pudo escribir PDF: {e}"))?;
    Ok(format!(
        "PDF creado en {} ({} página(s), {} bytes)",
        path.display(),
        pages.len(),
        pdf.len()
    ))
}
