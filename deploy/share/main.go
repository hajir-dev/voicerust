// Lets people share custom voices and soundboards with every VoiceRust user.
package main

import (
	"bytes"
	"crypto/ed25519"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"errors"
	"io"
	"log"
	"net"
	"net/http"
	"os"
	"path/filepath"
	"strings"
	"time"
)

const prefix = "/voicerust/share/v1/"
const purpose = "VoiceRust cdn.finty.space " + prefix
const perPage = 8

// Public key and signature in front of every signed request, in hexadecimal.
const signedHead = 64 + 128

type api struct {
	store  *Store
	limits Limits
	// Kinds that wait for a person before they appear.
	review  map[string]bool
	reports int
	// Large requests are held in memory, so only a few run together.
	heavy chan struct{}
}

func send(w http.ResponseWriter, v any) {
	w.Header().Set("Content-Type", "application/json")
	json.NewEncoder(w).Encode(v)
}
func refuse(w http.ResponseWriter, err error) {
	why := "server"
	for _, e := range []error{errBanned, errExists, errLimit, errFull, errGone, errFormat} {
		if errors.Is(err, e) {
			why = e.Error()
		}
	}
	if why == "server" {
		log.Print(err)
	}
	send(w, map[string]string{"error": why})
}

// verify returns the key that signed the rest of the body for this action.
func verify(action string, body []byte) (string, []byte, bool) {
	if len(body) < signedHead {
		return "", nil, false
	}
	pub := string(body[:64])
	key, err := hex.DecodeString(pub)
	sig, err2 := hex.DecodeString(string(body[64:signedHead]))
	rest := body[signedHead:]
	sum := sha256.Sum256(rest)
	text := purpose + action + " " + hex.EncodeToString(sum[:])
	if err != nil || err2 != nil || pub != strings.ToLower(pub) || !ed25519.Verify(key, []byte(text), sig) {
		return "", nil, false
	}
	return pub, rest, true
}

func (a *api) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Cache-Control", "private, no-store, max-age=0")
	w.Header().Set("X-Content-Type-Options", "nosniff")
	action, ok := strings.CutPrefix(r.URL.Path, prefix)
	most := map[string]int64{"list": 1 << 10, "fetch": 64, "remove": 512, "report": 1 << 10, "upload": boardLimit + 4096}[action]
	if !ok || r.Method != "POST" || r.URL.RawQuery != "" || most == 0 {
		http.NotFound(w, r)
		return
	}
	if action == "upload" || action == "fetch" {
		select {
		case a.heavy <- struct{}{}:
			defer func() { <-a.heavy }()
		default:
			w.WriteHeader(503)
			return
		}
	}
	body, err := io.ReadAll(http.MaxBytesReader(w, r.Body, most))
	if err != nil {
		w.WriteHeader(413)
		return
	}
	switch action {
	case "list":
		a.list(w, body)
		return
	case "fetch":
		data, err := a.store.fetch(string(body))
		if err != nil {
			w.WriteHeader(404)
			return
		}
		w.Header().Set("Content-Type", "application/octet-stream")
		w.Write(data)
		return
	}
	key, rest, ok := verify(action, body)
	if !ok {
		w.WriteHeader(403)
		return
	}
	switch action {
	case "remove":
		err = a.store.remove(string(rest), key)
	case "report":
		id, why, _ := strings.Cut(string(rest), "\n")
		if why != "" && !plain(why, 200) {
			why = ""
		}
		err = a.store.report(id, key, why, a.reports)
	case "upload":
		item, e := a.upload(key, rest)
		if e == nil {
			send(w, map[string]string{"id": item.ID, "state": item.State})
			return
		}
		err = e
	}
	if err != nil {
		refuse(w, err)
		return
	}
	send(w, map[string]bool{"ok": true})
}

func (a *api) upload(key string, body []byte) (*Item, error) {
	line, data, ok := bytes.Cut(body, []byte("\n"))
	var head struct {
		Kind   string `json:"kind"`
		Author string `json:"author"`
	}
	if !ok || json.Unmarshal(line, &head) != nil || !plain(head.Author, 24) {
		return nil, errFormat
	}
	item := &Item{Kind: head.Kind, Author: head.Author, Key: key, State: live}
	var err error
	switch head.Kind {
	case "voice":
		err = checkVoice(data, item)
	case "board":
		err = checkBoard(data, item)
	default:
		err = errFormat
	}
	if err != nil {
		return nil, err
	}
	if a.review[head.Kind] {
		item.State = waiting
	}
	return item, a.store.add(item, data, a.limits)
}

func (a *api) list(w http.ResponseWriter, body []byte) {
	var q struct {
		Kind, Query, Order, Key string
		Page                    int
	}
	if json.Unmarshal(body, &q) != nil || q.Page < 0 {
		w.WriteHeader(400)
		return
	}
	found := a.store.search(q.Kind, q.Query, q.Order, q.Key)
	total := len(found)
	start := min(min(q.Page, 1<<20)*perPage, total)
	send(w, map[string]any{"items": found[start:min(start+perPage, total)], "total": total})
}

func main() {
	log.SetFlags(0)
	state := os.Getenv("STATE_DIRECTORY")
	socket := filepath.Join(os.Getenv("RUNTIME_DIRECTORY"), "admin.sock")
	if len(os.Args) > 1 {
		if os.Getenv("RUNTIME_DIRECTORY") == "" {
			socket = "/run/voicerust-share/admin.sock"
		}
		os.Exit(command(socket, os.Args[1:]))
	}
	if state == "" {
		log.Fatal("STATE_DIRECTORY is missing")
	}
	store, err := openStore(filepath.Join(state, "items"))
	if err != nil {
		log.Fatal(err)
	}
	review := map[string]bool{}
	for _, kind := range strings.Fields(os.Getenv("VR_REVIEW")) {
		review[kind] = true
	}
	a := &api{store: store, review: review, reports: 5, heavy: make(chan struct{}, 8),
		limits: Limits{PerKey: 50, PerKeyDay: 10, PerDay: 500, Items: 20000, Bytes: 4 << 30}}
	go func() {
		for range time.Tick(time.Minute) {
			store.flush()
		}
	}()
	os.Remove(socket)
	l, err := net.Listen("unix", socket)
	if err != nil {
		log.Fatal(err)
	}
	// systemd makes the directory private, this also covers the file itself.
	os.Chmod(socket, 0600)
	go func() { log.Fatal(http.Serve(l, admin{store})) }()
	addr := os.Getenv("VR_LISTEN")
	if addr == "" {
		addr = "127.0.0.1:18750"
	}
	s := &http.Server{Addr: addr, Handler: a, ReadHeaderTimeout: 5 * time.Second, ReadTimeout: 4 * time.Minute,
		WriteTimeout: 4 * time.Minute, IdleTimeout: 15 * time.Second, MaxHeaderBytes: 8192}
	log.Fatal(s.ListenAndServe())
}
