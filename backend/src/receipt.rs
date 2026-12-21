//! Receipt parsing for the BagiBill feature.
//!
//! The receipt flow is: client sends an image (+ OCR text lines with their
//! normalized bounding boxes) → this module turns the lines into structured
//! bill data (merchant, items, subtotal/service/tax lines) using deterministic
//! heuristics, optionally improving it with the configured AI provider chain.
//!
//! OCR itself happens on the client (browser: no OCR engine in WASM today; the
//! mobile web/native shell uses the platform recognizer). The server only
//! parses text, which keeps the feature usable from any client.

use serde::{Deserialize, Serialize};

use crate::ai::AiState;
use crate::ai::provider::{ChatRequest, ChatRole, ChatTurn};

pub const MAX_LINES: usize = 400;
pub const MAX_LINE_CHARS: usize = 300;

#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ReceiptLine {
    /// Text as recognized.
    pub text: String,
    /// Normalized coordinates in [0,1]; top-left origin (y=0 top of image).
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default)]
    pub w: f64,
    #[serde(default)]
    pub h: f64,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ParsedItem {
    pub name: String,
    pub qty: i64,
    /// Harga satuan sebelum service/pajak.
    pub unit_price: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct ParsedReceipt {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merchant: Option<String>,
    pub items: Vec<ParsedItem>,
    pub subtotal: Option<i64>,
    pub service_pct: Option<f64>,
    pub tax_pct: Option<f64>,
    pub reported_total: Option<i64>,
    /// true when an AI provider refined the heuristics output.
    pub ai_used: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
}

// ---------------------------------------------------------------- helpers

/// Normalizes a price string: "145.000,00" / "145.000" / "145,000.00" →
/// 145000. Indonesian receipts use `.` as thousands separator and `,` for
/// decimals; English-style output uses the opposite. Both are handled by
/// checking the last separator's position.
pub fn parse_price(raw: &str) -> Option<i64> {
    // Keep only digits and separators; "Rp " prefix and other letters drop out.
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.' || *c == ',' || *c == ' ')
        .collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        return None;
    }
    let digits_only: String = cleaned.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits_only.is_empty() {
        return None;
    }
    let last_dot = cleaned.rfind('.');
    let last_comma = cleaned.rfind(',');
    // `frac` holds the decimal digits (0..=2); `int` the integer digits.
    let (int_part, frac_part) = match (last_dot, last_comma) {
        (Some(d), Some(c)) => {
            let (sep_pos, sep) = if d > c { (d, '.') } else { (c, ',') };
            let other = if sep == '.' { ',' } else { '.' };
            let int: String = cleaned[..sep_pos].replace(other, "");
            let frac: String = cleaned[sep_pos + 1..].replace(other, "");
            (int, frac[..frac.len().min(2)].to_owned())
        }
        (Some(_), None) => {
            let d = last_dot.unwrap();
            let after = &cleaned[d + 1..];
            if after.len() == 3 && !cleaned[..d].is_empty() {
                (cleaned.replace('.', ""), String::new())
            } else {
                (
                    cleaned[..d].replace('.', ""),
                    after[..after.len().min(2)].to_owned(),
                )
            }
        }
        (None, Some(_)) => {
            let c = last_comma.unwrap();
            let after = &cleaned[c + 1..];
            if after.len() == 3 && !cleaned[..c].is_empty() {
                (cleaned.replace(',', ""), String::new())
            } else {
                (
                    cleaned[..c].replace(',', ""),
                    after[after.len() - after.len().min(2)..].to_owned(),
                )
            }
        }
        (None, None) => (cleaned.to_owned(), String::new()),
    };
    let int_num: i64 = int_part.parse().ok()?;
    let frac_num: i64 = if frac_part.is_empty() {
        0
    } else {
        frac_part.parse().unwrap_or(0)
    };
    // 145.000,00 -> int=145000, frac="00" -> 145000. 145,5 -> int=145, frac="5" -> 145.
    let frac_scale = 10i64.pow(frac_part.len() as u32);
    let value = if frac_scale == 0 {
        int_num
    } else {
        (int_num * frac_scale + frac_num) / frac_scale
    };
    Some(value)
}

