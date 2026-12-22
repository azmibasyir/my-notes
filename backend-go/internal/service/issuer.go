package service

import (
	"strings"

	"my-notes-invoice/internal/model"
	"my-notes-invoice/internal/store"
)

// IssuerService mengelola profil penerbit invoice per user.
type IssuerService struct {
	store *store.IssuerStore
}

func NewIssuerService(st *store.IssuerStore) *IssuerService {
	return &IssuerService{store: st}
}

// IssuerInput adalah payload simpan profil penerbit.
type IssuerInput struct {
	Name    string `json:"name"`
	NPWP    string `json:"npwp"`
	City    string `json:"city"`
	Address string `json:"address"`
}

const (
	maxIssuerNameLen    = 160
	maxIssuerNpwpLen    = 40
	maxIssuerCityLen    = 80
	maxIssuerAddressLen = 300
)

// Get mengembalikan profil penerbit user.
func (s *IssuerService) Get(userID string) (*model.IssuerProfile, error) {
	return s.store.Get(userID)
}

// Save menyimpan profil penerbit user.
func (s *IssuerService) Save(userID string, in IssuerInput) (*model.IssuerProfile, error) {
	p := &model.IssuerProfile{
		UserID:  userID,
		Name:    strings.TrimSpace(in.Name),
		NPWP:    strings.TrimSpace(in.NPWP),
		City:    strings.TrimSpace(in.City),
		Address: strings.TrimSpace(in.Address),
	}
	if len([]rune(p.Name)) > maxIssuerNameLen {
		return nil, validationErr("nama penerbit terlalu panjang")
	}
	if len(p.NPWP) > maxIssuerNpwpLen {
		return nil, validationErr("NPWP terlalu panjang")
	}
	if len([]rune(p.City)) > maxIssuerCityLen {
		return nil, validationErr("kota terlalu panjang")
	}
	if len([]rune(p.Address)) > maxIssuerAddressLen {
		return nil, validationErr("alamat terlalu panjang")
	}
	// NPWP hanya angka, titik, dan strip (format 15 digit dengan pemisah).
	for _, r := range p.NPWP {
		if (r < '0' || r > '9') && r != '.' && r != '-' {
			return nil, validationErr("NPWP hanya boleh berisi angka, titik, dan strip")
		}
	}
	if err := s.store.Save(p); err != nil {
		return nil, err
	}
	return s.store.Get(userID)
}
