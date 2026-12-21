package service

import "my-notes-invoice/internal/model"

// Katalog pajak Indonesia (lihat docs/features/invoice-design.md §1.1.1).
// Percent dalam basis poin (x100): 1100 = 11%.
var (
	PPNOptions = []model.TaxOption{
		{Code: "NONE", Label: "Tanpa Pajak", Percent: 0},
		{Code: "PPN_10", Label: "PPN 10%", Percent: 1000},
		{Code: "PPN_11", Label: "PPN 11%", Percent: 1100},
		{Code: "PPN_12", Label: "PPN 12%", Percent: 1200},
		{Code: "PPN_0_TAXED", Label: "PPN 0% (dibebaskan)", Percent: 0},
	}
	PPHOptions = []model.TaxOption{
		{Code: "NONE", Label: "Tanpa PPh", Percent: 0},
		{Code: "PPh23_2", Label: "PPh Pasal 23 — 2% (jasa/sewa harta)", Percent: 200},
		{Code: "PPh23_4", Label: "PPh Pasal 23 — 4% (tanpa NPWP)", Percent: 400},
		{Code: "PPh4_0_5", Label: "PPh Pasal 4(2) — 0,5% (UMKM)", Percent: 50},
		{Code: "PPh4_10", Label: "PPh Pasal 4(2) — 10% (sewa tanah/bangunan)", Percent: 1000},
		{Code: "PPh4_1_75", Label: "PPh Pasal 4(2) — 1,75% (konstruksi kecil)", Percent: 175},
		{Code: "PPh4_2_65", Label: "PPh Pasal 4(2) — 2,65% (konstruksi)", Percent: 265},
		{Code: "PPh4_4", Label: "PPh Pasal 4(2) — 4% (konstruksi tanpa kualifikasi)", Percent: 400},
	}
)

func ppnByCode(code string) (model.TaxOption, bool) {
	for _, o := range PPNOptions {
		if o.Code == code {
			return o, true
		}
	}
	return model.TaxOption{}, false
}

func pphByCode(code string) (model.TaxOption, bool) {
	if code == "" || code == "NONE" {
		return model.TaxOption{Code: "NONE", Percent: 0}, true
	}
	for _, o := range PPHOptions {
		if o.Code == code {
			return o, true
		}
	}
	return model.TaxOption{}, false
}

// roundDiv membagi num/den dengan pembulatan half-up (untuk nilai non-negatif).
// Contoh: roundDiv(5, 2) = 3; roundDiv(4, 2) = 2.
func roundDiv(num, den int64) int64 {
	if den == 0 {
		return 0
	}
	if num >= 0 {
		return (num + den/2) / den
	}
	return -((-num + den/2) / den)
}

// grandFromSubtotal menghitung PPN dari subtotal (basis poin) dan grand total.
func ppnAmount(subtotal int64, taxPercentBasisPoints int) int64 {
	return roundDiv(subtotal*int64(taxPercentBasisPoints), 10000)
}
