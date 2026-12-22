package store

import (
	"database/sql"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"time"

	_ "modernc.org/sqlite"
)

// ErrNotFound dikembalikan saat baris tidak ada.
var ErrNotFound = errors.New("not found")

// Open membuka SQLite + PRAGMA + migrasi.
func Open(path string) (*sql.DB, error) {
	if dir := filepath.Dir(path); dir != "." && dir != "" {
		if err := os.MkdirAll(dir, 0o755); err != nil {
			return nil, err
		}
	}
	dsn := fmt.Sprintf("file:%s?_pragma=busy_timeout(5000)&_pragma=journal_mode(WAL)&_pragma=foreign_keys(ON)&_pragma=synchronous(NORMAL)", path)
	db, err := sql.Open("sqlite", dsn)
	if err != nil {
		return nil, err
	}
	db.SetMaxOpenConns(8)
	db.SetMaxIdleConns(8)
	db.SetConnMaxLifetime(time.Hour)
	if err := db.Ping(); err != nil {
		db.Close()
		return nil, err
	}
	if err := Migrate(db); err != nil {
		db.Close()
		return nil, err
	}
	return db, nil
}

// Migrate membuat skema (idempoten).
func Migrate(db *sql.DB) error {
	stmts := []string{
		`CREATE TABLE IF NOT EXISTS invoices (
			id               INTEGER PRIMARY KEY AUTOINCREMENT,
			user_id          TEXT NOT NULL,
			number           TEXT,
			status           TEXT NOT NULL DEFAULT 'Draft',
			customer_name    TEXT NOT NULL,
			customer_email   TEXT NOT NULL DEFAULT '',
			customer_phone   TEXT NOT NULL DEFAULT '',
			customer_address TEXT NOT NULL DEFAULT '',
			invoice_date     TEXT NOT NULL,
			due_date         TEXT NOT NULL,
			subtotal         INTEGER NOT NULL DEFAULT 0,
			discount_total   INTEGER NOT NULL DEFAULT 0,
			tax_total        INTEGER NOT NULL DEFAULT 0,
			grand_total      INTEGER NOT NULL DEFAULT 0,
			paid_total       INTEGER NOT NULL DEFAULT 0,
			tax_code         TEXT NOT NULL DEFAULT 'PPN_11',
			tax_percent      INTEGER NOT NULL DEFAULT 1100,
			pph_code         TEXT NOT NULL DEFAULT '',
			pph_percent      INTEGER NOT NULL DEFAULT 0,
			currency         TEXT NOT NULL DEFAULT 'IDR',
			notes            TEXT NOT NULL DEFAULT '',
			cancel_reason    TEXT NOT NULL DEFAULT '',
			created_at       TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
			updated_at       TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
			CHECK (status IN ('Draft','Unpaid','PartiallyPaid','Paid','Overdue','Cancelled')),
			CHECK (grand_total >= 0),
			UNIQUE (user_id, number)
		)`,
		`CREATE TABLE IF NOT EXISTS invoice_items (
			id          INTEGER PRIMARY KEY AUTOINCREMENT,
			invoice_id  INTEGER NOT NULL REFERENCES invoices(id) ON DELETE CASCADE,
			position    INTEGER NOT NULL DEFAULT 0,
			name        TEXT NOT NULL,
			description TEXT NOT NULL DEFAULT '',
			quantity    INTEGER NOT NULL CHECK (quantity > 0),
			unit_price  INTEGER NOT NULL CHECK (unit_price >= 0),
			discount    INTEGER NOT NULL DEFAULT 0 CHECK (discount >= 0),
			line_total  INTEGER NOT NULL DEFAULT 0,
			tax_amount  INTEGER NOT NULL DEFAULT 0
		)`,
		`CREATE TABLE IF NOT EXISTS invoice_payments (
			id              INTEGER PRIMARY KEY AUTOINCREMENT,
			invoice_id      INTEGER NOT NULL REFERENCES invoices(id) ON DELETE CASCADE,
			amount          INTEGER NOT NULL CHECK (amount > 0),
			paid_at         TEXT NOT NULL,
			method          TEXT NOT NULL DEFAULT 'TRANSFER',
			note            TEXT NOT NULL DEFAULT '',
			idempotency_key TEXT UNIQUE,
			created_at      TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
		)`,
		`CREATE TABLE IF NOT EXISTS invoice_counters (
			user_id     TEXT NOT NULL,
			year        TEXT NOT NULL,
			last_number INTEGER NOT NULL DEFAULT 0,
			PRIMARY KEY (user_id, year)
		)`,
		`CREATE TABLE IF NOT EXISTS invoice_idempotency (
			key      TEXT PRIMARY KEY,
			kind     TEXT NOT NULL,
			response TEXT NOT NULL DEFAULT '',
			created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
		)`,
		`CREATE TABLE IF NOT EXISTS customers (
			id          INTEGER PRIMARY KEY AUTOINCREMENT,
			user_id     TEXT NOT NULL,
			name        TEXT NOT NULL,
			email       TEXT NOT NULL DEFAULT '',
			phone       TEXT NOT NULL DEFAULT '',
			address     TEXT NOT NULL DEFAULT '',
			notes       TEXT NOT NULL DEFAULT '',
			created_at  TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
			updated_at  TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
		)`,
		`CREATE INDEX IF NOT EXISTS idx_customers_user_name ON customers(user_id, lower(name))`,
		`CREATE INDEX IF NOT EXISTS idx_customers_user_created ON customers(user_id, created_at)`,
		`CREATE UNIQUE INDEX IF NOT EXISTS ux_customers_email
		 ON customers(user_id, lower(email)) WHERE email <> ''`,
		`CREATE INDEX IF NOT EXISTS idx_invoices_user ON invoices(user_id)`,
		`CREATE INDEX IF NOT EXISTS idx_invoices_status ON invoices(user_id, status)`,
		`CREATE INDEX IF NOT EXISTS idx_items_invoice ON invoice_items(invoice_id)`,
		`CREATE INDEX IF NOT EXISTS idx_payments_invoice ON invoice_payments(invoice_id)`,
	}
	for _, s := range stmts {
		if _, err := db.Exec(s); err != nil {
			return err
		}
	}
	// Kolom tanda tangan (data URL gambar) — ditambahkan setelah tabel ada.
	if err := ensureColumn(db, "invoices", "signature", "TEXT NOT NULL DEFAULT ''"); err != nil {
		return err
	}
	// Baris "Kota, tanggal" di atas tanda tangan, dan flag tampilkan NPWP.
	if err := ensureColumn(db, "invoices", "signature_caption", "TEXT NOT NULL DEFAULT ''"); err != nil {
		return err
	}
	if err := ensureColumn(db, "invoices", "show_npwp", "INTEGER NOT NULL DEFAULT 0"); err != nil {
		return err
	}
	if err := migrateInvoiceNumberPerUser(db); err != nil {
		return err
	}
	if err := migrateInvoiceCountersPerUser(db); err != nil {
		return err
	}
	// Profil penerbit (per pemilik): nama, NPWP, kota, alamat.
	if _, err := db.Exec(`CREATE TABLE IF NOT EXISTS issuer_profiles (
		user_id    TEXT PRIMARY KEY,
		name       TEXT NOT NULL DEFAULT '',
		npwp       TEXT NOT NULL DEFAULT '',
		city       TEXT NOT NULL DEFAULT '',
		address    TEXT NOT NULL DEFAULT '',
		updated_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
	)`); err != nil {
		return err
	}
	return nil
}

