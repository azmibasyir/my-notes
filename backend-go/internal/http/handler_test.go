package http_test

import (
	"bytes"
	"encoding/json"
	"fmt"
	"net/http"
	"net/http/httptest"
	"path/filepath"
	"strings"
	"testing"

	httpx "my-notes-invoice/internal/http"
	"my-notes-invoice/internal/service"
	"my-notes-invoice/internal/store"
)

const secret = "test-secret"

func newTestServer(t *testing.T) http.Handler {
	t.Helper()
	db, err := store.Open(filepath.Join(t.TempDir(), "test.db"))
	if err != nil {
		t.Fatalf("open db: %v", err)
	}
	t.Cleanup(func() { db.Close() })
	st := store.NewInvoiceStore(db)
	svc := service.NewInvoiceService(db, st)
	custSvc := service.NewCustomerService(db, store.NewCustomerStore(db))
	issuerSvc := service.NewIssuerService(store.NewIssuerStore(db))
	return httpx.NewServer(svc, custSvc, issuerSvc, secret).Routes()
}

func req(t *testing.T, h http.Handler, method, path, uid string, body any) *httptest.ResponseRecorder {
	t.Helper()
	var buf bytes.Buffer
	if body != nil {
		if err := json.NewEncoder(&buf).Encode(body); err != nil {
			t.Fatal(err)
		}
	}
	r := httptest.NewRequest(method, path, &buf)
	r.Header.Set("Content-Type", "application/json")
	if uid != "" {
		r.Header.Set("X-Internal-Auth", secret)
		r.Header.Set("X-User-Id", uid)
	}
	rec := httptest.NewRecorder()
	h.ServeHTTP(rec, r)
	return rec
}

func draftBody() map[string]any {
	return map[string]any{
		"customer_name": "Budi",
		"invoice_date":  "2026-12-19",
		"due_date":      "2027-01-18",
		"tax_code":      "PPN_11",
		"items": []map[string]any{
			{"name": "Kopi", "quantity": 2, "unit_price": 50000, "discount": 10000},
			{"name": "Kemas", "quantity": 1, "unit_price": 10000},
		},
	}
}

func TestAuthRequired(t *testing.T) {
	h := newTestServer(t)
	rec := req(t, h, "GET", "/api/invoices", "", nil)
	if rec.Code != 401 {
		t.Fatalf("status = %d, want 401", rec.Code)
	}
	rec = req(t, h, "GET", "/api/invoices", "", nil)
	// kirim tanpa header internal → 401
	r := httptest.NewRequest("GET", "/api/invoices", nil)
	r.Header.Set("X-User-Id", "1")
	w := httptest.NewRecorder()
	h.ServeHTTP(w, r)
	if w.Code != 401 {
		t.Fatalf("missing internal secret: status = %d, want 401", w.Code)
	}
}

func TestCreateAndGetDraft(t *testing.T) {
	h := newTestServer(t)
	rec := req(t, h, "POST", "/api/invoices", "1", draftBody())
	if rec.Code != 201 {
		t.Fatalf("create status = %d body=%s", rec.Code, rec.Body.String())
	}
	var out struct {
		Invoice struct {
			ID         int64   `json:"id"`
			Status     string  `json:"status"`
			Subtotal   int64   `json:"subtotal"`
			TaxTotal   int64   `json:"tax_total"`
			GrandTotal int64   `json:"grand_total"`
			Number     *string `json:"number"`
		} `json:"invoice"`
	}
	json.Unmarshal(rec.Body.Bytes(), &out)
	if out.Invoice.Status != "Draft" || out.Invoice.Number != nil {
		t.Fatalf("draft = %+v", out.Invoice)
	}
	if out.Invoice.Subtotal != 100000 || out.Invoice.TaxTotal != 11000 || out.Invoice.GrandTotal != 111000 {
		t.Fatalf("totals = %+v", out.Invoice)
	}

	rec = req(t, h, "GET", "/api/invoices/1", "1", nil)
	if rec.Code != 200 {
		t.Fatalf("get status = %d", rec.Code)
	}
}

