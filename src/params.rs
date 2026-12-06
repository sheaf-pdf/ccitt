//! The parameters that travel with CCITT-coded data ([`Params`], [`Coding`],
//! [`Polarity`], [`Align`], [`BitOrder`]).
//!
//! For PDF `/CCITTFaxDecode` Table 11 dictionaries and PDFium parameter
//! resolution, see [`crate::pdf`]. For TIFF 6.0 / Class F strip and tile tags,
//! see [`crate::tiff`].

/// Which bit value represents a black pixel in packed rows.
///
/// There is no default: callers choose explicitly because CCITT bitstreams code
/// white and black runs rather than raw `0`/`1` bit values. Each variant is
/// named for what a `1` bit represents.
///
/// In TIFF 6.0 (sections 10 and 11), `PhotometricInterpretation` controls how
/// decoded samples are displayed rather than which sample a CCITT run decodes
/// to, so raw TIFF fax strips always use [`Polarity::BlackIs1`] (see
/// [`crate::tiff::Photometric`]).
///
/// Exhaustive on purpose: there are only two bit polarities.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Polarity {
    /// `1` = white, `0` = black (PDF default `/BlackIs1 false`, ISO 32000-2
    /// §7.4.6 Table 11).
    WhiteIs1,
    /// `1` = black, `0` = white (TIFF raw fax strips and PDF `/BlackIs1 true`).
    ///
    /// Note that in PDF, `/BlackIs1` applies only to the filter's output: an
    /// image XObject still displays sample `1` as white unless its own
    /// dictionary sets `/Decode [1 0]` (ISO 32000-2 §8.9.5.2) or uses it as a
    /// stencil mask (§8.9.6.2).
    BlackIs1,
}

impl Polarity {
    /// Returns [`Polarity::BlackIs1`] if `black_is_1` is `true`, otherwise
    /// [`Polarity::WhiteIs1`] (matching PDF `/BlackIs1`, ISO 32000-2 Table 11).
    #[must_use]
    pub const fn from_black_is_1(black_is_1: bool) -> Polarity {
        if black_is_1 {
            Polarity::BlackIs1
        } else {
            Polarity::WhiteIs1
        }
    }

    /// Returns `true` for [`Polarity::BlackIs1`] and `false` for
    /// [`Polarity::WhiteIs1`].
    #[must_use]
    pub const fn black_is_1(self) -> bool {
        matches!(self, Polarity::BlackIs1)
    }
}

/// CCITT fax coding scheme (ITU-T T.4 or T.6).
///
/// Exhaustive on purpose: ITU-T T.4 and T.6 define these three codings. For
/// converting to and from a PDF `/K` integer, see [`crate::pdf::coding_from_k`]
/// and [`crate::pdf::coding_k`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Coding {
    /// Group 4 (ITU-T T.6 §2.2): every row is coded 2D against the row above,
    /// starting from an imaginary all-white reference row.
    Group4,
    /// Group 3, 1D / Modified Huffman (ITU-T T.4 §4.1): every row is coded
    /// independently as alternating white and black runs.
    Group3,
    /// Group 3, 2D mixed (ITU-T T.4 §4.2): each row is preceded by a tag bit
    /// (`1` = 1D, `0` = 2D against the row above) following its end-of-line
    /// code.
    ///
    /// Encoding requires end-of-line codes ([`Params::with_end_of_line`]);
    /// encoding with `end_of_line: false` returns
    /// [`Unencodable::Format`](crate::Unencodable::Format).
    Group3Mixed {
        /// Encoder 1D-row cadence (ITU-T T.4 §4.2.1.1): the encoder codes row
        /// `0` and every `k`-th row (`k`, `2k`, …) in 1D and all other rows in
        /// 2D (`u32::MAX` encodes only row `0` in 1D).
        ///
        /// Decoders ignore `k` and follow each row's tag bit. The encoder
        /// refuses `k == 0` with [`Unencodable::Format`](crate::Unencodable::Format);
        /// [`crate::pdf::coding_k`] maps `k == 0` to `1` and clamps values
        /// above `i32::MAX` to `i32::MAX`.
        k: u32,
    },
}

