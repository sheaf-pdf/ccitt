# ccitt

[![Crates.io](https://img.shields.io/crates/v/ccitt.svg)](https://crates.io/crates/ccitt)
[![Documentation](https://docs.rs/ccitt/badge.svg)](https://docs.rs/ccitt)
[![CI](https://github.com/sheaf-pdf/ccitt/actions/workflows/ci.yml/badge.svg)](https://github.com/sheaf-pdf/ccitt/actions/workflows/ci.yml)
[![MSRV](https://img.shields.io/badge/rustc-1.88+-blue.svg)](https://github.com/sheaf-pdf/ccitt)
[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)

Pure-Rust, `#![no_std]` (`alloc`), safe (`unsafe`-free) encoder and decoder for **ITU-T T.4 (Group 3)** and **ITU-T T.6 (Group 4)** fax compression, with container-free helpers for TIFF and PDF.

- **T.4 / T.6 codings:** Group 4, Group 3 1D (Modified Huffman), and Group 3 2D mixed, in MSB- or LSB-first byte order (`FillOrder = 1 / 2`). Uncompressed mode is recognized and refused, not decoded or written.
- **TIFF & PDF helpers:** `ccitt::tiff` maps TIFF 6.0 / Class F tags (`Compression` 2/3/4, `T4Options`, `T6Options`, `FillOrder`, `Photometric`); `ccitt::pdf` maps ISO 32000-2 `/DecodeParms` and matches PDFium (`Reading::Pdfium`).
- **Streaming & reuse:** row-by-row `Encoder` / `Decoder`, zero-allocation strip reuse (`Scratch`), and direct G3 → G4 transcoding (`Encoder::push_row`).
- **Built for untrusted input:** configurable output and working-memory caps (`Limits`), worst-case size bounds (`max_encoded_len`), fault reporting (`Sink`), and a single dependency (`thiserror`).

## Usage

Pixels are packed 1 bit per pixel (leftmost pixel in bit `0x80` of each byte) with explicit `Polarity`.

### TIFF (`ccitt::tiff`)

```rust
use ccitt::tiff::{Compression, FillOrder, T4Options, TiffParams};
use ccitt::{decode, encode};

let pixels = [0b0000_0000, 0b0011_1100]; // two 8-pixel rows
let strip = TiffParams::new(Compression::Group3, 8)
    .with_rows(2)
    .with_t4_options(T4Options::TWO_DIMENSIONAL | T4Options::FILL_BITS)
    .with_fill_order(FillOrder::LsbToMsb);

let (params, options) = strip.to_decode().unwrap();
let mut coded = Vec::new();
encode(&pixels, &params, &mut coded).unwrap();
assert_eq!(decode(&coded, &params, &options).unwrap(), pixels);
```

### PDF `/CCITTFaxDecode` (`ccitt::pdf`)

```rust
use ccitt::pdf::DecodeParms;
use ccitt::{Options, Params, Reading, decode, decode_into, encode};

let pixels = [0b0000_0000, 0b0011_1100, 0b1111_0000];
let parms = DecodeParms { k: -1, columns: 8, rows: 3, black_is_1: true, ..Default::default() };

let params = Params::from(parms);
let mut coded = Vec::new();
encode(&pixels, &params, &mut coded).unwrap();
assert_eq!(decode(&coded, &params, &Options::DEFAULT).unwrap(), pixels);

// Or match PDFium's reading:
let pdfium = parms.pdfium_params(8, 3).unwrap();
let opts = Options::for_params(&pdfium).with_reading(Reading::Pdfium);
let mut out = Vec::new();
decode_into(&coded, &pdfium, &opts, &mut out).unwrap();
assert_eq!(out, pixels);
```

### Multi-Strip Reuse & Transcoding (`Scratch`, `Encoder::push_row`)

```rust
use ccitt::tiff::{Compression, TiffParams};
use ccitt::{Encoder, Options, Params, Polarity, Scratch, decode};

let (s0_px, s1_px) = ([0x3c, 0x0f, 0x3c, 0x0f], [0xf0, 0x00, 0x00, 0xf0]); // 16x2 strips
let (mh_params, mh_opts) = TiffParams::new(Compression::ModifiedHuffman, 16)
    .with_rows(2)
    .to_decode()
    .unwrap();

let mut scratch = Scratch::new();
let (mut s0, mut s1) = (Vec::new(), Vec::new());
scratch.encode(&s0_px, &mh_params, &mut s0).unwrap();
scratch.encode(&s1_px, &mh_params, &mut s1).unwrap();

// Transcode both Modified Huffman strips into one Group 4 stream without repainting:
let mut g4 = Vec::new();
let mut enc = Encoder::new(&Params::group4(16, Polarity::BlackIs1).with_rows(4)).unwrap();
for strip in [&s0, &s1] {
    let mut dec = scratch.decoder(strip, &mh_params, &mh_opts).unwrap();
    while let Some(row) = dec.next_row() {
        enc.push_row(&row, &mut g4).unwrap();
    }
    assert!(dec.finish().is_complete());
}
let written = enc.finish(&mut g4).unwrap();
assert_eq!(decode(&g4, &written, &Options::DEFAULT).unwrap(), [s0_px, s1_px].concat());
```

## Untrusted Input

- **Memory caps:** `Limits::output` (256 MiB default) and `Limits::working` (16 MiB default) bound decoded output and internal buffers; tighten to known dimensions with `Options::for_params`.
- **Encoder bounds:** call `max_encoded_len(&params, rows)` to size or reject output buffers before encoding.
- **Fault sinks:** pass `&mut ()` or `&mut Option<Fault>` instead of unbounded `Vec<Fault>` on untrusted streams.
- **Uncompressed mode:** T.4/T.6 uncompressed extensions are recognized and reported (`FaultKind::Uncompressed` / `Refused::Format`), not decoded.

### Hazards

Known, and the caller's to bound:

- **Damaged-row recovery can read past the block:** with `Options::damaged_rows` above `0`, a damaged Group 3 row is skipped to the next EOL, wherever it is in the bytes given. Pass the strip's or stream's own bytes alone, or an EOL in what follows them (the rest of a file) can be read as a row.
- **`Reading::Pdfium` promises less:** no fault ends its decode. A damaged row is painted as far as it got and the next one read, so `End::Rows` says that the rows stated were drawn, as PDFium draws them, not that they were sound (the faults sent to the `Sink` say that). And it reports no fault where PDFium checks nothing (missing EOLs, the end-of-block code, the mixed coding's first-row tag), so even `decode`'s `Ok` says less than under `Reading::Strict`, the default and the reading to judge a stream by.
- **The encoder's memory isn't capped:** `Encoder` and `encode` take no `Limits`. They hold the changes of color of the row above and of the row being coded, 8 bytes a change, up to 64 times a row's packed bytes for a row whose every pixel changes color. Bound the widths you encode.

See the [API documentation](https://docs.rs/ccitt) for full reference details, damaged-row recovery (`DamagedRowPolicy`), and reading differences (`Strict`, `Tiff`, `Pdfium`), [COMPARISON.md](https://github.com/sheaf-pdf/ccitt/blob/main/COMPARISON.md) for a feature and benchmark comparison with `fax` and `hayro-ccitt`, and [SECURITY.md](https://github.com/sheaf-pdf/ccitt/blob/main/SECURITY.md) for reporting vulnerabilities privately and what's in scope.

## MSRV

The minimum supported Rust version is **1.88** (verified in CI for both host and `#![no_std]` `thumbv6m-none-eabi` builds). MSRV increases are kept conservative and treated as a minor version bump.

## License

Licensed under either of Apache License, Version 2.0 ([LICENSE-APACHE](https://github.com/sheaf-pdf/ccitt/blob/main/LICENSE-APACHE)) or MIT license ([LICENSE-MIT](https://github.com/sheaf-pdf/ccitt/blob/main/LICENSE-MIT)) at your option.