fn lower(text: &str) -> String {
    text.to_lowercase()
}

/// Detects quantity × price patterns like "1 Porsi x Rp 145.000,00",
/// "2Porsi x Rp 90.000", "3 x 15000".
fn parse_qty_price(text: &str) -> Option<(i64, i64)> {
    let lower = lower(text);
    let stripped: String = lower
        .replace("porsi", " ")
        .replace("pcs", " ")
        .replace("rbu", "000")
        .replace("rp", " ");
    // find "<qty> x <price>"
    let chars: Vec<char> = stripped.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let starts_num = c.is_ascii_digit() && (i == 0 || !chars[i - 1].is_ascii_alphanumeric());
        if !starts_num {
            i += 1;
            continue;
        }
        // parse qty
        let mut j = i;
        while j < chars.len() && chars[j].is_ascii_digit() {
            j += 1;
        }
        let qty: i64 = chars[i..j].iter().collect::<String>().parse().ok()?;
        // skip spaces
        while j < chars.len() && chars[j] == ' ' {
            j += 1;
        }
        if j >= chars.len() || (chars[j] != 'x' && chars[j] != 'X' && chars[j] != '×') {
            i = j;
            continue;
        }
        j += 1;
        while j < chars.len() && !chars[j].is_ascii_digit() {
            j += 1;
        }
        let start = j;
        while j < chars.len()
            && (chars[j].is_ascii_digit() || chars[j] == '.' || chars[j] == ',' || chars[j] == ' ')
        {
            j += 1;
        }
        let price_str: String = chars[start..j].iter().collect();
        if let Some(price) = parse_price(&price_str)
            && qty > 0
            && qty <= 999
            && price > 0
        {
            return Some((qty, price));
        }
        i = j + 1;
    }
    None
}

/// Extracts the numeric part of a line, e.g. "Subtotal Rp 995.000" → 995000.
fn line_amount(text: &str) -> Option<i64> {
    // Drop common labels, then parse the trailing number.
    let lower = lower(text);
    let cleaned = lower
        .replace("rp", " ")
        .replace("ro", " ")
        .replace("rd", " ");
    // the last number-ish token is the amount
    let re_like: String = cleaned
        .chars()
        .map(|c| {
            if c.is_ascii_digit() || c == '.' || c == ',' {
                c
            } else {
                ' '
            }
        })
        .collect();
    let token = re_like.split_whitespace().last()?;
    parse_price(token)
}

fn percent_of(text: &str) -> Option<f64> {
    // "Service 5%" / "Service fee 5%" / "PB 10%" / "PPN 11%"
    let lower = lower(text);
    let pct_pos = lower.find('%')?;
    let prefix = &lower[..pct_pos];
    let num: String = prefix
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    let val: f64 = num.replace(',', ".").parse().ok()?;
    if (0.0..=100.0).contains(&val) {
        Some(val)
    } else {
        None
    }
}

// ---------------------------------------------------------------- heuristics

