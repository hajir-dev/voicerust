# Server berbagi VoiceRust

Server ini menerima suara Voice Forge dan profil Soundboard dari pengguna, lalu menampilkannya di **Pustaka** semua pengguna. Server ini terpisah dari API klip di `deploy/clips`.

## Cara kerja

- Nginx meneruskan `/voicerust/share/v1/` dari cdn.finty.space ke 127.0.0.1:18750. Semua permintaan memakai POST: `list`, `fetch`, `upload`, `remove`, dan `report`.
- Tidak ada akun. Aplikasi membuat kunci Ed25519 saat pertama kali berbagi dan menyimpannya di `share.key`, di sebelah `settings.json`. Unggahan, penghapusan, dan laporan ditandatangani dengan kunci itu, sehingga hanya pemiliknya yang bisa menghapus. Kunci yang hilang tidak bisa dipulihkan.
- Setiap berkas diperiksa sebelum disimpan: suara maksimal 16 KB, soundboard maksimal 24 klip, 6 MB per klip, dan 20 MB total. Ukuran, SHA-256, dan jenis audio tiap klip harus cocok.
- Batasnya 10 unggahan per hari dan 50 per kunci, 500 unggahan per hari untuk semua orang, serta 4 GB total. Kunci mudah dibuat, jadi batas harian bersama adalah pengaman utamanya.
- Data disimpan di `/var/lib/voicerust-share/items`. Cadangkan folder ini. Server tidak menyimpan alamat IP dan access log dimatikan.

## Peninjauan

**Soundboard baru tidak tampil sebelum disetujui**, karena berisi audio yang akan disiarkan dari domain Anda. Suara Voice Forge hanya berisi pengaturan efek, jadi langsung tampil. Ubah `VR_REVIEW` di unit systemd untuk mengganti aturan ini.

Jalankan sebagai root:

```sh
vr-share list waiting
vr-share show ID
vr-share get ID > soundboard.bin
vr-share approve ID
vr-share hide ID
vr-share delete ID
vr-share ban ID
```

Item yang dilaporkan lima kunci berbeda disembunyikan otomatis. Lihat dengan `vr-share list hidden`. `approve` menampilkannya lagi dan menghapus laporannya. Dengarkan isi soundboard dengan `python3 unpack.py soundboard.bin folder`.

## Pemasangan

Jalankan dari direktori ini dengan Go 1.24 atau lebih baru:

```sh
go test ./...
out=$(mktemp -d)
GOOS=linux GOARCH=amd64 CGO_ENABLED=0 go build -trimpath -o "$out/vrshare" .
cp install.sh route.conf limits.conf voicerust-share.service "$out/"
(cd "$out" && sha256sum vrshare install.sh route.conf limits.conf voicerust-share.service > checksums)
```

Kirim isi direktori tersebut lewat SSH ke direktori privat baru di VPS, lalu jalankan `VR_NGINX_SITE=/path/ke/konfigurasi-situs sh install.sh` sebagai root. Jika Nginx menolak konfigurasinya, skrip mengembalikan semua berkas Nginx ke keadaan semula. Cadangannya tetap ada di direktori staging.

Untuk menghentikan layanan, jalankan `systemctl disable --now voicerust-share`. Data kiriman tetap tersimpan.

Cloudflare berada di depan server. `route.conf` memuat daftar alamatnya supaya pembatasan laju dihitung per pengguna. Perbarui daftar itu jika [alamat Cloudflare](https://www.cloudflare.com/ips/) berubah.

## Menguji bersama aplikasi

Jalankan server lokal, lalu arahkan build debug ke sana:

```sh
STATE_DIRECTORY=/tmp/share RUNTIME_DIRECTORY=/tmp VR_REVIEW= go run .
VOICERUST_TEST_SHARE=http://127.0.0.1:18750/voicerust/share/v1 cargo run
```
