package service

import (
	"database/sql"
	"encoding/json"
	"errors"
	"fmt"
	"strings"
	"time"

	"my-notes-invoice/internal/model"
	"my-notes-invoice/internal/store"
)

// Sentinel error lifecycle (phase 2).
var (
	ErrInvalidTransition   = errors.New("transisi status tidak diizinkan")
	ErrPaymentExceeds      = errors.New("pembayaran melebihi sisa tagihan")
	ErrIdempotencyConflict = errors.New("idempotency key sudah dipakai dengan operasi berbeda")
)

// Alasan transisi ditolak (dipakai sebagai pesan error yang spesifik, tetap errors.Is ErrInvalidTransition).
var (
	ErrHasPayments   = fmt.Errorf("%w: invoice sudah punya pembayaran", ErrInvalidTransition)
	ErrNotUnpaid     = fmt.Errorf("%w: invoice harus berstatus Unpaid", ErrInvalidTransition)
	ErrAlreadyPaid   = fmt.Errorf("%w: invoice sudah lunas", ErrInvalidTransition)
	ErrAlreadyClosed = fmt.Errorf("%w: invoice sudah dibatalkan", ErrInvalidTransition)
)

// PaymentInput adalah input POST /api/invoices/{id}/payments.
type PaymentInput struct {
	Amount int64  `json:"amount"`
	PaidAt string `json:"paid_at"`
	Method string `json:"method"`
	Note   string `json:"note"`
}

// CancelInput adalah input POST /api/invoices/{id}/cancel.
type CancelInput struct {
	Reason string `json:"reason"`
}

// Batas ukuran data URL tanda tangan (±350 KB) agar kolom tidak membengkak.
const maxSignatureBytes = 400_000

// Now dipakai untuk tanggal hari ini (overdue, year nomor invoice). Bisa diganti di test.
var Now = time.Now

func mapStoreErr(err error) error {
	switch {
	case errors.Is(err, store.ErrNotFound):
		return ErrNotFound
	case errors.Is(err, store.ErrNotDraft):
		return ErrNotDraft
	case errors.Is(err, store.ErrHasPayments):
		return ErrHasPayments
	case errors.Is(err, store.ErrNotUnpaid):
		return ErrNotUnpaid
	case errors.Is(err, store.ErrAlreadyPaid):
		return ErrAlreadyPaid
	case errors.Is(err, store.ErrAlreadyClosed):
		return ErrAlreadyClosed
	case errors.Is(err, store.ErrInvalidTransition):
		return ErrInvalidTransition
	case errors.Is(err, store.ErrPaymentExceeds):
		return ErrPaymentExceeds
	case errors.Is(err, store.ErrIdempotencyConflict):
		return ErrIdempotencyConflict
	}
	return err
}

// runIdempotent menjalankan fn dalam satu transaksi. Idempotensi dikunci per
// (Idempotency-Key: key + operasi kind); key yang sama untuk operasi lain = 409. Bila key sudah pernah dipakai
// untuk operasi kind yang sama, respons tersimpan dikembalikan (replayed=true) tanpa
// memanggil fn lagi.
func (s *InvoiceService) runIdempotent(key, kind string, fn func(tx *sql.Tx) (any, error)) (map[string]any, bool, error) {
	key = strings.TrimSpace(key)
	tx, err := s.db.Begin()
	if err != nil {
		return nil, false, err
	}
	defer tx.Rollback()

	if key != "" {
		rec, found, err := s.store.IdemLookup(tx, key, kind)
		if err != nil {
			return nil, false, mapStoreErr(err)
		}
		if found {
			out := map[string]any{}
			if err := json.Unmarshal([]byte(rec.Response), &out); err != nil {
				return nil, false, err
			}
			return out, true, nil
		}
	}
	body, err := fn(tx)
	if err != nil {
		return nil, false, err
	}
	raw, err := json.Marshal(body)
	if err != nil {
		return nil, false, err
	}
	if err := s.store.IdemSave(tx, key, kind, string(raw)); err != nil {
		return nil, false, mapStoreErr(err)
	}
	if err := tx.Commit(); err != nil {
		return nil, false, err
	}
	out := map[string]any{}
	if err := json.Unmarshal(raw, &out); err != nil {
		return nil, false, err
	}
	return out, false, nil
}

// Finalize memberi nomor invoice dan memindahkan Draft → Unpaid.
// Idempotent: key yang sama mengembalikan respons tersimpan (replayed=true).
func (s *InvoiceService) Finalize(userID string, id int64, key string) (map[string]any, bool, error) {
	return s.runIdempotent(key, "finalize", func(tx *sql.Tx) (any, error) {
		year := Now().Format("2006")
		if err := s.store.FinalizeTx(tx, id, userID, year); err != nil {
			return nil, mapStoreErr(err)
		}
		var number string
		if err := tx.QueryRow(`SELECT number FROM invoices WHERE id=? AND user_id=?`, id, userID).Scan(&number); err != nil {
			return nil, err
		}
		return map[string]any{"id": id, "number": number}, nil
	})
}