/// Parses OCR lines into bill structure using layout (position-based) rules.
///
/// Lines are grouped by vertical position: an item name is a line with a
/// small x (left column), and the qty × price line sits below it, slightly
/// indented. Amount-only rows (subtotal/service/PB/total) are matched by
/// keyword.
pub fn parse_lines(lines: &[ReceiptLine]) -> ParsedReceipt {
    let mut parsed = ParsedReceipt::default();

    // sort by y then x
    let mut rows: Vec<&ReceiptLine> = lines.iter().filter(|l| !l.text.trim().is_empty()).collect();
    rows.sort_by(|a, b| a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal));

    // merchant: first few lines containing resto/restaurant/cafe/kopi/coffee,
    // else the first long line in the top area.
    for r in rows.iter().take(12) {
        let l = lower(&r.text);
        if parsed.merchant.is_none()
            && (l.contains("resto")
                || l.contains("restaurant")
                || l.contains("cafe")
                || l.contains("café")
                || l.contains("kopi")
                || l.contains("coffee")
                || l.contains("warung"))
        {
            parsed.merchant = Some(r.text.trim().to_owned());
        }
    }
    if parsed.merchant.is_none()
        && let Some(first) = rows.iter().find(|r| r.text.trim().len() >= 4 && r.y < 0.3)
    {
        parsed.merchant = Some(first.text.trim().to_owned());
    }

    // totals by keyword
    for r in &rows {
        let l = lower(&r.text);
        if (l.contains("subtotal") || l.contains("sub total")) && parsed.subtotal.is_none() {
            parsed.subtotal = line_amount(&r.text);
        }
        if l.contains("service") && l.contains('%') {
            parsed.service_pct = percent_of(&r.text);
        }
        if (l.starts_with("pb") || l.contains("pb ") || l.contains("ppn") || l.contains("pajak"))
            && l.contains('%')
        {
            parsed.tax_pct = percent_of(&r.text);
        }
        if l.contains("total") && !l.contains("subtotal") && !l.contains("service") {
            if let Some(amount) = line_amount(&r.text) {
                parsed.reported_total = Some(amount);
            }
            // "TOTAL" label may be on its own line with the amount elsewhere
            if parsed.reported_total.is_none()
                && let Some(same) = rows.iter().find(|o| {
                    (o.y - r.y).abs() < 0.02 && o.x > r.x && line_amount(&o.text).is_some()
                })
            {
                parsed.reported_total = line_amount(&same.text);
            }
        }
    }

    // items: find qty-price lines; the name is the closest line above/left
    let mut price_rows: Vec<&ReceiptLine> = rows
        .iter()
        .copied()
        .filter(|r| parse_qty_price(&r.text).is_some())
        .collect();
    price_rows.sort_by(|a, b| a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal));

    // index name candidates (not having qty-price, not totals keywords)
    let is_totals = |t: &str| {
        let l = lower(t);
        l.contains("subtotal")
            || l.contains("service")
            || l.contains("total")
            || l.contains("pb ")
            || l.contains("ppn")
            || l.contains("kembalian")
            || l.contains("bayar")
            || l.contains("cash")
            || l.contains("qris")
            || l.contains("bank")
    };

    for pr in &price_rows {
        let (qty, price) = parse_qty_price(&pr.text).unwrap_or((1, 0));
        // name: nearest row above with x clearly left of the price line, or
        // the same row if the row contains text before the qty (not here).
        let name_row = rows
            .iter()
            .copied()
            .filter(|r| {
                r.y < pr.y
                    && pr.y - r.y < 0.06
                    && parse_qty_price(&r.text).is_none()
                    && !is_totals(&r.text)
                    && r.x < pr.x
            })
            .max_by(|a, b| a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal));
        let name = name_row
            .map(|r| r.text.trim().to_owned())
            .filter(|s| !s.is_empty());
        if let Some(name) = name {
            parsed.items.push(ParsedItem {
                name,
                qty,
                unit_price: price,
                note: None,
            });
        }
    }

    // notes: lines that follow a price row within the same item block and are
    // indented to the right (not another item and not totals).
    for (idx, item) in parsed.items.iter_mut().enumerate() {
        let start_y = price_rows.get(idx).map(|r| r.y).unwrap_or(1.0);
        let end_y = price_rows.get(idx + 1).map(|r| r.y).unwrap_or(1.0);
        let notes: Vec<String> = rows
            .iter()
            .filter(|r| {
                r.y > start_y
                    && r.y < end_y
                    && !is_totals(&r.text)
                    && parse_qty_price(&r.text).is_none()
            })
            .filter(|r| r.x > 0.11)
            .map(|r| r.text.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        if !notes.is_empty() {
            item.note = Some(notes.join(" · "));
        }
    }

    parsed
}

// ---------------------------------------------------------------- AI refine

