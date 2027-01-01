<img src="assets/logo.png" width="96" alt="Logo VoiceRust">

# VoiceRust 0.25.0

Aplikasi Windows x64 dan macOS berbasis Rust. Panduan ini ditulis untuk Windows. Perbedaan di Mac ada di bagian [macOS](#macos). Pengolahan suara dan pemutaran klip berjalan lokal tanpa akun atau koneksi internet. Internet hanya dipakai untuk berbagi, paket klip, dan pembaruan. Jika Anda memilih berkas di folder jaringan atau layanan awan, sistem bisa mengakses jaringan.

## Paket klip

Buka **Soundboard → Unduh 100 klip**. Paket berisi 10 profil dengan 10 klip per profil. Buka daftar profil untuk memilih kategori. Gunakan panah halaman untuk melihat kategori berikutnya.

- **01 Meme**, **02 Reaksi**, **03 Tawa**, **04 Obrolan**, **05 Hewan**
- **06 Kartun**, **07 Game**, **08 Efek**, **09 Digital**, **10 Eksplisit** (bahasa kasar)

Pilih tombol unduh di aplikasi resmi VoiceRust tanpa login atau aktivasi perangkat. Jika unduhan gagal, periksa koneksi dan versi aplikasi. [Panduan pengelolaan server](deploy/clips/README.md).

VoiceRust mengambil paket melalui HTTPS dari `cdn.finty.space`, memeriksa SHA-256 sumber, memangkas jeda awal dan akhir, lalu menyimpan WAV dengan batas puncak sampel sekitar −12 dBFS. Volume profil awal 45%.

Folder `Clips/Popular 100` berada di sebelah `settings.json`. Jika paket sudah diunduh dengan versi lama, folder `Popular 100` yang lama tetap dipakai. Paket lokal yang lengkap ditambahkan saat aplikasi dibuka tanpa mengunduh ulang. Profil lama tetap ada. Menghapus profil tidak menghapus berkas WAV. Untuk memulihkan profil yang dihapus, tekan tombol unduh lagi. Klip lokal yang masih tersedia dipakai kembali. Untuk menghapus seluruh paket, hapus profil terkait dan folder `Popular 100`.

Klip berasal dari pihak ketiga. Periksa hak penggunaan sebelum menyiarkan atau membagikan ulang. Pemegang hak cipta dapat meminta penghapusan klip lewat notejir@gmail.com. Lihat [Ketentuan Layanan](TERMS.md).

## Pembaruan aplikasi

1. VoiceRust memeriksa rilis stabil di cdn.finty.space saat dibuka. Jika ada versi baru, catatan rilis muncul otomatis.
2. Buka **Pengaturan → Umum → Pembaruan** untuk memeriksa kembali atau melihat catatan versi terpasang secara offline.
3. Jika ada versi baru, baca catatan perubahan dan klik **Unduh**. Klik **Nanti** untuk kembali ke aplikasi selama unduhan berjalan. Buka kembali **Versi baru** setelah selesai. Unduhan yang belum dipasang hanya berada di memori sampai aplikasi keluar.
4. VoiceRust memeriksa ukuran dan SHA-256 berkas terhadap metadata bertanda tangan digital. Di Windows, klik **Pasang pembaruan**, lalu konfirmasi di pemasang. Audio akan berhenti saat aplikasi ditutup. Buka VoiceRust kembali setelah instalasi. Di Mac, klik **Buka DMG**, keluar dari VoiceRust, lalu seret aplikasi ke Applications dan ganti versi lama.
5. Setelah selesai, berkas pemasang dapat dihapus dari folder `updates` di sebelah `settings.json`. Lokasi berkas pengaturan ada di [Kebijakan Privasi](PRIVACY.md).

Pengguna v0.24.0 dan versi sebelumnya perlu memasang versi baru sekali dari [GitHub Releases](https://github.com/hajir-dev/voicerust/releases/latest) dengan akun yang memiliki akses repo privat. Mulai v0.24.1, pembaruan tidak memerlukan akun GitHub.

## Pasang

Baca [Kebijakan Privasi](PRIVACY.md) dan [Ketentuan Layanan](TERMS.md) sebelum memasang. Di aplikasi, buka **Pengaturan → Umum**, lalu pilih **Kebijakan Privasi** atau **Ketentuan Layanan** di bagian bawah. Pada antarmuka Inggris, buka **Settings → General**, lalu pilih **Privacy Policy** atau **Terms of Service**.

Dengan VB-CABLE atau BlackHole, mikrofon bisa menyala otomatis, termasuk saat masuk ke sistem. Menutup jendela biasanya tidak mematikan mikrofon. Matikan **Mic Input** atau keluar sepenuhnya. Aplikasi lain yang memakai kabel virtual bisa merekam atau menyiarkan suara Anda.

1. Jalankan `VoiceRust-Setup-0.25.0.exe` lalu tekan **Pasang**. Tidak perlu hak admin.
2. Buka VoiceRust dari Start Menu atau pintasan di desktop.
3. Untuk memperbarui, jalankan installer versi baru. Pengaturan dan slot tetap tersimpan.
4. Untuk mencopot, buka Settings, Apps, Installed apps. Pengaturan dipertahankan kecuali Anda mencentang penghapusannya. Berkas suara tidak dihapus.

Installer belum ditandatangani secara digital, jadi Windows SmartScreen dapat menampilkan peringatan. Program dipasang di `%LOCALAPPDATA%\Programs\VoiceRust`. Opsi baris perintah: `/S` tanpa jendela, `/NODESKTOP` tanpa pintasan desktop, `/D=folder` untuk lokasi lain, `/CABLE` untuk ikut memasang VB-CABLE saat tanpa jendela.

## Mulai otomatis

Aktifkan **Settings → General → Run on startup** atau **Pengaturan → Umum → Jalankan saat Windows dimulai** untuk membuka VoiceRust saat Anda masuk ke Windows. Opsi ini berlaku untuk akun Windows Anda dan secara bawaan nonaktif. Matikan opsi yang sama untuk membatalkan. Jika VB-CABLE terpasang, mikrofon dapat aktif saat aplikasi terbuka.

## Berjalan di latar belakang

Secara bawaan, tombol **X** atau **Alt+F4** menyembunyikan jendela ke tray Windows. Audio dan pintasan tetap berfungsi. Mikrofon yang menyala tetap aktif. Klik ikon VoiceRust untuk membuka kembali jendela atau klik kanan dan pilih **Keluar dari VoiceRust** untuk berhenti sepenuhnya.

Matikan **Pengaturan → Umum → Jalankan di latar belakang** agar menutup jendela langsung menghentikan aplikasi. Pilihan ini tersimpan otomatis.

## Bahasa dan profil

Bahasa awal adalah English. Pilih **Settings → General → Bahasa Indonesia** untuk menggantinya. Pilihan tersimpan otomatis. Klik baris perangkat untuk memilih masukan atau keluaran. Gunakan panah untuk melihat perangkat lain dan ikon putar untuk memuat ulang daftar.

Di **Soundboard**, pilih **Baru**, ketik nama, lalu tekan Enter. Pilih profil dari daftar di panel kanan. Gunakan ikon pensil untuk mengubah namanya. Pilih **Hapus profil**, periksa nama, lalu pilih **Hapus** atau **Batal**. Penghapusan hanya menghapus data profil, termasuk slot dan pintasan klip. Berkas audio tetap tersimpan. Setidaknya satu profil harus tetap ada. Setiap profil dimulai dengan 10 slot. Gunakan **Tambah slot** di samping slot terakhir untuk menambahnya. Setiap klip memiliki volume dan pintasan sendiri. Profil Bawaan memuat slot lama. Berpindah profil menghentikan klip yang sedang dimainkan. Pintasan sistem tetap berlaku di semua profil. Penambahan klip dari Pustaka mengisi profil aktif.

## Cara mencoba

1. Klik ikon gerigi di kanan atas untuk membuka **Pengaturan**. Pilih mikrofon fisik di **INPUT** dan headphone di **OUTPUT**. Mulai dengan volume kecil untuk menghindari feedback.
2. Pilih salah satu dari 14 efek di **Voice Effects**. Aktifkan **Mic Input**. **Voice Changer** menyalakan atau melewati efek dan EQ. Slider Bass, Middle, Treble, dan Mix tersimpan per efek. Volume di bar bawah berlaku untuk semua efek. Gunakan kotak pencarian untuk mencari nama atau deskripsi efek, misalnya **derau** dalam bahasa Indonesia. Panel atas menampilkan efek pilihan, level input mikrofon, dan kontrol nada. Klik bintang di samping nama efek pada panel ini untuk menyimpan atau melepas favorit.
3. Buka **Library** dan tekan ikon folder untuk memakai folder klip Anda sendiri. Lihat bagian di bawah.
   Buka **Soundboard** untuk memutar klip. Gulir untuk melihat slot lain. Gunakan ikon putar, jeda, dan stop untuk mengontrol pemutaran. Klik slot kosong untuk memilih berkas langsung. **Hapus** mengosongkan slot tanpa menghapus berkas. Soundboard tetap bisa dipakai saat mic mati.
4. Agar Discord, gim atau OBS mendengar VoiceRust, ikuti bagian VB-CABLE di bawah.
5. Mengganti perangkat menghentikan audio. Pengaturan disimpan di `%LOCALAPPDATA%\VoiceRust\settings.json` termasuk lokasi berkas klip. Audio tidak direkam ke disk.

### Saat perangkat terputus

Jika mikrofon atau kabel virtual terputus, tombol **Mikrofon** menampilkan **TUNGGU**. VoiceRust mencari perangkat yang sama setelah 1, 2, 4, 8, lalu setiap 15 detik, dan **menyalakan mikrofon lagi saat perangkat itu kembali**. VoiceRust tidak berpindah ke mikrofon atau speaker lain. Klik **Mikrofon** saat masih menunggu untuk membatalkan.

Jika hanya headphone yang terputus, suara Anda tetap masuk ke program lain. Saat headphone kembali, suara terputus sejenak karena audio dimulai ulang. Klip yang sedang diputar ditunggu sampai selesai.

### Menumpuk klip

Secara bawaan, klip baru menghentikan klip sebelumnya. Aktifkan **Tumpuk klip** di panel kanan **Soundboard** agar beberapa klip berbunyi bersamaan, maksimal 16. Klip ke-17 menggantikan yang paling lama. Memutar slot yang sama lagi akan menumpuknya juga. Volume tetap diatur per klip, sedangkan jeda dan stop berlaku untuk semua klip.

Jika gabungan klip dan suara Anda terlalu keras, VoiceRust menurunkannya sebentar agar tidak pecah. Suara yang masih dalam batas tidak diubah.

### Klip di memori

Klip di profil aktif dimuat ke memori di latar belakang, maksimal 64 MB, sehingga disk yang lambat tidak memutus suaranya. Klip yang belum dimuat, lebih dari 60 detik, atau tidak muat tetap diputar langsung dari berkas. Berkas yang hanya tersedia di layanan awan tidak diunduh otomatis. Jika berkas berubah, VoiceRust memuatnya lagi.

## Dipakai sebagai mikrofon di program lain

Program lain mendengar VoiceRust lewat VB-CABLE, kabel audio virtual dari VB-Audio. VB-CABLE adalah donationware, semua partisipasi disambut di [www.vb-cable.com](https://www.vb-cable.com).

1. Di installer VoiceRust, biarkan **Pasang mikrofon virtual VoiceRust (VB-CABLE)** tercentang. Pilihan ini hanya muncul bila installernya memuat paket VB-CABLE dan kabelnya belum terpasang. Windows meminta izin admin.
2. Mulai ulang komputer. VB-CABLE membutuhkannya untuk menyelesaikan pemasangan.
3. Buka VoiceRust. Mikrofon fisik, kabel dan headphone dipilih otomatis satu kali. Mikrofon virtualnya diberi nama "VoiceRust (VB-Audio Virtual Cable)" dan **MIC INPUT** menyala.
4. Di program lain, pilih mikrofon **VoiceRust**. Buka ulang programnya bila nama lama masih tampil.

Bila program lain tidak mendengar apa pun, pastikan **MIC INPUT** di bar bawah menyala.

VoiceRust mengganti label mikrofon dan perangkat pemutaran VB-CABLE di Windows. Pilih headphone atau speaker fisik untuk mendengarkan suara Windows. Drivernya tetap VB-CABLE dan nama VB-Audio sengaja dibiarkan terlihat, sesuai syarat distribusinya. Mencopot VoiceRust mengembalikan label aslinya dan tidak mencopot VB-CABLE.

**Keluaran** menentukan perangkat lokal. Dengan VB-CABLE, klip juga masuk ke kabel. Jika perangkat lokal dipilih, **Klip ikut output sistem** memakai speaker atau headphone bawaan sistem untuk klip saja. Matikan opsi ini agar klip mengikuti perangkat pilihan Anda. Pilihan **Mati** menonaktifkan keluaran lokal. **Monitor mic** menambahkan suara Anda ke perangkat pilihan dan mati secara bawaan. Tanpa VB-CABLE, suara hanya keluar di perangkat lokal.

## macOS

Fungsi dan tampilannya sama dengan versi Windows. Perbedaannya:

| | Windows | macOS |
|---|---|---|
| Mikrofon virtual | VB-CABLE, ikut di installer | [BlackHole 2ch](https://existential.audio/blackhole/), dipasang terpisah |
| Nama mikrofon di program lain | VoiceRust | BlackHole 2ch |
| Pengaturan | `%LOCALAPPDATA%\VoiceRust` | `~/Library/Application Support/VoiceRust` |
| Saat jendela ditutup | Ikon di tray | Ikon di bar menu dan Dock |
| Keluar | Klik kanan ikon tray | Cmd+Q atau menu ikon di bar menu |
| Pintasan | Ctrl, Alt, Shift | Ctrl, Option, Shift, dan Cmd sebagai tambahan |
| Mulai otomatis | Registry akun Anda | `~/Library/LaunchAgents/com.voicerust.app.plist` |

- VoiceRust meminta akses mikrofon saat mikrofon pertama kali dinyalakan. Bila ditolak, izinkan di **System Settings → Privacy & Security → Microphone**.
- VoiceRust tidak meminta izin Accessibility atau Input Monitoring. Pintasan global memakai hot key bawaan macOS.
- F1–F12 biasanya mengatur kecerahan dan volume. Tekan bersama **fn**, atau ubah di **System Settings → Keyboard**.
- Bila BlackHole menjadi keluaran bawaan macOS, suara sistem tidak terdengar. **Settings → Audio** menampilkan peringatan.
- Mikrofon AirPods menurunkan kualitas suara AirPods karena batasan Bluetooth. Pilih mikrofon Mac di **Input** untuk suara yang lebih jernih.
- Pindahkan aplikasi ke **Applications** sebelum menyalakan **Run on startup**. Matikan opsi itu sebelum menghapus aplikasi.

Unduhan VoiceRust memakai tanda tangan lokal. macOS memblokirnya saat pertama dibuka karena belum dinotarisasi Apple. Buka **System Settings → Privacy & Security**, lalu pilih **Open Anyway**. Agar unduhan terbuka tanpa langkah ini, isi `CODESIGN_IDENTITY` dengan sertifikat Developer ID, lalu lakukan notarisasi. Dengan tanda tangan lokal, macOS dapat meminta izin mikrofon lagi setelah tiap build.

## Efek suara

| Efek | Karakter |
|---|---|
| Natural | Suara asli, hanya EQ |
| Clean | Suara bersih untuk bicara: tanpa derau, volume rata, lebih jelas |
| Robot, Radio, Echo, Distortion | Modulasi logam, suara radio, gema berulang, suara pecah |
| Bass, Monster | Nada lebih rendah. Monster paling rendah dan sedikit serak |
| Helium, Chipmunk | Nada lebih tinggi. Chipmunk paling tinggi |
| Underwater | Teredam dan bergoyang |
| Cave | Gaung ruangan besar |
| Alien | Bergetar dengan warna logam |
| Cyborg | Suara mesin bernada tetap, lewat vocoder 12 pita |

### Clean

Urutannya penyaring dengung di bawah 80 Hz, peredam derau RNNoise, EQ, perata volume, lalu pembatas puncak. **Noise Reduction** mengatur derau, **Leveling** menyamakan suara pelan dan keras, **Clarity** menambah kejelasan, dan **Mix** mencampur suara asli. Clean menambah jeda sekitar 20 milidetik. Derau tetap seperti kipas dan dengung teredam paling baik. Desis yang sangat keras hanya sebagian.

Semua efek dihitung di komputer ini. Hanya Clean yang memakai jaringan saraf kecil, yaitu RNNoise. Cyborg mengikuti semua suara yang masuk, jadi suara latar ikut berubah. `cargo run --release --example render_effects -- masukan.wav folder` merender satu berkas dengan semua efek, titik awal suara kustom, dan tiap efek lanjutan.

## Voice Forge

**Voice Forge** adalah tempat membuat suara kustom. Buka tab itu, lalu pilih **Suara baru**. Suara langsung dipakai dan setiap perubahan langsung terdengar selama **Mikrofon** dan **Pengubah suara** aktif. Nyalakan **Monitor mic** untuk mendengar hasilnya sendiri. Semua perubahan tersimpan otomatis, maksimal 40 suara.

Suara kustom juga muncul di halaman **Efek Suara**. Jika kartunya lebih dari 15, gunakan panah halaman. Klik kanan kartunya atau klik ikon keyboard di editor untuk memberi pintasan. Ikon lain di editor mengganti nama, menduplikat, menyimpan ke berkas, dan menghapus suara. Klik gambarnya untuk memilih gambar lain.

### Mode Simpel

Pilih **Titik awal**, lalu geser sepuluh slider: Nada, Ukuran tubuh, Warna suara, Robot, Geraman, Radio, Getaran, Napas, Gema ulang, dan Ruangan. **Nada** dan **Ukuran tubuh** terpisah, jadi suara bisa lebih tinggi tanpa terdengar seperti tupai. **Hapus derau mikrofon** membersihkan suara sebelum efek lain.

### Mode Lanjutan

Mode ini dimulai dari hasil mode Simpel, lalu membuka setiap efek dan kontrolnya. Suara melewati efek dari atas ke bawah. Klik titik di depan nama untuk mematikan satu efek, dan gunakan panah untuk mengubah urutan. Satu jenis efek boleh dipakai beberapa kali.

| Kelompok | Efek |
|---|---|
| Kebersihan | Reduksi derau, Gerbang derau, Penjinak desis, Kompresor |
| Warna | Ekualiser 6 pita, Filter dengan LFO, Distorsi, Bit crusher |
| Nada | Nada & forman (termasuk auto-tune, intonasi, vibrato, dan serak), Harmoni 3 suara, Vibrato |
| Mesin | Vocoder 4–32 pita, Modulator cincin |
| Gerakan | Chorus, Flanger, Phaser, Tremolo |
| Ruang | Gema ulang, Gema ruang, Napas & derau |

- Putar roda mouse di atas slider untuk langkah halus. Klik kanan slider untuk mengembalikan nilai awalnya.
- Ekualiser, Filter, Gerbang derau, Kompresor, dan Distorsi menampilkan grafik dari pengaturannya.
- **Jeda tambahan** menunjukkan keterlambatan dari efek yang aktif: 20 milidetik untuk Reduksi derau, serta 24 milidetik untuk Nada & forman atau Harmoni. Efek lain tidak menambah jeda.
- Kembali ke mode Simpel tidak menghapus rangkaian Lanjutan. Suara memakai mode yang sedang dipilih. **Salin Simpel** mengganti rangkaian Lanjutan dengan hasil slider Simpel setelah Anda mengklik dua kali.

### Menyimpan ke berkas

Ikon disket menyimpan suara sebagai berkas `.vrvoice`. Pilih **Impor** untuk membukanya di komputer lain, termasuk antara Windows dan Mac. Berkas hanya berisi nama, gambar pilihan, dan pengaturan efek, tanpa rekaman atau pintasan. Untuk mengirimnya ke semua pengguna, lihat [Berbagi](#berbagi).

## Berbagi

Anda bisa mengirim suara Voice Forge dan profil Soundboard ke semua pengguna VoiceRust tanpa membuat akun.

### Mengirim

1. Klik ikon bagikan di **Voice Forge**, atau di panel profil **Soundboard**.
2. Isi nama yang dilihat orang lain. Nama ini diingat untuk kiriman berikutnya.
3. Setujui [ketentuannya](TERMS.md), lalu pilih **Bagikan**.

Suara langsung tampil untuk semua orang. Profil Soundboard tampil setelah ditinjau, karena berisi audio. Bagikan hanya klip yang boleh Anda sebarkan.

- Satu profil boleh berisi maksimal 24 klip, 30 detik per klip, dan 20 MB total. Nama klip ikut dikirim. Lokasi folder, tag MP3, dan pintasan tidak.
- Profil dari paket 100 klip tidak perlu dibagikan, karena semua orang sudah bisa mengunduhnya.
- Batasnya 10 kiriman per hari dan 50 kiriman total. Isi yang sama persis tidak bisa dikirim dua kali.
- **Pustaka → Kiriman saya** menampilkan status kiriman dan tombol **Berhenti membagikan**. Salinan yang sudah diambil orang lain tetap ada.
- Kepemilikan kiriman tersimpan di berkas `share.key` di sebelah `settings.json`. Cadangkan berkas ini. Tanpa berkas itu, Anda tidak bisa menghapus kiriman sendiri.

### Mengambil buatan orang lain

Buka **Pustaka**, lalu pilih **Suara** atau **Soundboard**. Cari berdasarkan nama, pembuat, atau nama klip. Ikon panah atas-bawah mengurutkan dari yang paling banyak dipakai.

- **Coba langsung** memakai suara itu sementara tanpa menambahkannya. Jika mikrofon menyala, orang lain juga mendengarnya.
- **Tambah ke Voice Forge** menyimpan salinan yang bebas Anda ubah.
- **Tambah ke Soundboard** mengunduh klipnya sebagai profil baru. Klip disimpan di `Clips/Shared` di sebelah `settings.json`, dan volumenya dibatasi agar tidak mengagetkan.
- **Laporkan** memberi tahu pengelola tentang kiriman yang kasar, melanggar hak cipta, atau rusak.

VoiceRust baru menghubungi server saat Anda membuka salah satu halaman itu atau mengirim sesuatu. [Panduan pengelolaan server](deploy/share/README.md).

## Library

**Klip saya** menampilkan klip dari folder Anda sendiri.


- Library menampilkan WAV, MP3, OGG Vorbis dan FLAC dari folder terpilih beserta subfoldernya, sampai kedalaman 8 dan maksimum 5.000 klip. Berkas hanya dibaca, tidak disalin, dipindah atau diubah.
- Ketik di kotak pencarian untuk menyaring menurut nama klip atau subfolder. Ikon muat ulang membaca folder lagi setelah isinya berubah.
- **Preview** memutar klip hanya di OUTPUT Anda. Bila OUTPUT disetel **Mati**, klip diputar ke kabel dan lawan bicara dapat mendengarnya.
- **Tambah ke slot** mengisi slot kosong pertama. Slot menyimpan lokasi berkas, jadi klip yang dipindah atau dihapus perlu dipilih ulang.
- Sebelum folder dipilih, Library memakai `%LOCALAPPDATA%\VoiceRust\Sounds` bila ada. Folder itu berisi klip yang diimpor versi lama.
- Pengaturan 4 slot dari versi lama dibaca otomatis.

## Tombol pintas global

- Di **Settings → Keybinds**, klik **Add keybind** untuk mengatur Voice Changer, Mic Monitor, gema ruangan (Background effects), Mute, Bleep, atau Stop all sounds.
- **Push to** berlaku selama kombinasi ditahan. Bleep mengganti suara mikrofon dengan nada selama ditekan. Mute hanya membisukan mikrofon, sehingga klip tetap terdengar. **Activation sound alert** menyalakan bunyi Windows untuk pintasan sakelar.
- **Tahan untuk bicara** (Push to talk) membuka mikrofon hanya selama tombolnya ditahan, juga saat **Bisukan** aktif. Mikrofon menutup 150 milidetik setelah tombol dilepas. Pilih tombol di baris pertama untuk menyalakannya, lalu gunakan sakelar **Tahan untuk bicara** untuk mematikan atau menyalakannya lagi. Selama fitur ini mati, mikrofon terbuka terus seperti biasa.
- Di Windows, semua tombol boleh dipakai untuk bicara, misalnya V, dan tombol itu tetap sampai ke gim. Di Mac, tombolnya mengikuti aturan pintasan lain. **Tahan untuk membisukan** selalu lebih kuat. Fitur ini tetap bekerja saat **Pintasan global** dimatikan.
- Jika gim berjalan sebagai admin, Windows bisa menyembunyikan tombol dari VoiceRust sehingga mikrofon tetap tertutup. Jalankan gim tanpa admin.
- Di **Efek Suara**, klik kanan sebuah efek, lalu tekan kombinasi tombol. Tombolnya tampil di kartu efek. Pintasan ini memilih efek dan sekaligus menyalakan **Pengubah suara**. Pintasan efek berlaku di semua profil Soundboard.
- Di **Soundboard**, klik **Pintas** pada slot berisi, lalu tekan kombinasi tombol. Esc membatalkan dan Delete menghapus. Ikon stop menghentikan klip yang sedang diputar.
- F1–F24 dan tombol numpad boleh dipakai sendiri. Tombol lain membutuhkan Ctrl atau Alt. Selama VoiceRust terbuka, tombol terdaftar tidak sampai ke gim atau aplikasi lain, jadi pilih yang tidak dipakai di sana.
- Satu kombinasi hanya untuk satu aksi, efek, suara kustom, atau slot. Menetapkannya lagi akan memindahkan pintasan. Teks merah berarti kombinasi sedang dipakai aplikasi lain.
- Tombol slot kosong dilepas sampai slot diisi lagi. Sakelar **Pintasan global** di Soundboard dan **Global** di Keybinds mengatur semua pintasan sekaligus, kecuali **Tahan untuk bicara**.
- VoiceRust memakai `RegisterHotKey` dari Windows. Untuk **Tahan untuk bicara**, VoiceRust hanya memeriksa apakah tombol pilihan Anda dan tombol Ctrl, Alt, atau Shift sedang ditekan. Tidak ada perekaman keyboard. Sebagian gim dapat memblokir tombol pintas.

## Catatan teknis

VoiceRust menggunakan CPAL, antrean rtrb, Rodio dan nnnoiseless (port RNNoise, BSD-3-Clause). Mikrofon dan output berjalan dengan jam yang sedikit berbeda, jadi suara mikrofon disesuaikan maksimal 0,3% agar tidak putus. Cadangannya sekitar 25 milidetik. Bass, Helium, Monster dan Chipmunk memakai dua delay dengan crossfade, sehingga bisa menimbulkan artefak. Suara kustom memotong suara per getaran pita suara (PSOLA), sehingga nada dan forman bisa diubah terpisah.

## Build

Di macOS, jalankan `./build.sh` untuk menguji dan membuat `target/release/voicerust`, atau `./package.sh` untuk membuat `dist/VoiceRust.app` dan `.dmg`. Keduanya membutuhkan Rust stable dari rustup dan Xcode Command Line Tools. Hasil `package.sh` berjalan di Mac Apple Silicon dan Intel. Antarmuka memakai panggilan Win32 yang sama di kedua sistem. Versi macOS dari panggilan itu ada di `src/mac`.

Untuk Windows, gunakan Rust stable untuk Windows x64. Jalankan `./build.ps1` dari PowerShell. Build GNU membutuhkan binutils. Hasil `target/release/voicerust.exe` berjalan sendiri. Folder .tools hanya untuk pengembangan. `cargo test --release --locked` menjalankan pengujian lokal.

`./package.ps1` menjalankan tes, membangun aplikasi, lalu membuat installer di folder `dist`. Sumber installer ada di `installer`. Agar installer memuat VB-CABLE, simpan ZIP asli dari vb-audio.com tanpa diubah di `installer/vbcable`. [Halaman lisensi VB-Audio](https://vb-audio.com/Services/licensing.htm) mengizinkan penyertaan ini selama asal dan sifat donationware-nya disebutkan. Untuk pembagian di perusahaan atau lembaga, halaman itu meminta pembelian lisensi. Setelah mengubah logo di `assets/logo.svg` atau `assets/logo-small.svg`, jalankan `cargo run --release --example make_icon`. Ikon efek adalah model 3D buatan proyek ini. Untuk merendernya ulang, jalankan `blender -b --factory-startup -P assets/icons/render.py -- assets/icons 256 160`. Tambahkan nama ikon di belakangnya untuk merender sebagian.

Untuk menerbitkan rilis, ubah versi di `Cargo.toml`, `Cargo.lock` dan panduan ini, perbarui `assets/changes.md` (bahasa Inggris lalu pemisah `## Indonesia` dan terjemahannya) serta `assets/release-notes.md`, lalu push tag `v<versi>`. GitHub Actions menguji, membuat installer Windows dan `.dmg`, lalu menerbitkannya di halaman Releases. Push ke branch `release/<nama>` menjalankan langkah yang sama tanpa menerbitkan. Setelah rilis stabil terbit, [deployment CDN](deploy/updates/README.md) berjalan otomatis.

Lisensi pustaka ada di `assets/THIRD-PARTY.txt`. Setelah mengubah dependensi, jalankan `python assets/licenses.py`.
