# Changelog

## 0.1.0 (2026-12-06)

Initial release of `ccitt`, a `#![no_std]` (`alloc`), `#![forbid(unsafe_code)]` ITU-T T.4 (Group 3) and T.6 (Group 4) fax codec (MSRV: Rust 1.88).

- **Group 4 & Group 3 encoding and decoding:** whole-page (`encode`, `decode`, `decode_into`, `decode_into_with`, `scan`, `scan_with`), row-streaming (`Encoder`, `Decoder`, `Row`), and worst-case output sizing (`max_encoded_len`).
- **Reusable buffers & transcoding:** `Scratch` for zero-allocation multi-strip and tiled images, plus `Encoder::push_row` for direct Group 3 / MH → Group 4 transcoding without painting or change finding.
- **TIFF 6.0 & Class F (`ccitt::tiff`):** Compressions 2, 3, and 4, `T4Options`, `T6Options`, `FillOrder` (`BitOrder::{MsbFirst, LsbFirst}`), `Photometric` polarity conversion, `Reading::Tiff` strict Compression 2 framing, and configurable damaged-row recovery (`DamagedRowPolicy`, `Decoded::replaced`, `Decoded::max_consecutive_replaced`).
- **PDF `/CCITTFaxDecode` (`ccitt::pdf`):** ISO 32000-2 Table 11 `DecodeParms`, `Reading::Strict`, and `Reading::Pdfium` (matching PDFium as of chromium/8152, including `pdfium_params` and `pdfium_inline_params`).
- **Resource bounds & diagnostics:** explicit output and working memory caps (`Limits`, `Options`), non-panicking typed errors (`Refused`, `Unencodable`, `Error`), and streaming fault reporting (`Sink`, `Fault`, `FaultKind`). Uncompressed mode is recognized and reported (`FaultKind::Uncompressed` / `Refused::Format`), not decoded.
