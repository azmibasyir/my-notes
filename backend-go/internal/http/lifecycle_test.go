package http_test

import (
	"bytes"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"strconv"
	"strings"
	"testing"
)

func itoa(n int64) string { return strconv.FormatInt(n, 10) }

type invResp struct {
	Invoice struct {
		ID         int64   `json:"id"`
		Number     *string `json:"number"`
		Status     string  `json:"status"`
		GrandTotal int64   `json:"grand_total"`
		PaidTotal  int64   `json:"paid_total"`
		AmountDue  int64   `json:"amount_due"`
		CancelRsn  string  `json:"cancel_reason"`
	} `json:"invoice"`
	Payment struct {
		ID     int64  `json:"id"`
		Amount int64  `json:"amount"`
		Method string `json:"method"`
	} `json:"payment"`
	Replayed bool `json:"replayed"`
}

func reqKey(t *testing.T, h http.Handler, method, path, uid, key string, body any) *httptest.ResponseRecorder {
	t.Helper()
	var buf bytes.Buffer
	if body != nil {
		if err := json.NewEncoder(&buf).Encode(body); err != nil {
			t.Fatal(err)
		}
	}
	r := httptest.NewRequest(method, path, &buf)
	r.Header.Set("Content-Type", "application/json")
	r.Header.Set("X-Internal-Auth", secret)
	r.Header.Set("X-User-Id", uid)
	if key != "" {
		r.Header.Set("Idempotency-Key", key)
	}
	rec := httptest.NewRecorder()
	h.ServeHTTP(rec, r)
	return rec
}

func createDraft(t *testing.T, h http.Handler, uid string) int64 {
	t.Helper()
	rec := req(t, h, "POST", "/api/invoices", uid, draftBody())
	if rec.Code != 201 {
		t.Fatalf("create: %d %s", rec.Code, rec.Body.String())
	}
	var out invResp
	json.Unmarshal(rec.Body.Bytes(), &out)
	return out.Invoice.ID
}

func TestFinalizeAssignsNumberAndIsIdempotent(t *testing.T) {
	h := newTestServer(t)
	id := createDraft(t, h, "1")
	path := "/api/invoices/1/finalize"
	_ = id

	rec := reqKey(t, h, "POST", path, "1", "fin-1", nil)
	if rec.Code != 200 {
		t.Fatalf("finalize: %d %s", rec.Code, rec.Body.String())
	}
	var out invResp
	json.Unmarshal(rec.Body.Bytes(), &out)
	if out.Invoice.Status != "Unpaid" || out.Invoice.Number == nil || *out.Invoice.Number != "INV-2026-000001" {
		t.Fatalf("after finalize: %+v", out.Invoice)
	}
	if out.Replayed {
		t.Fatal("first finalize must not be replayed")
	}

	// Replay with the same key → identical response, no new number.
	rec = reqKey(t, h, "POST", path, "1", "fin-1", nil)
	if rec.Code != 200 {
		t.Fatalf("replay: %d", rec.Code)
	}
	var replay invResp
	json.Unmarshal(rec.Body.Bytes(), &replay)
	if !replay.Replayed || replay.Invoice.Number == nil || *replay.Invoice.Number != "INV-2026-000001" {
		t.Fatalf("replay = %+v", replay)
	}

	// Finalize again without key → invalid transition.
	rec = req(t, h, "POST", path, "1", nil)
	if rec.Code != 409 {
		t.Fatalf("second finalize = %d, want 409", rec.Code)
	}

	// Edit/delete after finalize rejected.
	rec = req(t, h, "PUT", "/api/invoices/1", "1", draftBody())
	if rec.Code != 409 {
		t.Fatalf("update finalized = %d, want 409", rec.Code)
	}
	rec = req(t, h, "DELETE", "/api/invoices/1", "1", nil)
	if rec.Code != 409 {
		t.Fatalf("delete finalized = %d, want 409", rec.Code)
	}

	// Second invoice gets sequence 2.
	createDraft(t, h, "1")
	rec = req(t, h, "POST", "/api/invoices/2/finalize", "1", nil)
	json.Unmarshal(rec.Body.Bytes(), &out)
	if out.Invoice.Number == nil || *out.Invoice.Number != "INV-2026-000002" {
		t.Fatalf("second number = %v", out.Invoice.Number)
	}
}

