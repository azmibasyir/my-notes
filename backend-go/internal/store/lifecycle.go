package store

import (
	"database/sql"
	"errors"
	"fmt"

	"my-notes-invoice/internal/model"
)

// Sentinel error untuk transisi lifecycle invoice.
var (
	ErrInvalidTransition   = errors.New("transisi status tidak diizinkan")
	ErrPaymentExceeds      = errors.New("pembayaran melebihi sisa tagihan")
	ErrIdempotencyConflict = errors.New("idempotency key sudah dipakai dengan operasi berbeda")
)

// Alasan transisi ditolak (semua errors.Is ErrInvalidTransition).
var (
	ErrHasPayments   = fmt.Errorf("%w: invoice sudah punya pembayaran", ErrInvalidTransition)
	ErrNotUnpaid     = fmt.Errorf("%w: invoice harus berstatus Unpaid", ErrInvalidTransition)
	ErrAlreadyPaid   = fmt.Errorf("%w: invoice sudah lunas", ErrInvalidTransition)
	ErrAlreadyClosed = fmt.Errorf("%w: invoice sudah dibatalkan", ErrInvalidTransition)
)

func roundDivInt(num, den int64) int64 {
	if den == 0 {
		return 0
	}
	if num >= 0 {
		return (num + den/2) / den
	}
	return -((-num + den/2) / den)
}

// IdemRecord adalah respons JSON yang tersimpan untuk replay idempotensi.
type IdemRecord struct {
	Kind     string
	Response string
}

// idemLookup membaca record idempotensi di dalam tx. Mengembalikan (record, true, nil)
// bila key sudah dipakai untuk operasi yang sama; error bila payload/operasi beda.
func (s *InvoiceStore) IdemLookup(tx *sql.Tx, key, kind string) (IdemRecord, bool, error) {
	if key == "" {
		return IdemRecord{}, false, nil
	}
	var rec IdemRecord
	err := tx.QueryRow(`SELECT kind, response FROM invoice_idempotency WHERE key = ?`, key).Scan(&rec.Kind, &rec.Response)
	if errors.Is(err, sql.ErrNoRows) {
		return IdemRecord{}, false, nil
	}
	if err != nil {
		return IdemRecord{}, false, err
	}
	if rec.Kind != kind {
		return IdemRecord{}, false, ErrIdempotencyConflict
	}
	return rec, true, nil
}

func (s *InvoiceStore) IdemSave(tx *sql.Tx, key, kind, response string) error {
	if key == "" {
		return nil
	}
	_, err := tx.Exec(`INSERT INTO invoice_idempotency(key, kind, response) VALUES (?,?,?)`, key, kind, response)
	return err
}

// FinalizeTx memindahkan Draft → Unpaid dan memberi nomor invoice atomik.
// Mengembalikan nomor baru. Dipanggil di dalam transaksi yang juga menyimpan idempotensi.
func (s *InvoiceStore) FinalizeTx(tx *sql.Tx, id int64, userID string, year string) error {
	inv, err := scanInvoice(tx.QueryRow(`SELECT `+invoiceCols+` FROM invoices WHERE id = ? AND user_id = ?`, id, userID))
	if err != nil {
		return err
	}
	if inv.Status != model.StatusDraft {
		return ErrInvalidTransition
	}
	number, err := s.NextNumberTx(tx, userID, year)
	if err != nil {
		return err
	}
	_, err = tx.Exec(`UPDATE invoices SET status='Unpaid', number=?, updated_at=CURRENT_TIMESTAMP WHERE id=? AND user_id=?`,
		number, id, userID)
	return err
}

// CancelTx membatalkan invoice Draft/Unpaid (belum ada pembayaran).
func (s *InvoiceStore) CancelTx(tx *sql.Tx, id int64, userID string, reason string) error {
	inv, err := scanInvoice(tx.QueryRow(`SELECT `+invoiceCols+` FROM invoices WHERE id = ? AND user_id = ?`, id, userID))
	if err != nil {
		return err
	}
	if inv.Status == model.StatusCancelled {
		return ErrAlreadyClosed
	}
	if inv.Status == model.StatusPaid {
		return ErrAlreadyPaid
	}
	if inv.Status == model.StatusOverdue {
		// Overdue adalah turunan dari Unpaid/PartiallyPaid: Unpaid tanpa bayaran boleh dibatalkan.
		if inv.PaidTotal > 0 {
			return ErrHasPayments
		}
	} else if inv.PaidTotal > 0 {
		return ErrHasPayments
	}
	_, err = tx.Exec(`UPDATE invoices SET status='Cancelled', cancel_reason=?, updated_at=CURRENT_TIMESTAMP WHERE id=? AND user_id=?`,
		reason, id, userID)
	return err
}

