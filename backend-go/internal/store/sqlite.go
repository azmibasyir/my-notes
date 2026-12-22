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
			number           TEXT UNIQUE,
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
			CHECK (grand_total >= 0)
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
			year        TEXT PRIMARY KEY,
			last_number INTEGER NOT NULL DEFAULT 0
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
