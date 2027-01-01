package main

import (
	"crypto/rand"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"errors"
	"os"
	"path/filepath"
	"sort"
	"strings"
	"sync"
	"time"
)

// States of an item. Only live ones are visible to everyone.
const (
	live    = "live"
	waiting = "waiting"
	hidden  = "hidden"
)

// Item is what the server keeps beside the file itself.
type Item struct {
	ID      string          `json:"id"`
	Kind    string          `json:"kind"`
	Name    string          `json:"name"`
	Author  string          `json:"author"`
	Details []string        `json:"details,omitempty"`
	Voice   json.RawMessage `json:"voice,omitempty"`
	Size    int64           `json:"size"`
	Hash    string          `json:"hash"`
	Created int64           `json:"created"`
	Uses    int             `json:"uses"`
	State   string          `json:"state"`
	// Never sent to other people.
	Key     string            `json:"key,omitempty"`
	Reports map[string]string `json:"reports,omitempty"`
	// The counter changed since the last save.
	dirty bool
}

// Store keeps every item in memory and one pair of files per item on disk.
type Store struct {
	mu    sync.Mutex
	dir   string
	items map[string]*Item
	bans  map[string]bool
	total int64
}

func openStore(dir string) (*Store, error) {
	s := &Store{dir: dir, items: map[string]*Item{}, bans: map[string]bool{}}
	if err := os.MkdirAll(dir, 0700); err != nil {
		return nil, err
	}
	files, err := filepath.Glob(filepath.Join(dir, "*.json"))
	if err != nil {
		return nil, err
	}
	for _, f := range files {
		raw, err := os.ReadFile(f)
		if err != nil {
			return nil, err
		}
		item := &Item{}
		if json.Unmarshal(raw, item) != nil || item.ID+".json" != filepath.Base(f) {
			continue
		}
		s.items[item.ID] = item
		s.total += item.Size
	}
	if raw, err := os.ReadFile(filepath.Join(dir, "bans")); err == nil {
		for _, key := range strings.Fields(string(raw)) {
			s.bans[key] = true
		}
	}
	return s, nil
}

func (s *Store) file(id, end string) string { return filepath.Join(s.dir, id+end) }

// A crash must leave the old or the new file, never half of one.
func write(path string, data []byte) error {
	tmp := path + ".tmp"
	f, err := os.OpenFile(tmp, os.O_CREATE|os.O_TRUNC|os.O_WRONLY, 0600)
	if err != nil {
		return err
	}
	_, err = f.Write(data)
	if err == nil {
		err = f.Sync()
	}
	if e := f.Close(); err == nil {
		err = e
	}
	if err == nil {
		err = os.Rename(tmp, path)
	}
	if err != nil {
		os.Remove(tmp)
	}
	return err
}

func (s *Store) save(i *Item) error {
	raw, err := json.Marshal(i)
	if err != nil {
		return err
	}
	return write(s.file(i.ID, ".json"), raw)
}

var (
	errBanned = errors.New("banned")
	errExists = errors.New("exists")
	errLimit  = errors.New("limit")
	errFull   = errors.New("full")
	errGone   = errors.New("gone")
)

// Limits protect the disk and the people who review.
type Limits struct {
	PerKey, PerKeyDay, PerDay, Items int
	Bytes                            int64
}

func (s *Store) add(i *Item, data []byte, max Limits) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.bans[i.Key] {
		return errBanned
	}
	sum := sha256.Sum256(data)
	i.Hash = hex.EncodeToString(sum[:])
	i.Size = int64(len(data))
	day := time.Now().Add(-24 * time.Hour).Unix()
	own, ownDay, all := 0, 0, 0
	for _, o := range s.items {
		if o.Hash == i.Hash {
			return errExists
		}
		recent := o.Created > day
		if o.Key == i.Key {
			own++
			if recent {
				ownDay++
			}
		}
		if recent {
			all++
		}
	}
	if own >= max.PerKey || ownDay >= max.PerKeyDay {
		return errLimit
	}
	if all >= max.PerDay || len(s.items) >= max.Items || s.total+i.Size > max.Bytes {
		return errFull
	}
	id := make([]byte, 8)
	rand.Read(id)
	i.ID = hex.EncodeToString(id)
	i.Created = time.Now().Unix()
	if err := write(s.file(i.ID, ".bin"), data); err != nil {
		return err
	}
	if err := s.save(i); err != nil {
		os.Remove(s.file(i.ID, ".bin"))
		return err
	}
	s.items[i.ID] = i
	s.total += i.Size
	return nil
}

// Call with the lock held.
func (s *Store) drop(i *Item) {
	os.Remove(s.file(i.ID, ".json"))
	os.Remove(s.file(i.ID, ".bin"))
	delete(s.items, i.ID)
	s.total -= i.Size
}

func (s *Store) remove(id, key string) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	i := s.items[id]
	if i == nil || i.Key != key {
		return errGone
	}
	s.drop(i)
	return nil
}

// fetch returns the file of a visible item and counts it.
func (s *Store) fetch(id string) ([]byte, error) {
	s.mu.Lock()
	i := s.items[id]
	if i == nil || i.State != live {
		s.mu.Unlock()
		return nil, errGone
	}
	i.Uses++
	i.dirty = true
	s.mu.Unlock()
	return os.ReadFile(s.file(id, ".bin"))
}

// flush saves counters, which would be too much work for every download.
func (s *Store) flush() {
	s.mu.Lock()
	defer s.mu.Unlock()
	for _, i := range s.items {
		if i.dirty && s.save(i) == nil {
			i.dirty = false
		}
	}
}

func (s *Store) report(id, key, why string, enough int) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	i := s.items[id]
	if i == nil || i.State != live {
		return errGone
	}
	if i.Reports == nil {
		i.Reports = map[string]string{}
	}
	if len(i.Reports) < 100 {
		i.Reports[key] = why
	}
	if len(i.Reports) >= enough {
		i.State = hidden
	}
	return s.save(i)
}

// Search finds visible items, or all items of one key.
func (s *Store) search(kind, query, order, key string) []Item {
	words := strings.Fields(strings.ToLower(query))
	s.mu.Lock()
	found := []Item{}
	for _, i := range s.items {
		if key != "" {
			if i.Key != key {
				continue
			}
		} else if i.State != live || i.Kind != kind {
			continue
		}
		text := strings.ToLower(i.Name + " " + i.Author + " " + strings.Join(i.Details, " "))
		ok := true
		for _, w := range words {
			ok = ok && strings.Contains(text, w)
		}
		if !ok {
			continue
		}
		public := *i
		public.Key, public.Reports, public.Hash = "", nil, ""
		found = append(found, public)
	}
	s.mu.Unlock()
	sort.Slice(found, func(a, b int) bool {
		x, y := found[a], found[b]
		if order == "top" && x.Uses != y.Uses {
			return x.Uses > y.Uses
		}
		if x.Created != y.Created {
			return x.Created > y.Created
		}
		return x.ID < y.ID
	})
	return found
}
