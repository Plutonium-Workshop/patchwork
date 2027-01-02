//! DNS zone export (BIND) and import (BIND, CSV, JSON) helpers.
//!
//! The import parser is deliberately strict: it returns one clear error instead of silently
//! dropping a record. Valid records are validated with the same [`DnsRecordInput`] rules used by
//! the record form, so an import cannot submit data that the manual editor would reject.

use super::types::{
    normalize_record_type, proxiable_type, DnsRecord, DnsRecordInput, SUPPORTED_DNS_TYPES,
};
use serde_json::Value;

/// Export DNS records for a zone as a BIND zone file. Proxied records keep a trailing
/// `; proxied` comment so a Patchwork export can be imported again with the proxy state intact.
pub fn export_bind(zone_name: &str, records: &[DnsRecord]) -> String {
    let zone = zone_name.trim().trim_end_matches('.');
    let origin = if zone.is_empty() { "example.com".to_string() } else { zone.to_string() };
    let mut out = String::new();
    out.push_str(&format!("; Patchwork DNS export for {origin}\n"));
    out.push_str("; TTL 1 (Auto) is exported as 300 seconds because BIND has no Auto TTL.\n");
    out.push_str("; Records marked \"; proxied\" were proxied through Cloudflare.\n");
    out.push_str(&format!("$ORIGIN {origin}.\n"));
    out.push_str("$TTL 300\n");
    for record in records {
        let rtype = normalize_record_type(&record.rtype);
        if rtype.is_empty() {
            continue;
        }
        let owner = bind_owner(&record.name, &origin);
        let ttl = if record.ttl == 1 || record.ttl < 120 { 300 } else { record.ttl };
        let rdata = bind_rdata(record, &rtype);
        if rdata.is_empty() {
            continue;
        }
        let mut line = format!("{owner} {ttl} IN {rtype} {rdata}");
        if record.proxied && proxiable_type(&rtype) {
            line.push_str(" ; proxied");
        }
        if let Some(comment) = record.comment.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
            // Keep human notes readable without breaking the trailing marker.
            let clean: String = comment.chars().map(|c| if c == '\n' || c == '\r' { ' ' } else { c }).collect();
            if record.proxied && proxiable_type(&rtype) {
                line = format!("{line} · {}", clean);
            } else {
                line.push_str(&format!(" ; {}", clean));
            }
        }
        out.push_str(&line);
        out.push('\n');
    }
    out
}

fn bind_owner(name: &str, zone: &str) -> String {
    let name = name.trim();
    if name.is_empty() || name == "@" || name.eq_ignore_ascii_case(zone) {
        return "@".into();
    }
    let suffix = format!(".{}", zone.to_ascii_lowercase());
    if name.to_ascii_lowercase().ends_with(&suffix) {
        let cut = name.len() - suffix.len();
        return name[..cut].to_string();
    }
    name.trim_end_matches('.').to_string()
}

fn bind_rdata(record: &DnsRecord, rtype: &str) -> String {
    let content = record.content.trim();
    match rtype {
        "MX" => {
            let priority = record.priority.unwrap_or(10);
            format!("{priority} {}", absolute_target(content))
        }
        "SRV" => {
            let priority = record.priority.unwrap_or(0);
            format!("{priority} {content}")
        }
        "CNAME" | "NS" | "PTR" => absolute_target(content),
        "TXT" | "SPF" => format!("\"{}\"", content.replace('\\', "\\\\").replace('"', "\\\"")),
        "CAA" => {
            if content.contains('"') {
                content.to_string()
            } else {
                let mut parts = content.splitn(3, char::is_whitespace);
                match (parts.next(), parts.next(), parts.next()) {
                    (Some(flag), Some(tag), Some(value)) if !value.trim().is_empty() => {
                        format!("{flag} {tag} \"{}\"", value.trim().trim_matches('"'))
                    }
                    _ => content.to_string(),
                }
            }
        }
        _ => content.to_string(),
    }
}

