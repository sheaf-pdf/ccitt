# Changelog

## 0.1.1 (2026-12-18)

- **Fuzz-only code under the crate's own cfg:** the code only the fuzz targets use (the hidden `ccitt::fuzz` module, the slow second encoder and decoder it holds the crate's own to, and the decoder's count of its own work) is compiled under `--cfg ccitt_fuzzing`, which the crate's own fuzz builds set, no longer under `--cfg fuzzing`. cargo-fuzz sets `--cfg fuzzing` on every crate it builds, so a project that fuzzes its own code and depends on `ccitt` no longer compiles that code into its build. The documented API is unchanged.
- **`Reading`'s doc corrected:** it said that `DecodeParms::pdfium_params` refuses an image height above `PDFIUM_MAX_DIMENSION`. It refuses one only where the height stands in for `/Rows` (`/Rows` `0` or above 65,535), as `pdfium_params`' own doc says; the code is unchanged.
- **Hazards documented:** the README, the crate docs and SECURITY.md name what's known and the caller's to bound: damaged-row recovery (`Options::damaged_rows` above `0`) can read a row from bytes after the block; under `Reading::Pdfium` no fault ends a decode, so `End::Rows` and `decode`'s `Ok` say less than under `Reading::Strict`; and the encoder's memory, 8 bytes a change of color in a row, up to 64 times a row's packed bytes, isn't capped (`Encoder::new`'s doc says so too). SECURITY.md's scope names them as known, beside how to report a vulnerability privately. The README no longer says the crate covers T.4 and T.6 in full: uncompressed mode is recognized and refused, not decoded.
- **crates.io categories:** `multimedia::images` and `multimedia::encoding`, beside `compression`, `encoding` and `no-std`.

## 0.1.0 (2026-12-06)

Initial release of `ccitt`, a `#![no_std]` (`alloc`), `#![forbid(unsafe_code)]` ITU-T T.4 (Group 3) and T.6 (Group 4) fax codec (MSRV: Rust 1.88).

- **Group 4 & Group 3 encoding and decoding:** whole-page (`encode`, `decode`, `decode_into`, `decode_into_with`, `scan`, `scan_with`), row-streaming (`Encoder`, `Decoder`, `Row`), and worst-case output sizing (`max_encoded_len`).
- **Reusable buffers & transcoding:** `Scratch` for zero-allocation multi-strip and tiled images, plus `Encoder::push_row` for direct Group 3 / MH → Group 4 transcoding without painting or change finding.
- **TIFF 6.0 & Class F (`ccitt::tiff`):** Compressions 2, 3, and 4, `T4Options`, `T6Options`, `FillOrder` (`BitOrder::{MsbFirst, LsbFirst}`), `Photometric` polarity conversion, `Reading::Tiff` strict Compression 2 framing, and configurable damaged-row recovery (`DamagedRowPolicy`, `Decoded::replaced`, `Decoded::max_consecutive_replaced`).
- **PDF `/CCITTFaxDecode` (`ccitt::pdf`):** ISO 32000-2 Table 11 `DecodeParms`, `Reading::Strict`, and `Reading::Pdfium` (matching PDFium as of chromium/8152, including `pdfium_params` and `pdfium_inline_params`).
- **Resource bounds & diagnostics:** explicit output and working memory caps (`Limits`, `Options`), non-panicking typed errors (`Refused`, `Unencodable`, `Error`), and streaming fault reporting (`Sink`, `Fault`, `FaultKind`). Uncompressed mode is recognized and reported (`FaultKind::Uncompressed` / `Refused::Format`), not decoded.
