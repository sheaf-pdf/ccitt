# Comparison with Prior Art (`fax` and `hayro-ccitt`)

This document compares **`ccitt` 0.1.0** against the two primary pure-Rust CCITT crates on crates.io: **`fax` 0.3.0** and **`hayro-ccitt` 0.5.0**—covering capabilities, the limitations that motivated building `ccitt`, and head-to-head benchmarks.

## Feature Matrix

| Capability | `ccitt` 0.1.0 | `hayro-ccitt` 0.5.0 | `fax` 0.3.0 |
|---|---|---|---|
| **License** | `MIT OR Apache-2.0` | `Apache-2.0 OR MIT` | `MIT` |
| **MSRV / Edition** | `1.88` / 2024 | `1.92` / 2024 | `1.71` / 2018 |
| **`#![no_std]` (+ `alloc`)** | Yes | Yes | No (`std` required) |
| **`unsafe` code** | Forbidden (`0` blocks) | Forbidden (`0` blocks) | Denied (`0` blocks) |
| **Runtime dependencies** | 1 (`thiserror`, no-std) | 0 | 0 (optional `fax_derive`) |
| **Group 4 (T.6)** | Encode & decode | Decode only | Encode & decode |
| **Group 3 1D (MH)** | Encode & decode (EOL & EOL-less) | Decode only | Decode only (EOL-framed only) |
| **Group 3 2D mixed (MR)** | Encode & decode | Decode only | Neither |
| **LSB-first (`FillOrder = 2`)** | Encode & decode | No | No |
| **TIFF 6.0 / Class F helpers** | `ccitt::tiff` (Compressions 2/3/4, `T4Options`, `T6Options`, `FillOrder`, `Photometric`, `Reading::Tiff`) | None | Minimal single-strip G4 wrapper (`tiff::wrap`) |
| **PDF `/DecodeParms` & PDFium** | `ccitt::pdf` + `Reading::Pdfium` (as of chromium/8152) | Filter flags only (no `/K`, polarity, or PDFium mode) | None |
| **Built-in packed-bit painter** | Yes (`decode`, `decode_into`, `Row::paint`) | No (emits `&[u32]` changes only) | No (`&[u32]` changes / per-pixel iterator) |
| **Explicit `Polarity`** | Yes (`BlackIs1` / `WhiteIs1`) | No | No |
| **Resource limits (`Limits`)** | Output cap + working-memory cap | None | None |
| **Fault diagnostics** | Typed `FaultKind` + row/bit offset + streaming `Sink` | 3-variant `DecodeError`, no location | `Option<()>` / 3-variant `DecodeError` (`"Decode Error"`) |
| **Damaged-row recovery** | Configurable total or consecutive budget (`DamagedRowPolicy`: 4 strategies) | Binary only (unlimited partial-white when `!strict`, none when `strict`) | None |
| **Cross-strip buffer reuse** | `Scratch` (works across varying widths/heights) | `DecoderContext` (fixed settings; cannot change strip `rows`/`columns`) | None |
| **Direct G3 → G4 transcoding** | Yes (`Encoder::push_row`, zero repainting) | N/A (decode-only) | No |
| **Worst-case encoded size** | `const fn max_encoded_len` (proved upper bound) | N/A (decode-only) | No |
| **Uncompressed mode** | Distinctly reported (`FaultKind::Uncompressed` / `Refused::Format`), not decoded | Undistinguished `InvalidCode` | G4 `Unsupported` (ignores 3 mode bits); G3 unhandled |

## Motivation: Gaps in Prior Art

`ccitt` was built for workloads that need **both encoding and decoding**, **strict TIFF and PDF framing**, and **hardened behavior on untrusted inputs**.

### 1. Incomplete Coding, Direction, and Bit-Order Coverage
- **`hayro-ccitt` is decode-only**—it cannot encode Group 4 or Group 3 streams, compute output size bounds, or transcode between codings.
- **`fax` encodes only Group 4** (always appending EOFB), does not support Group 3 2D mixed at all, and its Group 3 1D decoder takes no width parameter and requires EOL markers, making it unable to decode EOL-less TIFF Compression 2 (Modified Huffman) or PDF `/K 0` streams without EOLs.
- **Neither crate supports LSB-first bit order (`FillOrder = 2`)**, common in Class F fax TIFFs.
- **Neither crate provides TIFF 6.0 tag conversion or a PDFium compatibility reading** (for matching real-world PDF viewers on malformed streams and inline-image boundaries).

### 2. Untrusted-Input Safety and Resource Bounds
- **No amplification or working-memory caps:** A valid Group 4 stream can encode an all-white row in a single `1` bit (`V(0)`), expanding 4 KiB of `0xFF` into 32,768 rows. Neither `fax` nor `hayro-ccitt` bounds decoded output bytes or internal change-list memory:
  - In `hayro-ccitt`, `Decoder::push_row(&mut self, &[u32])` returns `()`, so a caller cannot even abort decoding early when `rows == 0` amplifies indefinitely.
  - In `fax`, `decode_g4(..., Some(height), ...)` unconditionally pads short/EOFB streams up to `height` callbacks (turning a 2-byte EOFB with untrusted `height` into billions of calls); `Group4Decoder` does not enforce `a1 > a0` on vertical codes (allowing backwards steps and unbounded transition growth) and allows zero-length horizontal pairs to append without advancing `a0`; and `Group3Decoder` has no width limit.