func TestFinalizeCrossAccount(t *testing.T) {
	h := newTestServer(t)
	createDraft(t, h, "1")
	rec := req(t, h, "POST", "/api/invoices/1/finalize", "2", nil)
	if rec.Code != 404 {
		t.Fatalf("cross-account finalize = %d, want 404", rec.Code)
	}
}

func TestPaymentsTransitionToPaid(t *testing.T) {
	h := newTestServer(t)
	createDraft(t, h, "1")
	req(t, h, "POST", "/api/invoices/1/finalize", "1", nil)

	// Partial payment 50000 of 111000.
	rec := reqKey(t, h, "POST", "/api/invoices/1/payments", "1", "pay-1",
		map[string]any{"amount": 50000, "paid_at": "2026-12-20", "method": "transfer", "note": "dp"})
	if rec.Code != 201 {
		t.Fatalf("pay 1: %d %s", rec.Code, rec.Body.String())
	}
	var out invResp
	json.Unmarshal(rec.Body.Bytes(), &out)
	if out.Invoice.Status != "PartiallyPaid" || out.Invoice.PaidTotal != 50000 || out.Invoice.AmountDue != 61000 {
		t.Fatalf("after partial: %+v", out.Invoice)
	}
	if out.Payment.Method != "TRANSFER" {
		t.Fatalf("method = %q", out.Payment.Method)
	}

	// Replay same key → same payment, no double count.
	rec = reqKey(t, h, "POST", "/api/invoices/1/payments", "1", "pay-1",
		map[string]any{"amount": 50000, "paid_at": "2026-12-20"})
	json.Unmarshal(rec.Body.Bytes(), &out)
	if !out.Replayed || out.Invoice.PaidTotal != 50000 {
		t.Fatalf("replay payment: paid=%d replayed=%v", out.Invoice.PaidTotal, out.Replayed)
	}

	// Same key, different kind → conflict.
	rec = reqKey(t, h, "POST", "/api/invoices/1/finalize", "1", "pay-1", nil)
	if rec.Code != 409 {
		t.Fatalf("key conflict = %d, want 409", rec.Code)
	}

	// Overpayment rejected.
	rec = req(t, h, "POST", "/api/invoices/1/payments", "1", map[string]any{"amount": 70000})
	if rec.Code != 422 {
		t.Fatalf("overpay = %d, want 422", rec.Code)
	}
	// Invalid amounts.
	for _, amt := range []int64{0, -5} {
		rec = req(t, h, "POST", "/api/invoices/1/payments", "1", map[string]any{"amount": amt})
		if rec.Code != 400 {
			t.Fatalf("amount %d = %d, want 400", amt, rec.Code)
		}
	}

	// Remaining payment → Paid.
	rec = req(t, h, "POST", "/api/invoices/1/payments", "1", map[string]any{"amount": 61000})
	json.Unmarshal(rec.Body.Bytes(), &out)
	if rec.Code != 201 || out.Invoice.Status != "Paid" || out.Invoice.AmountDue != 0 {
		t.Fatalf("final pay: %d %+v", rec.Code, out.Invoice)
	}

	// No payments on a Paid invoice.
	rec = req(t, h, "POST", "/api/invoices/1/payments", "1", map[string]any{"amount": 1})
	if rec.Code != 409 {
		t.Fatalf("pay paid invoice = %d, want 409", rec.Code)
	}

	rec = req(t, h, "GET", "/api/invoices/1/payments", "1", nil)
	var list struct {
		Total int `json:"total"`
		Items []struct {
			Amount int64 `json:"amount"`
		} `json:"items"`
	}
	json.Unmarshal(rec.Body.Bytes(), &list)
	if rec.Code != 200 || list.Total != 2 {
		t.Fatalf("list payments: %d %+v", rec.Code, list)
	}
}

func TestPaymentsDraftAndCrossAccount(t *testing.T) {
	h := newTestServer(t)
	createDraft(t, h, "1")
	rec := req(t, h, "POST", "/api/invoices/1/payments", "1", map[string]any{"amount": 1000})
	if rec.Code != 409 {
		t.Fatalf("pay draft = %d, want 409", rec.Code)
	}
	req(t, h, "POST", "/api/invoices/1/finalize", "1", nil)
	rec = req(t, h, "POST", "/api/invoices/1/payments", "2", map[string]any{"amount": 1000})
	if rec.Code != 404 {
		t.Fatalf("cross-account pay = %d, want 404", rec.Code)
	}
	rec = req(t, h, "GET", "/api/invoices/1/payments", "2", nil)
	if rec.Code != 404 {
		t.Fatalf("cross-account list payments = %d, want 404", rec.Code)
	}
}