/// Where zero bits pad coded CCITT data to a byte boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Align {
    /// No byte alignment between rows: rows form a continuous bitstream
    /// (ISO 32000-2 §7.4.6 default).
    Unaligned,
    /// Pad with zero bits before each coded row so it starts on a byte
    /// boundary (TIFF Compression 2, TIFF 6.0 §10; PDF `/EncodedByteAlign
    /// true`).
    RowStart,
    /// In Group 3 with end-of-line codes, pad with zero bits *before* each EOL
    /// so the EOL ends on a byte boundary (TIFF `T4Options` bit 2 / T.4
    /// §4.1.3, §4.2.3).
    ///
    /// When encoding, the opening EOL is also padded (4 leading zero bits
    /// before the 12-bit EOL). Decoders treat [`Align::EndOfLine`] identically
    /// to [`Align::Unaligned`] because zero fill before an EOL is consumed
    /// automatically, and [`DecodeParms::from_params`](crate::pdf::DecodeParms::from_params)
    /// writes it as `/EncodedByteAlign false`.
    EndOfLine,
}

/// Which bit of each coded byte comes first in the bitstream.
///
/// Governs the coded bytes read by the decoder and written by the encoder, not
/// the packed pixel rows (whose leftmost pixel is always in the high bit of
/// its byte).
///
/// Exhaustive on purpose: there are two.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BitOrder {
    /// High bit (`0x80`) first, low bit (`0x01`) last: ITU-T T.4/T.6's
    /// canonical byte packing, PDF `/CCITTFaxDecode` (ISO 32000-2, 7.4.6),
    /// and TIFF `FillOrder = 1` (TIFF 6.0, section 8). The default.
    #[default]
    MsbFirst,
    /// Low bit (`0x01`) first, high bit (`0x80`) last: the wire order fax
    /// modems transmit in, TIFF `FillOrder = 2` (TIFF 6.0, section 8;
    /// RFC 2306 Class F). Each coded byte is the bit-reversal of its
    /// [`MsbFirst`](BitOrder::MsbFirst) counterpart.
    LsbFirst,
}

