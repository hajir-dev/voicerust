package main

import (
	"bytes"
	"crypto/ed25519"
	"crypto/sha256"
	"encoding/binary"
	"encoding/hex"
	"encoding/json"
	"fmt"
	"net/http/httptest"
	"strings"
	"testing"
)

func setup(t *testing.T, dir string) *api {
	s, err := openStore(dir)
	if err != nil {
		t.Fatal(err)
	}
	return &api{store: s, review: map[string]bool{"board": true}, reports: 2, heavy: make(chan struct{}, 2),
		limits: Limits{PerKey: 3, PerKeyDay: 3, PerDay: 6, Items: 100, Bytes: 1 << 20}}
}
func call(t *testing.T, a *api, action string, body []byte, code int) []byte {
	t.Helper()
	w := httptest.NewRecorder()
	a.ServeHTTP(w, httptest.NewRequest("POST", prefix+action, bytes.NewReader(body)))
	if w.Code != code {
		t.Fatalf("%s: got %d, want %d", action, w.Code, code)
	}
	return w.Body.Bytes()
}
func sign(key ed25519.PrivateKey, action string, rest []byte) []byte {
	sum := sha256.Sum256(rest)
	sig := ed25519.Sign(key, []byte(purpose+action+" "+hex.EncodeToString(sum[:])))
	return append([]byte(hex.EncodeToString(key.Public().(ed25519.PublicKey))+hex.EncodeToString(sig)), rest...)
}
func newKey() ed25519.PrivateKey {
	_, key, _ := ed25519.GenerateKey(nil)
	return key
}
func voice(name string) []byte {
	return []byte(`{"kind":"voice","author":"Sari"}` + "\n" + fmt.Sprintf(`{"name":%q, "simple":{}}`, name))
}
func makeBoard(name string, clips ...[]byte) []byte {
	b := board{Name: name, Volume: 50}
	var all []byte
	for n, c := range clips {
		sum := sha256.Sum256(c)
		b.Clips = append(b.Clips, clip{fmt.Sprint("Klip ", n), len(c), hex.EncodeToString(sum[:]), "wav", 100})
		all = append(all, c...)
	}
	head, _ := json.Marshal(b)
	out := binary.LittleEndian.AppendUint32([]byte(magic), uint32(len(head)))
	return append(append(out, head...), all...)
}
func wav(fill byte) []byte {
	return append([]byte("RIFF0000WAVE"), bytes.Repeat([]byte{fill}, 60)...)
}
func answer(t *testing.T, raw []byte) map[string]any {
	t.Helper()
	m := map[string]any{}
	if err := json.Unmarshal(raw, &m); err != nil {
		t.Fatalf("%q: %v", raw, err)
	}
	return m
}
func count(t *testing.T, a *api, query string) int {
	return int(answer(t, call(t, a, "list", []byte(query), 200))["total"].(float64))
}

func TestVoicesAreSharedAndRemovedByTheirOwner(t *testing.T) {
	dir := t.TempDir()
	a := setup(t, dir)
	key, other := newKey(), newKey()
	up := answer(t, call(t, a, "upload", sign(key, "upload", voice("Kapten")), 200))
	id := up["id"].(string)
	if up["state"] != live {
		t.Fatal(up)
	}
	raw := call(t, a, "list", []byte(`{"kind":"voice","query":"kapt sari"}`), 200)
	if !strings.Contains(string(raw), `"voice":{"name":"Kapten","simple":{}}`) {
		t.Fatalf("%s", raw)
	}
	if strings.Contains(string(raw), hex.EncodeToString(key.Public().(ed25519.PublicKey))) {
		t.Fatal("the key of a creator is private")
	}
	if count(t, a, `{"kind":"voice","query":"robot"}`) != 0 || count(t, a, `{"kind":"board"}`) != 0 {
		t.Fatal("search")
	}
	if got := call(t, a, "fetch", []byte(id), 200); !strings.Contains(string(got), "Kapten") {
		t.Fatalf("%s", got)
	}
	call(t, a, "fetch", []byte("../../etc/passwd"), 404)
	if e := answer(t, call(t, a, "upload", sign(other, "upload", voice("Kapten")), 200)); e["error"] != "exists" {
		t.Fatal(e)
	}
	if e := answer(t, call(t, a, "remove", sign(other, "remove", []byte(id)), 200)); e["error"] != "gone" {
		t.Fatal("someone else removed it")
	}
	// A signature is only good for its own action and content.
	call(t, a, "remove", sign(key, "upload", []byte(id)), 403)
	bad := sign(key, "remove", []byte(id))
	bad[len(bad)-1] ^= 1
	call(t, a, "remove", bad, 403)
	a.store.flush()
	a = setup(t, dir)
	if a.store.items[id].Uses != 1 {
		t.Fatal("counter lost after a restart")
	}
	call(t, a, "remove", sign(key, "remove", []byte(id)), 200)
	if count(t, setup(t, dir), `{"kind":"voice"}`) != 0 {
		t.Fatal("still there")
	}
}

