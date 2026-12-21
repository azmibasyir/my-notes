package service

import (
	"database/sql"
	"errors"
	"strings"
	"time"

	"my-notes-invoice/internal/model"
	"my-notes-invoice/internal/store"
)

// Sentinel error bisnis invoice.
var (
	ErrValidation     = errors.New("validasi gagal")
	ErrNotFound       = errors.New("invoice tidak ditemukan")
	ErrNotDraft       = errors.New("invoice bukan draft")
	ErrInvalidStatus  = errors.New("status invoice tidak diizinkan")
	ErrPercentInvalid = errors.New("kode pajak tidak dikenal")
)

// MaxItem / MaxAmount menjaga input.
const (
	maxItems        = 100
	maxNameLen      = 200
	maxQty          = 1_000_000
	maxPrice        = 1_000_000_000
	maxGrandTotal   = 100_000_000_000
	defaultTaxCode  = "PPN_11"
	defaultCurrency = "IDR"
)

// InvoiceService menyimpan logika bisnis invoice.
type InvoiceService struct {
	db    *sql.DB
	store *store.InvoiceStore
}

func NewInvoiceService(db *sql.DB, st *store.InvoiceStore) *InvoiceService {
	return &InvoiceService{db: db, store: st}
}

// InputItem adalah item dari request.
type InputItem struct {
	Name        string `json:"name"`
	Description string `json:"description"`
	Quantity    int64  `json:"quantity"`
	UnitPrice   int64  `json:"unit_price"`
	Discount    int64  `json:"discount"`
}

// InvoiceInput adalah input create/update draft.
type InvoiceInput struct {
	CustomerName  string      `json:"customer_name"`
	CustomerEmail string      `json:"customer_email"`
	CustomerPhone string      `json:"customer_phone"`
	CustomerAddr  string      `json:"customer_address"`
	InvoiceDate   string      `json:"invoice_date"`
	DueDate       string      `json:"due_date"`
	TaxCode       string      `json:"tax_code"`
	PPHCode       string      `json:"pph_code"`
	Notes         string      `json:"notes"`
	Items         []InputItem `json:"items"`
}

// TotalsResult adalah hasil perhitungan total invoice.
type TotalsResult struct {
	Items         []model.InvoiceItem
	Subtotal      int64
	DiscountTotal int64
	TaxTotal      int64
	GrandTotal    int64
	TaxCode       string
	TaxPercent    int
	PPHCode       string
	PPHPercent    int
}

// ComputeTotals menghitung totals server-side (pure, tanpa DB).
// Aturan: subtotal = SUM(qty*price - discount); PPN = round(subtotal * ppn); grand = subtotal + PPN.
// PPh tidak menambah grand total (dipotong pembeli) — hanya disimpan sebagai info.
func ComputeTotals(items []InputItem, taxCode, pphCode string) (TotalsResult, error) {
	if taxCode == "" {
		taxCode = defaultTaxCode
	}
	ppn, ok := ppnByCode(taxCode)
	if !ok {
		return TotalsResult{}, ErrPercentInvalid
	}
	pph, ok := pphByCode(pphCode)
	if !ok {
		return TotalsResult{}, ErrPercentInvalid
	}
	if len(items) == 0 || len(items) > maxItems {
		return TotalsResult{}, ErrValidation
	}

	res := TotalsResult{TaxCode: ppn.Code, TaxPercent: ppn.Percent, PPHCode: pph.Code, PPHPercent: pph.Percent}
	res.Items = make([]model.InvoiceItem, 0, len(items))
	for _, in := range items {
		name := strings.TrimSpace(in.Name)
		if name == "" || len(name) > maxNameLen {
			return TotalsResult{}, ErrValidation
		}
		if in.Quantity <= 0 || in.Quantity > maxQty {
			return TotalsResult{}, ErrValidation
		}
		if in.UnitPrice < 0 || in.UnitPrice > maxPrice {
			return TotalsResult{}, ErrValidation
		}
		if in.Discount < 0 || in.Discount > in.Quantity*in.UnitPrice {
			return TotalsResult{}, ErrValidation
		}
		base := in.Quantity*in.UnitPrice - in.Discount
		res.Subtotal += base
		res.DiscountTotal += in.Discount
		res.Items = append(res.Items, model.InvoiceItem{
			Name:        name,
			Description: strings.TrimSpace(in.Description),
			Quantity:    in.Quantity,
			UnitPrice:   in.UnitPrice,
			Discount:    in.Discount,
			LineTotal:   base,
		})
	}
	res.TaxTotal = ppnAmount(res.Subtotal, ppn.Percent)
	res.GrandTotal = res.Subtotal + res.TaxTotal
	if res.GrandTotal > maxGrandTotal {
		return TotalsResult{}, ErrValidation
	}
	return res, nil
}