/// Codec parameters describing how a CCITT stream is framed and interpreted.
///
/// CCITT streams are headerless—width, coding, alignment, end-of-block, bit
/// order, and pixel polarity must travel alongside the coded bytes.
///
/// Construct with [`Params::new`], [`Params::group4`],
/// [`DecodeParms`](crate::pdf::DecodeParms) (`From` / `to_params` /
/// `pdfium_params`), or [`TiffParams`](crate::tiff::TiffParams)
/// (`TryFrom` / `to_params`), then adjust via the `with_*` builders or public
/// fields.
///
/// [`encode`](crate::encode) and [`Encoder::finish`](crate::Encoder::finish)
/// return the matching `Params` with `rows` filled in so the result can be
/// passed straight back to [`decode`](crate::decode) or
/// [`Decoder::new`](crate::Decoder::new).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Params {
    /// CCITT coding scheme.
    pub coding: Coding,
    /// Image width in pixels. Both encoder and decoder refuse `0`
    /// ([`Unencodable::Columns`](crate::Unencodable::Columns) /
    /// [`Refused::Columns`](crate::Refused::Columns)).
    pub columns: u32,
    /// Row count, when known.
    ///
    /// - **Encoder:** when `Some(n)`, the encoder requires exactly `n` rows
    ///   (refusing more on push or fewer on finish with
    ///   [`Unencodable::Rows`](crate::Unencodable::Rows)) and terminates the
    ///   block as soon as row `n` is pushed. When `None`, the encoder counts
    ///   pushed rows and returns the total in the finished `Params`.
    /// - **Decoder (`Strict` / `Tiff`):** caps decoded rows at `n` and stops
    ///   with [`End::Rows`](crate::End::Rows) (consuming only a trailing EOB
    ///   or final Group 3 EOL if immediately present). Fewer rows emit
    ///   [`FaultKind::MissingRows`](crate::FaultKind::MissingRows). When
    ///   `None`, decoding runs until EOB or end of input.
    /// - **Decoder (`Pdfium`):** required (`None` returns
    ///   [`Refused::Pdfium`](crate::Refused::Pdfium)); stops immediately after
    ///   row `n` with no extra lookahead.
    pub rows: Option<u32>,
    /// Bit polarity of packed input/output pixel rows.
    pub polarity: Polarity,
    /// Whether end-of-line (EOL) codes are expected in the stream (PDF
    /// `/EndOfLine`).
    ///
    /// - **Encoder:** in Group 3 1D, `true` writes an EOL before each row and
    ///   `false` writes none. Group 3 mixed requires `true` (each EOL carries
    ///   the row's 1D/2D tag bit). Group 4 requires `false` (else
    ///   [`Unencodable::Format`](crate::Unencodable::Format)).
    /// - **Decoder (`Strict`):** accepts EOLs before any row regardless of
    ///   this flag. When `true`, missing EOLs between rows report
    ///   [`FaultKind::NoEndOfLine`](crate::FaultKind::NoEndOfLine). In Group 3,
    ///   if `end_of_line` is `true` or the stream starts with an EOL, zero
    ///   fill before EOLs is consumed and an optional trailing EOL after the
    ///   last stated row is accepted cleanly.
    /// - **Decoder (`Tiff`):** same as `Strict`, except TIFF Compression 2
    ///   (`Coding::Group3`, `end_of_line: false`, `Align::RowStart`) never
    ///   consumes EOLs (any EOL bits are decoded as row data and fail with
    ///   [`FaultKind::ShortRow`](crate::FaultKind::ShortRow)).
    /// - **Decoder (`Pdfium`):** when `true`, consumes an EOL after each row
    ///   if present without faulting if absent.
    pub end_of_line: bool,
    /// Byte-alignment rule for coded rows (PDF `/EncodedByteAlign` or TIFF
    /// fill).
    ///
    /// - **Encoder:** [`Align::Unaligned`] is accepted in all codings;
    ///   [`Align::RowStart`] is accepted in Group 3 1D with
    ///   `end_of_line: false`; [`Align::EndOfLine`] is accepted in Group 3
    ///   with `end_of_line: true`. Other combinations return
    ///   [`Unencodable::Format`](crate::Unencodable::Format).
    /// - **Decoder (`Strict`):** treats [`Align::EndOfLine`] as
    ///   [`Align::Unaligned`]. Under [`Align::RowStart`], skips pad bits to
    ///   the next byte before each row and reports non-zero pad bits as
    ///   [`FaultKind::Fill`](crate::FaultKind::Fill). In Group 3 streams with
    ///   EOLs, fill zeros before an EOL are consumed first (zeros *between* an
    ///   EOL and its row are not skipped, per T.4 §4.1.3; if an EOL is missing
    ///   and pad zeros plus a row's leading zeros reach 11+ zeros, they are
    ///   parsed as an EOL).
    /// - **Decoder (`Tiff`):** same as `Strict`, except in TIFF Compression 2
    ///   (`Coding::Group3`, `!end_of_line`, `Align::RowStart`) non-zero
    ///   row-end pad bits are ignored silently without
    ///   [`FaultKind::Fill`](crate::FaultKind::Fill).
    /// - **Decoder (`Pdfium`):** treats [`Align::EndOfLine`] as
    ///   [`Align::Unaligned`]. Under [`Align::RowStart`], skips zero pad bits
    ///   after each row; on the first non-zero pad byte, disables byte
    ///   alignment for the remainder of the stream.
    pub align: Align,
    /// Whether the stream ends with an end-of-block pattern (PDF
    /// `/EndOfBlock`): EOFB (24 bits) in Group 4 (T.6 §2.4.1.1) or RTC
    /// (6 consecutive EOLs) in Group 3 (T.4 §4.1.4, §4.2.4).
    ///
    /// - **Encoder:** emits EOFB/RTC when `true` and omits it when `false`.
    /// - **Decoder (`Strict` / `Tiff`):** in Group 3, 6 consecutive EOLs form
    ///   RTC (2–5 report [`FaultKind::RepeatedEndOfLine`](crate::FaultKind::RepeatedEndOfLine)
    ///   and decoding continues; 7+ stop after the 6th). After the last stated
    ///   row, EOB is consumed only when `true` (if missing, reports
    ///   [`FaultKind::NoEndOfBlock`](crate::FaultKind::NoEndOfBlock) or
    ///   [`FaultKind::DataAfterRows`](crate::FaultKind::DataAfterRows)).
    ///   Encountering EOB earlier ends the stream (reporting
    ///   [`FaultKind::StrayEndOfBlock`](crate::FaultKind::StrayEndOfBlock)
    ///   if `false`). Exception: under [`Reading::Tiff`](crate::Reading::Tiff)
    ///   Compression 2 (`Coding::Group3`, `!end_of_line`, `Align::RowStart`),
    ///   RTC is never recognized.
    /// - **Decoder (`Pdfium`):** EOB is never recognized; its bits are decoded
    ///   as row data.
    pub end_of_block: bool,
    /// Bit order within each coded byte: [`BitOrder::MsbFirst`] by default
    /// (PDF and TIFF `FillOrder = 1`), or [`BitOrder::LsbFirst`] (TIFF
    /// `FillOrder = 2` / Class F).
    ///
    /// Packed pixel rows are always MSB-first regardless of this setting; only
    /// coded bitstream bytes are affected.
    pub bit_order: BitOrder,
}

