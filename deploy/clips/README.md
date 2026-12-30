# API klip VoiceRust

## Rilis resmi

Semua pengguna dari berkas aplikasi yang sama mendapat akses otomatis. Tidak ada pendaftaran per pengguna. Workflow CDN mendaftarkan kedua build rilis stabil secara otomatis. Langkah manual berikut tersedia untuk pemulihan atau pengujian. Setiap kompilasi atau tanda tangan baru dapat mengubah ID. Pertahankan ID sebelumnya selama versi itu masih didukung.

1. Ambil ID build dari langkah pengemasan di GitHub Actions atau jalankan `cargo run --release --locked --example clip_build_id -- target/release/voicerust.exe` di akar proyek. Di macOS gunakan `dist/VoiceRust.app/Contents/MacOS/voicerust` setelah penandatanganan. Gunakan executable final, bukan installer atau DMG. Jangan menyetujui ID yang dikirim pengguna.
2. Sebelum mendistribusikan rilis, jalankan `vr-build allow ID` di VPS sebagai root. ID terdiri dari 24 digit heksadesimal.
3. Gunakan `vr-build list` untuk memeriksa daftar dan `vr-build revoke ID` untuk menghentikan unduhan baru bagi semua pengguna build tersebut. File yang sudah diunduh tetap bisa diputar offline.

## Cara kerja

- Nginx meneruskan jalur /voicerust/v1/ dari cdn.finty.space ke 127.0.0.1:18749. Paket disimpan di /opt/voicerust/pack.bin. Tidak ada URL statis.
- POST challenge memerlukan kunci publik Ed25519 dengan ID yang disetujui di /etc/voicerust/builds. ID adalah 12 byte awal SHA-256 dari kunci publik, ditulis dalam heksadesimal.
- POST pack memerlukan tanda tangan atas konteks endpoint dan tantangan acak sekali pakai yang berlaku 60 detik. Server mengecek izin lagi sebelum transfer. Nginx membatasi laju permintaan dan menonaktifkan cache serta access log untuk jalur API ini.
- Aplikasi menurunkan kunci Ed25519 dari isi executable. Ini hanya penghalang unduhan langsung. Siapa pun yang memiliki binary resmi bisa meniru klien atau menyalin kredensial build. Tidak ada verifikasi integritas proses oleh sistem operasi. Ini tidak mengendalikan salinan WAV atau sumber pihak ketiga.
- Cloudflare dan VPS menangani permintaan. Simpan dokumen izin distribusi untuk tiap klip sebelum memperluas akses.

## Pengoperasian

```sh
systemctl status voicerust-clips
journalctl -u voicerust-clips -n 30
nginx -t
```

Untuk menghentikan unduhan gunakan `systemctl stop voicerust-clips`. Untuk mengaktifkan kembali gunakan `systemctl start voicerust-clips`.

## Build server

Jalankan dari direktori ini dengan Go 1.24 atau lebih baru dan Python 3. Direktori sumber berisi MP3 dengan nama slug dari katalog. Simpan direktori build di luar web root dan Git.

```sh
go test ./...
out=$(mktemp -d)
GOOS=linux GOARCH=amd64 CGO_ENABLED=0 go build -trimpath -o "$out/vrclips" .
python3 build_pack.py /path/to/mp3 "$out/pack.bin"
cp vr-build install.sh route.conf limits.conf voicerust-clips.service "$out/"
(cd "$out" && sha256sum vrclips pack.bin vr-build install.sh route.conf limits.conf voicerust-clips.service > checksums)
```

Kirim isi direktori tersebut lewat SSH ke direktori privat baru di VPS dan jalankan `VR_NGINX_SITE=/path/ke/konfigurasi-situs sh install.sh` sebagai root. Skrip khusus konfigurasi Nginx host ini. Periksa jalur vhost dan port sebelum dipakai di host lain. Cadangan vhost disimpan sebagai nginx-site.backup di direktori staging. Pertahankan urutan katalog dan hash untuk versi API ini. Gunakan jalur baru untuk paket yang tidak kompatibel.

Untuk tes integrasi, atur variabel lingkungan `VOICERUST_TEST_EXE` ke jalur executable yang sudah diizinkan lalu gunakan `cargo test --locked --release live_clip_api -- --ignored` dari akar proyek VoiceRust. Tes memeriksa SHA-256 dan dekode 100 klip tanpa mengubah profil.