func TestCrossAccountNotFound(t *testing.T) {
	h := newTestServer(t)
	rec := req(t, h, "POST", "/api/invoices", "1", draftBody())
	if rec.Code != 201 {
		t.Fatal("create failed")
	}
	rec = req(t, h, "GET", "/api/invoices/1", "2", nil)
	if rec.Code != 404 {
		t.Fatalf("cross-account status = %d, want 404", rec.Code)
	}
}

func TestUpdateAndDeleteOnlyDraft(t *testing.T) {
	h := newTestServer(t)
	req(t, h, "POST", "/api/invoices", "1", draftBody())

	body := draftBody()
	body["customer_name"] = "Budi Update"
	rec := req(t, h, "PUT", "/api/invoices/1", "1", body)
	if rec.Code != 200 {
		t.Fatalf("update status = %d body=%s", rec.Code, rec.Body.String())
	}

	rec = req(t, h, "DELETE", "/api/invoices/1", "1", nil)
	if rec.Code != 204 {
		t.Fatalf("delete status = %d", rec.Code)
	}
	rec = req(t, h, "GET", "/api/invoices/1", "1", nil)
	if rec.Code != 404 {
		t.Fatalf("get after delete = %d, want 404", rec.Code)
	}
}

func TestValidationErrors(t *testing.T) {
	h := newTestServer(t)
	cases := []map[string]any{
		{},
		{"customer_name": "A", "invoice_date": "2026-12-19", "due_date": "2026-12-18", "items": []map[string]any{{"name": "X", "quantity": 1, "unit_price": 1000}}},
		{"customer_name": "A", "invoice_date": "2026-12-19", "due_date": "2027-01-01", "items": []any{}},
		{"customer_name": "A", "invoice_date": "2026-12-19", "due_date": "2027-01-01", "tax_code": "BOGUS", "items": []map[string]any{{"name": "X", "quantity": 1, "unit_price": 1000}}},
	}
	for i, c := range cases {
		rec := req(t, h, "POST", "/api/invoices", "1", c)
		if rec.Code != 400 {
			t.Errorf("case %d: status = %d, want 400 (%s)", i, rec.Code, rec.Body.String())
		}
	}
}

func TestListFilterAndStats(t *testing.T) {
	h := newTestServer(t)
	req(t, h, "POST", "/api/invoices", "1", draftBody())
	body := draftBody()
	body["customer_name"] = "Sari"
	req(t, h, "POST", "/api/invoices", "1", body)

	rec := req(t, h, "GET", "/api/invoices?status=Draft", "1", nil)
	if rec.Code != 200 {
		t.Fatalf("list status = %d", rec.Code)
	}
	var list struct {
		Total int64 `json:"total"`
	}
	json.Unmarshal(rec.Body.Bytes(), &list)
	if list.Total != 2 {
		t.Fatalf("total = %d, want 2", list.Total)
	}

	rec = req(t, h, "GET", "/api/invoices?q=sari", "1", nil)
	json.Unmarshal(rec.Body.Bytes(), &list)
	if list.Total != 1 {
		t.Fatalf("search total = %d, want 1", list.Total)
	}

	rec = req(t, h, "GET", "/api/invoices/stats", "1", nil)
	if rec.Code != 200 {
		t.Fatalf("stats status = %d", rec.Code)
	}
}

func TestTaxesEndpoint(t *testing.T) {
	h := newTestServer(t)
	rec := req(t, h, "GET", "/api/invoices/taxes", "1", nil)
	if rec.Code != 200 {
		t.Fatalf("status = %d", rec.Code)
	}
	var out map[string]any
	json.Unmarshal(rec.Body.Bytes(), &out)
	if _, ok := out["ppn"]; !ok {
		t.Fatal("missing ppn")
	}
	if _, ok := out["pph"]; !ok {
		t.Fatal("missing pph")
	}
}