// buildInvoice memvalidasi header + totals → model.Invoice.
func buildInvoice(userID string, in InvoiceInput) (*model.Invoice, []model.InvoiceItem, error) {
	name := strings.TrimSpace(in.CustomerName)
	if name == "" || len(name) > maxNameLen {
		return nil, nil, ErrValidation
	}
	dueDate, err := validateDates(in.InvoiceDate, in.DueDate)
	if err != nil {
		return nil, nil, err
	}
	totals, err := ComputeTotals(in.Items, in.TaxCode, in.PPHCode)
	if err != nil {
		return nil, nil, err
	}
	inv := &model.Invoice{
		UserID:        userID,
		Status:        model.StatusDraft,
		CustomerName:  name,
		CustomerEmail: strings.TrimSpace(in.CustomerEmail),
		CustomerPhone: strings.TrimSpace(in.CustomerPhone),
		CustomerAddr:  strings.TrimSpace(in.CustomerAddr),
		InvoiceDate:   in.InvoiceDate,
		DueDate:       dueDate,
		Subtotal:      totals.Subtotal,
		DiscountTotal: totals.DiscountTotal,
		TaxTotal:      totals.TaxTotal,
		GrandTotal:    totals.GrandTotal,
		TaxCode:       totals.TaxCode,
		TaxPercent:    totals.TaxPercent,
		PPHCode:       totals.PPHCode,
		PPHPercent:    totals.PPHPercent,
		Currency:      defaultCurrency,
		Notes:         strings.TrimSpace(in.Notes),
	}
	return inv, totals.Items, nil
}

func validateDates(invoiceDate, dueDate string) (string, error) {
	invoiceDate = strings.TrimSpace(invoiceDate)
	dueDate = strings.TrimSpace(dueDate)
	if _, err := time.Parse("2006-01-02", invoiceDate); err != nil {
		return "", ErrValidation
	}
	if _, err := time.Parse("2006-01-02", dueDate); err != nil {
		return "", ErrValidation
	}
	if dueDate < invoiceDate {
		return "", ErrValidation
	}
	return dueDate, nil
}

// Create membuat invoice Draft.
func (s *InvoiceService) Create(userID string, in InvoiceInput) (*model.Invoice, error) {
	inv, items, err := buildInvoice(userID, in)
	if err != nil {
		return nil, err
	}
	if err := s.store.Create(inv, items); err != nil {
		return nil, err
	}
	return s.store.Get(inv.ID, userID)
}

// Get detail invoice milik user.
func (s *InvoiceService) Get(userID string, id int64) (*model.Invoice, error) {
	inv, err := s.store.Get(id, userID)
	if err != nil {
		if errors.Is(err, store.ErrNotFound) {
			return nil, ErrNotFound
		}
		return nil, err
	}
	return withDerivedStatus(inv, Now()), nil
}

// withDerivedStatus menandai Overdue saat read (status Unpaid/PartiallyPaid dan due date lewat).
// Status asli disimpan di DB; Overdue hanya tampilan/derived.
func withDerivedStatus(inv *model.Invoice, now time.Time) *model.Invoice {
	if inv.Status == model.StatusUnpaid || inv.Status == model.StatusPartiallyPaid {
		today := now.Format("2006-01-02")
		if inv.DueDate < today {
			inv.Status = model.StatusOverdue
		}
	}
	return inv
}

// RefreshOverdue menulis status Overdue untuk list/sort dan stats (dipanggil berkala).
func (s *InvoiceService) RefreshOverdue() error {
	return s.store.RefreshOverdue(Now().Format("2006-01-02"))
}

// Update mengubah draft milik user.
func (s *InvoiceService) Update(userID string, id int64, in InvoiceInput) (*model.Invoice, error) {
	inv, items, err := buildInvoice(userID, in)
	if err != nil {
		return nil, err
	}
	inv.ID = id
	if err := s.store.UpdateDraft(inv, items); err != nil {
		switch {
		case errors.Is(err, store.ErrNotFound):
			return nil, ErrNotFound
		case errors.Is(err, store.ErrNotDraft):
			return nil, ErrNotDraft
		default:
			return nil, err
		}
	}
	return s.store.Get(id, userID)
}

