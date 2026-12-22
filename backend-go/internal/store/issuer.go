package store

import (
	"database/sql"
	"errors"

	"my-notes-invoice/internal/model"
)

// IssuerStore menyimpan profil penerbit invoice per user.
type IssuerStore struct{ db *sql.DB }

func NewIssuerStore(db *sql.DB) *IssuerStore { return &IssuerStore{db: db} }

// Get mengembalikan profil penerbit user, atau profil kosong jika belum ada.
func (s *IssuerStore) Get(userID string) (*model.IssuerProfile, error) {
	var p model.IssuerProfile
	p.UserID = userID
	err := s.db.QueryRow(`SELECT user_id, name, npwp, city, address, updated_at
		FROM issuer_profiles WHERE user_id = ?`, userID).
		Scan(&p.UserID, &p.Name, &p.NPWP, &p.City, &p.Address, &p.UpdatedAt)
	if errors.Is(err, sql.ErrNoRows) {
		return &p, nil
	}
	if err != nil {
		return nil, err
	}
	return &p, nil
}

// Save membuat atau memperbarui profil penerbit.
func (s *IssuerStore) Save(p *model.IssuerProfile) error {
	_, err := s.db.Exec(`INSERT INTO issuer_profiles (user_id, name, npwp, city, address)
		VALUES (?,?,?,?,?)
		ON CONFLICT(user_id) DO UPDATE SET name=excluded.name, npwp=excluded.npwp,
			city=excluded.city, address=excluded.address, updated_at=CURRENT_TIMESTAMP`,
		p.UserID, p.Name, p.NPWP, p.City, p.Address)
	return err
}
