# Contoh Bebek Duck Race

Folder ini berisi contoh gaya bebek untuk animasi duck race. Keempat gaya sudah
diterapkan di `frontend/src/lib/components/DuckSprite.svelte` sebagai prop `variant`
(`rubber`, `cartoon`, `flat`, `glossy`) dan dirotasi per peserta di
`DuckRace.svelte`.

## Isi

| File | Gaya | Varian di aplikasi | Aksesori contoh |
| --- | --- | --- | --- |
| `style-1-rubber.svg` | Bebek karet klasik, mengilap, nomor balap | `rubber` | — |
| `style-2-cartoon.svg` | Kartun outline tebal, mata besar | `cartoon` | Kacamata renang |
| `style-3-flat.svg` | Flat modern tanpa outline | `flat` | Topi rajut |
| `style-4-glossy.svg` | Glossy 3D dengan gradien dan kilau | `glossy` | Kacamata hitam |

Semua SVG sudah membawa animasi renang sendiri (naik-turun dan riak air), jadi bisa
dibuka langsung atau lewat galeri.

## Cara melihat

```bash
open duck-sample/index.html
```

Atau buka masing-masing SVG di browser.

## Penerapan di aplikasi

`DuckSprite.svelte` menerima prop `variant`; `DuckRace.svelte` merotasi varian, warna,
dan aksesori per peserta:

```ts
variant: ['rubber', 'cartoon', 'flat', 'glossy'][index % 4]
```

Warna tetap 8 pilihan dan aksesori tetap 7 pilihan, sehingga kombinasi bebek berbeda
sampai 56 peserta (batas arisan 50). Galeri ini menjadi acuan visual; file SVG di sini
tidak diimpor oleh aplikasi.

Setelah mengubah desain, verifikasi di desktop dan mobile, lalu jalankan
`npm run check` dan `npm run build`.
