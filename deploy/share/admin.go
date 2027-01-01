package main

import (
	"context"
	"fmt"
	"io"
	"net"
	"net/http"
	"net/url"
	"os"
	"path/filepath"
	"sort"
	"strings"
	"time"
)

// admin answers on a local socket that only root can open.
type admin struct{ store *Store }

const usage = `usage: vr-share COMMAND
  list [waiting|live|hidden]   show items, newest first
  show ID                      show reports, creator and clip names
  get ID > FILE                copy the shared file
  approve ID                   make an item visible and forget its reports
  hide ID                      hide an item from everyone
  delete ID                    delete an item for good
  ban ID                       block the creator and hide everything they shared
`

func (a admin) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	id := r.URL.Query().Get("id")
	s := a.store
	s.mu.Lock()
	defer s.mu.Unlock()
	if r.URL.Path == "/list" {
		all := []*Item{}
		for _, i := range s.items {
			if id == "" || i.State == id {
				all = append(all, i)
			}
		}
		sort.Slice(all, func(a, b int) bool { return all[a].Created > all[b].Created })
		for _, i := range all {
			fmt.Fprintf(w, "%s  %-7s  %-5s  %s  %4d uses  %2d reports  %q by %q\n", i.ID, i.State, i.Kind,
				time.Unix(i.Created, 0).UTC().Format("2006-01-02"), i.Uses, len(i.Reports), i.Name, i.Author)
		}
		return
	}
	i := s.items[id]
	if i == nil {
		http.Error(w, "no such item", 404)
		return
	}
	var err error
	switch r.URL.Path {
	case "/show":
		fmt.Fprintf(w, "%q by %q\nkey %s\n%s, %d bytes\n", i.Name, i.Author, i.Key, i.State, i.Size)
		for _, d := range i.Details {
			fmt.Fprintf(w, "clip %q\n", d)
		}
		for _, why := range i.Reports {
			fmt.Fprintf(w, "report %q\n", why)
		}
		return
	case "/get":
		f, e := os.Open(s.file(i.ID, ".bin"))
		if e == nil {
			defer f.Close()
			io.Copy(w, f)
			return
		}
		err = e
	case "/approve":
		i.State, i.Reports = live, nil
		err = s.save(i)
	case "/hide":
		i.State = hidden
		err = s.save(i)
	case "/delete":
		s.drop(i)
	case "/ban":
		s.bans[i.Key] = true
		keys := []string{}
		for k := range s.bans {
			keys = append(keys, k)
		}
		err = write(filepath.Join(s.dir, "bans"), []byte(strings.Join(keys, "\n")+"\n"))
		for _, o := range s.items {
			if o.Key == i.Key && err == nil {
				o.State = hidden
				err = s.save(o)
			}
		}
	default:
		http.Error(w, "unknown command", 404)
		return
	}
	if err != nil {
		http.Error(w, err.Error(), 500)
		return
	}
	fmt.Fprintln(w, "ok")
}

func command(socket string, args []string) int {
	known := map[string]bool{"list": true, "show": true, "get": true, "approve": true, "hide": true, "delete": true, "ban": true}
	if !known[args[0]] || len(args) > 2 || (args[0] != "list" && len(args) != 2) {
		fmt.Fprint(os.Stderr, usage)
		return 2
	}
	id := ""
	if len(args) == 2 {
		id = args[1]
	}
	client := http.Client{Transport: &http.Transport{DialContext: func(context.Context, string, string) (net.Conn, error) {
		return net.Dial("unix", socket)
	}}}
	r, err := client.Post("http://admin/"+args[0]+"?id="+url.QueryEscape(id), "", nil)
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		return 1
	}
	defer r.Body.Close()
	if r.StatusCode != 200 {
		io.Copy(os.Stderr, r.Body)
		return 1
	}
	io.Copy(os.Stdout, r.Body)
	return 0
}
