package service

import (
	"testing"
	"time"

	"my-notes-invoice/internal/model"
)

func TestRoundDiv(t *testing.T) {
	cases := []struct{ num, den, want int64 }{
		{5, 2, 3}, {4, 2, 2}, {0, 3, 0}, {100, 10, 10}, {999, 1000, 1},
	}
	for _, c := range cases {
		if got := roundDiv(c.num, c.den); got != c.want {
			t.Errorf("roundDiv(%d,%d) = %d, want %d", c.num, c.den, got, c.want)
		}
	}
}

func TestComputeTotals(t *testing.T) {
	items := []InputItem{
		{Name: "Kopi Arabika 1kg", Quantity: 2, UnitPrice: 50000, Discount: 10000},
		{Name: "Jasa Kemas", Quantity: 1, UnitPrice: 10000, Discount: 0},
	}
	res, err := ComputeTotals(items, "PPN_11", "NONE")
	if err != nil {
		t.Fatal(err)
	}
	if res.Subtotal != 100000 {
		t.Errorf("subtotal = %d, want 100000", res.Subtotal)
	}
	if res.DiscountTotal != 10000 {
		t.Errorf("discount = %d, want 10000", res.DiscountTotal)
	}
	if res.TaxTotal != 11000 {
		t.Errorf("tax = %d, want 11000", res.TaxTotal)
	}
	if res.GrandTotal != 111000 {
		t.Errorf("grand = %d, want 111000", res.GrandTotal)
	}
	if res.TaxPercent != 1100 {
		t.Errorf("tax percent = %d, want 1100 (basis points)", res.TaxPercent)
	}
}

func TestComputeTotalsTaxCodes(t *testing.T) {
	items := []InputItem{{Name: "X", Quantity: 1, UnitPrice: 100000}}
	for _, c := range []struct {
		code string
		want int64
	}{
		{"NONE", 0},
		{"PPN_10", 10000},
		{"PPN_11", 11000},
		{"PPN_12", 12000},
		{"PPN_0_TAXED", 0},
	} {
		res, err := ComputeTotals(items, c.code, "")
		if err != nil {
			t.Fatalf("%s: %v", c.code, err)
		}
		if res.TaxTotal != c.want {
			t.Errorf("%s: tax = %d, want %d", c.code, res.TaxTotal, c.want)
		}
	}
}

func TestComputeTotalsValidation(t *testing.T) {
	bad := []struct {
		name  string
		items []InputItem
	}{
		{"empty", nil},
		{"zero qty", []InputItem{{Name: "A", Quantity: 0, UnitPrice: 1000}}},
		{"negative price", []InputItem{{Name: "A", Quantity: 1, UnitPrice: -1}}},
		{"discount too big", []InputItem{{Name: "A", Quantity: 1, UnitPrice: 1000, Discount: 2000}}},
		{"empty name", []InputItem{{Quantity: 1, UnitPrice: 1000}}},
	}
	for _, c := range bad {
		if _, err := ComputeTotals(c.items, "PPN_11", ""); err == nil {
			t.Errorf("%s: expected error", c.name)
		}
	}
	if _, err := ComputeTotals([]InputItem{{Name: "A", Quantity: 1, UnitPrice: 1000}}, "BOGUS", ""); err == nil {
		t.Error("unknown tax code: expected error")
	}
}

func TestWithDerivedStatusOverdue(t *testing.T) {
	inv := &model.Invoice{Status: model.StatusUnpaid, DueDate: "2026-10-31"}
	got := withDerivedStatus(inv, time.Date(2026, 12, 19, 0, 0, 0, 0, time.UTC))
	if got.Status != model.StatusOverdue {
		t.Errorf("status = %s, want Overdue", got.Status)
	}
	paid := &model.Invoice{Status: model.StatusPaid, DueDate: "2026-10-31"}
	if withDerivedStatus(paid, time.Date(2026, 12, 19, 0, 0, 0, 0, time.UTC)).Status != model.StatusPaid {
		t.Error("paid invoice should stay Paid")
	}
}