func TestCancelAndRevertToDraft(t *testing.T) {
	h := newTestServer(t)

	// Cancel draft.
	createDraft(t, h, "1")
	rec := req(t, h, "POST", "/api/invoices/1/cancel", "1", map[string]any{"reason": "salah input"})
	var out invResp
	json.Unmarshal(rec.Body.Bytes(), &out)
	if rec.Code != 200 || out.Invoice.Status != "Cancelled" || out.Invoice.CancelRsn != "salah input" {
		t.Fatalf("cancel draft: %d %+v", rec.Code, out.Invoice)
	}
	// Cannot finalize or re-cancel a cancelled invoice.
	if rec := req(t, h, "POST", "/api/invoices/1/finalize", "1", nil); rec.Code != 409 {
		t.Fatalf("finalize cancelled = %d", rec.Code)
	}
	if rec := req(t, h, "POST", "/api/invoices/1/cancel", "1", nil); rec.Code != 409 {
		t.Fatalf("re-cancel = %d", rec.Code)
	}

	// Cancel Unpaid.
	createDraft(t, h, "1")
	req(t, h, "POST", "/api/invoices/2/finalize", "1", nil)
	if rec := req(t, h, "POST", "/api/invoices/2/cancel", "1", nil); rec.Code != 200 {
		t.Fatalf("cancel unpaid = %d", rec.Code)
	}

	// PartiallyPaid cannot be cancelled.
	createDraft(t, h, "1")
	req(t, h, "POST", "/api/invoices/3/finalize", "1", nil)
	req(t, h, "POST", "/api/invoices/3/payments", "1", map[string]any{"amount": 1000})
	if rec := req(t, h, "POST", "/api/invoices/3/cancel", "1", nil); rec.Code != 409 {
		t.Fatalf("cancel partially paid = %d, want 409", rec.Code)
	}

	// Revert-to-draft allowed on Unpaid without payments, clears number.
	createDraft(t, h, "1")
	req(t, h, "POST", "/api/invoices/4/finalize", "1", nil)
	rec = req(t, h, "POST", "/api/invoices/4/revert-to-draft", "1", nil)
	json.Unmarshal(rec.Body.Bytes(), &out)
	if rec.Code != 200 || out.Invoice.Status != "Draft" || out.Invoice.Number != nil {
		t.Fatalf("revert: %d %+v", rec.Code, out.Invoice)
	}
	// Revert rejected when payments exist.
	if rec := req(t, h, "POST", "/api/invoices/3/revert-to-draft", "1", nil); rec.Code != 409 {
		t.Fatalf("revert partially paid = %d, want 409", rec.Code)
	}
}