fn ai_prompt(lines: &[ReceiptLine]) -> (String, String) {
    let system = "Kamu mengubah teks hasil OCR struk restoran Indonesia menjadi JSON. \
Return HANYA JSON tanpa penjelasan, dengan bentuk: \
{\"merchant\": string|null, \"items\": [{\"name\": string, \"qty\": number, \"unitPrice\": number, \"note\"?: string}], \
\"subtotal\": number|null, \"servicePct\": number|null, \"taxPct\": number|null, \"reportedTotal\": number|null}. \
unitPrice adalah harga satuan SEBELUM service/pajak (angka rupiah tanpa pemisah). \
Abaikan baris total/pajak dari daftar items. Jika nilai tidak ada, pakai null.".to_owned();
    let joined: String = lines
        .iter()
        .map(|l| l.text.trim())
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    (system, joined)
}

/// Ask the configured AI provider chain to refine the heuristic parse. Returns
/// `None` when AI is disabled, fails, or returns unusable JSON — callers keep
/// the heuristic result.
pub async fn ai_refine(
    ai: &AiState,
    base: &ParsedReceipt,
    lines: &[ReceiptLine],
) -> Option<ParsedReceipt> {
    if !ai.config.enabled || ai.config.providers.is_empty() {
        return None;
    }
    let (system, user) = ai_prompt(lines);
    let request = ChatRequest {
        system,
        messages: vec![ChatTurn {
            role: ChatRole::User,
            content: user,
        }],
        max_tokens: 1200,
    };

    for provider in ai.config.providers.iter().filter(|p| p.enabled) {
        let reply = match crate::ai::provider::complete_once(&ai.client, provider, &request).await {
            Ok(text) => text,
            Err(err) => {
                tracing::warn!(provider = %provider.id, error = %err, "receipt AI refine failed");
                continue;
            }
        };
        if let Some(parsed) = parse_ai_json(&reply) {
            return Some(merge_ai(base, parsed));
        }
    }
    None
}

fn parse_ai_json(reply: &str) -> Option<ParsedReceipt> {
    // The reply may be wrapped in code fences.
    let trimmed = reply.trim();
    let body = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```"))
        .unwrap_or(trimmed);
    let body = body.trim_end_matches("```").trim();
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let merchant = value
        .get("merchant")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let mut items = Vec::new();
    if let Some(arr) = value.get("items").and_then(|v| v.as_array()) {
        for it in arr {
            let name = it
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_owned();
            if name.is_empty() {
                continue;
            }
            let qty = it
                .get("qty")
                .and_then(|v| v.as_f64())
                .unwrap_or(1.0)
                .round() as i64;
            let unit_price = it
                .get("unitPrice")
                .or_else(|| it.get("unit_price"))
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0)
                .round() as i64;
            let note = it
                .get("note")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty());
            if qty >= 1 && unit_price >= 0 {
                items.push(ParsedItem {
                    name,
                    qty,
                    unit_price,
                    note,
                });
            }
        }
    }
    if items.is_empty() {
        return None;
    }
    Some(ParsedReceipt {
        merchant,
        items,
        subtotal: value
            .get("subtotal")
            .and_then(|v| v.as_f64())
            .map(|v| v.round() as i64),
        service_pct: value.get("servicePct").and_then(|v| v.as_f64()),
        tax_pct: value.get("taxPct").and_then(|v| v.as_f64()),
        reported_total: value
            .get("reportedTotal")
            .and_then(|v| v.as_f64())
            .map(|v| v.round() as i64),
        ai_used: false,
        warning: None,
    })
}

/// AI result replaces item-level data, but heuristic totals fill gaps when the
/// AI omitted them (or the other way around when the AI is more confident).
fn merge_ai(base: &ParsedReceipt, ai: ParsedReceipt) -> ParsedReceipt {
    ParsedReceipt {
        merchant: ai.merchant.or_else(|| base.merchant.clone()),
        items: ai.items,
        subtotal: ai.subtotal.or(base.subtotal),
        service_pct: ai.service_pct.or(base.service_pct),
        tax_pct: ai.tax_pct.or(base.tax_pct),
        reported_total: ai.reported_total.or(base.reported_total),
        ai_used: true,
        warning: None,
    }
}

// ---------------------------------------------------------------- vision OCR