func TestListFilterDateDueCustomerAmount(t *testing.T) {
	h := newTestServer(t)
	// Invoice 1: Budi, invoice_date 2026-12-19, due 2027-01-18, grand ~111000
	b1 := draftBody()
	b1["customer_name"] = "Budi"
	req(t, h, "POST", "/api/invoices", "1", b1)
	// Invoice 2: Sari, tanggal & jatuh tempo berbeda, nilai kecil
	b2 := map[string]any{
		"customer_name": "Sari Labs",
		"invoice_date":  "2026-11-01",
		"due_date":      "2026-11-30",
		"tax_code":      "NONE",
		"items":         []map[string]any{{"name": "X", "quantity": 1, "unit_price": 10000}},
	}
	req(t, h, "POST", "/api/invoices", "1", b2)

	var list struct {
		Total int64 `json:"total"`
	}
	check := func(query string, want int64) {
		t.Helper()
		rec := req(t, h, "GET", "/api/invoices?"+query, "1", nil)
		if rec.Code != 200 {
			t.Fatalf("%s: status %d body %s", query, rec.Code, rec.Body.String())
		}
		list.Total = -1
		json.Unmarshal(rec.Body.Bytes(), &list)
		if list.Total != want {
			t.Fatalf("%s: total = %d, want %d", query, list.Total, want)
		}
	}
	check("customer=sari", 1)
	check("date_from=2026-12-01", 1) // hanya Budi (2026-12-19)
	check("date_to=2026-11-30", 1)   // hanya Sari
	check("due_from=2027-01-01", 1)  // hanya Budi (2027-01-18)
	check("due_to=2026-12-31", 1)    // hanya Sari (2026-11-30)
	check("min_amount=50000", 1)     // hanya Budi
	check("max_amount=50000", 1)     // hanya Sari
	check("min_amount=50000&max_amount=200000", 1)
	check("status=Draft&customer=budi", 1)
	check("min_amount=999999", 0)

	// tanggal format salah -> 400
	rec := req(t, h, "GET", "/api/invoices?date_from=19-12-2026", "1", nil)
	if rec.Code != 400 {
		t.Fatalf("bad date status = %d, want 400", rec.Code)
	}
}

func TestListSortOrder(t *testing.T) {
	h := newTestServer(t)
	// 3 invoice: customer beda + grand_total beda (dibuat berurutan).
	mk := func(name string, price int) {
		req(t, h, "POST", "/api/invoices", "1", map[string]any{
			"customer_name": name,
			"invoice_date":  "2026-12-19",
			"due_date":      "2027-01-18",
			"tax_code":      "NONE",
			"items":         []map[string]any{{"name": "X", "quantity": 1, "unit_price": price}},
		})
	}
	mk("Budi", 10000)
	mk("Andi", 30000)
	mk("Citra", 20000)

	var out struct {
		Items []struct {
			ID           int64  `json:"id"`
			CustomerName string `json:"customer_name"`
			GrandTotal   int64  `json:"grand_total"`
		} `json:"items"`
	}
	fetch := func(q string) []string {
		t.Helper()
		rec := req(t, h, "GET", "/api/invoices?"+q, "1", nil)
		if rec.Code != 200 {
			t.Fatalf("%s: status %d body %s", q, rec.Code, rec.Body.String())
		}
		json.Unmarshal(rec.Body.Bytes(), &out)
		names := make([]string, 0, len(out.Items))
		for _, it := range out.Items {
			names = append(names, it.CustomerName)
		}
		return names
	}

	got := fetch("sort=customer_name&order=asc")
	if len(got) != 3 || got[0] != "Andi" || got[1] != "Budi" || got[2] != "Citra" {
		t.Fatalf("sort asc = %v", got)
	}
	got = fetch("sort=grand_total&order=desc")
	if got[0] != "Andi" || got[2] != "Budi" {
		t.Fatalf("sort grand_total desc = %v", got)
	}
	// invalid sort → 400
	rec := req(t, h, "GET", "/api/invoices?sort=drop_table", "1", nil)
	if rec.Code != 400 {
		t.Fatalf("invalid sort status = %d, want 400", rec.Code)
	}
	rec = req(t, h, "GET", "/api/invoices?order=sideways", "1", nil)
	if rec.Code != 400 {
		t.Fatalf("invalid order status = %d, want 400", rec.Code)
	}
}