impl Params {
    /// Creates parameters for `columns` pixels in `coding` and `polarity` with
    /// defaults: `rows: None`, `end_of_line: false`, `align: Align::Unaligned`,
    /// `end_of_block: true`, `bit_order: BitOrder::MsbFirst`.
    ///
    /// Decoders accept these defaults for all codings. Encoders accept them
    /// for [`Coding::Group4`] and [`Coding::Group3`]; for
    /// [`Coding::Group3Mixed`], also chain `.with_end_of_line(true)`.
    #[must_use]
    pub const fn new(coding: Coding, columns: u32, polarity: Polarity) -> Params {
        Params {
            coding,
            columns,
            rows: None,
            polarity,
            end_of_line: false,
            align: Align::Unaligned,
            end_of_block: true,
            bit_order: BitOrder::MsbFirst,
        }
    }

    /// Shorthand for `Params::new(Coding::Group4, columns, polarity)`.
    #[must_use]
    pub const fn group4(columns: u32, polarity: Polarity) -> Params {
        Params::new(Coding::Group4, columns, polarity)
    }

    /// Sets [`Params::rows`] to `Some(rows)`.
    #[must_use]
    pub const fn with_rows(mut self, rows: u32) -> Params {
        self.rows = Some(rows);
        self
    }

    /// Sets [`Params::end_of_line`].
    #[must_use]
    pub const fn with_end_of_line(mut self, end_of_line: bool) -> Params {
        self.end_of_line = end_of_line;
        self
    }

    /// Sets [`Params::align`].
    #[must_use]
    pub const fn with_align(mut self, align: Align) -> Params {
        self.align = align;
        self
    }

    /// Sets [`Params::end_of_block`].
    #[must_use]
    pub const fn with_end_of_block(mut self, end_of_block: bool) -> Params {
        self.end_of_block = end_of_block;
        self
    }

    /// Sets [`Params::polarity`].
    #[must_use]
    pub const fn with_polarity(mut self, polarity: Polarity) -> Params {
        self.polarity = polarity;
        self
    }