func TestBoardsWaitForReview(t *testing.T) {
	a := setup(t, t.TempDir())
	key := newKey()
	pub := hex.EncodeToString(key.Public().(ed25519.PublicKey))
	head := []byte(`{"kind":"board","author":"Sari"}` + "\n")
	good := makeBoard("Lucu", wav(1), wav(2))
	up := answer(t, call(t, a, "upload", sign(key, "upload", append(head, good...)), 200))
	id := up["id"].(string)
	if up["state"] != waiting || count(t, a, `{"kind":"board"}`) != 0 {
		t.Fatal("visible before review")
	}
	call(t, a, "fetch", []byte(id), 404)
	if count(t, a, `{"key":"`+pub+`"}`) != 1 {
		t.Fatal("the creator has to see it")
	}
	do := func(path string, code int) string {
		w := httptest.NewRecorder()
		admin{a.store}.ServeHTTP(w, httptest.NewRequest("POST", path, nil))
		if w.Code != code {
			t.Fatalf("%s: %d", path, w.Code)
		}
		return w.Body.String()
	}
	if !strings.Contains(do("/list?id=waiting", 200), id) {
		t.Fatal("not in the queue")
	}
	do("/approve?id="+id, 200)
	if !bytes.Equal(call(t, a, "fetch", []byte(id), 200), good) {
		t.Fatal("different file")
	}
	// The same person counts once.
	for range 3 {
		call(t, a, "report", sign(key, "report", []byte(id+"\nkasar")), 200)
	}
	if count(t, a, `{"kind":"board"}`) != 1 {
		t.Fatal("hidden by one person")
	}
	call(t, a, "report", sign(newKey(), "report", []byte(id)), 200)
	if count(t, a, `{"kind":"board"}`) != 0 {
		t.Fatal("enough reports have to hide it")
	}
	if !strings.Contains(do("/show?id="+id, 200), `report "kasar"`) {
		t.Fatal("reason lost")
	}
	do("/ban?id="+id, 200)
	if e := answer(t, call(t, a, "upload", sign(key, "upload", voice("Baru")), 200)); e["error"] != "banned" {
		t.Fatal(e)
	}
	do("/delete?id="+id, 200)
	do("/show?id="+id, 404)
}

func TestDamagedFilesAreRefused(t *testing.T) {
	good := makeBoard("Lucu", wav(1), wav(2))
	if checkBoard(good, &Item{}) != nil {
		t.Fatal("good board refused")
	}
	// Any cut or changed byte has to be noticed, except in harmless text.
	for n := range len(good) {
		if checkBoard(good[:n], &Item{}) == nil {
			t.Fatalf("cut at %d", n)
		}
	}
	for n := len(good) - 120; n < len(good); n++ {
		b := bytes.Clone(good)
		b[n] ^= 1
		if checkBoard(b, &Item{}) == nil {
			t.Fatalf("changed at %d", n)
		}
	}
	text := append([]byte("<script>"), bytes.Repeat([]byte("x"), 60)...)
	many := make([][]byte, clipCount+1)
	for n := range many {
		many[n] = wav(byte(n))
	}
	for n, b := range [][]byte{append(bytes.Clone(good), 0), makeBoard("Lucu"), makeBoard("Lucu", text), makeBoard("a\nb", wav(1)),
		makeBoard(strings.Repeat("x", 32), wav(1)), makeBoard("Lucu", many...), nil} {
		if checkBoard(b, &Item{}) == nil {
			t.Fatal(n)
		}
	}
	for _, v := range []string{`{}`, `[]`, `{"name":"A"}`, `{"name":"","simple":{}}`, `{"name":"A\u202eB","simple":{}}`, `{"name":"A","simple":{}} x`,
		`{"name":"A","simple":{},"x":"` + strings.Repeat("y", voiceLimit) + `"}`} {
		if checkVoice([]byte(v), &Item{}) == nil {
			t.Fatal(v[:min(40, len(v))])
		}
	}
}

func TestLimits(t *testing.T) {
	a := setup(t, t.TempDir())
	key := newKey()
	for n := range 3 {
		call(t, a, "upload", sign(key, "upload", voice(fmt.Sprint("A", n))), 200)
	}
	if e := answer(t, call(t, a, "upload", sign(key, "upload", voice("B")), 200)); e["error"] != "limit" {
		t.Fatal(e)
	}
	for n := range 3 {
		call(t, a, "upload", sign(newKey(), "upload", voice(fmt.Sprint("C", n))), 200)
	}
	if e := answer(t, call(t, a, "upload", sign(newKey(), "upload", voice("D")), 200)); e["error"] != "full" {
		t.Fatal(e)
	}
	call(t, a, "upload", make([]byte, boardLimit+5000), 413)
	call(t, a, "list", []byte(`{"page":-1}`), 400)
	call(t, a, "other", nil, 404)
	if count(t, a, `{"kind":"voice","page":9999999999}`) != 6 {
		t.Fatal("far page")
	}
}

func TestPagesAndOrder(t *testing.T) {
	a := setup(t, t.TempDir())
	a.limits.PerKey, a.limits.PerKeyDay, a.limits.PerDay = 99, 99, 99
	key := newKey()
	var last string
	for n := range 10 {
		last = answer(t, call(t, a, "upload", sign(key, "upload", voice(fmt.Sprint("A", n))), 200))["id"].(string)
	}
	call(t, a, "fetch", []byte(last), 200)
	page := func(q string) []any { return answer(t, call(t, a, "list", []byte(q), 200))["items"].([]any) }
	if len(page(`{"kind":"voice"}`)) != 8 || len(page(`{"kind":"voice","page":1}`)) != 2 || len(page(`{"kind":"voice","page":5}`)) != 0 {
		t.Fatal("pages")
	}
	if page(`{"kind":"voice","order":"top"}`)[0].(map[string]any)["id"] != last {
		t.Fatal("most used comes first")
	}
}