// Delete menghapus draft milik user.
func (s *InvoiceService) Delete(userID string, id int64) error {
	err := s.store.DeleteDraft(id, userID)
	switch {
	case errors.Is(err, store.ErrNotFound):
		return ErrNotFound
	case errors.Is(err, store.ErrNotDraft):
		return ErrNotDraft
	}
	return err
}

// ListParams adalah input filter list invoice (dari query string).
type ListParams struct {
	Status    string
	Query     string
	Customer  string
	DateFrom  string
	DateTo    string
	DueFrom   string
	DueTo     string
	MinAmount int64
	MaxAmount int64
	Sort      string // number|customer_name|invoice_date|due_date|grand_total|status|paid_total
	Order     string // asc|desc
	Limit     int
	Offset    int
}

// validateDate memastikan format YYYY-MM-DD (atau kosong).
func validateDate(v string) error {
	if v == "" {
		return nil
	}
	if _, err := time.Parse("2006-01-02", v); err != nil {
		return ErrValidation
	}
	return nil
}

// List mengambil list invoice dengan filter.
func (s *InvoiceService) List(userID string, p ListParams) ([]model.Invoice, int64, error) {
	if p.Limit <= 0 || p.Limit > 200 {
		p.Limit = 50
	}
	if p.Offset < 0 {
		p.Offset = 0
	}
	p.Status = strings.TrimSpace(p.Status)
	if p.Status != "" {
		switch p.Status {
		case model.StatusDraft, model.StatusUnpaid, model.StatusPartiallyPaid, model.StatusPaid, model.StatusOverdue, model.StatusCancelled:
		default:
			return nil, 0, ErrValidation
		}
	}
	for _, d := range []string{p.DateFrom, p.DateTo, p.DueFrom, p.DueTo} {
		if err := validateDate(d); err != nil {
			return nil, 0, err
		}
	}
	if p.MinAmount < 0 || p.MaxAmount < 0 {
		return nil, 0, ErrValidation
	}
	if p.MinAmount > 0 && p.MaxAmount > 0 && p.MinAmount > p.MaxAmount {
		return nil, 0, ErrValidation
	}
	p.Sort = strings.TrimSpace(p.Sort)
	p.Order = strings.ToLower(strings.TrimSpace(p.Order))
	if p.Sort != "" {
		switch p.Sort {
		case "id", "number", "customer_name", "invoice_date", "due_date", "grand_total", "status", "paid_total":
		default:
			return nil, 0, ErrValidation
		}
	}
	if p.Order != "" && p.Order != "asc" && p.Order != "desc" {
		return nil, 0, ErrValidation
	}

	f := store.ListFilter{
		Status:    p.Status,
		Query:     strings.TrimSpace(p.Query),
		Customer:  strings.TrimSpace(p.Customer),
		DateFrom:  p.DateFrom,
		DateTo:    p.DateTo,
		DueFrom:   p.DueFrom,
		DueTo:     p.DueTo,
		MinAmount: p.MinAmount,
		MaxAmount: p.MaxAmount,
		Sort:      p.Sort,
		Order:     p.Order,
		Limit:     p.Limit,
		Offset:    p.Offset,
	}
	if p.Status == model.StatusOverdue {
		// Overdue derived: Unpaid/PartiallyPaid yang lewat jatuh tempo.
		items, total, err := s.store.ListDueBefore(userID, Now().Format("2006-01-02"), f, p.Limit, p.Offset)
		if err != nil {
			return nil, 0, err
		}
		for i := range items {
			items[i].Status = model.StatusOverdue
		}
		return items, total, nil
	}
	items, total, err := s.store.List(userID, f)
	if err != nil {
		return nil, 0, err
	}
	now := Now()
	for i := range items {
		withDerivedStatus(&items[i], now)
	}
	return items, total, nil
}

// Stats counts per status (Overdue dihitung dari tanggal, bukan status tersimpan).
func (s *InvoiceService) Stats(userID string) (map[string]int64, error) {
	out, err := s.store.Stats(userID)
	if err != nil {
		return nil, err
	}
	overdue, err := s.store.CountOverdue(userID, Now().Format("2006-01-02"))
	if err != nil {
		return nil, err
	}
	out[model.StatusOverdue] = overdue
	for _, st := range []string{model.StatusDraft, model.StatusUnpaid, model.StatusPartiallyPaid, model.StatusPaid, model.StatusCancelled} {
		if _, ok := out[st]; !ok {
			out[st] = 0
		}
	}
	return out, nil
}

// Taxes mengembalikan katalog dropdown.
func (s *InvoiceService) Taxes() map[string]any {
	return map[string]any{"ppn": PPNOptions, "pph": PPHOptions}
}