- **Width integer edge cases:** Although `fax` 0.3.0 exposes `u32` dimensions, its encoder computes `a1 as i16 - b1 as i16` (overflowing in debug/checked builds whenever changes straddle 32,768) and its decoder casts `b1 as i32 + delta as i32` (breaking when `width > i32::MAX`). `hayro-ccitt` overflows `a + 1` in debug builds at `columns == u32::MAX` and uses unchecked `len * 8` bit lengths on 32-bit targets.

### 3. Framing Fidelity, Diagnostics, and Recovery
- **Framing shortcuts:** `fax`'s G4 decoder treats any 7 consecutive zero bits as a full EOFB without verifying the full 24-bit pattern, and its G3 EOL scanner accepts 0+ zeros followed by `1` (even a bare `1`). `hayro-ccitt` unconditionally skips EOLs in Group 3 even when `end_of_line: false` and `strict: true` (violating TIFF 6.0 §10 Compression 2), swallows 2–5 repeated EOLs and extra trailing EOLs past 6, and never validates that `Align::RowStart` padding bits are zero.
- **Diagnostics and recovery:** `fax`'s high-level decoders return `Option<()>` and its low-level `DecodeError` prints `"Decode Error"` for all variants. `hayro-ccitt` exposes a 3-variant `DecodeError` without row/bit offsets, returns `Ok` when fewer than `rows` decode, and has only binary all-or-nothing Group 3 recovery (no `DamagedRowsBeforeError`, no TIFF Class F `ConsecutiveBadFaxLines` limit, and no configurable replacement policy).
- **`ccitt` reports typed `FaultKind`s with exact `(row, bit)` offsets** through a zero-overhead `Sink` (skipping fault-only work for `()` and stopping after the first fault for `Option<Fault>`), tracks `Decoded::replaced` and `Decoded::max_consecutive_replaced`, and supports all four `Replacement` strategies across both `Total` and `Consecutive` scopes.

### 4. Multi-Strip Reuse and Direct Transcoding
- `fax` allocates fresh buffers per decoder/encoder and requires per-pixel iteration (`Iterator<Item = Color>`) to encode.
- `hayro-ccitt`'s `DecoderContext` keeps `settings` private and immutable, so it cannot be reused when strip dimensions change (for example, the shorter final strip of a multi-strip TIFF).
- `ccitt::Scratch` reuses internal row buffers across arbitrary strip widths, heights, codings, and readings (zero heap allocations after warming, while strictly shrinking buffers if reused under a tighter `Limits::working`), and `Encoder::push_row` transcodes decoded rows directly from a `Decoder` without painting pixels or re-scanning for changes.

---

## Performance Benchmarks

Measured with `cargo bench --bench ccitt` on an **AMD EPYC 7302P** (Linux `x86_64`), **Rust 1.99.0**, comparing `ccitt 0.1.0` against `fax 0.3.0` and `hayro-ccitt 0.5.0`. Throughput is reported in **uncompressed 1-bit pixel MiB/s** (higher is better).

**Test pages** (deterministically generated in `benches/ccitt.rs`):
- `blank` (2,550 × 3,300): all-white letter page at 300 dpi (1.00 MiB raw)
- `text300` (2,550 × 3,300): synthetic text at 300 dpi (1.00 MiB raw)
- `text600` (5,100 × 6,600): synthetic text at 600 dpi (4.01 MiB raw)
- `halftone` (2,550 × 1,024): clustered-dot halftone screen (311 KiB raw)
- `checker` / `noise` (2,550 × 512): worst-case 1-pixel checkerboard and random noise (156 KiB raw)
- `wide` (100,000 × 256): wide-format 300 dpi text (3.05 MiB raw)

> **Methodology note:** Because `hayro-ccitt` emits run-change lists rather than packed pixels, `benches/ccitt.rs` pairs it with a bit-run painter (`PackedRowSink`) into a reusable page buffer so both decoders are timed producing identical packed 1-bit pixel bytes. On `blank`, `PackedRowSink` clears the buffer in a single `memset` and skips empty rows, whereas `ccitt::decode_into` grows the output buffer row-by-row without pre-allocating from untrusted dimensions—accounting for the `blank` result below.

### Group 4 Encoding (`ccitt` vs. `fax`)

| Page | `ccitt` 0.1.0 | `fax` 0.3.0 | Speedup |
|---|---:|---:|---:|
| `text300` (300 dpi) | **2.43 ms** (413.7 MiB/s) | 19.45 ms (51.6 MiB/s) | **8.0×** |
| `text600` (600 dpi) | **5.17 ms** (776.7 MiB/s) | 57.27 ms (70.1 MiB/s) | **11.1×** |

### Group 4 Decoding (`ccitt` vs. `hayro-ccitt`)

