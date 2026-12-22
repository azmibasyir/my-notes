package main

import (
	"context"
	"log"
	"net/http"
	"os/signal"
	"syscall"
	"time"

	"my-notes-invoice/internal/config"
	httpx "my-notes-invoice/internal/http"
	"my-notes-invoice/internal/service"
	"my-notes-invoice/internal/store"
)

func main() {
	cfg := config.Load()
	if err := cfg.Validate(); err != nil {
		log.Fatalf("config tidak valid: %v", err)
	}

	db, err := store.Open(cfg.DBPath)
	if err != nil {
		log.Fatalf("gagal membuka database: %v", err)
	}
	defer db.Close()

	invStore := store.NewInvoiceStore(db)
	svc := service.NewInvoiceService(db, invStore)
	custStore := store.NewCustomerStore(db)
	custSvc := service.NewCustomerService(db, custStore)
	issuerSvc := service.NewIssuerService(store.NewIssuerStore(db))
	srv := httpx.NewServer(svc, custSvc, issuerSvc, cfg.InternalSecret)

	server := &http.Server{
		Addr:              cfg.Addr,
		Handler:           srv.Routes(),
		ReadHeaderTimeout: 10 * time.Second,
		ReadTimeout:       30 * time.Second,
		WriteTimeout:      30 * time.Second,
		IdleTimeout:       120 * time.Second,
	}

	log.Printf("invoice-api listening on http://%s (db=%s)", cfg.Addr, cfg.DBPath)

	ctx, stop := signal.NotifyContext(context.Background(), syscall.SIGINT, syscall.SIGTERM)
	defer stop()
	go func() {
		<-ctx.Done()
		shutdownCtx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
		defer cancel()
		_ = server.Shutdown(shutdownCtx)
	}()

	if err := server.ListenAndServe(); err != nil && err != http.ErrServerClosed {
		log.Fatalf("server error: %v", err)
	}
}