func TestListOverdueFilterAndStats(t *testing.T) {
	h := newTestServer(t)
	// Past due invoice (due 2026-11-30 < today 2026-12-20).
	past := draftBody()
	past["invoice_date"] = "2026-11-01"
	past["due_date"] = "2026-11-30"
	req(t, h, "POST", "/api/invoices", "1", past)
	req(t, h, "POST", "/api/invoices/1/finalize", "1", nil)

	// Second invoice is not due yet (due 2027-01-18).
	id2 := createDraft(t, h, "1")
	req(t, h, "POST", "/api/invoices/"+itoa(id2)+"/finalize", "1", nil)

	rec := req(t, h, "GET", "/api/invoices?status=Overdue", "1", nil)
	var list struct {
		Total int64 `json:"total"`
		Items []struct {
			ID     int64  `json:"id"`
			Status string `json:"status"`
		} `json:"items"`
	}
	json.Unmarshal(rec.Body.Bytes(), &list)
	if rec.Code != 200 || list.Total != 1 || list.Items[0].ID != 1 || list.Items[0].Status != "Overdue" {
		t.Fatalf("overdue list: %d %+v", rec.Code, list)
	}

	for _, st := range []string{"", "Unpaid", "Overdue", "Draft", "PartiallyPaid", "Paid", "Cancelled"} {
		rx := req(t, h, "GET", "/api/invoices?status="+st+"&limit=200", "1", nil)
		var x struct {
			Total int64 `json:"total"`
			Items []struct {
				ID     int64  `json:"id"`
				Status string `json:"status"`
			} `json:"items"`
		}
		json.Unmarshal(rx.Body.Bytes(), &x)
		t.Logf("status=%q total=%d items=%+v", st, x.Total, x.Items)
	}
	rec = req(t, h, "GET", "/api/invoices/stats", "1", nil)
	var stats map[string]int64
	json.Unmarshal(rec.Body.Bytes(), &stats)
	// Status Unpaid yang tersimpan mencakup invoice overdue (derived), jadi Unpaid=2.
	if stats["Unpaid"] != 2 || stats["Overdue"] != 1 {
		t.Fatalf("stats = %+v", stats)
	}

	// Paying an overdue invoice still works and moves it to PartiallyPaid
	// (overdue is derived, so the read still shows Overdue).
	rec = req(t, h, "POST", "/api/invoices/1/payments", "1", map[string]any{"amount": 1000})
	var out invResp
	json.Unmarshal(rec.Body.Bytes(), &out)
	if rec.Code != 201 || out.Invoice.Status != "Overdue" || out.Invoice.PaidTotal != 1000 {
		t.Fatalf("pay overdue: %d %+v", rec.Code, out.Invoice)
	}
}

func TestInvalidFilterStatus(t *testing.T) {
	h := newTestServer(t)
	rec := req(t, h, "GET", "/api/invoices?status=Bogus", "1", nil)
	if rec.Code != 400 {
		t.Fatalf("bogus status = %d, want 400", rec.Code)
	}
}

func TestPagination(t *testing.T) {
	h := newTestServer(t)
	for i := 0; i < 3; i++ {
		body := draftBody()
		body["customer_name"] = []string{"A", "B", "C"}[i]
		req(t, h, "POST", "/api/invoices", "1", body)
	}
	rec := req(t, h, "GET", "/api/invoices?limit=2&offset=0", "1", nil)
	var page struct {
		Total int64 `json:"total"`
		Items []any `json:"items"`
	}
	json.Unmarshal(rec.Body.Bytes(), &page)
	if page.Total != 3 || len(page.Items) != 2 {
		t.Fatalf("page 1 = %+v", page)
	}
	rec = req(t, h, "GET", "/api/invoices?limit=2&offset=2", "1", nil)
	json.Unmarshal(rec.Body.Bytes(), &page)
	if len(page.Items) != 1 {
		t.Fatalf("page 2 items = %d", len(page.Items))
	}
}

func TestErrorShape(t *testing.T) {
	h := newTestServer(t)
	rec := req(t, h, "POST", "/api/invoices", "1", map[string]any{})
	var out struct {
		Error struct {
			Code    string `json:"code"`
			Message string `json:"message"`
		} `json:"error"`
	}
	json.Unmarshal(rec.Body.Bytes(), &out)
	if rec.Code != 400 || out.Error.Code != "VALIDATION_ERROR" || out.Error.Message == "" {
		t.Fatalf("error shape = %d %s", rec.Code, rec.Body.String())
	}
}

// --- Phase 4 hardening ---

func TestPayloadTooLarge(t *testing.T) {
	h := newTestServer(t)
	// Valid JSON with a 2 MiB notes field: far above the 1 MiB limit.
	big := []byte(`{"customer_name":"X","notes":"` + strings.Repeat("a", 2<<20) + `"}`)
	r := httptest.NewRequest("POST", "/api/invoices", bytes.NewReader(big))
	r.Header.Set("Content-Type", "application/json")
	r.Header.Set("X-Internal-Auth", secret)
	r.Header.Set("X-User-Id", "1")
	rec := httptest.NewRecorder()
	h.ServeHTTP(rec, r)
	if rec.Code != http.StatusRequestEntityTooLarge {
		t.Fatalf("status = %d, want 413", rec.Code)
	}
	var out struct {
		Error struct {
			Code string `json:"code"`
		} `json:"error"`
	}
	json.Unmarshal(rec.Body.Bytes(), &out)
	if out.Error.Code != "PAYLOAD_TOO_LARGE" {
		t.Fatalf("code = %q", out.Error.Code)
	}
}

