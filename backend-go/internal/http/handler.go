package http

import (
	"context"
	"crypto/subtle"
	"encoding/json"
	"errors"
	"net/http"
	"strconv"
	"strings"

	"github.com/go-chi/chi/v5"

	"my-notes-invoice/internal/service"
)

// Server merakit handler HTTP invoice.
type Server struct {
	svc    *service.InvoiceService
	cust   *service.CustomerService
	issuer *service.IssuerService
	secret string
}

func NewServer(svc *service.InvoiceService, cust *service.CustomerService, issuer *service.IssuerService, secret string) *Server {
	return &Server{svc: svc, cust: cust, issuer: issuer, secret: secret}
}

// maxBodyBytes membatasi payload JSON (invoice + 100 item masih jauh di bawah batas ini).
const maxBodyBytes = 1 << 20 // 1 MiB

// limitBody menolak body yang terlalu besar dengan 413 sebelum di-decode.
func limitBody(next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Body != nil {
			r.Body = http.MaxBytesReader(w, r.Body, maxBodyBytes)
		}
		next.ServeHTTP(w, r)
	})
}

func (s *Server) Routes() chi.Router {
	r := chi.NewRouter()
	r.Get("/healthz", func(w http.ResponseWriter, _ *http.Request) {
		writeJSON(w, http.StatusOK, map[string]string{"status": "ok"})
	})

	r.Route("/api/invoices", func(r chi.Router) {
		r.Use(s.internalAuth)
		r.Use(limitBody)
		r.Get("/", s.list)
		r.Post("/", s.create)
		r.Get("/stats", s.stats)
		r.Get("/taxes", s.taxes)
		r.Get("/{id}", s.get)
		r.Put("/{id}", s.update)
		r.Delete("/{id}", s.delete)
		r.Post("/{id}/finalize", s.finalize)
		r.Post("/{id}/revert-to-draft", s.revertToDraft)
		r.Post("/{id}/cancel", s.cancel)
		r.Get("/{id}/payments", s.listPayments)
		r.Post("/{id}/payments", s.addPayment)
		r.Put("/{id}/signature", s.setSignature)
	})
	r.Route("/api/issuer-profile", func(r chi.Router) {
		r.Use(s.internalAuth)
		r.Use(limitBody)
		r.Get("/", s.getIssuerProfile)
		r.Put("/", s.saveIssuerProfile)
	})
	r.Route("/api/customers", func(r chi.Router) {
		r.Use(s.internalAuth)
		r.Use(limitBody)
		r.Get("/", s.listCustomers)
		r.Post("/", s.createCustomer)
		r.Get("/{id}", s.getCustomer)
		r.Put("/{id}", s.updateCustomer)
		r.Delete("/{id}", s.deleteCustomer)
	})
	return r
}

// internalAuth: wajib X-Internal-Auth cocok + X-User-Id valid. Hanya SvelteKit proxy yang boleh.
func (s *Server) internalAuth(next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		got := r.Header.Get("X-Internal-Auth")
		if subtle.ConstantTimeCompare([]byte(got), []byte(s.secret)) != 1 {
			writeError(w, http.StatusUnauthorized, "UNAUTHORIZED", "unauthenticated")
			return
		}
		// Opaque owner id from the SvelteKit proxy (the Rust API uses UUIDs).
		uid := strings.TrimSpace(r.Header.Get("X-User-Id"))
		if uid == "" || len(uid) > 64 {
			writeError(w, http.StatusUnauthorized, "UNAUTHORIZED", "X-User-Id tidak valid")
			return
		}
		ctx := context.WithValue(r.Context(), userIDKey{}, uid)
		next.ServeHTTP(w, r.WithContext(ctx))
	})
}

type userIDKey struct{}

func userID(r *http.Request) string {
	v, _ := r.Context().Value(userIDKey{}).(string)
	return v
}

// --- handlers ---

type listResponse struct {
	Items []any `json:"items"`
	Total int64 `json:"total"`
}

