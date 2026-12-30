package main

import (
	"crypto/ed25519"
	"crypto/rand"
	"crypto/sha256"
	"encoding/hex"
	"io"
	"log"
	"net/http"
	"os"
	"path/filepath"
	"sync"
	"time"
)

const prefix = "/voicerust/v1/"
const context = "VoiceRust cdn.finty.space /voicerust/v1/pack "

type ticket struct {
	key   string
	until time.Time
}
type api struct {
	mu      sync.Mutex
	pending map[string]ticket
	allowed string
	pack    []byte
}

func buildID(key []byte) string {
	sum := sha256.Sum256(key)
	return hex.EncodeToString(sum[:12])
}
func (a *api) trusted(key []byte) bool {
	entry, err := os.Stat(filepath.Join(a.allowed, buildID(key)))
	return err == nil && entry.Mode().IsRegular()
}
func (a *api) issue(key string) string {
	a.mu.Lock()
	defer a.mu.Unlock()
	now := time.Now()
	for id, t := range a.pending {
		if !t.until.After(now) {
			delete(a.pending, id)
		}
	}
	if len(a.pending) >= 4096 {
		return ""
	}
	nonce := make([]byte, 32)
	rand.Read(nonce)
	id := hex.EncodeToString(nonce)
	a.pending[id] = ticket{key, now.Add(time.Minute)}
	return id
}
func (a *api) consume(key, nonce string) bool {
	a.mu.Lock()
	defer a.mu.Unlock()
	t, ok := a.pending[nonce]
	if !ok || t.key != key {
		return false
	}
	delete(a.pending, nonce)
	return t.until.After(time.Now())
}
func (a *api) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Cache-Control", "private, no-store, max-age=0")
	w.Header().Set("X-Content-Type-Options", "nosniff")
	if r.Method != "POST" || r.URL.RawQuery != "" || (r.URL.Path != prefix+"challenge" && r.URL.Path != prefix+"pack") {
		http.NotFound(w, r)
		return
	}
	body, err := io.ReadAll(http.MaxBytesReader(w, r.Body, 256))
	if err != nil || len(body) < 64 {
		w.WriteHeader(403)
		return
	}
	pub := string(body[:64])
	key, err := hex.DecodeString(pub)
	if err != nil || !a.trusted(key) {
		w.WriteHeader(403)
		return
	}
	if r.URL.Path == prefix+"challenge" && len(body) == 64 {
		nonce := a.issue(pub)
		if nonce == "" {
			w.WriteHeader(429)
			return
		}
		w.Header().Set("Content-Type", "text/plain")
		io.WriteString(w, nonce)
		return
	}
	if r.URL.Path != prefix+"pack" || len(body) != 256 {
		w.WriteHeader(403)
		return
	}
	nonce := string(body[64:128])
	sig, err := hex.DecodeString(string(body[128:]))
	if err != nil || !ed25519.Verify(key, []byte(context+nonce), sig) || !a.consume(pub, nonce) {
		w.WriteHeader(403)
		return
	}
	w.Header().Set("Content-Type", "application/octet-stream")
	w.Write(a.pack)
}
func main() {
	pack, err := os.ReadFile("/opt/voicerust/pack.bin")
	if err != nil || len(pack) == 0 {
		log.Fatal("clip pack unavailable")
	}
	s := &http.Server{Addr: "127.0.0.1:18749", Handler: &api{pending: map[string]ticket{}, allowed: "/etc/voicerust/builds", pack: pack},
		ReadHeaderTimeout: 5 * time.Second, ReadTimeout: 10 * time.Second, WriteTimeout: 90 * time.Second, IdleTimeout: 15 * time.Second, MaxHeaderBytes: 8192}
	log.Fatal(s.ListenAndServe())
}