// ensureColumn menambah kolom ke tabel lama bila belum ada (migrasi idempoten).
func ensureColumn(db *sql.DB, table, column, definition string) error {
	rows, err := db.Query(fmt.Sprintf("PRAGMA table_info(%s)", table))
	if err != nil {
		return err
	}
	defer rows.Close()
	for rows.Next() {
		var cid int
		var name, ctype string
		var notnull, pk int
		var dflt sql.NullString
		if err := rows.Scan(&cid, &name, &ctype, &notnull, &dflt, &pk); err != nil {
			return err
		}
		if name == column {
			return nil
		}
	}
	if err := rows.Err(); err != nil {
		return err
	}
	_, err = db.Exec(fmt.Sprintf("ALTER TABLE %s ADD COLUMN %s %s", table, column, definition))
	return err
}

// IsUniqueErr melaporkan apakah error berasal dari UNIQUE constraint SQLite.
func IsUniqueErr(err error) bool {
	return err != nil && strings.Contains(strings.ToLower(err.Error()), "unique constraint")
}

// migrateInvoiceCountersPerUser mengubah invoice_counters dari counter global
// per tahun menjadi counter per (user_id, year). Nomor yang sudah terbit
// (INV-YYYY-NNNNNN) dipakai untuk men-seed counter tiap user.
func migrateInvoiceCountersPerUser(db *sql.DB) error {
	if columnExists(db, "invoice_counters", "user_id") {
		return nil
	}
	tx, err := db.Begin()
	if err != nil {
		return err
	}
	defer tx.Rollback()
	if _, err := tx.Exec(`CREATE TABLE invoice_counters_new (
		user_id     TEXT NOT NULL,
		year        TEXT NOT NULL,
		last_number INTEGER NOT NULL DEFAULT 0,
		PRIMARY KEY (user_id, year)
	)`); err != nil {
		return err
	}
	// Seed per user/year from the highest number already issued.
	if _, err := tx.Exec(`INSERT INTO invoice_counters_new (user_id, year, last_number)
		SELECT user_id, substr(number, 5, 4), MAX(CAST(substr(number, 10) AS INTEGER))
		FROM invoices
		WHERE number IS NOT NULL AND length(number) >= 15 AND number LIKE 'INV-____-%'
		GROUP BY user_id, substr(number, 5, 4)`); err != nil {
		return err
	}
	if _, err := tx.Exec(`DROP TABLE invoice_counters`); err != nil {
		return err
	}
	if _, err := tx.Exec(`ALTER TABLE invoice_counters_new RENAME TO invoice_counters`); err != nil {
		return err
	}
	return tx.Commit()
}