func (s *Server) list(w http.ResponseWriter, r *http.Request) {
	q := r.URL.Query()
	limit, offset := atoiDefault(q.Get("limit"), 50), atoiDefault(q.Get("offset"), 0)
	params := service.ListParams{
		Status:    q.Get("status"),
		Query:     q.Get("q"),
		Customer:  q.Get("customer"),
		DateFrom:  q.Get("date_from"),
		DateTo:    q.Get("date_to"),
		DueFrom:   q.Get("due_from"),
		DueTo:     q.Get("due_to"),
		MinAmount: atoi64(q.Get("min_amount")),
		MaxAmount: atoi64(q.Get("max_amount")),
		Sort:      q.Get("sort"),
		Order:     q.Get("order"),
		Limit:     limit,
		Offset:    offset,
	}
	items, total, err := s.svc.List(userID(r), params)
	if err != nil {
		writeServiceErr(w, err)
		return
	}
	writeJSON(w, http.StatusOK, listResponse{Items: toAny(items), Total: total})
}

func (s *Server) create(w http.ResponseWriter, r *http.Request) {
	var in service.InvoiceInput
	if !decodeBody(w, r, &in) {
		return
	}
	inv, err := s.svc.Create(userID(r), in)
	if err != nil {
		writeServiceErr(w, err)
		return
	}
	writeJSON(w, http.StatusCreated, map[string]any{"invoice": inv})
}

func (s *Server) get(w http.ResponseWriter, r *http.Request) {
	id, ok := pathID(w, r)
	if !ok {
		return
	}
	inv, err := s.svc.Get(userID(r), id)
	if err != nil {
		writeServiceErr(w, err)
		return
	}
	writeJSON(w, http.StatusOK, map[string]any{"invoice": inv})
}

func (s *Server) update(w http.ResponseWriter, r *http.Request) {
	id, ok := pathID(w, r)
	if !ok {
		return
	}
	var in service.InvoiceInput
	if !decodeBody(w, r, &in) {
		return
	}
	inv, err := s.svc.Update(userID(r), id, in)
	if err != nil {
		writeServiceErr(w, err)
		return
	}
	writeJSON(w, http.StatusOK, map[string]any{"invoice": inv})
}

func (s *Server) delete(w http.ResponseWriter, r *http.Request) {
	id, ok := pathID(w, r)
	if !ok {
		return
	}
	if err := s.svc.Delete(userID(r), id); err != nil {
		writeServiceErr(w, err)
		return
	}
	w.WriteHeader(http.StatusNoContent)
}

func (s *Server) finalize(w http.ResponseWriter, r *http.Request) {
	id, ok := pathID(w, r)
	if !ok {
		return
	}
	_, replayed, err := s.svc.Finalize(userID(r), id, r.Header.Get("Idempotency-Key"))
	if err != nil {
		writeServiceErr(w, err)
		return
	}
	inv, err := s.svc.Get(userID(r), id)
	if err != nil {
		writeServiceErr(w, err)
		return
	}
	writeJSON(w, http.StatusOK, map[string]any{"invoice": inv, "replayed": replayed})
}

func (s *Server) revertToDraft(w http.ResponseWriter, r *http.Request) {
	id, ok := pathID(w, r)
	if !ok {
		return
	}
	inv, err := s.svc.RevertToDraft(userID(r), id)
	if err != nil {
		writeServiceErr(w, err)
		return
	}
	writeJSON(w, http.StatusOK, map[string]any{"invoice": inv})
}

func (s *Server) cancel(w http.ResponseWriter, r *http.Request) {
	id, ok := pathID(w, r)
	if !ok {
		return
	}
	var in service.CancelInput
	if r.Body != nil {
		// Alasan opsional: body kosong/absen tidak dianggap error.
		_ = json.NewDecoder(r.Body).Decode(&in)
	}
	inv, err := s.svc.Cancel(userID(r), id, in.Reason)
	if err != nil {
		writeServiceErr(w, err)
		return
	}
	writeJSON(w, http.StatusOK, map[string]any{"invoice": inv})
}

func (s *Server) setSignature(w http.ResponseWriter, r *http.Request) {
	id, ok := pathID(w, r)
	if !ok {
		return
	}
	var in service.SignBlockInput
	if !decodeBody(w, r, &in) {
		return
	}
	inv, err := s.svc.SetSignBlock(userID(r), id, in)
	if err != nil {
		writeServiceErr(w, err)
		return
	}
	writeJSON(w, http.StatusOK, map[string]any{"invoice": inv})
}

func (s *Server) getIssuerProfile(w http.ResponseWriter, r *http.Request) {
	p, err := s.issuer.Get(userID(r))
	if err != nil {
		writeError(w, http.StatusInternalServerError, "INTERNAL", "terjadi kesalahan pada server")
		return
	}
	writeJSON(w, http.StatusOK, map[string]any{"profile": p})
}