fn absolute_target(content: &str) -> String {
    let content = content.trim();
    if content.is_empty() || content.ends_with('.') {
        content.to_string()
    } else {
        format!("{content}.")
    }
}

/// Parse DNS records from BIND, CSV or JSON text. Returns valid records plus non-fatal warnings.
/// `zone_name` is used to make relative BIND owner names and `$ORIGIN` values zone-relative.
pub fn parse_dns_import(
    input: &str,
    zone_name: &str,
) -> Result<(Vec<DnsRecordInput>, Vec<String>), String> {
    let trimmed = input.trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return Err("Paste BIND, CSV or JSON records, or choose a file.".into());
    }
    let zone = zone_name.trim().trim_end_matches('.');
    if trimmed.starts_with('[') || trimmed.starts_with('{') {
        parse_json_import(trimmed)
    } else if looks_like_csv(trimmed) {
        parse_csv_import(trimmed, zone)
    } else {
        parse_bind_import(trimmed, zone)
    }
}

fn push_unique(warnings: &mut Vec<String>, warning: String) {
    if !warnings.contains(&warning) {
        warnings.push(warning);
    }
}

fn normalize_import_ttl(raw: Option<u32>, warnings: &mut Vec<String>) -> u32 {
    match raw {
        None | Some(1) => 1,
        Some(ttl) if (120..=86400).contains(&ttl) => ttl,
        Some(ttl) => {
            push_unique(
                warnings,
                format!("TTL {ttl} is not supported by Cloudflare; changed it to Auto (1)."),
            );
            1
        }
    }
}

fn parse_bool(value: Option<&Value>) -> Option<bool> {
    match value {
        Some(Value::Bool(b)) => Some(*b),
        Some(Value::Number(n)) => Some(n.as_u64().unwrap_or(0) != 0),
        Some(Value::String(s)) => match s.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" | "on" | "proxied" => Some(true),
            "false" | "0" | "no" | "off" | "dns only" | "" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

fn parse_priority(value: Option<&Value>) -> Option<u16> {
    match value {
        Some(Value::Number(n)) => n.as_u64().and_then(|v| u16::try_from(v).ok()),
        Some(Value::String(s)) => s.trim().parse::<u16>().ok(),
        _ => None,
    }
}

fn json_string(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn parse_json_import(input: &str) -> Result<(Vec<DnsRecordInput>, Vec<String>), String> {
    let value: Value = serde_json::from_str(input).map_err(|e| format!("Invalid JSON: {e}"))?;
    let items = match &value {
        Value::Array(items) => items.clone(),
        Value::Object(map) => map
            .get("records")
            .or_else(|| map.get("result"))
            .and_then(Value::as_array)
            .cloned()
            .ok_or_else(|| "JSON import needs an array of records or an object with a \"records\" array.".to_string())?,
        _ => return Err("JSON import must be an array of records or an object with a \"records\" array.".into()),
    };
    if items.is_empty() {
        return Err("No records were found in the JSON input.".into());
    }
    let mut records = Vec::new();
    let mut warnings = Vec::new();
    let mut errors = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let Some(obj) = item.as_object() else {
            errors.push(format!("Record {} is not a JSON object.", index + 1));
            continue;
        };
        let name = json_string(obj.get("name"));
        let rtype = normalize_record_type(&json_string(obj.get("type").or_else(|| obj.get("rtype"))));
        let content = json_string(obj.get("content"));
        let ttl_raw = match obj.get("ttl") {
            Some(Value::Number(n)) => n.as_u64().and_then(|v| u32::try_from(v).ok()),
            Some(Value::String(s)) => s.trim().parse::<u32>().ok(),
            _ => None,
        };
        let ttl = normalize_import_ttl(ttl_raw, &mut warnings);
        let priority = parse_priority(obj.get("priority"));
        let proxied = parse_bool(obj.get("proxied")).unwrap_or(false) && proxiable_type(&rtype);
        let comment = match obj.get("comment") {
            Some(Value::String(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
            _ => None,
        };
        let record = DnsRecordInput {
            name,
            rtype,
            content,
            ttl,
            proxied,
            priority,
            comment,
        };
        match record.validate() {
            Ok(()) => records.push(record),
            Err(e) => errors.push(format!("Record {}: {e}", index + 1)),
        }
    }
    finish_import(records, warnings, errors)
}

fn looks_like_csv(input: &str) -> bool {
    let first = input.lines().find(|l| !l.trim().is_empty()).unwrap_or("").to_ascii_lowercase();
    let has_comma = first.contains(',');
    let has_header = first.contains("name") && (first.contains("type") || first.contains("rtype")) && first.contains("content");
    has_comma && (has_header || is_headerless_csv_row(&first))
}

fn is_headerless_csv_row(line: &str) -> bool {
    let cols: Vec<String> = line.split(',').map(|c| c.trim().trim_matches('"').to_ascii_uppercase()).collect();
    cols.len() >= 3 && cols.get(1).map(|t| SUPPORTED_DNS_TYPES.contains(&t.as_str())).unwrap_or(false)
}

fn parse_csv_line(line: &str) -> Result<Vec<String>, String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    current.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                current.push(ch);
            }
        } else if ch == '"' {
            in_quotes = true;
        } else if ch == ',' {
            fields.push(current.trim().to_string());
            current.clear();
        } else {
            current.push(ch);
        }
    }
    if in_quotes {
        return Err("unterminated quoted CSV field".into());
    }
    fields.push(current.trim().to_string());
    Ok(fields)
}