| Page | `ccitt` 0.1.0 | `hayro-ccitt` 0.5.0 | Speedup |
|---|---:|---:|---:|
| `text300` (default) | **2.44 ms** (411.0 MiB/s) | 5.05 ms (199.0 MiB/s) | **2.07×** |
| `text300` (`strict`) | **2.44 ms** (411.0 MiB/s) | 5.15 ms (195.1 MiB/s) | **2.11×** |
| `text600` (default) | **4.83 ms** (830.8 MiB/s) | 9.48 ms (423.7 MiB/s) | **1.96×** |
| `text600` (`strict`) | **4.83 ms** (830.8 MiB/s) | 9.92 ms (404.8 MiB/s) | **2.05×** |
| `halftone` | **3.83 ms** (81.4 MiB/s) | 6.64 ms (46.9 MiB/s) | **1.73×** |
| `checker` | **7.93 ms** (19.6 MiB/s) | 15.74 ms (9.9 MiB/s) | **1.99×** |
| `noise` | **7.52 ms** (20.7 MiB/s) | 15.76 ms (9.9 MiB/s) | **2.10×** |
| `wide` (100k px) | **4.98 ms** (612.9 MiB/s) | 10.51 ms (290.3 MiB/s) | **2.11×** |
| `blank` *(see note)* | 138.9 µs (7.06 GiB/s) | **71.4 µs** (13.73 GiB/s) | 0.51× |

### Group 3 Decoding (`ccitt` vs. `hayro-ccitt`)

| Coding & Page | `ccitt` 0.1.0 | `hayro-ccitt` 0.5.0 | Speedup |
|---|---:|---:|---:|
| G3 1D (`text300`) | **2.60 ms** (385.7 MiB/s) | 3.38 ms (297.4 MiB/s) | **1.30×** |
| G3 1D (`text600`) | **5.97 ms** (672.2 MiB/s) | 7.38 ms (544.4 MiB/s) | **1.23×** |
| G3 1D (`halftone`) | **2.68 ms** (116.3 MiB/s) | 4.58 ms (68.0 MiB/s) | **1.71×** |
| G3 1D (`noise`) | **3.50 ms** (44.5 MiB/s) | 4.78 ms (32.6 MiB/s) | **1.37×** |
| G3 Compression 2 (`text300`) | **2.34 ms** (428.6 MiB/s) | 2.94 ms (341.3 MiB/s) | **1.26×** |
| G3 Compression 2 (`text600`) | **5.68 ms** (706.5 MiB/s) | 6.06 ms (663.0 MiB/s) | **1.07×** |
| G3 2D mixed (`text300`) | **2.58 ms** (389.8 MiB/s) | 4.60 ms (218.5 MiB/s) | **1.78×** |
| G3 2D mixed (`text600`) | **5.20 ms** (771.7 MiB/s) | 8.91 ms (450.9 MiB/s) | **1.71×** |
| G3 2D mixed (`halftone`) | **3.57 ms** (87.3 MiB/s) | 6.12 ms (50.9 MiB/s) | **1.72×** |
| G3 2D mixed (`noise`) | **6.51 ms** (23.9 MiB/s) | 12.92 ms (12.1 MiB/s) | **1.98×** |

### Direct Transcoding (`Encoder::push_row` vs. Paint + Re-Encode)

| Pipeline (`text300`) | `Encoder::push_row` | `Row::paint` + `Encoder::push` | Speedup |
|---|---:|---:|---:|
| Group 3 1D → Group 4 | **3.62 ms** (277.4 MiB/s) | 4.95 ms (202.8 MiB/s) | **1.37×** |
| TIFF Compression 2 (MH) → Group 4 | **3.50 ms** (286.8 MiB/s) | 4.74 ms (211.8 MiB/s) | **1.35×** |

### Why `ccitt` Is Faster
- **Word-at-a-time change finding (`encode`):** `ccitt` scans 256 pixels at a time (4×`u64` blocks via `u64::trailing_zeros` / `leading_zeros`) with a 64-bit bit writer, whereas `fax` iterates pixel-by-pixel over `Iterator<Item = Color>` and linearly rewinds its transition cursor inside the inner loop.
- **Fast 2D & zero-run paths (`decode`):** `ccitt` bulk-copies runs of 8+ consecutive `V(0)` (`1`) bits in 2D rows, checks EOLs via `u64::leading_zeros` (whereas `hayro-ccitt`'s `zero_run()` reads one bit at a time on every row boundary), and pairs a compact L1-friendly Huffman table layout with a built-in word-aligned bit painter.

## When Another Crate May Fit Better

- **`fax` 0.3.0** is a reasonable choice if you need **Rust 1.71 / Edition 2018 compatibility**, zero dependencies, or streaming input from an arbitrary `Iterator<Item = Result<u8, E>>` on trusted Group 4 data.
- **`hayro-ccitt` 0.5.0** is a clean, small (~950 LoC), **zero-dependency** `no_std` decoder if you are on Rust 1.92+, only decode MSB-first PDF streams, and already handle pixel bit-packing, polarity, and untrusted-input resource limits externally.
