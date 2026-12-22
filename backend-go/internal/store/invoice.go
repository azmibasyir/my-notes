package store

import (
	"database/sql"
	"errors"
	"fmt"
	"strings"

	"my-notes-invoice/internal/model"
)

type InvoiceStore struct{ db *sql.DB }

func NewInvoiceStore(db *sql.DB) *InvoiceStore { return &InvoiceStore{db: db} }

const invoiceCols = `id, user_id, number, status, customer_name, customer_email, customer_phone,
	customer_address, invoice_date, due_date, subtotal, discount_total, tax_total, grand_total,
	paid_total, tax_code, tax_percent, pph_code, pph_percent, currency, notes, cancel_reason,
	signature, signature_caption, show_npwp, created_at, updated_at`

func scanInvoice(sc interface{ Scan(...any) error }) (*model.Invoice, error) {
	var inv model.Invoice
	var number sql.NullString
	err := sc.Scan(&inv.ID, &inv.UserID, &number, &inv.Status, &inv.CustomerName, &inv.CustomerEmail,
		&inv.CustomerPhone, &inv.CustomerAddr, &inv.InvoiceDate, &inv.DueDate, &inv.Subtotal,
		&inv.DiscountTotal, &inv.TaxTotal, &inv.GrandTotal, &inv.PaidTotal, &inv.TaxCode,
		&inv.TaxPercent, &inv.PPHCode, &inv.PPHPercent, &inv.Currency, &inv.Notes, &inv.CancelReason,
		&inv.Signature, &inv.SignatureCaption, &inv.ShowNPWP, &inv.CreatedAt, &inv.UpdatedAt)
	if errors.Is(err, sql.ErrNoRows) {
		return nil, ErrNotFound
	}
	if err != nil {
		return nil, err
	}
	if number.Valid {
		inv.Number = &number.String
	}
	inv.AmountDue = inv.GrandTotal - inv.PaidTotal
	// Jumlah Diterima = Grand Total - PPh (PPh dihitung dari subtotal, basis poin).
	inv.AmountReceived = inv.GrandTotal - roundDivInt(inv.Subtotal*int64(inv.PPHPercent), 10000)
	return &inv, nil
}

// Create menyimpan invoice draft + item dalam satu transaksi.
func (s *InvoiceStore) Create(inv *model.Invoice, items []model.InvoiceItem) error {
	tx, err := s.db.Begin()
	if err != nil {
		return err
	}
	defer tx.Rollback()

	res, err := tx.Exec(`INSERT INTO invoices
		(user_id, status, customer_name, customer_email, customer_phone, customer_address,
		 invoice_date, due_date, subtotal, discount_total, tax_total, grand_total, paid_total,
		 tax_code, tax_percent, pph_code, pph_percent, currency, notes, cancel_reason)
		VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)`,
		inv.UserID, inv.Status, inv.CustomerName, inv.CustomerEmail, inv.CustomerPhone,
		inv.CustomerAddr, inv.InvoiceDate, inv.DueDate, inv.Subtotal, inv.DiscountTotal,
		inv.TaxTotal, inv.GrandTotal, inv.PaidTotal, inv.TaxCode, inv.TaxPercent, inv.PPHCode,
		inv.PPHPercent, inv.Currency, inv.Notes, inv.CancelReason)
	if err != nil {
		return err
	}
	inv.ID, _ = res.LastInsertId()
	if err := insertItems(tx, inv.ID, items); err != nil {
		return err
	}
	return tx.Commit()
}

func insertItems(tx *sql.Tx, invoiceID int64, items []model.InvoiceItem) error {
	for i, it := range items {
		if _, err := tx.Exec(`INSERT INTO invoice_items
			(invoice_id, position, name, description, quantity, unit_price, discount, line_total, tax_amount)
			VALUES (?,?,?,?,?,?,?,?,?)`,
			invoiceID, i, it.Name, it.Description, it.Quantity, it.UnitPrice, it.Discount,
			it.LineTotal, it.TaxAmount); err != nil {
			return err
		}
	}
	return nil
}

// Get mengambil invoice milik user (item + payment dimuat), ErrNotFound jika bukan milik / tidak ada.
func (s *InvoiceStore) Get(id int64, userID string) (*model.Invoice, error) {
	row := s.db.QueryRow(`SELECT `+invoiceCols+` FROM invoices WHERE id = ? AND user_id = ?`, id, userID)
	inv, err := scanInvoice(row)
	if err != nil {
		return nil, err
	}
	if inv.Items, err = s.items(id); err != nil {
		return nil, err
	}
	if inv.Payments, err = s.payments(id); err != nil {
		return nil, err
	}
	return inv, nil
}