// AddPaymentTx mencatat pembayaran + memperbarui paid_total dan status (Unpaid/PartiallyPaid/Paid).
// Mengembalikan payment yang tersimpan.
func (s *InvoiceStore) AddPaymentTx(tx *sql.Tx, invoiceID int64, p *model.Payment, idemKey string) (*model.Payment, error) {
	// paid_total dan status berasal dari DB (bukan derived overdue) agar transisi benar.
	var status string
	var grand, paid int64
	err := tx.QueryRow(`SELECT status, grand_total, paid_total FROM invoices WHERE id = ?`, invoiceID).Scan(&status, &grand, &paid)
	if err != nil {
		if errors.Is(err, sql.ErrNoRows) {
			return nil, ErrNotFound
		}
		return nil, err
	}
	if status != model.StatusUnpaid && status != model.StatusPartiallyPaid {
		return nil, ErrNotUnpaid
	}
	if p.Amount <= 0 || paid+p.Amount > grand {
		return nil, ErrPaymentExceeds
	}
	var key any
	if idemKey != "" {
		key = idemKey
	}
	res, err := tx.Exec(`INSERT INTO invoice_payments(invoice_id, amount, paid_at, method, note, idempotency_key)
		VALUES (?,?,?,?,?,?)`, invoiceID, p.Amount, p.PaidAt, p.Method, p.Note, key)
	if err != nil {
		return nil, err
	}
	p.ID, _ = res.LastInsertId()
	p.InvoiceID = invoiceID
	newPaid := paid + p.Amount
	newStatus := model.StatusUnpaid
	if newPaid == grand {
		newStatus = model.StatusPaid
	} else if newPaid > 0 {
		newStatus = model.StatusPartiallyPaid
	}
	if _, err := tx.Exec(`UPDATE invoices SET paid_total=?, status=?, updated_at=CURRENT_TIMESTAMP WHERE id=?`,
		newPaid, newStatus, invoiceID); err != nil {
		return nil, err
	}
	return p, nil
}

// ListPayments mengembalikan pembayaran satu invoice milik user.
func (s *InvoiceStore) ListPayments(invoiceID int64, userID string) ([]model.Payment, error) {
	var exists int
	if err := s.db.QueryRow(`SELECT COUNT(*) FROM invoices WHERE id=? AND user_id=?`, invoiceID, userID).Scan(&exists); err != nil {
		return nil, err
	}
	if exists == 0 {
		return nil, ErrNotFound
	}
	return s.payments(invoiceID)
}

// RefreshOverdue menulis status Overdue untuk invoice Unpaid/PartiallyPaid yang lewat jatuh tempo.
func (s *InvoiceStore) RefreshOverdue(today string) error {
	_, err := s.db.Exec(`UPDATE invoices SET status='Overdue', updated_at=CURRENT_TIMESTAMP
		WHERE status IN ('Unpaid','PartiallyPaid') AND due_date < ?`, today)
	return err
}

// RevertToDraftTx mengembalikan invoice Unpaid tanpa pembayaran ke Draft dan menghapus nomornya.
func (s *InvoiceStore) RevertToDraftTx(tx *sql.Tx, id int64, userID string) error {
	inv, err := scanInvoice(tx.QueryRow(`SELECT `+invoiceCols+` FROM invoices WHERE id = ? AND user_id = ?`, id, userID))
	if err != nil {
		return err
	}
	if inv.PaidTotal > 0 {
		return ErrHasPayments
	}
	if inv.Status != model.StatusUnpaid && inv.Status != model.StatusOverdue {
		return ErrNotUnpaid
	}
	_, err = tx.Exec(`UPDATE invoices SET status='Draft', number=NULL, updated_at=CURRENT_TIMESTAMP WHERE id=? AND user_id=?`, id, userID)
	return err
}

// ListDueBefore: invoice Unpaid/PartiallyPaid dengan due_date < today (Overdue derived),
// dengan filter tambahan (customer, tanggal, jumlah) yang sama seperti list biasa.
func (s *InvoiceStore) ListDueBefore(userID string, today string, f ListFilter, limit, offset int) ([]model.Invoice, int64, error) {
	f.Status = ""
	where, args := f.whereClause(userID)
	where += ` AND status IN ('Unpaid','PartiallyPaid') AND due_date < ?`
	args = append(args, today)
	var total int64
	if err := s.db.QueryRow(`SELECT COUNT(*) FROM invoices WHERE `+where, args...).Scan(&total); err != nil {
		return nil, 0, err
	}
	rows, err := s.db.Query(`SELECT `+invoiceCols+` FROM invoices WHERE `+where+` ORDER BY due_date ASC, id DESC LIMIT ? OFFSET ?`,
		append(args, limit, offset)...)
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

// CountOverdue menghitung invoice yang lewat jatuh tempo dan belum lunas.
func (s *InvoiceStore) CountOverdue(userID string, today string) (int64, error) {
	var n int64
	err := s.db.QueryRow(`SELECT COUNT(*) FROM invoices WHERE user_id = ? AND status IN ('Unpaid','PartiallyPaid') AND due_date < ?`,
		userID, today).Scan(&n)
	return n, err
}

// SetSignBlock menyimpan tanda tangan, keterangan "Kota, tanggal", dan flag NPWP.
func (s *InvoiceStore) SetSignBlock(id int64, userID, signature, caption string, showNPWP bool) error {
	flag := 0
	if showNPWP {
		flag = 1
	}
	res, err := s.db.Exec(`UPDATE invoices SET signature=?, signature_caption=?, show_npwp=?,
		updated_at=CURRENT_TIMESTAMP WHERE id=? AND user_id=? AND status <> 'Cancelled'`,
		signature, caption, flag, id, userID)
	if err != nil {
		return err
	}
	n, _ := res.RowsAffected()
	if n == 0 {
		return ErrNotFound
	}
	return nil
}
