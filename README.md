<img src="assets/logo-readme.svg" width="88" alt="Logo VoiceRust">

# VoiceRust

Pengubah suara dan soundboard untuk Windows x64 dan macOS 12 atau lebih baru. Pilih dari 14 efek suara, buat suara Anda sendiri, dan putar klip WAV, MP3, OGG, atau FLAC. Bagikan suara dan soundboard Anda, atau ambil buatan pengguna lain. Semua audio diproses lokal tanpa akun. Internet hanya diperlukan untuk berbagi, paket klip, dan pembaruan.

Sebelum memasang, baca [Kebijakan Privasi / Privacy Policy](PRIVACY.md) dan [Ketentuan Layanan / Terms of Service](TERMS.md). Keduanya tersedia tanpa internet di bagian bawah **Pengaturan → Umum**.

**Dengan kabel virtual, mikrofon bisa menyala otomatis saat aplikasi dibuka dan tetap aktif setelah jendela ditutup.** Matikan **Mic Input** atau keluar dari aplikasi untuk menghentikannya.

[Unduh versi terbaru dari GitHub Releases](https://github.com/hajir-dev/voicerust/releases/latest) (memerlukan akses repo privat)

## Pembaruan

Mulai v0.24.1, VoiceRust memeriksa CDN saat dibuka. Buka **Pengaturan → Umum → Pembaruan** untuk memeriksa kembali. Pengunduhan dan pemasangan memerlukan tindakan Anda. Pembaruan di dalam aplikasi tidak memerlukan akun GitHub.

## Mulai di Windows

1. Unduh dan jalankan `VoiceRust-Setup-<versi>.exe`. Untuk Discord, OBS, atau gim, pasang juga [VB-CABLE](https://www.vb-cable.com), perangkat audio virtual donationware dari VB-Audio. Mulai ulang Windows lalu pilih **VoiceRust** sebagai mikrofon di aplikasi tujuan.
2. Klik ikon gerigi untuk membuka **Settings**. Di **Settings → Audio**, pilih mikrofon dan headphone. Bahasa dapat diganti di **Settings → General**. **Mic Input** menyala otomatis jika VB-CABLE terpasang.
3. Pilih efek di **Voice Effects**. Gunakan **Voice Changer** untuk mengaktifkan atau menonaktifkannya.
   Untuk membuat suara sendiri, buka **Voice Forge → New voice**. Mode **Simple** memakai sepuluh slider. Mode **Advanced** merangkai hingga 15 dari 20 efek dengan semua kontrolnya. [Panduannya di sini](PANDUAN.md#voice-forge).
   Klik ikon bagikan di **Voice Forge** atau **Soundboard** untuk mengirimnya ke semua pengguna. Buka **Library → Voices** atau **Soundboards** untuk mengambil buatan orang lain.
4. Di **Soundboard**, klik slot kosong untuk memilih klip. Setiap profil dimulai dengan 10 slot. Gunakan **Add slot** untuk menambah slot dan atur volume tiap klip langsung di kartunya.

Secara bawaan, tombol **X** menyembunyikan VoiceRust ke tray dan mikrofon yang aktif tetap menyala. Klik kanan ikon tray untuk keluar, atau matikan **Settings → General → Run in background**.

Aktifkan **Settings → General → Run on startup** agar VoiceRust terbuka saat Anda masuk ke Windows.

## Mulai di macOS

1. Pasang [BlackHole 2ch](https://existential.audio/blackhole/), perangkat audio virtual gratis, atau jalankan `brew install blackhole-2ch`. Lewati langkah ini jika hanya ingin mendengar suara sendiri atau memutar klip.
2. Unduh dan buka `VoiceRust-<versi>.dmg`, untuk Apple Silicon dan Intel. Seret **VoiceRust** ke **Applications**.
3. Buka VoiceRust. macOS memblokirnya saat pertama dibuka karena belum dinotarisasi Apple. Buka **System Settings → Privacy & Security**, lalu pilih **Open Anyway**. Izinkan akses mikrofon saat diminta.
4. Di Discord, OBS, atau gim, pilih **BlackHole 2ch** sebagai mikrofon.

Tombol merah menyembunyikan jendela dan mikrofon yang aktif tetap menyala. Buka kembali lewat Dock atau ikon di bar menu. Tekan Cmd+Q untuk keluar.

## Build

Di macOS, pasang Rust stable dan Xcode Command Line Tools. Jalankan `./build.sh` untuk menguji dan membuat aplikasi, atau `./package.sh` untuk membuat `VoiceRust.app` dan berkas `.dmg` di `dist/`.

Di Windows, gunakan Rust stable dan PowerShell. Jalankan `./build.ps1` untuk menguji dan membuat aplikasi, atau `./package.ps1` untuk membuat installer di `dist/`.

## Lisensi

Kode VoiceRust dirilis di bawah [Lisensi MIT](LICENSE). Pustaka pihak ketiga, VB-CABLE, dan klip unduhan tidak termasuk dan tetap mengikuti hak atau lisensinya masing-masing.

Untuk laporan hak cipta, hubungi notejir@gmail.com.

[Panduan lengkap](PANDUAN.md) · [Lisensi pustaka](assets/THIRD-PARTY.txt)