func (s *InvoiceStore) items(invoiceID int64) ([]model.InvoiceItem, error) {
	rows, err := s.db.Query(`SELECT id, invoice_id, position, name, description, quantity,
		unit_price, discount, line_total, tax_amount FROM invoice_items
		WHERE invoice_id = ? ORDER BY position, id`, invoiceID)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	out := []model.InvoiceItem{}
	for rows.Next() {
		var it model.InvoiceItem
		if err := rows.Scan(&it.ID, &it.InvoiceID, &it.Position, &it.Name, &it.Description,
			&it.Quantity, &it.UnitPrice, &it.Discount, &it.LineTotal, &it.TaxAmount); err != nil {
			return nil, err
		}
		out = append(out, it)
	}
	return out, rows.Err()
}

func (s *InvoiceStore) payments(invoiceID int64) ([]model.Payment, error) {
	rows, err := s.db.Query(`SELECT id, invoice_id, amount, paid_at, method, note, created_at
		FROM invoice_payments WHERE invoice_id = ? ORDER BY id`, invoiceID)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	out := []model.Payment{}
	for rows.Next() {
		var p model.Payment
		if err := rows.Scan(&p.ID, &p.InvoiceID, &p.Amount, &p.PaidAt, &p.Method, &p.Note, &p.CreatedAt); err != nil {
			return nil, err
		}
		out = append(out, p)
	}
	return out, rows.Err()
}

// UpdateDraft memperbarui invoice Draft + mengganti item, hanya jika milik user & status Draft.
func (s *InvoiceStore) UpdateDraft(inv *model.Invoice, items []model.InvoiceItem) error {
	tx, err := s.db.Begin()
	if err != nil {
		return err
	}
	defer tx.Rollback()

	res, err := tx.Exec(`UPDATE invoices SET
		customer_name=?, customer_email=?, customer_phone=?, customer_address=?,
		invoice_date=?, due_date=?, subtotal=?, discount_total=?, tax_total=?, grand_total=?,
		tax_code=?, tax_percent=?, pph_code=?, pph_percent=?, notes=?, updated_at=CURRENT_TIMESTAMP
		WHERE id=? AND user_id=? AND status='Draft'`,
		inv.CustomerName, inv.CustomerEmail, inv.CustomerPhone, inv.CustomerAddr,
		inv.InvoiceDate, inv.DueDate, inv.Subtotal, inv.DiscountTotal, inv.TaxTotal, inv.GrandTotal,
		inv.TaxCode, inv.TaxPercent, inv.PPHCode, inv.PPHPercent, inv.Notes, inv.ID, inv.UserID)
	if err != nil {
		return err
	}
	if n, _ := res.RowsAffected(); n == 0 {
		var exists int
		if err := tx.QueryRow(`SELECT COUNT(*) FROM invoices WHERE id=? AND user_id=?`, inv.ID, inv.UserID).Scan(&exists); err != nil {
			return err
		}
		if exists == 0 {
			return ErrNotFound
		}
		return ErrNotDraft
	}
	if _, err := tx.Exec(`DELETE FROM invoice_items WHERE invoice_id = ?`, inv.ID); err != nil {
		return err
	}
	if err := insertItems(tx, inv.ID, items); err != nil {
		return err
	}
	return tx.Commit()
}

// ErrNotDraft menandakan operasi only-draft ditolak karena status bukan Draft.
var ErrNotDraft = errors.New("invoice is not draft")

// DeleteDraft menghapus invoice Draft milik user.
func (s *InvoiceStore) DeleteDraft(id int64, userID string) error {
	res, err := s.db.Exec(`DELETE FROM invoices WHERE id=? AND user_id=? AND status='Draft'`, id, userID)
	if err != nil {
		return err
	}
	if n, _ := res.RowsAffected(); n == 0 {
		var exists int
		if err := s.db.QueryRow(`SELECT COUNT(*) FROM invoices WHERE id=? AND user_id=?`, id, userID).Scan(&exists); err != nil {
			return err
		}
		if exists == 0 {
			return ErrNotFound
		}
		return ErrNotDraft
	}
	return nil
}

// ListFilter adalah filter list invoice.
type ListFilter struct {
	Status    string
	Query     string
	Customer  string
	DateFrom  string // invoice_date >= (YYYY-MM-DD)
	DateTo    string // invoice_date <= (YYYY-MM-DD)
	DueFrom   string // due_date >=
	DueTo     string // due_date <=
	MinAmount int64  // grand_total >= (0 = tidak dipakai)
	MaxAmount int64  // grand_total <= (0 = tidak dipakai)
	Sort      string // number|customer_name|invoice_date|due_date|grand_total|status (kosong = id)
	Order     string // asc|desc (kosong = desc)
	Limit     int
	Offset    int
}