fn parse_csv_import(input: &str, zone: &str) -> Result<(Vec<DnsRecordInput>, Vec<String>), String> {
    let mut lines = input.lines().enumerate().filter(|(_, l)| !l.trim().is_empty());
    let Some((_, first)) = lines.next() else {
        return Err("No CSV rows found.".into());
    };
    let first_cols = parse_csv_line(first.trim()).map_err(|e| format!("Line 1: {e}"))?;
    let first_lower: Vec<String> = first_cols.iter().map(|c| c.trim().trim_start_matches('\u{feff}').to_ascii_lowercase()).collect();
    let has_header = first_lower.iter().any(|c| c == "name") && first_lower.iter().any(|c| c == "type" || c == "rtype");
    let mut name_idx = 0usize;
    let mut type_idx = 1usize;
    let mut content_idx = 2usize;
    let mut ttl_idx = 3usize;
    let mut proxied_idx = 4usize;
    let mut priority_idx = 5usize;
    let mut comment_idx = 6usize;
    let mut data_lines: Vec<(usize, &str)> = Vec::new();
    if has_header {
        let find = |names: &[&str], default: usize| {
            first_lower
                .iter()
                .position(|c| names.contains(&c.as_str()))
                .unwrap_or(default)
        };
        name_idx = find(&["name", "host", "owner"], 0);
        type_idx = find(&["type", "rtype"], 1);
        content_idx = find(&["content", "value", "data", "target"], 2);
        ttl_idx = find(&["ttl"], 3);
        proxied_idx = find(&["proxied", "proxy"], 4);
        priority_idx = find(&["priority"], 5);
        comment_idx = find(&["comment", "note"], 6);
        data_lines.extend(lines);
    } else {
        data_lines.push((0, first));
        data_lines.extend(lines);
    }
    if data_lines.is_empty() {
        return Err("The CSV file has a header but no record rows.".into());
    }
    let mut records = Vec::new();
    let mut warnings = Vec::new();
    let mut errors = Vec::new();
    for (line_no, raw) in data_lines {
        let cols = match parse_csv_line(raw.trim()) {
            Ok(c) => c,
            Err(e) => {
                errors.push(format!("Line {}: {e}", line_no + 1));
                continue;
            }
        };
        let get = |idx: usize| cols.get(idx).map(|s| s.trim()).unwrap_or("");
        let mut record = DnsRecordInput {
            name: get(name_idx).to_string(),
            rtype: normalize_record_type(get(type_idx)),
            content: get(content_idx).to_string(),
            ttl: normalize_import_ttl(get(ttl_idx).parse::<u32>().ok(), &mut warnings),
            proxied: false,
            priority: get(priority_idx).parse::<u16>().ok(),
            comment: {
                let c = get(comment_idx);
                if c.is_empty() { None } else { Some(c.to_string()) }
            },
        };
        if !zone.is_empty() {
            record.name = normalize_owner_from_fqdn(&record.name, zone);
        }
        let proxied_raw = get(proxied_idx).to_ascii_lowercase();
        record.proxied = matches!(proxied_raw.as_str(), "true" | "1" | "yes" | "on" | "proxied") && proxiable_type(&record.rtype);
        if matches!(record.rtype.as_str(), "MX" | "SRV") && record.priority.is_none() {
            // Also accept priority at the start of the content column for CSV exports from other tools.
            if let Some((first, rest)) = record.content.split_once(char::is_whitespace) {
                if let Ok(priority) = first.parse::<u16>() {
                    record.priority = Some(priority);
                    record.content = rest.trim().to_string();
                }
            }
        }
        match record.validate() {
            Ok(()) => records.push(record),
            Err(e) => errors.push(format!("Line {}: {e}", line_no + 1)),
        }
    }
    finish_import(records, warnings, errors)
}