// Cancel membatalkan invoice Draft/Unpaid yang belum ada pembayaran.
func (s *InvoiceService) Cancel(userID string, id int64, reason string) (*model.Invoice, error) {
	tx, err := s.db.Begin()
	if err != nil {
		return nil, err
	}
	defer tx.Rollback()
	reason = strings.TrimSpace(reason)
	if len(reason) > maxNameLen {
		return nil, ErrValidation
	}
	if err := s.store.CancelTx(tx, id, userID, reason); err != nil {
		return nil, mapStoreErr(err)
	}
	if err := tx.Commit(); err != nil {
		return nil, err
	}
	return s.Get(userID, id)
}

// RevertToDraft mengembalikan invoice Unpaid (tanpa pembayaran) ke Draft.
func (s *InvoiceService) RevertToDraft(userID string, id int64) (*model.Invoice, error) {
	tx, err := s.db.Begin()
	if err != nil {
		return nil, err
	}
	defer tx.Rollback()
	if err := s.store.RevertToDraftTx(tx, id, userID); err != nil {
		return nil, mapStoreErr(err)
	}
	if err := tx.Commit(); err != nil {
		return nil, err
	}
	return s.Get(userID, id)
}

// AddPayment mencatat pembayaran (parsial atau penuh) dan memperbarui status.
// Idempotent: key yang sama mengembalikan pembayaran tersimpan (replayed=true).
func (s *InvoiceService) AddPayment(userID string, id int64, in PaymentInput, key string) (map[string]any, bool, error) {
	p := &model.Payment{
		Amount: in.Amount,
		PaidAt: strings.TrimSpace(in.PaidAt),
		Method: strings.ToUpper(strings.TrimSpace(in.Method)),
		Note:   strings.TrimSpace(in.Note),
	}
	if p.Amount <= 0 {
		return nil, false, ErrValidation
	}
	if p.PaidAt == "" {
		p.PaidAt = Now().Format("2006-01-02")
	}
	if _, err := time.Parse("2006-01-02", p.PaidAt); err != nil {
		return nil, false, ErrValidation
	}
	if p.Method == "" {
		p.Method = "TRANSFER"
	}
	if len(p.Method) > 32 || len(p.Note) > maxNameLen {
		return nil, false, ErrValidation
	}
	return s.runIdempotent(key, "payment", func(tx *sql.Tx) (any, error) {
		inv, err := s.store.Get(id, userID)
		if err != nil {
			return nil, mapStoreErr(err)
		}
		// Overdue adalah status turunan; normalisasi dulu agar transisi sah.
		if inv.Status == model.StatusOverdue {
			if inv.PaidTotal > 0 {
				_, err = tx.Exec(`UPDATE invoices SET status='PartiallyPaid' WHERE id=?`, id)
			} else {
				_, err = tx.Exec(`UPDATE invoices SET status='Unpaid' WHERE id=?`, id)
			}
			if err != nil {
				return nil, err
			}
		}
		saved, err := s.store.AddPaymentTx(tx, id, p, key)
		if err != nil {
			return nil, mapStoreErr(err)
		}
		return map[string]any{"payment": saved}, nil
	})
}

// Payments mengembalikan daftar pembayaran invoice milik user.
func (s *InvoiceService) Payments(userID string, id int64) ([]model.Payment, error) {
	ps, err := s.store.ListPayments(id, userID)
	if err != nil {
		return nil, mapStoreErr(err)
	}
	return ps, nil
}

// SignBlockInput adalah blok tanda tangan: gambar, baris "Kota, tanggal", dan flag NPWP.
type SignBlockInput struct {
	Signature        string `json:"signature"`
	SignatureCaption string `json:"signature_caption"`
	ShowNPWP         bool   `json:"show_npwp"`
}

// maxSignCaptionLen membatasi baris "Kota, tanggal".
const maxSignCaptionLen = 120

// SetSignBlock menyimpan tanda tangan penerbit beserta keterangan dan flag NPWP.
func (s *InvoiceService) SetSignBlock(userID string, id int64, in SignBlockInput) (*model.Invoice, error) {
	signature := strings.TrimSpace(in.Signature)
	if signature != "" {
		if len(signature) > maxSignatureBytes {
			return nil, validationErr("tanda tangan terlalu besar")
		}
		if !strings.HasPrefix(signature, "data:image/") {
			return nil, validationErr("tanda tangan harus berupa gambar data URL")
		}
	}
	caption := strings.TrimSpace(in.SignatureCaption)
	if len([]rune(caption)) > maxSignCaptionLen {
		return nil, validationErr("keterangan tanda tangan terlalu panjang")
	}
	if err := s.store.SetSignBlock(id, userID, signature, caption, in.ShowNPWP); err != nil {
		return nil, mapStoreErr(err)
	}
	return s.store.Get(id, userID)
}
