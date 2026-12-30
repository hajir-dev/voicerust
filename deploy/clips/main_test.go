package main

import (
	"crypto/ed25519"
	"encoding/hex"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

func TestAccess(t *testing.T) {
	pub, key, _ := ed25519.GenerateKey(nil)
	id := hex.EncodeToString(pub)
	dir := t.TempDir()
	file := filepath.Join(dir, buildID(pub))
	a := api{pending: map[string]ticket{}, allowed: dir, pack: []byte("test bytes")}
	call := func(method, route, body string, code int) string {
		w := httptest.NewRecorder()
		a.ServeHTTP(w, httptest.NewRequest(method, prefix+route, strings.NewReader(body)))
		if w.Code != code || !strings.Contains(w.Header().Get("Cache-Control"), "no-store") {
			t.Fatalf("%s: got %d want %d", route, w.Code, code)
		}
		return w.Body.String()
	}
	call("GET", "pack", "", 404)
	call("POST", "challenge", id, 403)
	if err := os.WriteFile(file, nil, 0600); err != nil {
		t.Fatal(err)
	}
	signed := func(n string) string { return id + n + hex.EncodeToString(ed25519.Sign(key, []byte(context+n))) }
	nonce := call("POST", "challenge", id, 200)
	req := signed(nonce)
	call("POST", "pack", id+nonce+strings.Repeat("0", 128), 403)
	if call("POST", "pack", req, 200) != "test bytes" {
		t.Fatal("wrong data")
	}
	call("POST", "pack", req, 403)
	nonce = call("POST", "challenge", id, 200)
	a.pending[nonce] = ticket{id, time.Now().Add(-time.Second)}
	call("POST", "pack", signed(nonce), 403)
	nonce = call("POST", "challenge", id, 200)
	os.Remove(file)
	call("POST", "pack", signed(nonce), 403)
}