// columnExists memeriksa kolom pada tabel via PRAGMA table_info.
func columnExists(db *sql.DB, table, column string) bool {
	rows, err := db.Query(fmt.Sprintf("PRAGMA table_info(%s)", table))
	if err != nil {
		return false
	}
	defer rows.Close()
	for rows.Next() {
		var cid int
		var name, ctype string
		var notnull, pk int
		var dflt sql.NullString
		if err := rows.Scan(&cid, &name, &ctype, &notnull, &dflt, &pk); err != nil {
			return false
		}
		if name == column {
			return true
		}
	}
	return false
}

// migrateInvoiceNumberPerUser mengubah keunikan nomor invoice dari global
// (number UNIQUE) menjadi per user (user_id, number). Tabel lama dibangun ulang
// karena SQLite tidak bisa melepas constraint kolom.
func migrateInvoiceNumberPerUser(db *sql.DB) error {
	var schema string
	err := db.QueryRow(`SELECT sql FROM sqlite_master WHERE type='table' AND name='invoices'`).Scan(&schema)
	if err != nil {
		return err
	}
	if !strings.Contains(schema, "number           TEXT UNIQUE") || strings.Contains(schema, "UNIQUE (user_id, number)") {
		return nil
	}
	tx, err := db.Begin()
	if err != nil {
		return err
	}
	defer tx.Rollback()
	if _, err := tx.Exec(`CREATE TABLE invoices_new (
		id               INTEGER PRIMARY KEY AUTOINCREMENT,
		user_id          TEXT NOT NULL,
		number           TEXT,
		status           TEXT NOT NULL DEFAULT 'Draft',
		customer_name    TEXT NOT NULL,
		customer_email   TEXT NOT NULL DEFAULT '',
		customer_phone   TEXT NOT NULL DEFAULT '',
		customer_address TEXT NOT NULL DEFAULT '',
		invoice_date     TEXT NOT NULL,
		due_date         TEXT NOT NULL,
		subtotal         INTEGER NOT NULL DEFAULT 0,
		discount_total   INTEGER NOT NULL DEFAULT 0,
		tax_total        INTEGER NOT NULL DEFAULT 0,
		grand_total      INTEGER NOT NULL DEFAULT 0,
		paid_total       INTEGER NOT NULL DEFAULT 0,
		tax_code         TEXT NOT NULL DEFAULT 'PPN_11',
		tax_percent      INTEGER NOT NULL DEFAULT 1100,
		pph_code         TEXT NOT NULL DEFAULT '',
		pph_percent      INTEGER NOT NULL DEFAULT 0,
		currency         TEXT NOT NULL DEFAULT 'IDR',
		notes            TEXT NOT NULL DEFAULT '',
		cancel_reason    TEXT NOT NULL DEFAULT '',
		signature        TEXT NOT NULL DEFAULT '',
		signature_caption TEXT NOT NULL DEFAULT '',
		show_npwp        INTEGER NOT NULL DEFAULT 0,
		created_at       TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
		updated_at       TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
		CHECK (status IN ('Draft','Unpaid','PartiallyPaid','Paid','Overdue','Cancelled')),
		CHECK (grand_total >= 0),
		UNIQUE (user_id, number)
	)`); err != nil {
		return err
	}
	if _, err := tx.Exec(`INSERT INTO invoices_new (id, user_id, number, status, customer_name,
		customer_email, customer_phone, customer_address, invoice_date, due_date, subtotal,
		discount_total, tax_total, grand_total, paid_total, tax_code, tax_percent, pph_code,
		pph_percent, currency, notes, cancel_reason, signature, signature_caption, show_npwp,
		created_at, updated_at)
		SELECT id, user_id, number, status, customer_name, customer_email, customer_phone,
		customer_address, invoice_date, due_date, subtotal, discount_total, tax_total,
		grand_total, paid_total, tax_code, tax_percent, pph_code, pph_percent, currency, notes,
		cancel_reason, signature, signature_caption, show_npwp, created_at, updated_at
		FROM invoices`); err != nil {
		return err
	}
	if _, err := tx.Exec(`DROP TABLE invoices`); err != nil {
		return err
	}
	if _, err := tx.Exec(`ALTER TABLE invoices_new RENAME TO invoices`); err != nil {
		return err
	}
	if _, err := tx.Exec(`CREATE INDEX IF NOT EXISTS idx_invoices_user ON invoices(user_id)`); err != nil {
		return err
	}
	if _, err := tx.Exec(`CREATE INDEX IF NOT EXISTS idx_invoices_status ON invoices(user_id, status)`); err != nil {
		return err
	}
	return tx.Commit()
}