/// Extracts structure from a receipt IMAGE using the separately configured OCR
/// provider (OCR_* env): a vision-capable model is asked to return the same
/// JSON shape as the text parser. Returns the parsed receipt on success.
/// Default system prompt for the vision OCR path. Exposed so the UI can show
/// the baseline the user is tweaking against.
pub const DEFAULT_OCR_PROMPT: &str = "Kamu membaca foto struk restoran Indonesia dan mengubahnya menjadi JSON. \
Return HANYA JSON tanpa penjelasan, bentuk:        \
{\"merchant\": string|null, \"items\": [{\"name\": string, \"qty\": number, \"unitPrice\": number, \"note\"?: string}], \
\"subtotal\": number|null, \"servicePct\": number|null, \"taxPct\": number|null, \"reportedTotal\": number|null}. \
unitPrice adalah harga satuan SEBELUM service/pajak (angka rupiah tanpa pemisah). \
Abaikan baris total/pajak dari daftar items. Jika nilai tidak ada, pakai null.";

/// Vision OCR with an explicit system prompt. `prompt` (per-user DB prompt)
/// wins over `OCR_PROMPT` from env, which wins over the built-in default.
pub async fn vision_ocr_with_prompt(
    client: &reqwest::Client,
    ocr: &crate::config::OcrConfig,
    image_b64: &str,
    mime: &str,
    prompt: Option<&str>,
) -> Result<ParsedReceipt, String> {
    let system = prompt
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .map(|p| p.to_owned())
        .or_else(|| ocr.prompt.clone())
        .unwrap_or_else(|| DEFAULT_OCR_PROMPT.to_owned());
    vision_ocr_request(client, ocr, image_b64, mime, system).await
}

/// Vision OCR using the configured prompt (env or default).
pub async fn vision_ocr(
    client: &reqwest::Client,
    ocr: &crate::config::OcrConfig,
    image_b64: &str,
    mime: &str,
) -> Result<ParsedReceipt, String> {
    vision_ocr_with_prompt(client, ocr, image_b64, mime, None).await
}

async fn vision_ocr_request(
    client: &reqwest::Client,
    ocr: &crate::config::OcrConfig,
    image_b64: &str,
    mime: &str,
    system: String,
) -> Result<ParsedReceipt, String> {
    if !ocr.is_ready() {
        return Err("OCR belum dikonfigurasi (isi OCR_BASE_URL, OCR_API_KEY, OCR_MODEL).".into());
    }
    let url = format!("{}/chat/completions", ocr.base_url.trim_end_matches('/'));
    let body = serde_json::json!({
        "model": ocr.model,
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": [
                { "type": "text", "text": "Baca struk ini dan kembalikan JSON sesuai format." },
                { "type": "image_url", "image_url": { "url": format!("data:{mime};base64,{image_b64}") } }
            ]}
        ],
        "max_tokens": 1200,
        "temperature": 0,
    });
    let response = client
        .post(&url)
        .bearer_auth(&ocr.api_key)
        .timeout(std::time::Duration::from_secs(ocr.timeout_seconds.max(5)))
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("network: {e}"))?;
    let status = response.status();
    let text = response.text().await.map_err(|e| format!("body: {e}"))?;
    if !status.is_success() {
        return Err(format!(
            "http {}: {}",
            status.as_u16(),
            text.chars().take(200).collect::<String>()
        ));
    }
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("json: {e}"))?;
    let content = value
        .pointer("/choices/0/message/content")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "respons OCR tidak berisi konten".to_owned())?;
    parse_ai_json(content).ok_or_else(|| "JSON dari OCR tidak valid".to_owned())
}

// ---------------------------------------------------------------- orchestration

pub async fn parse_receipt(
    lines: &[ReceiptLine],
    ai: Option<&AiState>,
) -> Result<ParsedReceipt, String> {
    if lines.is_empty() {
        return Err("Tidak ada teks yang terbaca dari struk.".into());
    }
    if lines.len() > MAX_LINES {
        return Err(format!("Terlalu banyak baris teks (maks. {MAX_LINES})."));
    }
    let mut cleaned = Vec::with_capacity(lines.len());
    for line in lines {
        let text: String = line.text.trim().chars().take(MAX_LINE_CHARS).collect();
        if text.is_empty() {
            continue;
        }
        cleaned.push(ReceiptLine {
            text,
            x: line.x.clamp(0.0, 1.0),
            y: line.y.clamp(0.0, 1.0),
            w: line.w.clamp(0.0, 1.0),
            h: line.h.clamp(0.0, 1.0),
        });
    }

    let base = parse_lines(&cleaned);
    let mut result = base.clone();
    if let Some(ai) = ai
        && let Some(refined) = ai_refine(ai, &base, &cleaned).await
    {
        result = refined;
    }
    if result.items.is_empty() && !result.ai_used {
        result.warning = Some("Item tidak terbaca otomatis — silakan isi manual.".into());
    }
    Ok(result)
}