func (s *Server) saveIssuerProfile(w http.ResponseWriter, r *http.Request) {
	var in service.IssuerInput
	if !decodeBody(w, r, &in) {
		return
	}
	p, err := s.issuer.Save(userID(r), in)
	if err != nil {
		writeServiceErr(w, err)
		return
	}
	writeJSON(w, http.StatusOK, map[string]any{"profile": p})
}

func (s *Server) listPayments(w http.ResponseWriter, r *http.Request) {
	id, ok := pathID(w, r)
	if !ok {
		return
	}
	ps, err := s.svc.Payments(userID(r), id)
	if err != nil {
		writeServiceErr(w, err)
		return
	}
	writeJSON(w, http.StatusOK, map[string]any{"items": toAny(ps), "total": len(ps)})
}

func (s *Server) addPayment(w http.ResponseWriter, r *http.Request) {
	id, ok := pathID(w, r)
	if !ok {
		return
	}
	var in service.PaymentInput
	if !decodeBody(w, r, &in) {
		return
	}
	out, replayed, err := s.svc.AddPayment(userID(r), id, in, r.Header.Get("Idempotency-Key"))
	if err != nil {
		writeServiceErr(w, err)
		return
	}
	inv, err := s.svc.Get(userID(r), id)
	if err != nil {
		writeServiceErr(w, err)
		return
	}
	out["invoice"] = inv
	out["replayed"] = replayed
	writeJSON(w, http.StatusCreated, out)
}

func (s *Server) stats(w http.ResponseWriter, r *http.Request) {
	stats, err := s.svc.Stats(userID(r))
	if err != nil {
		writeServiceErr(w, err)
		return
	}
	writeJSON(w, http.StatusOK, stats)
}

func (s *Server) taxes(w http.ResponseWriter, _ *http.Request) {
	writeJSON(w, http.StatusOK, s.svc.Taxes())
}

// decodeBody membaca JSON body dan memetakan body terlalu besar ke 413.
func decodeBody(w http.ResponseWriter, r *http.Request, dst any) bool {
	if err := json.NewDecoder(r.Body).Decode(dst); err != nil {
		var tooBig *http.MaxBytesError
		if errors.As(err, &tooBig) {
			writeError(w, http.StatusRequestEntityTooLarge, "PAYLOAD_TOO_LARGE", "payload terlalu besar")
			return false
		}
		writeError(w, http.StatusBadRequest, "VALIDATION_ERROR", "payload tidak valid")
		return false
	}
	return true
}

// --- helpers ---

func pathID(w http.ResponseWriter, r *http.Request) (int64, bool) {
	id, err := strconv.ParseInt(chi.URLParam(r, "id"), 10, 64)
	if err != nil || id <= 0 {
		writeError(w, http.StatusNotFound, "NOT_FOUND", "invoice tidak ditemukan")
		return 0, false
	}
	return id, true
}

func atoiDefault(s string, def int) int {
	if s == "" {
		return def
	}
	n, err := strconv.Atoi(s)
	if err != nil {
		return def
	}
	return n
}

func atoi64(s string) int64 {
	n, err := strconv.ParseInt(strings.TrimSpace(s), 10, 64)
	if err != nil || n < 0 {
		return 0
	}
	return n
}

func toAny[T any](in []T) []any {
	out := make([]any, len(in))
	for i := range in {
		out[i] = in[i]
	}
	return out
}

func writeJSON(w http.ResponseWriter, status int, v any) {
	w.Header().Set("Content-Type", "application/json")
	w.WriteHeader(status)
	_ = json.NewEncoder(w).Encode(v)
}

// transitionMessage memisahkan alasan transisi ditolak supaya klien bisa menampilkan pesan tepat.
func transitionMessage(err error) string {
	msg := err.Error()
	switch {
	case strings.Contains(msg, "pembayaran"):
		return "invoice sudah punya pembayaran; batalkan/ubah tidak diizinkan"
	case strings.Contains(msg, "draft"):
		return "invoice harus berstatus Draft"
	case strings.Contains(msg, "lunas") || strings.Contains(msg, "paid"):
		return "invoice sudah lunas"
	default:
		return "transisi status invoice tidak diizinkan"
	}
}

func writeError(w http.ResponseWriter, status int, code, msg string) {
	writeJSON(w, status, map[string]any{"error": map[string]string{"code": code, "message": msg}})
}

