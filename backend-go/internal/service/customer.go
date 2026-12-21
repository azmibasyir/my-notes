package service

import (
	"database/sql"
	"errors"
	"strings"

	"my-notes-invoice/internal/model"
	"my-notes-invoice/internal/store"
)

// Sentinel error khusus customer.
var (
	ErrCustomerDuplicate = errors.New("customer dengan email ini sudah ada")
	ErrCustomerInUse     = errors.New("customer masih dipakai invoice")
)

// CustomerService menyimpan logika business customer.
type CustomerService struct {
	db    *sql.DB
	store *store.CustomerStore
}

func NewCustomerService(db *sql.DB, st *store.CustomerStore) *CustomerService {
	return &CustomerService{db: db, store: st}
}

// CustomerInput adalah payload create/update customer.
type CustomerInput struct {
	Name    string `json:"name"`
	Email   string `json:"email"`
	Phone   string `json:"phone"`
	Address string `json:"address"`
	Notes   string `json:"notes"`
}

const (
	maxCustomerNameLen  = 120
	maxCustomerEmailLen = 200
	maxCustomerPhoneLen = 40
	maxCustomerAddrLen  = 300
	maxCustomerNotesLen = 500
)

func normalizeCustomer(in CustomerInput) (model.Customer, error) {
	c := model.Customer{
		Name:    strings.TrimSpace(in.Name),
		Email:   strings.ToLower(strings.TrimSpace(in.Email)),
		Phone:   strings.TrimSpace(in.Phone),
		Address: strings.TrimSpace(in.Address),
		Notes:   strings.TrimSpace(in.Notes),
	}
	if c.Name == "" {
		return c, validationErr("nama customer wajib diisi")
	}
	if len([]rune(c.Name)) > maxCustomerNameLen {
		return c, validationErr("nama customer terlalu panjang")
	}
	if len(c.Email) > maxCustomerEmailLen {
		return c, validationErr("email customer terlalu panjang")
	}
	if c.Email != "" && !strings.Contains(c.Email, "@") {
		return c, validationErr("email customer tidak valid")
	}
	if len(c.Phone) > maxCustomerPhoneLen {
		return c, validationErr("telepon customer terlalu panjang")
	}
	if len([]rune(c.Address)) > maxCustomerAddrLen {
		return c, validationErr("alamat customer terlalu panjang")
	}
	if len([]rune(c.Notes)) > maxCustomerNotesLen {
		return c, validationErr("catatan customer terlalu panjang")
	}
	return c, nil
}

type validationErr string

func (v validationErr) Error() string { return string(v) }
func (v validationErr) Is(target error) bool {
	return target == ErrValidation
}

// List mengembalikan customer milik user.
func (s *CustomerService) List(userID, q string, limit, offset int) ([]model.Customer, int64, error) {
	if limit <= 0 || limit > 200 {
		limit = 50
	}
	if offset < 0 {
		offset = 0
	}
	return s.store.List(userID, q, limit, offset)
}

// Create menambah customer.
func (s *CustomerService) Create(userID string, in CustomerInput) (*model.Customer, error) {
	c, err := normalizeCustomer(in)
	if err != nil {
		return nil, err
	}
	c.UserID = userID
	if c.Email != "" {
		if existing, err := s.findByEmail(userID, c.Email); err == nil && existing != nil {
			return nil, ErrCustomerDuplicate
		} else if err != nil {
			return nil, err
		}
	}
	if err := s.store.Create(&c); err != nil {
		if store.IsUniqueErr(err) {
			return nil, ErrCustomerDuplicate
		}
		return nil, err
	}
	return s.store.Get(c.ID, userID)
}

// Update mengubah customer.
func (s *CustomerService) Update(userID string, id int64, in CustomerInput) (*model.Customer, error) {
	c, err := normalizeCustomer(in)
	if err != nil {
		return nil, err
	}
	c.ID = id
	c.UserID = userID
	if c.Email != "" {
		if existing, err := s.findByEmail(userID, c.Email); err == nil && existing != nil && existing.ID != id {
			return nil, ErrCustomerDuplicate
		} else if err != nil {
			return nil, err
		}
	}
	if err := s.store.Update(&c); err != nil {
		if errors.Is(err, store.ErrNotFound) {
			return nil, ErrCustomerNotFound
		}
		if store.IsUniqueErr(err) {
			return nil, ErrCustomerDuplicate
		}
		return nil, err
	}
	return s.store.Get(id, userID)
}

// ErrCustomerNotFound mengembalikan not-found khusus customer.
var ErrCustomerNotFound = errors.New("customer tidak ditemukan")

// Get mengambil customer milik user.
func (s *CustomerService) Get(userID string, id int64) (*model.Customer, error) {
	c, err := s.store.Get(id, userID)
	if errors.Is(err, store.ErrNotFound) {
		return nil, ErrCustomerNotFound
	}
	return c, err
}

// Delete menghapus customer hanya jika belum dipakai invoice (simple, tanpa soft delete).
func (s *CustomerService) Delete(userID string, id int64) error {
	c, err := s.store.Get(id, userID)
	if errors.Is(err, store.ErrNotFound) {
		return ErrCustomerNotFound
	}
	if err != nil {
		return err
	}
	n, err := s.store.InvoiceCount(userID, c.Name, c.Email)
	if err != nil {
		return err
	}
	if n > 0 {
		return ErrCustomerInUse
	}
	err = s.store.Delete(id, userID)
	if errors.Is(err, store.ErrNotFound) {
		return ErrCustomerNotFound
	}
	return err
}

func (s *CustomerService) findByEmail(userID, email string) (*model.Customer, error) {
	var c model.Customer
	row := s.db.QueryRow(`SELECT id, user_id, name, email, phone, address, notes, created_at, updated_at
		FROM customers WHERE user_id = ? AND lower(email) = lower(?) LIMIT 1`, userID, email)
	err := row.Scan(&c.ID, &c.UserID, &c.Name, &c.Email, &c.Phone, &c.Address, &c.Notes,
		&c.CreatedAt, &c.UpdatedAt)
	if errors.Is(err, sql.ErrNoRows) {
		return nil, nil
	}
	if err != nil {
		return nil, err
	}
	return &c, nil
}
