package main

import (
	"bytes"
	"crypto/sha256"
	"encoding/binary"
	"encoding/hex"
	"encoding/json"
	"errors"
	"strings"
	"unicode"
	"unicode/utf8"
)

const (
	voiceLimit = 16 << 10
	boardLimit = 20 << 20
	clipLimit  = 6 << 20
	clipCount  = 24
	magic      = "VRBOARD1"
)

var errFormat = errors.New("format")

// One line of readable text. Direction marks could disguise a name.
func plain(s string, most int) bool {
	if s == "" || strings.TrimSpace(s) != s || !utf8.ValidString(s) || utf8.RuneCountInString(s) > most {
		return false
	}
	for _, r := range s {
		if !unicode.IsPrint(r) {
			return false
		}
	}
	return true
}

type clip struct {
	Name   string `json:"name"`
	Size   int    `json:"size"`
	Hash   string `json:"sha256"`
	Format string `json:"format"`
	Volume int    `json:"volume"`
}
type board struct {
	Name   string `json:"name"`
	Volume int    `json:"volume"`
	Clips  []clip `json:"clips"`
}

// checkVoice reads the name and keeps a compact copy for the list.
func checkVoice(data []byte, i *Item) error {
	var v struct {
		Name   string           `json:"name"`
		Simple *json.RawMessage `json:"simple"`
	}
	if len(data) > voiceLimit || json.Unmarshal(data, &v) != nil || v.Simple == nil || !plain(v.Name, 24) {
		return errFormat
	}
	var small bytes.Buffer
	if json.Compact(&small, data) != nil {
		return errFormat
	}
	i.Name, i.Voice = v.Name, small.Bytes()
	return nil
}

func audio(data []byte, format string) bool {
	switch format {
	case "wav":
		return len(data) > 44 && string(data[:4]) == "RIFF" && string(data[8:12]) == "WAVE"
	case "mp3":
		// Tags are removed by the sender, so the first frame comes first.
		return len(data) > 4 && data[0] == 0xff && data[1]&0xe0 == 0xe0
	}
	return false
}

// checkBoard makes sure that the file is exactly what its header says.
func checkBoard(data []byte, i *Item) error {
	if len(data) > boardLimit || len(data) < 12 || string(data[:8]) != magic {
		return errFormat
	}
	n := binary.LittleEndian.Uint32(data[8:12])
	if n > 64<<10 || int(n) > len(data)-12 {
		return errFormat
	}
	var b board
	if json.Unmarshal(data[12:12+n], &b) != nil || !plain(b.Name, 31) || len(b.Clips) == 0 || len(b.Clips) > clipCount {
		return errFormat
	}
	rest := data[12+n:]
	for _, c := range b.Clips {
		if !plain(c.Name, 64) || c.Size <= 0 || c.Size > clipLimit || c.Size > len(rest) || c.Volume < 0 || c.Volume > 100 {
			return errFormat
		}
		sum := sha256.Sum256(rest[:c.Size])
		if hex.EncodeToString(sum[:]) != c.Hash || !audio(rest[:c.Size], c.Format) {
			return errFormat
		}
		i.Details = append(i.Details, c.Name)
		rest = rest[c.Size:]
	}
	if len(rest) != 0 {
		return errFormat
	}
	i.Name = b.Name
	return nil
}