// sortClause memetakan Sort/Order ke klausa ORDER BY yang aman (whitelist, bukan input mentah).
func (f ListFilter) sortClause() string {
	col := "id"
	switch f.Sort {
	case "number", "customer_name", "invoice_date", "due_date", "grand_total", "status", "paid_total":
		col = f.Sort
	}
	dir := "DESC"
	if strings.EqualFold(f.Order, "asc") {
		dir = "ASC"
	}
	// Tie-breaker id agar urutan stabil.
	if col == "id" {
		return `id DESC`
	}
	return col + ` ` + dir + `, id DESC`
}

// whereClause membangun klausa WHERE + args dari filter (dipakai List & ListDueBefore).
func (f ListFilter) whereClause(userID string) (string, []any) {
	where := `user_id = ?`
	args := []any{userID}
	if f.Status != "" {
		where += ` AND status = ?`
		args = append(args, f.Status)
	}
	if f.Query != "" {
		where += ` AND (lower(customer_name) LIKE ? OR lower(COALESCE(number,'')) LIKE ?)`
		like := "%" + strings.ToLower(f.Query) + "%"
		args = append(args, like, like)
	}
	if f.Customer != "" {
		where += ` AND lower(customer_name) LIKE ?`
		args = append(args, "%"+strings.ToLower(f.Customer)+"%")
	}
	if f.DateFrom != "" {
		where += ` AND invoice_date >= ?`
		args = append(args, f.DateFrom)
	}
	if f.DateTo != "" {
		where += ` AND invoice_date <= ?`
		args = append(args, f.DateTo)
	}
	if f.DueFrom != "" {
		where += ` AND due_date >= ?`
		args = append(args, f.DueFrom)
	}
	if f.DueTo != "" {
		where += ` AND due_date <= ?`
		args = append(args, f.DueTo)
	}
	if f.MinAmount > 0 {
		where += ` AND grand_total >= ?`
		args = append(args, f.MinAmount)
	}
	if f.MaxAmount > 0 {
		where += ` AND grand_total <= ?`
		args = append(args, f.MaxAmount)
	}
	return where, args
}

// List mengembalikan invoice milik user + total.
func (s *InvoiceStore) List(userID string, f ListFilter) ([]model.Invoice, int64, error) {
	where, args := f.whereClause(userID)
	var total int64
	if err := s.db.QueryRow(`SELECT COUNT(*) FROM invoices WHERE `+where, args...).Scan(&total); err != nil {
		return nil, 0, err
	}
	rows, err := s.db.Query(`SELECT `+invoiceCols+` FROM invoices WHERE `+where+` ORDER BY `+f.sortClause()+` LIMIT ? OFFSET ?`,
		append(args, f.Limit, f.Offset)...)
	if err != nil {
		return nil, 0, err
	}
	defer rows.Close()
	out := []model.Invoice{}
	for rows.Next() {
		inv, err := scanInvoice(rows)
		if err != nil {
			return nil, 0, err
		}
		out = append(out, *inv)
	}
	return out, total, rows.Err()
}

// Stats mengembalikan jumlah invoice per status.
func (s *InvoiceStore) Stats(userID string) (map[string]int64, error) {
	// Overdue dihitung terpisah dari tanggal oleh service, jadi jangan dihitung
	// lagi dari status tersimpan.
	rows, err := s.db.Query(`SELECT status, COUNT(*) FROM invoices
		WHERE user_id = ? AND status != 'Overdue' GROUP BY status`, userID)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	out := map[string]int64{}
	for rows.Next() {
		var status string
		var n int64
		if err := rows.Scan(&status, &n); err != nil {
			return nil, err
		}
		out[status] = n
	}
	return out, rows.Err()
}

// NextNumber menaikkan counter tahun dan mengembalikan nomor baru (dipanggil dalam tx finalize).
// NextNumberTx memberi nomor invoice berikutnya untuk user & tahun tertentu.
// Counter bersifat per user, jadi dua akun berbeda mulai dari 000001.
func (s *InvoiceStore) NextNumberTx(tx *sql.Tx, userID, year string) (string, error) {
	if _, err := tx.Exec(`INSERT INTO invoice_counters(user_id, year, last_number) VALUES (?, ?, 0)
		ON CONFLICT(user_id, year) DO NOTHING`, userID, year); err != nil {
		return "", err
	}
	if _, err := tx.Exec(`UPDATE invoice_counters SET last_number = last_number + 1
		WHERE user_id = ? AND year = ?`, userID, year); err != nil {
		return "", err
	}
	var n int64
	if err := tx.QueryRow(`SELECT last_number FROM invoice_counters WHERE user_id = ? AND year = ?`,
		userID, year).Scan(&n); err != nil {
		return "", err
	}
	return fmt.Sprintf("INV-%s-%06d", year, n), nil
}