func writeServiceErr(w http.ResponseWriter, err error) {
	switch {
	case errors.Is(err, service.ErrValidation):
		writeError(w, http.StatusBadRequest, "VALIDATION_ERROR", err.Error())
	case errors.Is(err, service.ErrPercentInvalid):
		writeError(w, http.StatusBadRequest, "VALIDATION_ERROR", "kode pajak tidak dikenal")
	case errors.Is(err, service.ErrNotFound):
		writeError(w, http.StatusNotFound, "NOT_FOUND", "invoice tidak ditemukan")
	case errors.Is(err, service.ErrNotDraft):
		writeError(w, http.StatusConflict, "INVOICE_NOT_DRAFT", "hanya invoice Draft yang bisa diubah atau dihapus")
	case errors.Is(err, service.ErrInvalidTransition):
		writeError(w, http.StatusConflict, "INVALID_TRANSITION", transitionMessage(err))
	case errors.Is(err, service.ErrPaymentExceeds):
		writeError(w, http.StatusUnprocessableEntity, "PAYMENT_EXCEEDS_TOTAL", "pembayaran melebihi sisa tagihan")
	case errors.Is(err, service.ErrIdempotencyConflict):
		writeError(w, http.StatusConflict, "IDEMPOTENCY_KEY_CONFLICT", "Idempotency-Key sudah dipakai untuk operasi lain")
	default:
		writeError(w, http.StatusInternalServerError, "INTERNAL", "terjadi kesalahan pada server")
	}
}

// --- customers ---

func (s *Server) listCustomers(w http.ResponseWriter, r *http.Request) {
	q := r.URL.Query()
	limit := atoiDefault(q.Get("limit"), 50)
	offset := atoiDefault(q.Get("offset"), 0)
	items, total, err := s.cust.List(userID(r), q.Get("q"), limit, offset)
	if err != nil {
		writeCustomerErr(w, err)
		return
	}
	writeJSON(w, http.StatusOK, map[string]any{"items": toAny(items), "total": total})
}

func (s *Server) createCustomer(w http.ResponseWriter, r *http.Request) {
	var in service.CustomerInput
	if !decodeBody(w, r, &in) {
		return
	}
	c, err := s.cust.Create(userID(r), in)
	if err != nil {
		writeCustomerErr(w, err)
		return
	}
	writeJSON(w, http.StatusCreated, map[string]any{"customer": c})
}

func (s *Server) getCustomer(w http.ResponseWriter, r *http.Request) {
	id, ok := pathID(w, r)
	if !ok {
		return
	}
	c, err := s.cust.Get(userID(r), id)
	if err != nil {
		writeCustomerErr(w, err)
		return
	}
	writeJSON(w, http.StatusOK, map[string]any{"customer": c})
}

func (s *Server) updateCustomer(w http.ResponseWriter, r *http.Request) {
	id, ok := pathID(w, r)
	if !ok {
		return
	}
	var in service.CustomerInput
	if !decodeBody(w, r, &in) {
		return
	}
	c, err := s.cust.Update(userID(r), id, in)
	if err != nil {
		writeCustomerErr(w, err)
		return
	}
	writeJSON(w, http.StatusOK, map[string]any{"customer": c})
}

func (s *Server) deleteCustomer(w http.ResponseWriter, r *http.Request) {
	id, ok := pathID(w, r)
	if !ok {
		return
	}
	if err := s.cust.Delete(userID(r), id); err != nil {
		writeCustomerErr(w, err)
		return
	}
	w.WriteHeader(http.StatusNoContent)
}

func writeCustomerErr(w http.ResponseWriter, err error) {
	switch {
	case errors.Is(err, service.ErrValidation):
		writeError(w, http.StatusBadRequest, "VALIDATION_ERROR", err.Error())
	case errors.Is(err, service.ErrCustomerNotFound):
		writeError(w, http.StatusNotFound, "NOT_FOUND", "customer tidak ditemukan")
	case errors.Is(err, service.ErrCustomerDuplicate):
		writeError(w, http.StatusConflict, "CUSTOMER_DUPLICATE", err.Error())
	case errors.Is(err, service.ErrCustomerInUse):
		writeError(w, http.StatusConflict, "CUSTOMER_IN_USE", err.Error())
	default:
		writeError(w, http.StatusInternalServerError, "INTERNAL", "terjadi kesalahan pada server")
	}
}