    /// Sets [`Params::bit_order`].
    #[must_use]
    pub const fn with_bit_order(mut self, bit_order: BitOrder) -> Params {
        self.bit_order = bit_order;
        self
    }

    /// Byte length of one packed 1-bit pixel row (`columns.div_ceil(8)`).
    ///
    /// Encoders take rows of this exact byte width (or wider via
    /// [`Encoder::push_strided`](crate::Encoder::push_strided)), and decoders
    /// write rows of this width.
    #[must_use]
    pub const fn stride(&self) -> usize {
        (self.columns as usize).div_ceil(8)
    }
}

#[cfg(test)]
mod tests {
    use super::{Align, BitOrder, Coding, Params, Polarity};

    /// `value` with `change` made to it.
    fn changed<T: Copy>(value: T, change: impl FnOnce(&mut T)) -> T {
        let mut value = value;
        change(&mut value);
        value
    }

    /// A row's bytes are its columns over 8, rounded up, to the widest.
    #[test]
    fn a_row_is_its_columns_over_8_rounded_up() {
        for (columns, stride) in [(0, 0), (1, 1), (8, 1), (9, 2), (u32::MAX, 536_870_912)] {
            let params = Params::group4(columns, Polarity::WhiteIs1);
            assert_eq!(params.stride(), stride, "{columns}");
        }
    }

    /// `black_is_1` and the polarity, each way.
    #[test]
    fn black_is_1_says_the_polarity() {
        assert_eq!(Polarity::from_black_is_1(true), Polarity::BlackIs1);
        assert_eq!(Polarity::from_black_is_1(false), Polarity::WhiteIs1);
        assert!(Polarity::BlackIs1.black_is_1());
        assert!(!Polarity::WhiteIs1.black_is_1());
        for polarity in [Polarity::WhiteIs1, Polarity::BlackIs1] {
            assert_eq!(Polarity::from_black_is_1(polarity.black_is_1()), polarity);
        }
    }

    /// Each `with_` method sets its field and no other, and `group4` is
    /// `new` in Group 4.
    #[test]
    fn each_with_sets_its_field_alone() {
        let base = Params::group4(100, Polarity::WhiteIs1);
        assert_eq!(base, Params::new(Coding::Group4, 100, Polarity::WhiteIs1));
        for rows in [0, 1, u32::MAX] {
            let with = base.with_rows(rows);
            assert_eq!(with, changed(base, |p| p.rows = Some(rows)));
        }
        for end_of_line in [true, false] {
            let with = base.with_end_of_line(end_of_line);
            assert_eq!(with, changed(base, |p| p.end_of_line = end_of_line));
        }
        for align in [Align::RowStart, Align::Unaligned] {
            let with = base.with_align(align);
            assert_eq!(with, changed(base, |p| p.align = align));
        }
        for end_of_block in [false, true] {
            let with = base.with_end_of_block(end_of_block);
            assert_eq!(with, changed(base, |p| p.end_of_block = end_of_block));
        }
        for polarity in [Polarity::BlackIs1, Polarity::WhiteIs1] {
            let with = base.with_polarity(polarity);
            assert_eq!(with, changed(base, |p| p.polarity = polarity));
        }
        assert_eq!(base.bit_order, BitOrder::MsbFirst);
        assert_eq!(BitOrder::default(), BitOrder::MsbFirst);
        for bit_order in [BitOrder::LsbFirst, BitOrder::MsbFirst] {
            let with = base.with_bit_order(bit_order);
            assert_eq!(with, changed(base, |p| p.bit_order = bit_order));
        }
    }

    /// Every public type can be sent and shared between threads, and
    /// copied.
    #[test]
    fn every_type_is_send_sync_and_copy() {
        fn holds<T: Send + Sync + Copy>() {}
        holds::<Polarity>();
        holds::<Coding>();
        holds::<Align>();
        holds::<BitOrder>();
        holds::<Params>();
    }
}