fn finish_import(
    records: Vec<DnsRecordInput>,
    warnings: Vec<String>,
    errors: Vec<String>,
) -> Result<(Vec<DnsRecordInput>, Vec<String>), String> {
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    if records.is_empty() {
        return Err("No DNS records were found in the input.".into());
    }
    Ok((records, warnings))
}

fn split_bind_comment(line: &str) -> (String, Option<String>) {
    let mut out = String::new();
    let mut comment = None;
    let mut in_quotes = false;
    let mut escaped = false;
    for (index, ch) in line.char_indices() {
        if escaped {
            out.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' {
            out.push(ch);
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_quotes = !in_quotes;
            out.push(ch);
            continue;
        }
        if ch == ';' && !in_quotes {
            comment = Some(line[index + 1..].trim().to_string());
            break;
        }
        out.push(ch);
    }
    (out, comment)
}

fn tokenize_bind(code: &str) -> Result<Vec<String>, String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut escaped = false;
    let mut has_token = false;
    for ch in code.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            has_token = true;
            continue;
        }
        if ch == '\\' && in_quotes {
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_quotes = !in_quotes;
            has_token = true;
            continue;
        }
        if !in_quotes && ch.is_whitespace() {
            if has_token {
                tokens.push(current.clone());
                current.clear();
                has_token = false;
            }
        } else {
            current.push(ch);
            has_token = true;
        }
    }
    if in_quotes {
        return Err("unterminated quoted string".into());
    }
    if has_token {
        tokens.push(current);
    }
    Ok(tokens)
}