func TestCustomerCRUD(t *testing.T) {
	h := newTestServer(t)
	uid := "user-customer-test"

	// create
	rec := req(t, h, "POST", "/api/customers", uid, map[string]any{
		"name": "PT Maju", "email": "Budi@Example.com", "phone": "0812", "address": "Bintaro",
	})
	if rec.Code != 201 {
		t.Fatalf("create status = %d: %s", rec.Code, rec.Body.String())
	}
	var created struct {
		Customer struct {
			ID    int64  `json:"id"`
			Email string `json:"email"`
		} `json:"customer"`
	}
	if err := json.Unmarshal(rec.Body.Bytes(), &created); err != nil {
		t.Fatal(err)
	}
	if created.Customer.ID == 0 || created.Customer.Email != "budi@example.com" {
		t.Fatalf("unexpected customer: %+v", created.Customer)
	}

	// duplicate email (case-insensitive) is rejected
	rec = req(t, h, "POST", "/api/customers", uid, map[string]any{
		"name": "Lain", "email": "budi@example.com",
	})
	if rec.Code != 409 {
		t.Fatalf("duplicate status = %d, want 409", rec.Code)
	}

	// list/search by name
	rec = req(t, h, "GET", "/api/customers?q=maju", uid, nil)
	if rec.Code != 200 {
		t.Fatalf("list status = %d", rec.Code)
	}
	var list struct {
		Items []struct {
			ID int64 `json:"id"`
		} `json:"items"`
		Total int64 `json:"total"`
	}
	_ = json.Unmarshal(rec.Body.Bytes(), &list)
	if list.Total != 1 || len(list.Items) != 1 {
		t.Fatalf("list = %+v", list)
	}

	// other user cannot see it
	rec = req(t, h, "GET", "/api/customers", "someone-else", nil)
	var other struct {
		Total int64 `json:"total"`
	}
	_ = json.Unmarshal(rec.Body.Bytes(), &other)
	if other.Total != 0 {
		t.Fatalf("isolation broken: %+v", other)
	}

	// update
	rec = req(t, h, "PUT", "/api/customers/1", uid, map[string]any{
		"name": "PT Maju Jaya", "email": "budi@example.com", "phone": "0813",
	})
	if rec.Code != 200 {
		t.Fatalf("update status = %d: %s", rec.Code, rec.Body.String())
	}

	// delete
	rec = req(t, h, "DELETE", "/api/customers/1", uid, nil)
	if rec.Code != 204 {
		t.Fatalf("delete status = %d", rec.Code)
	}
}

func TestCustomerInUseCannotBeDeleted(t *testing.T) {
	h := newTestServer(t)
	uid := "user-customer-inuse"

	rec := req(t, h, "POST", "/api/customers", uid, map[string]any{
		"name": "Budi", "email": "budi@example.com",
	})
	if rec.Code != 201 {
		t.Fatalf("create status = %d", rec.Code)
	}
	var created struct {
		Customer struct {
			ID int64 `json:"id"`
		} `json:"customer"`
	}
	_ = json.Unmarshal(rec.Body.Bytes(), &created)

	// invoice with the same customer email
	body := draftBody()
	body["customer_name"] = "Budi"
	body["customer_email"] = "budi@example.com"
	rec = req(t, h, "POST", "/api/invoices", uid, body)
	if rec.Code != 201 {
		t.Fatalf("create invoice status = %d: %s", rec.Code, rec.Body.String())
	}

	rec = req(t, h, "DELETE", "/api/customers/1", uid, nil)
	if rec.Code != 409 {
		t.Fatalf("delete in-use status = %d, want 409", rec.Code)
	}
	_ = created
}

