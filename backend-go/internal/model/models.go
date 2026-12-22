package model

import "time"

// Status invoice.
const (
	StatusDraft         = "Draft"
	StatusUnpaid        = "Unpaid"
	StatusPartiallyPaid = "PartiallyPaid"
	StatusPaid          = "Paid"
	StatusOverdue       = "Overdue"
	StatusCancelled     = "Cancelled"
)

// Invoice adalah dokumen tagihan penjualan.
// Semua uang INTEGER rupiah. Percent disimpan basis poin (x100): 1100 = 11%.
type Invoice struct {
	ID            int64   `json:"id"`
	UserID        string  `json:"-"`
	Number        *string `json:"number"`
	Status        string  `json:"status"`
	CustomerName  string  `json:"customer_name"`
	CustomerEmail string  `json:"customer_email"`
	CustomerPhone string  `json:"customer_phone"`
	CustomerAddr  string  `json:"customer_address"`
	InvoiceDate   string  `json:"invoice_date"`
	DueDate       string  `json:"due_date"`
	Subtotal      int64   `json:"subtotal"`
	DiscountTotal int64   `json:"discount_total"`
	TaxTotal      int64   `json:"tax_total"`
	GrandTotal    int64   `json:"grand_total"`
	PaidTotal     int64   `json:"paid_total"`
	TaxCode       string  `json:"tax_code"`
	TaxPercent    int     `json:"tax_percent"`
	PPHCode       string  `json:"pph_code,omitempty"`
	PPHPercent    int     `json:"pph_percent,omitempty"`
	Currency      string  `json:"currency"`
	Notes         string  `json:"notes"`
	CancelReason  string  `json:"cancel_reason,omitempty"`
	// Signature adalah tanda tangan penerbit (data URL gambar, kosong = belum ada).
	Signature string `json:"signature,omitempty"`
	// SignatureCaption adalah baris "Kota, tanggal" di atas tanda tangan.
	SignatureCaption string `json:"signature_caption,omitempty"`
	// ShowNPWP menampilkan NPWP penerbit (dari profil penerbit) di cetakan.
	ShowNPWP  bool      `json:"show_npwp"`
	CreatedAt time.Time `json:"created_at"`
	UpdatedAt time.Time `json:"updated_at"`

	Items     []InvoiceItem `json:"items,omitempty"`
	Payments  []Payment     `json:"payments,omitempty"`
	AmountDue int64         `json:"amount_due"`
	// AmountReceived = grand_total - PPh withholding (money the seller actually gets).
	AmountReceived int64 `json:"amount_received"`
}

// InvoiceItem adalah baris item pada invoice.
type InvoiceItem struct {
	ID          int64  `json:"id,omitempty"`
	InvoiceID   int64  `json:"-"`
	Position    int    `json:"position"`
	Name        string `json:"name"`
	Description string `json:"description"`
	Quantity    int64  `json:"quantity"`
	UnitPrice   int64  `json:"unit_price"`
	Discount    int64  `json:"discount"`
	LineTotal   int64  `json:"line_total"`
	TaxAmount   int64  `json:"tax_amount"`
}

// Payment adalah pembayaran yang tercatat untuk invoice.
type Payment struct {
	ID        int64     `json:"id"`
	InvoiceID int64     `json:"-"`
	Amount    int64     `json:"amount"`
	PaidAt    string    `json:"paid_at"`
	Method    string    `json:"method"`
	Note      string    `json:"note"`
	CreatedAt time.Time `json:"created_at"`
}

// IssuerProfile adalah data penerbit invoice milik satu akun (per user).
type IssuerProfile struct {
	UserID    string    `json:"-"`
	Name      string    `json:"name"`
	NPWP      string    `json:"npwp"`
	City      string    `json:"city"`
	Address   string    `json:"address"`
	UpdatedAt time.Time `json:"updated_at"`
}

// Customer adalah data pelanggan yang bisa dipakai ulang di invoice.
type Customer struct {
	ID        int64     `json:"id"`
	UserID    string    `json:"-"`
	Name      string    `json:"name"`
	Email     string    `json:"email"`
	Phone     string    `json:"phone"`
	Address   string    `json:"address"`
	Notes     string    `json:"notes"`
	CreatedAt time.Time `json:"created_at"`
	UpdatedAt time.Time `json:"updated_at"`
}

// TaxOption adalah satu pilihan pajak untuk dropdown.
type TaxOption struct {
	Code    string `json:"code"`
	Label   string `json:"label"`
	Percent int    `json:"percent"` // basis poin
}
