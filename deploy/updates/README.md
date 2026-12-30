# Pembaruan VoiceRust

Pemasangan pertama melalui [GitHub Releases](https://github.com/hajir-dev/voicerust/releases/latest) memerlukan akses repo privat. Aplikasi v0.24.1 dan seterusnya mengambil metadata dan installer langsung dari CDN tanpa token. URL berkas CDN tetap publik untuk kompatibilitas. Tidak ada halaman unduhan atau daftar direktori di CDN.

## Penerbitan

1. Perbarui versi, catatan rilis dan kebijakan di repo. Gunakan tag stabil baru dengan format `vX.Y.Z`.
2. Push tag untuk membangun serta menerbitkan lewat Release. Jika menerbitkan manual, lampirkan kedua aset sebelum publikasi, misalnya `VoiceRust-Setup-0.24.1.exe` dan `VoiceRust-0.24.1.dmg`. Gunakan format setup GNU dan DMG universal dari proyek ini.
3. Workflow Release memanggil cdn.yml secara langsung karena GITHUB_TOKEN tidak memicu event rilis lanjutan. Publikasi manual diproses oleh event GitHub Release. Draft dan prarilis tidak dipromosikan. Jika membuat rilis manual dari tag yang juga memicu build, workflow mempertahankan aset yang sudah terbit.
4. Pantau Actions. Runner mengambil aset dari rilis privat, membandingkan digest GitHub, mengekstrak executable tanpa menjalankannya dan menghitung ID seperti src/clip_build.rs. Kebijakan berasal dari tag. Tanda tangan Ed25519 mencakup metadata, digest, dan kedua ID.
5. VPS memvalidasi seluruh paket, menambahkan dua ID tanpa menghapus ID lama, lalu mengganti symlink current. Runner memeriksa tanda tangan publik dan SHA-256 kedua unduhan CDN. Untuk mencoba lagi jalankan `gh workflow run cdn.yml --ref main -f tag=v0.24.1` dengan tag yang sesuai. Pengulangan versi yang sama menjaga metadata lama dan memulihkan entri allowlist yang hilang. Versi lebih rendah atau pergantian installer dengan nomor yang sama ditolak.

## Infrastruktur

Environment GitHub Actions voicerust-cdn membatasi deployment ke main dan tag v*. VR_UPDATE_SIGNING_KEY berisi seed Ed25519 dalam format hex. Public key harus cocok dengan public.hex yang ditanam di aplikasi. Cadangan terenkripsi Windows berada di %LOCALAPPDATA%/VoiceRustRelease/signing.dpapi, terikat profil penerbit. Jangan mengganti kunci ini tanpa rencana migrasi klien.

VR_CDN_DEPLOY_KEY adalah kunci OpenSSH khusus akun vrdeploy. VR_CDN_HOST berisi alamat server dan VR_CDN_KNOWN_HOSTS berisi baris known_hosts untuk memastikan identitasnya. Jangan menulis keduanya di repo. Kunci publik akun dibatasi ke receive.py tanpa shell, forwarding atau sudo. Otorisasi pengiriman dan penandatanganan adalah rahasia terpisah. Lindungi akses tulis workflow dan tag.

Provisioning ulang pada VPS yang sudah memiliki konfigurasi VoiceRust memerlukan Python 3, python3-cryptography, nginx dan layanan klip. Salin install.sh, route.conf, receive.py, public.hex dan kunci publik SSH ke direktori staging privat lalu jalankan `VR_NGINX_SITE=/path/ke/konfigurasi-situs bash install.sh vr-deploy.pub` sebagai root dari direktori itu. Skrip ini diperlukan saat mengubah konfigurasi server atau protokol, bukan setiap rilis. Jangan mengirim kunci penandatanganan ke VPS.