func TestInvoiceSignature(t *testing.T) {
	h := newTestServer(t)
	uid := "user-signature-test"
	rec := req(t, h, "POST", "/api/invoices", uid, draftBody())
	if rec.Code != 201 {
		t.Fatalf("create invoice = %d: %s", rec.Code, rec.Body.String())
	}
	var created struct {
		Invoice struct {
			ID int64 `json:"id"`
		} `json:"invoice"`
	}
	_ = json.Unmarshal(rec.Body.Bytes(), &created)
	id := created.Invoice.ID

	// empty → validation error
	rec = req(t, h, "PUT", pathSig(id), uid, map[string]any{"signature": ""})
	if rec.Code != 200 {
		t.Fatalf("clear signature = %d", rec.Code)
	}

	// non-data-url rejected
	rec = req(t, h, "PUT", pathSig(id), uid, map[string]any{"signature": "hello"})
	if rec.Code != 400 {
		t.Fatalf("bad signature = %d, want 400", rec.Code)
	}

	// valid data URL saved and returned
	svg := "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=="
	rec = req(t, h, "PUT", pathSig(id), uid, map[string]any{"signature": svg})
	if rec.Code != 200 {
		t.Fatalf("save signature = %d: %s", rec.Code, rec.Body.String())
	}
	rec = req(t, h, "GET", fmt.Sprintf("/api/invoices/%d", id), uid, nil)
	if !strings.Contains(rec.Body.String(), "signature") {
		t.Fatalf("get invoice missing signature: %s", rec.Body.String())
	}
	// other user cannot set signature
	rec = req(t, h, "PUT", pathSig(id), "other-user", map[string]any{"signature": svg})
	if rec.Code != 404 {
		t.Fatalf("other user signature = %d, want 404", rec.Code)
	}
}

func pathSig(id int64) string { return fmt.Sprintf("/api/invoices/%d/signature", id) }

func TestIssuerProfileAndSignBlock(t *testing.T) {
	h := newTestServer(t)
	uid := "user-issuer-test"

	// empty profile by default
	rec := req(t, h, "GET", "/api/issuer-profile", uid, nil)
	if rec.Code != 200 {
		t.Fatalf("get issuer = %d", rec.Code)
	}
	if !strings.Contains(rec.Body.String(), `"npwp":""`) {
		t.Fatalf("expected empty npwp: %s", rec.Body.String())
	}

	// bad npwp characters rejected
	rec = req(t, h, "PUT", "/api/issuer-profile", uid, map[string]any{"name": "PT X", "npwp": "abc"})
	if rec.Code != 400 {
		t.Fatalf("bad npwp = %d, want 400", rec.Code)
	}

	// save profile
	rec = req(t, h, "PUT", "/api/issuer-profile", uid, map[string]any{
		"name": "PT Maju Jaya", "npwp": "01.234.567.8-901.000", "city": "Jakarta",
	})
	if rec.Code != 200 {
		t.Fatalf("save issuer = %d: %s", rec.Code, rec.Body.String())
	}
	rec = req(t, h, "GET", "/api/issuer-profile", uid, nil)
	if !strings.Contains(rec.Body.String(), "01.234.567.8-901.000") {
		t.Fatalf("issuer not persisted: %s", rec.Body.String())
	}

	// invoice sign block with caption + show_npwp
	rec = req(t, h, "POST", "/api/invoices", uid, draftBody())
	var created struct {
		Invoice struct {
			ID int64 `json:"id"`
		} `json:"invoice"`
	}
	_ = json.Unmarshal(rec.Body.Bytes(), &created)
	id := created.Invoice.ID
	rec = req(t, h, "PUT", pathSig(id), uid, map[string]any{
		"signature":         "data:image/png;base64,iVBORw0KGgo=",
		"signature_caption": "Jakarta, 20 Agustus 2027",
		"show_npwp":         true,
	})
	if rec.Code != 200 {
		t.Fatalf("sign block = %d: %s", rec.Code, rec.Body.String())
	}
	rec = req(t, h, "GET", fmt.Sprintf("/api/invoices/%d", id), uid, nil)
	body := rec.Body.String()
	if !strings.Contains(body, "Jakarta, 20 Agustus 2027") || !strings.Contains(body, `"show_npwp":true`) {
		t.Fatalf("sign block not persisted: %s", body)
	}
}
