package store

import (
	"database/sql"
	"errors"
	"strings"

	"my-notes-invoice/internal/model"
)

// CustomerStore menyimpan data customer (per user invoice owner).
type CustomerStore struct{ db *sql.DB }

func NewCustomerStore(db *sql.DB) *CustomerStore { return &CustomerStore{db: db} }

const customerCols = `id, user_id, name, email, phone, address, notes, created_at, updated_at`

func scanCustomer(sc interface{ Scan(...any) error }) (*model.Customer, error) {
	var c model.Customer
	err := sc.Scan(&c.ID, &c.UserID, &c.Name, &c.Email, &c.Phone, &c.Address,
		&c.Notes, &c.CreatedAt, &c.UpdatedAt)
	if errors.Is(err, sql.ErrNoRows) {
		return nil, ErrNotFound
	}
	if err != nil {
		return nil, err
	}
	return &c, nil
}

// List mencari customer milik user (q = nama/email/phone substring).
func (s *CustomerStore) List(userID, q string, limit, offset int) ([]model.Customer, int64, error) {
	where := `user_id = ?`
	args := []any{userID}
	if q = strings.TrimSpace(q); q != "" {
		like := "%" + strings.ToLower(q) + "%"
		where += ` AND (lower(name) LIKE ? OR lower(email) LIKE ? OR lower(phone) LIKE ?)`
		args = append(args, like, like, like)
	}
	var total int64
	if err := s.db.QueryRow(`SELECT COUNT(*) FROM customers WHERE `+where, args...).Scan(&total); err != nil {
		return nil, 0, err
	}
	args = append(args, limit, offset)
	rows, err := s.db.Query(`SELECT `+customerCols+` FROM customers WHERE `+where+
		` ORDER BY lower(name), id LIMIT ? OFFSET ?`, args...)
	if err != nil {
		return nil, 0, err
	}
	defer rows.Close()
	var out []model.Customer
	for rows.Next() {
		c, err := scanCustomer(rows)
		if err != nil {
			return nil, 0, err
		}
		out = append(out, *c)
	}
	return out, total, rows.Err()
}

// Get mengambil satu customer milik user.
func (s *CustomerStore) Get(id int64, userID string) (*model.Customer, error) {
	row := s.db.QueryRow(`SELECT `+customerCols+` FROM customers WHERE id = ? AND user_id = ?`, id, userID)
	return scanCustomer(row)
}

// Create menambah customer baru.
func (s *CustomerStore) Create(c *model.Customer) error {
	res, err := s.db.Exec(`INSERT INTO customers (user_id, name, email, phone, address, notes)
		VALUES (?,?,?,?,?,?)`, c.UserID, c.Name, c.Email, c.Phone, c.Address, c.Notes)
	if err != nil {
		return err
	}
	c.ID, _ = res.LastInsertId()
	return nil
}

// Update mengubah customer milik user.
func (s *CustomerStore) Update(c *model.Customer) error {
	res, err := s.db.Exec(`UPDATE customers SET name=?, email=?, phone=?, address=?, notes=?,
		updated_at=CURRENT_TIMESTAMP WHERE id=? AND user_id=?`,
		c.Name, c.Email, c.Phone, c.Address, c.Notes, c.ID, c.UserID)
	if err != nil {
		return err
	}
	n, _ := res.RowsAffected()
	if n == 0 {
		return ErrNotFound
	}
	return nil
}

// Delete menghapus customer milik user.
func (s *CustomerStore) Delete(id int64, userID string) error {
	res, err := s.db.Exec(`DELETE FROM customers WHERE id=? AND user_id=?`, id, userID)
	if err != nil {
		return err
	}
	n, _ := res.RowsAffected()
	if n == 0 {
		return ErrNotFound
	}
	return nil
}

// InvoiceCount menghitung invoice milik user yang memakai nama/email customer ini
// (invoice menyimpan snapshot teks customer, belum ada customer_id).
func (s *CustomerStore) InvoiceCount(userID, name, email string) (int64, error) {
	var n int64
	if email != "" {
		err := s.db.QueryRow(`SELECT COUNT(*) FROM invoices WHERE user_id=? AND lower(customer_email)=lower(?)`,
			userID, email).Scan(&n)
		return n, err
	}
	err := s.db.QueryRow(`SELECT COUNT(*) FROM invoices WHERE user_id=? AND lower(customer_name)=lower(?)`,
		userID, name).Scan(&n)
	return n, err
}