fn parse_bind_import(input: &str, zone: &str) -> Result<(Vec<DnsRecordInput>, Vec<String>), String> {
    let mut records = Vec::new();
    let mut warnings = Vec::new();
    let default_origin = if zone.is_empty() { String::new() } else { zone.to_string() };
    let mut origin = default_origin.clone();
    let mut default_ttl: u32 = 1;
    let mut last_owner: Option<String> = None;
    let mut logical = String::new();
    let mut logical_line = 1usize;
    let mut comment_for_line: Option<String> = None;
    let mut depth = 0i32;
    let lines: Vec<&str> = input.lines().collect();

    for (idx, raw) in lines.iter().enumerate() {
        let line_no = idx + 1;
        let (code, comment) = split_bind_comment(raw);
        if logical.is_empty() {
            logical_line = line_no;
            comment_for_line = None;
        }
        if comment_for_line.is_none() {
            comment_for_line = comment.clone();
        }
        let clean: String = code.chars().filter(|c| *c != '(' && *c != ')').collect();
        depth += code.chars().filter(|c| *c == '(').count() as i32;
        depth -= code.chars().filter(|c| *c == ')').count() as i32;
        if !logical.is_empty() {
            logical.push(' ');
        }
        logical.push_str(clean.trim());
        if depth > 0 {
            continue;
        }
        depth = 0;
        let statement = std::mem::take(&mut logical);
        let trimmed = statement.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('$') {
            let parts: Vec<&str> = trimmed.split_whitespace().collect();
            match parts.first().map(|s| s.to_ascii_uppercase()).as_deref() {
                Some("$TTL") => {
                    if let Some(ttl) = parts.get(1).and_then(|s| s.parse::<u32>().ok()) {
                        default_ttl = normalize_import_ttl(Some(ttl), &mut warnings);
                    } else {
                        return Err(format!("Line {logical_line}: $TTL needs a number of seconds."));
                    }
                }
                Some("$ORIGIN") => {
                    if let Some(value) = parts.get(1) {
                        origin = value.trim().trim_end_matches('.').to_string();
                    }
                }
                Some("$INCLUDE") => {
                    return Err(format!("Line {logical_line}: $INCLUDE files are not supported. Paste the included records instead."));
                }
                _ => {}
            }
            continue;
        }
        let tokens = tokenize_bind(trimmed).map_err(|e| format!("Line {logical_line}: {e}"))?;
        if tokens.is_empty() {
            continue;
        }
        let mut pos = 0usize;
        let first_upper = tokens[0].to_ascii_uppercase();
        let first_is_type = SUPPORTED_DNS_TYPES.contains(&first_upper.as_str());
        let first_is_ttl = tokens[0].parse::<u32>().is_ok();
        let first_is_class = matches!(first_upper.as_str(), "IN" | "CH" | "HS");
        // A name such as "txt" or "mx" looks like a record type. Treat the first token as a type
        // only when no later token is also a type; otherwise it is the owner name.
        let has_later_type = tokens
            .iter()
            .skip(1)
            .any(|t| SUPPORTED_DNS_TYPES.contains(&t.to_ascii_uppercase().as_str()));
        let owner_omitted = first_is_ttl || first_is_class || (first_is_type && !has_later_type);
        let owner = if owner_omitted {
            last_owner
                .clone()
                .ok_or_else(|| format!("Line {logical_line}: record has no owner name."))?
        } else {
            pos = 1;
            tokens[0].clone()
        };
        let mut ttl = default_ttl;
        let mut saw_ttl = false;
        let mut rtype: Option<String> = None;
        while pos < tokens.len() {
            let token = &tokens[pos];
            let upper = token.to_ascii_uppercase();
            if SUPPORTED_DNS_TYPES.contains(&upper.as_str()) {
                rtype = Some(upper);
                pos += 1;
                break;
            }
            if matches!(upper.as_str(), "IN" | "CH" | "HS") {
                pos += 1;
                continue;
            }
            if !saw_ttl {
                if let Ok(value) = token.parse::<u32>() {
                    ttl = normalize_import_ttl(Some(value), &mut warnings);
                    saw_ttl = true;
                    pos += 1;
                    continue;
                }
            }
            return Err(format!(
                "Line {logical_line}: unsupported record type \"{token}\". Supported types: {}.",
                SUPPORTED_DNS_TYPES.join(", ")
            ));
        }
        let Some(rtype) = rtype else {
            return Err(format!("Line {logical_line}: record is missing a type."));
        };
        let rdata = &tokens[pos..];
        if rdata.is_empty() {
            return Err(format!("Line {logical_line}: {rtype} record is missing its content."));
        }
        let mut priority: Option<u16> = None;
        let content = match rtype.as_str() {
            "MX" => {
                if rdata.len() < 2 {
                    return Err(format!("Line {logical_line}: MX needs priority and mail server."));
                }
                priority = Some(
                    rdata[0]
                        .parse::<u16>()
                        .map_err(|_| format!("Line {logical_line}: MX priority must be a number."))?,
                );
                strip_target_dot(&rdata[1..].join(" "))
            }
            "SRV" => {
                if rdata.len() < 4 {
                    return Err(format!("Line {logical_line}: SRV needs priority, weight, port and target."));
                }
                priority = Some(
                    rdata[0]
                        .parse::<u16>()
                        .map_err(|_| format!("Line {logical_line}: SRV priority must be a number."))?,
                );
                let target = strip_target_dot(rdata.last().unwrap());
                format!("{} {} {}", rdata[1], rdata[2], target)
            }
            "CNAME" | "NS" | "PTR" => strip_target_dot(&rdata.join(" ")),
            "CAA" => {
                if rdata.len() < 3 {
                    return Err(format!("Line {logical_line}: CAA needs flags, tag and value."));
                }
                format!("{} {} \"{}\"", rdata[0], rdata[1], rdata[2..].join(" ").trim_matches('"'))
            }
            "TXT" | "SPF" => rdata.join(" "),
            _ => rdata.join(" "),
        };
        let name = resolve_owner(&owner, &origin, zone);
        let proxied = comment_for_line
            .as_deref()
            .map(|c| {
                let lower = c.to_ascii_lowercase();
                lower.contains("proxied") && !lower.contains("dns only") && !lower.contains("not proxied")
            })
            .unwrap_or(false)
            && proxiable_type(&rtype);
        let record = DnsRecordInput {
            name,
            rtype,
            content,
            ttl: if proxied { 1 } else { ttl },
            proxied,
            priority,
            comment: None,
        };
        match record.validate() {
            Ok(()) => {
                last_owner = Some(owner);
                records.push(record);
            }
            Err(e) => return Err(format!("Line {logical_line}: {e}")),
        }
    }
    if depth > 0 {
        return Err("Unclosed parenthesis in BIND zone file.".into());
    }
    if records.is_empty() {
        return Err("No DNS records were found in the BIND input.".into());
    }
    Ok((records, warnings))
}

