//! Bill splitter: bills scanned/saved per account, with items, participants,
//! per-item assignments (one or several participants = split equally), and
//! computed per-person totals. Split math lives here so the web client and any
//! future client agree bit-for-bit.

use axum::Json;
use axum::extract::{Extension, Path, State};
use axum::http::StatusCode;
use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::error::AppError;
use crate::routes::AppState;
use crate::routes::auth::AuthUser;

const MAX_ITEMS: usize = 200;
const MAX_PARTICIPANTS: usize = 50;
const MAX_TEXT: usize = 120;
/// Upper bound for a custom OCR prompt (characters).
pub const MAX_OCR_PROMPT_CHARS: usize = 4000;
/// Upper bound for the optional note that explains a prompt version.
pub const MAX_OCR_PROMPT_NOTE_CHARS: usize = 200;

// ---------------------------------------------------------------- models

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct BillItem {
    pub id: String,
    pub name: String,
    pub qty: i64,
    /// Harga satuan sebelum service/pajak (sesuai struk).
    pub unit_price: i64,
    #[serde(default)]
    pub note: Option<String>,
    /// Participant ids; item dibagi rata ke semua peserta di sini.
    #[serde(default)]
    pub assigned: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct BillParticipant {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub color: Option<String>,
    /// Yang bayar duluan: menanggung sisa pembulatan.
    #[serde(default)]
    pub is_payer: bool,
    #[serde(default)]
    pub paid: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct BillFees {
    pub service_pct: f64,
    pub tax_pct: f64,
    /// Biaya lain di luar service & pajak (mis. biaya layanan, parkir) yang
    /// ditambahkan di atas subtotal; hanya dipakai di mode eksklusif
    /// (`tax_included = false`).
    #[serde(default)]
    pub extra_fee: i64,
    /// Total struk tertulis dari foto struk. Hanya disimpan sebagai referensi
    /// tampilan — TIDAK dipakai sebagai total perhitungan. Total selalu
    /// dihitung dari item + service + pajak + biaya lain supaya item yang
    /// kurang/kelebihan langsung mengubah total.
    #[serde(default)]
    pub reported_total: Option<i64>,
}

impl Default for BillFees {
    fn default() -> Self {
        Self {
            service_pct: 0.0,
            tax_pct: 0.0,
            extra_fee: 0,
            reported_total: None,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Bill {
    pub id: String,
    pub merchant: String,
    #[serde(default)]
    pub note: String,
    pub items: Vec<BillItem>,
    pub participants: Vec<BillParticipant>,
    pub fees: BillFees,
    /// Harga yang ditampilkan sudah termasuk service+pajak (mode "simplify").
    pub tax_included: bool,
    pub created_at: String,
    pub updated_at: String,
}

/// Per-participant computed share.
#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SplitShare {
    pub participant_id: String,
    pub total: i64,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SplitSummary {
    pub subtotal: i64,
    pub service: i64,
    pub tax: i64,
    /// Biaya lain (mode eksklusif): `extra_fee` yang dipakai. Mode inklusif: 0.
    pub other: i64,
    pub total: i64,
    pub shares: Vec<SplitShare>,
    /// Item yang belum di-assign ke peserta mana pun.
    pub unassigned: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BillInput {
    pub merchant: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub items: Vec<BillItem>,
    #[serde(default)]
    pub participants: Vec<BillParticipant>,
    #[serde(default)]
    pub fees: BillFees,
    #[serde(default = "default_true")]
    pub tax_included: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Serialize)]
pub struct BillsResponse {
    pub bills: Vec<Bill>,
}

#[derive(Debug, Serialize)]
pub struct BillWithSplit {
    #[serde(flatten)]
    pub bill: Bill,
    pub split: SplitSummary,
}

// ---------------------------------------------------------------- split math

fn rupiah(value: f64) -> i64 {
    value.round() as i64
}

/// Computes totals and per-participant shares from a bill definition.
///
/// Two pricing modes, chosen by `tax_included`:
///
/// **Exclusive** (`tax_included = false`): item prices are the menu price
/// before service/tax.
/// * subtotal = sum(qty * unit_price)
/// * service = subtotal * service_pct / 100
/// * tax = subtotal * tax_pct / 100 (PB dihitung dari subtotal)
/// * other = fees.extra_fee
/// * total = subtotal + service + tax + other
///
/// **Inclusive** (`tax_included = true`): item prices ALREADY include
/// service + tax (the common case for Indonesian receipts that print the
/// final price per item). The receipt total is the sum of the item prices, so
/// service and tax are NOT added on top:
/// * total = subtotal = sum(item prices), other = 0
/// * service/tax shown in the summary are the portions already contained in
///   that total (back-calculated so that subtotal + service + tax == total).
///
/// In both modes the total is ALWAYS derived from the current items/fees.
/// `fees.reported_total` (the printed receipt total) is display-only: when an
/// item is missing or removed, the total drops accordingly instead of being
/// pinned to the printed number.
///
/// In both modes:
/// * each item is divided equally among the participants assigned to it;
///   unassigned items are listed in `unassigned` and are not shared.
/// * each share is multiplied by total / sum(item prices), so the service and
///   tax are distributed proportionally to what each person claimed.
/// * the rounding residual is charged to the payer (the participant with
///   `is_payer`, else the first participant).
pub fn compute_split(
    items: &[BillItem],
    participants: &[BillParticipant],
    fees: &BillFees,
    tax_included: bool,
) -> SplitSummary {
    let subtotal: i64 = items
        .iter()
        .map(|i| i.qty.max(0) * i.unit_price.max(0))
        .sum();
    let (service, tax, other, total) = if tax_included {
        // Harga item sudah termasuk service+pajak. Total = jumlah harga item
        // (bukan total struk tertulis). Pecahan service/pajak dihitung balik
        // dari total supaya subtotal + service + tax == total.
        let total = subtotal;
        let combined = fees.service_pct + fees.tax_pct;
        let base = if combined > 0.0 && combined < 100.0 {
            // DPP: total / (1 + (service% + pajak%)/100)
            total as f64 / (1.0 + combined / 100.0)
        } else {
            subtotal as f64
        };
        let service = rupiah(base * fees.service_pct / 100.0);
        let tax = rupiah(base * fees.tax_pct / 100.0);
        (service, tax, 0, total)
    } else {
        let service = rupiah(subtotal as f64 * fees.service_pct / 100.0);
        // Pajak pada restoran dihitung dari subtotal saja (bukan subtotal + service).
        let tax = rupiah(subtotal as f64 * fees.tax_pct / 100.0);
        let other = fees.extra_fee.max(0);
        let total = subtotal + service + tax + other;
        (service, tax, other, total)
    };
    // Faktor proporsional: (total / subtotal). Untuk mode eksklusif ini
    // menambahkan service+pajak secara proporsional; untuk mode inklusif
    // subtotal == total sehingga faktor = 1 (tidak ada penambahan).
    let factor = if subtotal > 0 {
        total as f64 / subtotal as f64
    } else {
        0.0
    };

    let mut shares = vec![0f64; participants.len()];
    let mut unassigned = Vec::new();

    for item in items {
        let line = (item.qty.max(0) * item.unit_price.max(0)) as f64;
        let ids: Vec<&String> = item
            .assigned
            .iter()
            .filter(|id| participants.iter().any(|p| &p.id == *id))
            .collect();
        if ids.is_empty() {
            if line > 0.0 {
                unassigned.push(item.id.clone());
            }
            continue;
        }
        let each = line / ids.len() as f64;
        for id in ids {
            if let Some(idx) = participants.iter().position(|p| &p.id == id) {
                shares[idx] += each;
            }
        }
    }

    // Bulatkan setelah akumulasi supaya error pembulatan hanya terjadi sekali
    // per peserta. Sisa 1 rupiah per orang jatuh ke payer (yang bayar duluan)
    // agar jumlah kartu selalu == total. Bila rata sempurna tidak ada sisa.
    let mut rounded: Vec<i64> = shares.iter().map(|s| rupiah(s * factor)).collect();
    let sum: i64 = rounded.iter().sum();
    let residual = total - sum;
    if residual != 0 && !participants.is_empty() {
        let payer_idx = participants.iter().position(|p| p.is_payer).unwrap_or(0);
        rounded[payer_idx] += residual;
    }

    let share_list = participants
        .iter()
        .zip(rounded.iter())
        .map(|(p, &total)| SplitShare {
            participant_id: p.id.clone(),
            total,
        })
        .collect();

    SplitSummary {
        subtotal,
        service,
        tax,
        other,
        total,
        shares: share_list,
        unassigned,
    }
}

// ---------------------------------------------------------------- validation

fn text(raw: &str, field: &str, max: usize) -> Result<String, AppError> {
    let trimmed = raw.trim();
    if trimmed.chars().count() > max {
        return Err(AppError::BadRequest(format!(
            "{field} terlalu panjang (maks. {max} karakter)."
        )));
    }
    Ok(trimmed.to_owned())
}

type ValidBill = (
    String,
    String,
    Vec<BillItem>,
    Vec<BillParticipant>,
    BillFees,
);

fn validate(input: &BillInput) -> Result<ValidBill, AppError> {
    let merchant = text(&input.merchant, "Nama merchant", MAX_TEXT)?;
    if merchant.is_empty() {
        return Err(AppError::BadRequest("Nama merchant wajib diisi.".into()));
    }
    let note = text(&input.note, "Catatan", 500)?;
    if input.items.len() > MAX_ITEMS {
        return Err(AppError::BadRequest(format!(
            "Maksimal {MAX_ITEMS} item per bill."
        )));
    }
    if input.participants.len() > MAX_PARTICIPANTS {
        return Err(AppError::BadRequest(format!(
            "Maksimal {MAX_PARTICIPANTS} peserta per bill."
        )));
    }
    let fees = BillFees {
        service_pct: input.fees.service_pct,
        tax_pct: input.fees.tax_pct,
        extra_fee: input.fees.extra_fee.max(0),
        reported_total: input.fees.reported_total,
    };
    if !(0.0..=100.0).contains(&fees.service_pct) || !(0.0..=100.0).contains(&fees.tax_pct) {
        return Err(AppError::BadRequest("Persentase pajak harus 0–100.".into()));
    }
    if input.fees.extra_fee < 0 {
        return Err(AppError::BadRequest(
            "Biaya lain tidak boleh negatif.".into(),
        ));
    }
    if let Some(total) = fees.reported_total
        && total < 0
    {
        return Err(AppError::BadRequest(
            "Total struk tidak boleh negatif.".into(),
        ));
    }

    let mut items = Vec::with_capacity(input.items.len());
    for raw in &input.items {
        let name = text(&raw.name, "Nama item", MAX_TEXT)?;
        if name.is_empty() {
            return Err(AppError::BadRequest("Nama item wajib diisi.".into()));
        }
        if raw.qty < 1 {
            return Err(AppError::BadRequest("Qty item minimal 1.".into()));
        }
        if raw.unit_price < 0 {
            return Err(AppError::BadRequest(
                "Harga item tidak boleh negatif.".into(),
            ));
        }
        let note = match raw.note.as_deref() {
            Some(n) if !n.trim().is_empty() => Some(text(n, "Catatan item", 200)?),
            _ => None,
        };
        items.push(BillItem {
            id: if raw.id.trim().is_empty() {
                Uuid::new_v4().to_string()
            } else {
                text(&raw.id, "Id item", 64)?
            },
            name,
            qty: raw.qty,
            unit_price: raw.unit_price,
            note,
            assigned: raw.assigned.clone(),
        });
    }

    let mut participants = Vec::with_capacity(input.participants.len());
    for raw in &input.participants {
        let name = text(&raw.name, "Nama peserta", MAX_TEXT)?;
        if name.is_empty() {
            return Err(AppError::BadRequest("Nama peserta wajib diisi.".into()));
        }
        let color = match raw.color.as_deref() {
            Some(c) if !c.trim().is_empty() => Some(text(c, "Warna", 32)?),
            _ => None,
        };
        participants.push(BillParticipant {
            id: if raw.id.trim().is_empty() {
                Uuid::new_v4().to_string()
            } else {
                text(&raw.id, "Id peserta", 64)?
            },
            name,
            color,
            is_payer: raw.is_payer,
            paid: raw.paid,
        });
    }

    // drop assignments to participants that do not exist so a renamed/removed
    // participant never leaves dangling ids in the JSON
    let ids: Vec<&str> = participants.iter().map(|p| p.id.as_str()).collect();
    for item in &mut items {
        item.assigned.retain(|id| ids.contains(&id.as_str()));
        item.assigned.dedup();
    }

    Ok((merchant, note, items, participants, fees))
}

// ---------------------------------------------------------------- persistence

fn row_to_bill(row: &sqlx::sqlite::SqliteRow) -> Result<Bill, AppError> {
    let parse_json = |key: &str| -> Result<serde_json::Value, AppError> {
        let raw: String = row.try_get(key)?;
        serde_json::from_str(&raw).map_err(|_| AppError::Internal(anyhow::anyhow!("json rusak")))
    };
    let items: Vec<BillItem> = serde_json::from_value(parse_json("items_json")?)
        .map_err(|_| AppError::Internal(anyhow::anyhow!("items rusak")))?;
    let participants: Vec<BillParticipant> =
        serde_json::from_value(parse_json("participants_json")?)
            .map_err(|_| AppError::Internal(anyhow::anyhow!("participants rusak")))?;
    let fees: BillFees = serde_json::from_value(parse_json("fees_json")?)
        .map_err(|_| AppError::Internal(anyhow::anyhow!("fees rusak")))?;

    Ok(Bill {
        id: row.get("id"),
        merchant: row.get("merchant"),
        note: row.get("note"),
        items,
        participants,
        fees,
        tax_included: row.get::<i64, _>("tax_included") != 0,
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    })
}

const SELECT_BILL: &str = "SELECT id, merchant, note, items_json, participants_json, fees_json, \
    tax_included, created_at, updated_at FROM billsplit_bills";

async fn fetch_bill(pool: &sqlx::SqlitePool, id: &str, user_id: &str) -> Result<Bill, AppError> {
    let row = sqlx::query(&format!("{SELECT_BILL} WHERE id = ? AND user_id = ?"))
        .bind(id)
        .bind(user_id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Bill tidak ditemukan.".into()))?;
    row_to_bill(&row)
}

fn now_iso() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn to_json<T: Serialize>(value: &T) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "null".into())
}

// ---------------------------------------------------------------- handlers

pub async fn list(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
) -> Result<Json<BillsResponse>, AppError> {
    let rows = sqlx::query(&format!(
        "{SELECT_BILL} WHERE user_id = ? ORDER BY updated_at DESC"
    ))
    .bind(&user.id)
    .fetch_all(&state.pool)
    .await?;

    let mut bills = Vec::with_capacity(rows.len());
    for row in &rows {
        bills.push(row_to_bill(row)?);
    }
    Ok(Json(BillsResponse { bills }))
}

pub async fn create(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(input): Json<BillInput>,
) -> Result<(StatusCode, Json<BillWithSplit>), AppError> {
    // Anonymous guests may only own a limited number of bills.
    if crate::rbac::is_guest_scope(&user.id) {
        let limit = state.config.billsplit.guest_max_bills;
        if limit > 0 {
            let count = crate::rbac::guest_bill_count(&state.pool, &user.id).await?;
            if count >= limit {
                return Err(AppError::Forbidden(format!(
                    "Tamu maksimal {limit} bill. Masuk untuk menyimpan lebih banyak."
                )));
            }
        }
    }

    let (merchant, note, items, participants, fees) = validate(&input)?;
    let id = Uuid::new_v4().to_string();
    let now = now_iso();

    sqlx::query(
        "INSERT INTO billsplit_bills
         (id, user_id, merchant, note, items_json, participants_json, fees_json,
          tax_included, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(&user.id)
    .bind(&merchant)
    .bind(&note)
    .bind(to_json(&items))
    .bind(to_json(&participants))
    .bind(to_json(&fees))
    .bind(if input.tax_included { 1 } else { 0 })
    .bind(&now)
    .bind(&now)
    .execute(&state.pool)
    .await?;

    let bill = fetch_bill(&state.pool, &id, &user.id).await?;
    let split = compute_split(
        &bill.items,
        &bill.participants,
        &bill.fees,
        bill.tax_included,
    );
    Ok((StatusCode::CREATED, Json(BillWithSplit { bill, split })))
}

pub async fn get(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
) -> Result<Json<BillWithSplit>, AppError> {
    let bill = fetch_bill(&state.pool, &id, &user.id).await?;
    let split = compute_split(
        &bill.items,
        &bill.participants,
        &bill.fees,
        bill.tax_included,
    );
    Ok(Json(BillWithSplit { bill, split }))
}

pub async fn update(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
    Json(input): Json<BillInput>,
) -> Result<Json<BillWithSplit>, AppError> {
    let existing = fetch_bill(&state.pool, &id, &user.id).await?;
    let (merchant, note, items, participants, fees) = validate(&input)?;
    let now = now_iso();

    sqlx::query(
        "UPDATE billsplit_bills
         SET merchant = ?, note = ?, items_json = ?, participants_json = ?, fees_json = ?,
             tax_included = ?, updated_at = ?
         WHERE id = ? AND user_id = ?",
    )
    .bind(&merchant)
    .bind(&note)
    .bind(to_json(&items))
    .bind(to_json(&participants))
    .bind(to_json(&fees))
    .bind(if input.tax_included { 1 } else { 0 })
    .bind(&now)
    .bind(&existing.id)
    .bind(&user.id)
    .execute(&state.pool)
    .await?;

    let bill = fetch_bill(&state.pool, &id, &user.id).await?;
    let split = compute_split(
        &bill.items,
        &bill.participants,
        &bill.fees,
        bill.tax_included,
    );
    Ok(Json(BillWithSplit { bill, split }))
}

pub async fn delete(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
) -> Result<StatusCode, AppError> {
    // Ownership check first so another user's id yields 404, not 204.
    fetch_bill(&state.pool, &id, &user.id).await?;
    sqlx::query("DELETE FROM billsplit_bills WHERE id = ? AND user_id = ?")
        .bind(&id)
        .bind(&user.id)
        .execute(&state.pool)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;

    fn participant(id: &str, name: &str, is_payer: bool) -> BillParticipant {
        BillParticipant {
            id: id.into(),
            name: name.into(),
            color: None,
            is_payer,
            paid: false,
        }
    }

    fn item(id: &str, qty: i64, price: i64, assigned: &[&str]) -> BillItem {
        BillItem {
            id: id.into(),
            name: format!("Item {id}"),
            qty,
            unit_price: price,
            note: None,
            assigned: assigned.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn four_people() -> Vec<BillParticipant> {
        vec![
            participant("a", "Anton", true),
            participant("b", "Budi", false),
            participant("c", "Citra", false),
            participant("d", "Dewi", false),
        ]
    }

    fn ajwad_items() -> Vec<BillItem> {
        vec![
            item("1", 1, 145_000, &["a"]),
            item("2", 1, 90_000, &["b"]),
            item("3", 1, 20_000, &["c"]),
            item("4", 1, 65_000, &["d"]),
            item("5", 1, 35_000, &["a"]),
            item("6", 2, 20_000, &["b", "c"]),
            item("7", 2, 90_000, &["c", "d"]),
            item("8", 2, 55_000, &["a", "d"]),
            item("9", 2, 25_000, &["b"]),
            item("10", 2, 15_000, &["a", "b", "c", "d"]),
            item("11", 1, 35_000, &["d"]),
            item("12", 1, 25_000, &["a"]),
            item("13", 1, 125_000, &["d"]),
            item("14", 3, 15_000, &["c", "d"]),
        ]
    }

    #[test]
    fn ajwad_receipt_total_is_item_sum_plus_fees() {
        let fees = BillFees {
            extra_fee: 0,
            service_pct: 5.0,
            tax_pct: 10.0,
            reported_total: Some(1_144_250),
        };
        let split = compute_split(&ajwad_items(), &four_people(), &fees, false);
        assert!(split.unassigned.is_empty());
        assert_eq!(split.subtotal, 995_000);
        assert_eq!(split.service, 49_750);
        assert_eq!(split.tax, 99_500);
        // Total dihitung dari item + service + pajak (bukan total struk
        // tertulis). Untuk struk Ajwad cocok dengan cetakan struk (1.144.250).
        assert_eq!(split.total, 1_144_250);
        let totals: Vec<i64> = split.shares.iter().map(|s| s.total).collect();
        assert_eq!(totals, vec![307_625, 192_625, 184_000, 460_000]);
        assert_eq!(totals.iter().sum::<i64>(), 1_144_250);
    }

    #[test]
    fn missing_item_lowers_the_total_even_with_reported_total() {
        // Struk tertulis 1.000.000 (sudah termasuk service 5% + PB 10%),
        // tetapi satu item 200.000 belum masuk. Total harus ikut turun.
        let fees = BillFees {
            extra_fee: 0,
            service_pct: 5.0,
            tax_pct: 10.0,
            reported_total: Some(1_000_000),
        };
        let items = vec![item("1", 1, 800_000, &["a"])];
        let split = compute_split(&items, &four_people()[..1], &fees, true);
        assert_eq!(split.subtotal, 800_000);
        assert_eq!(split.total, 800_000);
        assert_eq!(split.shares[0].total, 800_000);

        let split = compute_split(&items, &four_people()[..1], &fees, false);
        assert_eq!(split.subtotal, 800_000);
        assert_eq!(split.service, 40_000);
        assert_eq!(split.tax, 80_000);
        assert_eq!(split.total, 920_000);
        assert_eq!(split.shares[0].total, 920_000);
    }

    #[test]
    fn extra_fee_is_added_on_top_in_exclusive_mode() {
        let fees = BillFees {
            service_pct: 0.0,
            tax_pct: 0.0,
            extra_fee: 25_000,
            reported_total: None,
        };
        let split = compute_split(
            &[item("1", 1, 100_000, &["a", "b"])],
            &four_people()[..2],
            &fees,
            false,
        );
        assert_eq!(split.subtotal, 100_000);
        assert_eq!(split.other, 25_000);
        assert_eq!(split.total, 125_000);
        // 25.000 dibagi proporsional: tiap orang 50.000 * 1,25 = 62.500.
        assert_eq!(split.shares[0].total, 62_500);
        assert_eq!(split.shares[1].total, 62_500);

        // Mode inklusif: biaya lain tidak ditambahkan (harga item sudah final).
        let split = compute_split(
            &[item("1", 1, 100_000, &["a", "b"])],
            &four_people()[..2],
            &fees,
            true,
        );
        assert_eq!(split.other, 0);
        assert_eq!(split.total, 100_000);
    }

    #[test]
    fn totals_without_reported_total_use_service_then_tax() {
        let fees = BillFees {
            extra_fee: 0,
            service_pct: 5.0,
            tax_pct: 10.0,
            reported_total: None,
        };
        let split = compute_split(
            &[item("1", 1, 100_000, &["a", "b"])],
            &four_people()[..2],
            &fees,
            false,
        );
        // 100.000 + 5.000 service + 10.000 PB (10% dari subtotal) = 115.000
        assert_eq!(split.total, 115_000);
        assert_eq!(split.shares.iter().map(|s| s.total).sum::<i64>(), 115_000);
    }

    #[test]
    fn residual_goes_to_payer() {
        let participants = vec![
            participant("a", "Anton", false),
            participant("b", "Budi", true),
        ];
        let split = compute_split(
            &[item("1", 1, 10_001, &["a", "b"])],
            &participants,
            &BillFees::default(),
            false,
        );
        // 10.001 / 2 = 5.000,5 -> dibulatkan 5.001 tiap orang; sisa -1 jatuh ke
        // payer (Budi) supaya jumlah == 10.001.
        assert_eq!(split.shares[0].total, 5_001);
        assert_eq!(split.shares[1].total, 5_000);
        assert_eq!(split.shares.iter().map(|s| s.total).sum::<i64>(), 10_001);
    }

    #[test]
    fn unassigned_items_are_reported_and_not_shared() {
        let fees = BillFees {
            extra_fee: 0,
            service_pct: 10.0,
            tax_pct: 0.0,
            reported_total: None,
        };
        let split = compute_split(
            &[item("1", 1, 10_000, &["a"]), item("2", 1, 5_000, &[])],
            &[participant("a", "Anton", true)],
            &fees,
            false,
        );
        assert_eq!(split.unassigned, vec!["2".to_string()]);
        assert_eq!(split.total, 16_500);
        // Item 1 milik Anton; item 2 belum di-assign. Share Anton = 10.000 * 1,1,
        // sisanya ditanggung payer supaya total kartu == 16.500.
        assert_eq!(split.shares[0].total, 16_500);
    }

    #[test]
    fn unknown_participant_assignments_are_ignored() {
        let split = compute_split(
            &[item("1", 1, 100_000, &["ghost"])],
            &[participant("a", "Anton", true)],
            &BillFees::default(),
            false,
        );
        assert_eq!(split.unassigned, vec!["1".to_string()]);
        // Item belum terbagi -> tidak ada yang ditagih; sisa pembulatan (kalau
        // ada) hanya bisa muncul bila ada peserta. Tanpa share, payer kan
        // menyerap seluruh total.
        assert_eq!(split.shares[0].total, 100_000);
    }

    #[test]
    fn tax_included_prices_are_not_taxed_again() {
        // Struk menulis harga sudah termasuk service 5% + pajak 10%: total
        // tidak boleh ditambah lagi; share hanya membagi jumlah harga item.
        let fees = BillFees {
            extra_fee: 0,
            service_pct: 5.0,
            tax_pct: 10.0,
            reported_total: None,
        };
        let participants = vec![
            participant("a", "Anton", true),
            participant("b", "Budi", false),
        ];
        let items = vec![item("1", 1, 115_000, &["a"]), item("2", 2, 57_500, &["b"])];
        let split = compute_split(&items, &participants, &fees, true);
        // Total = 115.000 + 115.000 = 230.000 (harga sudah termasuk).
        assert_eq!(split.total, 230_000);
        assert_eq!(split.shares.iter().map(|s| s.total).sum::<i64>(), 230_000);
        assert_eq!(split.shares[0].total, 115_000);
        assert_eq!(split.shares[1].total, 115_000);
        // Service & pajak yang ditampilkan adalah bagian dari total (DPP = 230.000/1,15 = 200.000).
        assert_eq!(split.service, 10_000);
        assert_eq!(split.tax, 20_000);
    }

    #[test]
    fn tax_included_with_reported_total() {
        // Mode inklusif: total = jumlah harga item; total struk tertulis
        // hanya referensi. Service/pajak tetap dilaporkan sebagai pecahan
        // dari total, bukan ditambahkan.
        let fees = BillFees {
            extra_fee: 0,
            service_pct: 5.0,
            tax_pct: 10.0,
            reported_total: Some(999_999),
        };
        let split = compute_split(&ajwad_items(), &four_people(), &fees, true);
        assert_eq!(split.total, 995_000);
        assert_eq!(split.shares.iter().map(|s| s.total).sum::<i64>(), 995_000);
        assert_eq!(
            split.service + split.tax,
            995_000 - rupiah(995_000.0 / 1.15)
        );
    }

    #[test]
    fn tax_included_without_fees_is_plain_split() {
        let fees = BillFees::default();
        let split = compute_split(
            &[item("1", 1, 100_000, &["a", "b"])],
            &four_people()[..2],
            &fees,
            true,
        );
        assert_eq!(split.total, 100_000);
        assert_eq!(split.service, 0);
        assert_eq!(split.tax, 0);
        assert_eq!(split.shares[0].total, 50_000);
        assert_eq!(split.shares[1].total, 50_000);
    }

    #[test]
    fn validation_rejects_bad_input() {
        let base = BillInput {
            merchant: "Ajwad".into(),
            note: String::new(),
            items: vec![item("1", 1, 10_000, &[])],
            participants: vec![participant("a", "Anton", true)],
            fees: BillFees::default(),
            tax_included: true,
        };
        let mut bad = BillInput {
            merchant: "   ".into(),
            ..clone_input(&base)
        };
        assert!(validate(&bad).is_err());
        bad.merchant = "Ajwad".into();
        bad.items[0].qty = 0;
        assert!(validate(&bad).is_err());
        bad.items[0].qty = 1;
        bad.fees.tax_pct = 150.0;
        assert!(validate(&bad).is_err());
        // assignment to a removed participant is dropped
        let mut cleaned = clone_input(&base);
        cleaned.items[0].assigned = vec!["a".into(), "rusak".into()];
        let (_, _, items, _, _) = validate(&cleaned).unwrap();
        assert_eq!(items[0].assigned, vec!["a".to_string()]);
    }

    fn clone_input(input: &BillInput) -> BillInput {
        BillInput {
            merchant: input.merchant.clone(),
            note: input.note.clone(),
            items: input.items.clone(),
            participants: input.participants.clone(),
            fees: input.fees.clone(),
            tax_included: input.tax_included,
        }
    }
}

// ---------------------------------------------------------------- receipt OCR

/// Parses OCR text lines from a receipt image into bill data. The client does
/// the OCR (browser/platform recognizer) and posts `{ lines: [...], useAi }`.
/// Heuristics run server-side; the configured AI provider chain refines the
/// result when `useAi` is true and AI is enabled.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiptParseRequest {
    pub lines: Vec<crate::receipt::ReceiptLine>,
    #[serde(default)]
    pub use_ai: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiptParseResponse {
    pub receipt: crate::receipt::ParsedReceipt,
}

pub async fn parse_receipt(
    State(state): State<AppState>,
    Extension(_user): Extension<AuthUser>,
    Json(input): Json<ReceiptParseRequest>,
) -> Result<Json<ReceiptParseResponse>, AppError> {
    let ai = if input.use_ai { Some(&*state.ai) } else { None };
    let receipt = crate::receipt::parse_receipt(&input.lines, ai)
        .await
        .map_err(AppError::BadRequest)?;
    Ok(Json(ReceiptParseResponse { receipt }))
}

// ---------------------------------------------------------------- public share

/// Guest view of a bill: everything a participant needs without an account
/// (merchant, items, shares, and the payer's transfer info if set).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicShare {
    pub token: String,
    pub merchant: String,
    pub note: String,
    pub tax_included: bool,
    pub items: Vec<BillItem>,
    pub participants: Vec<BillParticipant>,
    pub fees: BillFees,
    pub split: SplitSummary,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
pub struct ShareTokenResponse {
    pub token: String,
}

fn new_share_token() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 18];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    const ALPHABET: &[u8] = b"abcdefghijkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    bytes
        .iter()
        .map(|b| ALPHABET[(*b as usize) % ALPHABET.len()] as char)
        .collect()
}

/// Owner-only: create (or reuse) a share token for a bill.
pub async fn create_share(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
) -> Result<Json<ShareTokenResponse>, AppError> {
    // 404 when the bill does not exist or belongs to someone else.
    fetch_bill(&state.pool, &id, &user.id).await?;

    let existing: Option<String> =
        sqlx::query_scalar("SELECT token FROM billsplit_shares WHERE bill_id = ? LIMIT 1")
            .bind(&id)
            .fetch_optional(&state.pool)
            .await?;
    if let Some(token) = existing {
        return Ok(Json(ShareTokenResponse { token }));
    }

    let token = new_share_token();
    let now = now_iso();
    sqlx::query("INSERT INTO billsplit_shares (token, bill_id, created_at) VALUES (?, ?, ?)")
        .bind(&token)
        .bind(&id)
        .bind(&now)
        .execute(&state.pool)
        .await?;
    Ok(Json(ShareTokenResponse { token }))
}

/// Public: resolve a share token to the bill + computed split. No account is
/// needed; the response only exposes the bill content, never the owner.
pub async fn public_share(
    State(state): State<AppState>,
    Path(token): Path<String>,
) -> Result<Json<PublicShare>, AppError> {
    if token.len() < 8 || token.len() > 64 {
        return Err(AppError::NotFound("Link tidak valid.".into()));
    }
    let bill_id: Option<String> =
        sqlx::query_scalar("SELECT bill_id FROM billsplit_shares WHERE token = ?")
            .bind(&token)
            .fetch_optional(&state.pool)
            .await?;
    let bill_id = bill_id.ok_or_else(|| AppError::NotFound("Link tidak ditemukan.".into()))?;
    let row = sqlx::query(&format!("{SELECT_BILL} WHERE id = ?"))
        .bind(&bill_id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Bill tidak ditemukan.".into()))?;
    let bill = row_to_bill(&row)?;
    let split = compute_split(
        &bill.items,
        &bill.participants,
        &bill.fees,
        bill.tax_included,
    );
    Ok(Json(PublicShare {
        token,
        merchant: bill.merchant,
        note: bill.note,
        tax_included: bill.tax_included,
        items: bill.items,
        participants: bill.participants,
        fees: bill.fees,
        split,
        created_at: bill.created_at,
    }))
}

// ---------------------------------------------------------------- OCR (separate config)

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrStatus {
    pub enabled: bool,
    pub model: String,
    /// True when the user has saved (and activated) a custom prompt in the DB.
    pub custom_prompt: bool,
    /// Version number of the active DB prompt, or null when using the default.
    pub prompt_version: Option<i64>,
}

/// Tells the web client whether a separate OCR provider is configured.
pub async fn ocr_status(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
) -> Result<Json<OcrStatus>, AppError> {
    let (custom_prompt, prompt_version) = active_ocr_prompt_version(&state.pool, &user.id).await?;
    Ok(Json(OcrStatus {
        enabled: state.config.ocr.is_ready(),
        model: state.config.ocr.model.clone(),
        custom_prompt,
        prompt_version,
    }))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrImageRequest {
    /// Base64 image payload (without the data: prefix).
    pub image: String,
    #[serde(default = "default_image_mime")]
    pub mime: String,
}

fn default_image_mime() -> String {
    "image/jpeg".to_owned()
}

/// OCR from an image via the separately configured OCR provider (OCR_* env).
/// Accepts the base64 image in JSON so the SvelteKit proxy (which reads the
/// body as JSON) can forward it; the image is never stored.
pub async fn ocr_image(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(input): Json<OcrImageRequest>,
) -> Result<Json<crate::receipt::ParsedReceipt>, AppError> {
    if !state.config.ocr.is_ready() {
        return Err(AppError::ServiceUnavailable(
            "OCR belum dikonfigurasi. Isi OCR_ENABLED, OCR_BASE_URL, OCR_API_KEY, OCR_MODEL di .env.".into(),
        ));
    }
    if input.image.len() > 12_000_000 {
        return Err(AppError::BadRequest(
            "Gambar terlalu besar (maks. ±8 MB).".into(),
        ));
    }
    let mime = if input.mime.starts_with("image/") {
        input.mime.as_str()
    } else {
        "image/jpeg"
    };
    // Per-user prompt (latest active version) wins over OCR_PROMPT / default.
    let active_prompt = active_ocr_prompt(&state.pool, &user.id).await?;
    let parsed = crate::receipt::vision_ocr_with_prompt(
        &state.ai.client,
        &state.config.ocr,
        &input.image,
        mime,
        active_prompt.as_deref(),
    )
    .await
    .map_err(|err| {
        tracing::warn!(error = %err, "receipt vision OCR failed");
        let detail: String = err.chars().take(160).collect();
        AppError::BadGateway(format!(
            "Gagal membaca struk lewat OCR ({detail}). Coba lagi atau isi manual."
        ))
    })?;
    Ok(Json(parsed))
}

// ------------------------------------------------------------ OCR prompt (per user)

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrPromptVersion {
    pub id: String,
    pub version: i64,
    pub prompt: String,
    pub note: String,
    pub active: bool,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrPromptSettings {
    /// Active prompt text, or None when the user has never saved one (the
    /// built-in default / OCR_PROMPT env is then used).
    pub prompt: Option<String>,
    pub active_version: Option<i64>,
    /// Built-in prompt, shown in the UI as the baseline.
    pub default_prompt: String,
    pub max_chars: usize,
    pub versions: Vec<OcrPromptVersion>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrPromptInput {
    pub prompt: String,
    #[serde(default)]
    pub note: String,
}

fn validate_prompt(prompt: &str) -> Result<String, AppError> {
    let trimmed = prompt.trim();
    if trimmed.is_empty() {
        return Err(AppError::BadRequest(
            "Prompt OCR tidak boleh kosong.".into(),
        ));
    }
    if trimmed.chars().count() > MAX_OCR_PROMPT_CHARS {
        return Err(AppError::BadRequest(format!(
            "Prompt OCR maksimal {MAX_OCR_PROMPT_CHARS} karakter."
        )));
    }
    Ok(trimmed.to_owned())
}

fn validate_note(note: &str) -> Result<String, AppError> {
    let trimmed = note.trim();
    if trimmed.chars().count() > MAX_OCR_PROMPT_NOTE_CHARS {
        return Err(AppError::BadRequest(format!(
            "Catatan maksimal {MAX_OCR_PROMPT_NOTE_CHARS} karakter."
        )));
    }
    Ok(trimmed.to_owned())
}

/// (has custom active prompt, its version number).
async fn active_ocr_prompt_version(
    pool: &sqlx::SqlitePool,
    user_id: &str,
) -> Result<(bool, Option<i64>), AppError> {
    let row =
        sqlx::query("SELECT version FROM billsplit_ocr_prompts WHERE user_id = ? AND active = 1")
            .bind(user_id)
            .fetch_optional(pool)
            .await?;
    Ok(match row {
        Some(r) => (true, Some(r.try_get::<i64, _>("version")?)),
        None => (false, None),
    })
}

/// Active prompt text for the user, or None to fall back to env/default.
async fn active_ocr_prompt(
    pool: &sqlx::SqlitePool,
    user_id: &str,
) -> Result<Option<String>, AppError> {
    let row =
        sqlx::query("SELECT prompt FROM billsplit_ocr_prompts WHERE user_id = ? AND active = 1")
            .bind(user_id)
            .fetch_optional(pool)
            .await?;
    match row {
        Some(r) => Ok(Some(r.try_get::<String, _>("prompt")?)),
        None => Ok(None),
    }
}

async fn prompt_settings(
    pool: &sqlx::SqlitePool,
    user_id: &str,
) -> Result<OcrPromptSettings, AppError> {
    let rows = sqlx::query(
        "SELECT id, version, prompt, note, active, created_at
         FROM billsplit_ocr_prompts WHERE user_id = ? ORDER BY version DESC",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    let mut versions = Vec::with_capacity(rows.len());
    for row in rows {
        versions.push(OcrPromptVersion {
            id: row.try_get("id")?,
            version: row.try_get("version")?,
            prompt: row.try_get("prompt")?,
            note: row.try_get("note")?,
            active: row.try_get::<i64, _>("active")? != 0,
            created_at: row.try_get("created_at")?,
        });
    }
    let active = versions.iter().find(|v| v.active);
    Ok(OcrPromptSettings {
        prompt: active.map(|v| v.prompt.clone()),
        active_version: active.map(|v| v.version),
        default_prompt: crate::receipt::DEFAULT_OCR_PROMPT.to_owned(),
        max_chars: MAX_OCR_PROMPT_CHARS,
        versions,
    })
}

pub async fn get_ocr_settings(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
) -> Result<Json<OcrPromptSettings>, AppError> {
    Ok(Json(prompt_settings(&state.pool, &user.id).await?))
}

/// Saves the prompt as a new version and makes it active.
pub async fn save_ocr_settings(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(input): Json<OcrPromptInput>,
) -> Result<Json<OcrPromptSettings>, AppError> {
    let prompt = validate_prompt(&input.prompt)?;
    let note = validate_note(&input.note)?;

    let mut tx = state.pool.begin().await?;
    let next: i64 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(version), 0) + 1 FROM billsplit_ocr_prompts WHERE user_id = ?",
    )
    .bind(&user.id)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query("UPDATE billsplit_ocr_prompts SET active = 0 WHERE user_id = ?")
        .bind(&user.id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO billsplit_ocr_prompts (id, user_id, version, prompt, note, active, created_at)
         VALUES (?, ?, ?, ?, ?, 1, ?)",
    )
    .bind(Uuid::new_v4().to_string())
    .bind(&user.id)
    .bind(next)
    .bind(&prompt)
    .bind(&note)
    .bind(now_iso())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(Json(prompt_settings(&state.pool, &user.id).await?))
}

/// Makes an older version active again (e.g. the last tweak worked better).
pub async fn activate_ocr_version(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
) -> Result<Json<OcrPromptSettings>, AppError> {
    let mut tx = state.pool.begin().await?;
    let found: Option<i64> = sqlx::query_scalar(
        "SELECT version FROM billsplit_ocr_prompts WHERE id = ? AND user_id = ?",
    )
    .bind(&id)
    .bind(&user.id)
    .fetch_optional(&mut *tx)
    .await?;
    if found.is_none() {
        return Err(AppError::NotFound("Versi prompt tidak ditemukan.".into()));
    }
    sqlx::query("UPDATE billsplit_ocr_prompts SET active = 0 WHERE user_id = ?")
        .bind(&user.id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE billsplit_ocr_prompts SET active = 1 WHERE id = ? AND user_id = ?")
        .bind(&id)
        .bind(&user.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(prompt_settings(&state.pool, &user.id).await?))
}

/// Deletes a prompt version. The active one cannot be deleted directly; reset
/// first (activate another version, or delete all to go back to the default).
pub async fn delete_ocr_version(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
) -> Result<Json<OcrPromptSettings>, AppError> {
    let row = sqlx::query("SELECT active FROM billsplit_ocr_prompts WHERE id = ? AND user_id = ?")
        .bind(&id)
        .bind(&user.id)
        .fetch_optional(&state.pool)
        .await?;
    let Some(row) = row else {
        return Err(AppError::NotFound("Versi prompt tidak ditemukan.".into()));
    };
    if row.try_get::<i64, _>("active")? != 0 {
        return Err(AppError::BadRequest(
            "Versi yang aktif tidak bisa dihapus. Aktifkan versi lain dulu.".into(),
        ));
    }
    sqlx::query("DELETE FROM billsplit_ocr_prompts WHERE id = ? AND user_id = ?")
        .bind(&id)
        .bind(&user.id)
        .execute(&state.pool)
        .await?;
    Ok(Json(prompt_settings(&state.pool, &user.id).await?))
}

/// Removes all saved versions for the user → back to OCR_PROMPT default.
pub async fn reset_ocr_settings(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
) -> Result<Json<OcrPromptSettings>, AppError> {
    sqlx::query("DELETE FROM billsplit_ocr_prompts WHERE user_id = ?")
        .bind(&user.id)
        .execute(&state.pool)
        .await?;
    Ok(Json(prompt_settings(&state.pool, &user.id).await?))
}