/// Returns the AI config for tests (disabled config when no AI is in use).
pub fn ai_is_available(ai: &AiState) -> bool {
    ai.config.enabled && !ai.config.providers.is_empty()
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, x: f64, y: f64) -> ReceiptLine {
        ReceiptLine {
            text: text.into(),
            x,
            y,
            w: 0.3,
            h: 0.01,
        }
    }

    #[test]
    fn parses_indonesian_prices() {
        assert_eq!(parse_price("145.000,00"), Some(145_000));
        assert_eq!(parse_price("Rp 20.000"), Some(20_000));
        assert_eq!(parse_price("25.00"), Some(25));
        assert_eq!(parse_price("1,144,250"), Some(1_144_250));
        assert_eq!(parse_price("abc"), None);
    }

    #[test]
    fn parses_qty_price_patterns() {
        assert_eq!(parse_qty_price("2 Porsi x Rp 90.000,00"), Some((2, 90_000)));
        assert_eq!(parse_qty_price("1Porsi x Rp 145.000"), Some((1, 145_000)));
        assert_eq!(parse_qty_price("3x15.000"), Some((3, 15_000)));
        assert_eq!(parse_qty_price("Subtotal"), None);
    }

    #[test]
    fn recognizes_pct_lines() {
        assert_eq!(percent_of("Service fee 5%"), Some(5.0));
        assert_eq!(percent_of("PB 10%"), Some(10.0));
        assert_eq!(percent_of("PPN 11%"), Some(11.0));
    }

    #[test]
    fn parses_structured_receipt_lines() {
        let lines = vec![
            line("Ajwad Resto Kebayoran", 0.25, 0.14),
            line("KBM Kabsah", 0.05, 0.20),
            line("1 Porsi x Rp 145.000,00", 0.12, 0.22),
            line("Yang reservasi bareng table 3", 0.12, 0.235),
            line("Mango (Jus)", 0.05, 0.30),
            line("2 Porsi x Rp 35.000,00", 0.12, 0.32),
            line("Subtotal", 0.08, 0.66),
            line("Service fee 5%", 0.08, 0.67),
            line("PB 10%", 0.08, 0.69),
            line("TOTAL Rp 292.250,00", 0.38, 0.72),
        ];
        let parsed = parse_lines(&lines);
        assert_eq!(parsed.merchant.as_deref(), Some("Ajwad Resto Kebayoran"));
        assert_eq!(parsed.items.len(), 2);
        assert_eq!(parsed.items[0].name, "KBM Kabsah");
        assert_eq!(parsed.items[0].qty, 1);
        assert_eq!(parsed.items[0].unit_price, 145_000);
        assert_eq!(parsed.items[1].name, "Mango (Jus)");
        assert_eq!(parsed.items[1].qty, 2);
        assert_eq!(parsed.service_pct, Some(5.0));
        assert_eq!(parsed.tax_pct, Some(10.0));
        assert_eq!(parsed.reported_total, Some(292_250));
    }

    #[test]
    fn ai_json_is_sanitized() {
        let reply = r#"```json
        {"merchant": "Ajwad", "items": [{"name": "Kopi", "qty": 2, "unitPrice": 20000}], "total": 88000}
        ```"#;
        let parsed = parse_ai_json(reply).expect("valid json");
        assert_eq!(parsed.merchant.as_deref(), Some("Ajwad"));
        assert_eq!(parsed.items.len(), 1);
        assert_eq!(parsed.items[0].qty, 2);
        assert!(parse_ai_json("not json").is_none());
    }
}