func TestDeleteOnlyDraftGuard(t *testing.T) {
	h := newTestServer(t)
	createDraft(t, h, "1")
	req(t, h, "POST", "/api/invoices/1/finalize", "1", nil)
	rec := req(t, h, "DELETE", "/api/invoices/1", "1", nil)
	if rec.Code != 409 {
		t.Fatalf("delete finalized = %d, want 409", rec.Code)
	}
	var out struct {
		Error struct {
			Code    string `json:"code"`
			Message string `json:"message"`
		} `json:"error"`
	}
	json.Unmarshal(rec.Body.Bytes(), &out)
	if out.Error.Code != "INVOICE_NOT_DRAFT" || out.Error.Message == "" {
		t.Fatalf("error = %+v", out.Error)
	}
}

func TestGuardErrorMessagesAreSpecific(t *testing.T) {
	h := newTestServer(t)
	createDraft(t, h, "1")
	req(t, h, "POST", "/api/invoices/1/finalize", "1", nil)
	req(t, h, "POST", "/api/invoices/1/payments", "1", map[string]any{"amount": 1000})

	// Cancel with payments → INVALID_TRANSITION mentioning payment.
	rec := req(t, h, "POST", "/api/invoices/1/cancel", "1", nil)
	var out struct {
		Error struct {
			Code    string `json:"code"`
			Message string `json:"message"`
		} `json:"error"`
	}
	json.Unmarshal(rec.Body.Bytes(), &out)
	if rec.Code != 409 || out.Error.Code != "INVALID_TRANSITION" || !strings.Contains(out.Error.Message, "pembayaran") {
		t.Fatalf("cancel with payments: %d %+v", rec.Code, out.Error)
	}
	// Revert with payments → 409 mentioning payment.
	rec = req(t, h, "POST", "/api/invoices/1/revert-to-draft", "1", nil)
	json.Unmarshal(rec.Body.Bytes(), &out)
	if rec.Code != 409 || !strings.Contains(out.Error.Message, "pembayaran") {
		t.Fatalf("revert with payments: %d %+v", rec.Code, out.Error)
	}
	// Overpay → 422 with message.
	rec = req(t, h, "POST", "/api/invoices/1/payments", "1", map[string]any{"amount": 500000})
	json.Unmarshal(rec.Body.Bytes(), &out)
	if rec.Code != 422 || out.Error.Code != "PAYMENT_EXCEEDS_TOTAL" || out.Error.Message == "" {
		t.Fatalf("overpay: %d %+v", rec.Code, out.Error)
	}
}

func TestInvoiceNumberingIsPerUser(t *testing.T) {
	h := newTestServer(t)

	// user A finalizes two invoices → 000001, 000002
	createDraft(t, h, "user-a")
	rec := reqKey(t, h, "POST", "/api/invoices/1/finalize", "user-a", "a-1", nil)
	if rec.Code != 200 {
		t.Fatalf("finalize a1 = %d: %s", rec.Code, rec.Body.String())
	}
	var out invResp
	json.Unmarshal(rec.Body.Bytes(), &out)
	if out.Invoice.Number == nil || !strings.HasSuffix(*out.Invoice.Number, "-000001") {
		t.Fatalf("a1 number = %v", out.Invoice.Number)
	}

	// user B gets its own 000001 (not 000002)
	createDraft(t, h, "user-b")
	rec = reqKey(t, h, "POST", "/api/invoices/2/finalize", "user-b", "b-1", nil)
	if rec.Code != 200 {
		t.Fatalf("finalize b1 = %d: %s", rec.Code, rec.Body.String())
	}
	json.Unmarshal(rec.Body.Bytes(), &out)
	if out.Invoice.Number == nil || !strings.HasSuffix(*out.Invoice.Number, "-000001") {
		t.Fatalf("b1 number = %v (want 000001)", out.Invoice.Number)
	}

	// user A's next invoice → 000002
	createDraft(t, h, "user-a")
	rec = reqKey(t, h, "POST", "/api/invoices/3/finalize", "user-a", "a-2", nil)
	json.Unmarshal(rec.Body.Bytes(), &out)
	if out.Invoice.Number == nil || !strings.HasSuffix(*out.Invoice.Number, "-000002") {
		t.Fatalf("a2 number = %v (want 000002)", out.Invoice.Number)
	}
}