fn strip_target_dot(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed == "." {
        ".".to_string()
    } else {
        trimmed.trim_end_matches('.').to_string()
    }
}

fn normalize_owner_from_fqdn(name: &str, zone: &str) -> String {
    let name = name.trim().trim_end_matches('.');
    if name.is_empty() || name == "@" {
        return name.to_string();
    }
    let zone = zone.trim().trim_end_matches('.');
    if zone.is_empty() {
        return name.to_string();
    }
    if name.eq_ignore_ascii_case(zone) {
        return "@".into();
    }
    let suffix = format!(".{}", zone.to_ascii_lowercase());
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(&suffix) && name.len() > suffix.len() {
        return name[..name.len() - suffix.len()].to_string();
    }
    name.to_string()
}

fn resolve_owner(raw: &str, origin: &str, zone: &str) -> String {
    let raw = raw.trim();
    let zone = zone.trim().trim_end_matches('.');
    let origin = origin.trim().trim_end_matches('.');
    if zone.is_empty() {
        return raw.trim_end_matches('.').to_string();
    }
    let origin = if origin.is_empty() { zone } else { origin };
    let fqdn = if raw == "@" {
        origin.to_string()
    } else if raw.ends_with('.') {
        raw.trim_end_matches('.').to_string()
    } else if raw.eq_ignore_ascii_case(zone) || raw.eq_ignore_ascii_case(origin) {
        raw.to_string()
    } else {
        format!("{raw}.{origin}")
    };
    normalize_owner_from_fqdn(&fqdn, zone)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(name: &str, rtype: &str, content: &str) -> DnsRecord {
        DnsRecord {
            id: "id".into(),
            zone_id: "zone".into(),
            zone_name: "example.com".into(),
            name: name.into(),
            rtype: rtype.into(),
            content: content.into(),
            ttl: 300,
            proxied: false,
            proxiable: proxiable_type(rtype),
            priority: None,
            comment: None,
            tags: vec![],
            created_on: None,
            modified_on: None,
        }
    }

    #[test]
    fn exports_bind_zone() {
        let mut mx = record("example.com", "MX", "mail.example.com");
        mx.priority = Some(10);
        let mut txt = record("txt", "TXT", "v=spf1 -all \"quoted\"");
        txt.ttl = 1;
        let proxied = DnsRecord { proxied: true, ..record("www.example.com", "A", "203.0.113.10") };
        let text = export_bind("example.com", &[mx, txt, proxied]);
        assert!(text.contains("$ORIGIN example.com."));
        assert!(text.contains("@ 300 IN MX 10 mail.example.com."));
        assert!(text.contains("txt 300 IN TXT \"v=spf1 -all \\\"quoted\\\"\""));
        assert!(text.contains("www 300 IN A 203.0.113.10 ; proxied"));
    }

    #[test]
    fn parses_bind_zone_with_directives_and_comments() {
        let input = r#"
; comment
$ORIGIN example.com.
$TTL 3600
@ IN A 203.0.113.10
www 300 IN CNAME example.com. ; proxied
mail IN A 203.0.113.11 ; mail server
_sip._tcp 300 IN SRV 10 5 5060 sip.example.com.
@ IN MX 10 mail.example.com.
txt IN TXT "v=spf1 include:_spf.example.com ~all"
@ IN CAA 0 issue "letsencrypt.org"
"#;
        let (records, warnings) = parse_dns_import(input, "example.com").expect("parse bind");
        assert!(warnings.is_empty());
        assert_eq!(records.len(), 7);
        assert_eq!(records[0].name, "@");
        assert_eq!(records[0].rtype, "A");
        assert_eq!(records[0].ttl, 3600);
        assert_eq!(records[1].name, "www");
        assert!(records[1].proxied);
        assert_eq!(records[1].content, "example.com");
        let srv = records.iter().find(|r| r.rtype == "SRV").unwrap();
        assert_eq!(srv.priority, Some(10));
        assert_eq!(srv.content, "5 5060 sip.example.com");
        let mx = records.iter().find(|r| r.rtype == "MX").unwrap();
        assert_eq!(mx.priority, Some(10));
        assert_eq!(mx.content, "mail.example.com");
        let txt = records.iter().find(|r| r.rtype == "TXT").unwrap();
        assert_eq!(txt.content, "v=spf1 include:_spf.example.com ~all");
        let caa = records.iter().find(|r| r.rtype == "CAA").unwrap();
        assert_eq!(caa.content, "0 issue \"letsencrypt.org\"");
    }

    #[test]
    fn parses_csv_with_header_and_proxy() {
        let input = "name,type,content,ttl,proxied,priority\n@,A,203.0.113.10,1,true,\nwww,CNAME,example.com,300,false,\n@,MX,mail.example.com,3600,false,10\n";
        let (records, _) = parse_dns_import(input, "example.com").expect("parse csv");
        assert_eq!(records.len(), 3);
        assert!(records[0].proxied);
        assert_eq!(records[1].ttl, 300);
        assert_eq!(records[2].priority, Some(10));
    }

    #[test]
    fn parses_json_and_reports_errors() {
        let input = r#"[
            {"name":"@","type":"A","content":"203.0.113.10","ttl":300},
            {"name":"www","type":"CNAME","content":"example.com","proxied":true}
        ]"#;
        let (records, _) = parse_dns_import(input, "example.com").expect("parse json");
        assert_eq!(records.len(), 2);
        assert!(records[1].proxied);

        let bad = r#"[{"name":"www","type":"A","content":"not-an-ip"}]"#;
        let err = parse_dns_import(bad, "example.com").unwrap_err();
        assert!(err.contains("IPv4"));
    }

    #[test]
    fn rejects_bad_bind_line() {
        let input = "$TTL 300\n@ IN A not-an-ip\n";
        let err = parse_dns_import(input, "example.com").unwrap_err();
        assert!(err.contains("Line 2"));
        assert!(err.contains("IPv4"));
    }

    #[test]
    fn normalizes_relative_and_absolute_owners() {
        let input = "$ORIGIN sub.example.com.\n$TTL 300\napp IN A 203.0.113.9\n@ IN A 203.0.113.10\n";
        let (records, _) = parse_dns_import(input, "example.com").expect("parse");
        assert_eq!(records[0].name, "app.sub");
        assert_eq!(records[1].name, "sub");
    }
}
