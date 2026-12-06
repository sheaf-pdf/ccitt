//! PDF `/CCITTFaxDecode` parameters (ISO 32000-2, 7.4.6, Table 11) and
//! PDFium's reading parameters (as of chromium/8152).
//!
//! [`DecodeParms`] holds the eight keys of ISO 32000-2 Table 11 as plain
//! integers and booleans, with `Default` giving the table's defaults:
//!
//! - [`Params::from`] and [`DecodeParms::to_params`] convert them to the
//!   codec's [`Params`] under ISO 32000-2's strict rules; [`DecodeParms::from_params`]
//!   and [`DecodeParms::from`] convert [`Params`] back to Table 11 keys.
//! - [`DecodeParms::damaged_rows`] settles `/DamagedRowsBeforeError` for
//!   [`Options::with_damaged_rows`](crate::Options::with_damaged_rows).
//! - [`DecodeParms::pdfium_params`] and [`DecodeParms::pdfium_inline_params`]
//!   settle `/K`, `/Columns`, and `/Rows` as PDFium's fax decoder does
//!   (bounded by [`PDFIUM_MAX_DIMENSION`]), paired with
//!   [`Reading::Pdfium`](crate::Reading::Pdfium).
//!
//! ```
//! use ccitt::pdf::{DecodeParms, coding_from_k};
//! use ccitt::{Align, Coding, Params, Polarity};
//!
//! // A Group 4 stream's `/DecodeParms`, read from its dictionary by the caller.
//! let parms = DecodeParms {
//!     k: -1,
//!     columns: 2550,
//!     rows: 3300,
//!     black_is_1: true,
//!     ..DecodeParms::default()
//! };
//!
//! // What must travel with the coded bytes, in this crate's terms.
//! let params = Params::from(parms);
//! assert_eq!(params.coding, Coding::Group4);
//! assert_eq!(params.polarity, Polarity::BlackIs1);
//! assert_eq!((params.columns, params.rows), (2550, Some(3300)));
//! assert!(params.end_of_block);
//!
//! // Each row of pixels is a whole number of bytes: 2,550 pixels in 319.
//! assert_eq!(params.stride(), 319);
//!
//! // And back, as a PDF writes them.
//! assert_eq!(DecodeParms::from_params(&params), parms);
//!
//! // As PDFium reads them for an image 2,550 by 3,300: here the same.
//! assert_eq!(parms.pdfium_params(2550, 3300), Ok(params));
//!
//! // Group 3, one-dimensional, no end-of-line codes, each row starting on a byte.
//! let fax = Params::new(coding_from_k(0), 1728, Polarity::WhiteIs1).with_align(Align::RowStart);
//! let written = DecodeParms::from_params(&fax);
//! assert_eq!((written.k, written.end_of_line, written.encoded_byte_align), (0, false, true));
//! ```

use crate::{Align, BitOrder, Coding, Params, Polarity, Refused};

/// Maximum columns and rows accepted by PDFium's fax decoder (as of
/// chromium/8152).
///
/// [`DecodeParms::pdfium_params`] and [`DecodeParms::pdfium_inline_params`]
/// reject widths or decoder row counts above this limit with
/// [`Refused::Pdfium`] (PDFium and Chrome refuse to render such images).
///
/// The encoder itself accepts any `u32` width and height—PDF writers that need
/// compatibility with PDFium/Chrome can check dimensions against this constant.
/// Under [`Reading::Pdfium`](crate::Reading::Pdfium), [`Decoder`](crate::Decoder)
/// enforces this cap on `columns` (while accepting any `rows` count, since
/// PDFium requests the image's full height once the decoder is created).
pub const PDFIUM_MAX_DIMENSION: u32 = 65_535;

/// Converts a PDF `/K` integer to [`Coding`] under ISO 32000-2's strict sign
/// rule: `< 0` → [`Coding::Group4`], `0` → [`Coding::Group3`], `> 0` →
/// [`Coding::Group3Mixed`] (clamped to `u32::MAX`).
///
/// For PDFium's 32-bit wrapping rule on `/K`, use
/// [`DecodeParms::pdfium_params`].
#[must_use]
pub const fn coding_from_k(k: i64) -> Coding {
    if k < 0 {
        Coding::Group4
    } else if k == 0 {
        Coding::Group3
    } else if k > u32::MAX as i64 {
        Coding::Group3Mixed { k: u32::MAX }
    } else {
        Coding::Group3Mixed { k: k as u32 }
    }
}

/// Converts a [`Coding`] to a PDF `/K` integer within signed 32-bit range
/// (`-1..=i32::MAX`): `-1` for [`Coding::Group4`], `0` for [`Coding::Group3`],
/// and `k.clamp(1, i32::MAX as u32)` for [`Coding::Group3Mixed`].
///
/// Staying within `i32::MAX` avoids 32-bit wrap-around in PDF processors such
/// as PDFium (which reads `2³¹..2³²` as negative / Group 4); decoders only
/// inspect the sign of `/K`, not the cadence.
#[must_use]
pub const fn coding_k(coding: Coding) -> i64 {
    match coding {
        Coding::Group4 => -1,
        Coding::Group3 => 0,
        Coding::Group3Mixed { k: 0 } => 1,
        Coding::Group3Mixed { k } if k > i32::MAX as u32 => i32::MAX as i64,
        Coding::Group3Mixed { k } => k as i64,
    }
}

/// PDF `/CCITTFaxDecode` `/DecodeParms` dictionary (ISO 32000-2 §7.4.6
/// Table 11).
///
/// [`Default`] returns the specification's Table 11 defaults, so callers can
/// construct values with struct update syntax:
/// `DecodeParms { k: -1, columns: 2550, ..DecodeParms::default() }`.
///
/// Integer keys use `i64` so values read from a PDF parser can be passed
/// without narrowing; [`DecodeParms::to_params`] and
/// [`DecodeParms::damaged_rows`] clamp out-of-range values consistently.
/// Seven keys convert to [`Params`]; `/DamagedRowsBeforeError` is a decoder
/// option converted via [`DecodeParms::damaged_rows`].
///
/// Exhaustive on purpose: these are the eight keys defined by Table 11.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DecodeParms {
    /// `/K`: coding selected by sign (`< 0` Group 4, `0` Group 3 1D, `> 0`
    /// Group 3 2D mixed; see [`coding_from_k`]). Default: `0`.
    pub k: i64,
    /// `/EndOfLine`: whether EOL codes are expected
    /// ([`Params::end_of_line`]). Default: `false`.
    pub end_of_line: bool,
    /// `/EncodedByteAlign`: whether rows start on a byte boundary
    /// ([`Align::RowStart`]). Default: `false`.
    pub encoded_byte_align: bool,
    /// `/Columns`: image width in pixels. Default: `1728`.
    ///
    /// A value of `0` is preserved by [`DecodeParms::to_params`] (and refused
    /// by the decoder); callers resolving `0` to the image's `/Width` should
    /// substitute it first (or use [`DecodeParms::pdfium_params`]).
    pub columns: i64,
    /// `/Rows`: row count, or `0` if unspecified. Default: `0`.
    pub rows: i64,
    /// `/EndOfBlock`: whether the stream ends with EOFB/RTC
    /// ([`Params::end_of_block`]). Default: `true`.
    pub end_of_block: bool,
    /// `/BlackIs1`: whether `1` bits represent black
    /// ([`Polarity::from_black_is_1`]). Default: `false`.
    ///
    /// Applies to the filter output only; see [`Polarity::BlackIs1`] for PDF
    /// `/Decode` interaction.
    pub black_is_1: bool,
    /// `/DamagedRowsBeforeError`: tolerated damaged rows in Group 3 with EOLs.
    /// Default: `0`. Convert for decoder options via
    /// [`DecodeParms::damaged_rows`].
    pub damaged_rows_before_error: i64,
}

impl DecodeParms {
    /// Converts `self` to [`Params`] under ISO 32000-2's strict rules.
    ///
    /// - `/K` maps by sign ([`coding_from_k`]).
    /// - `/Columns` and `/Rows` clamp to `0..=u32::MAX`; `/Rows 0` becomes
    ///   `None`.
    /// - `/EncodedByteAlign` maps to [`Align::RowStart`] / [`Align::Unaligned`].
    /// - `/BlackIs1` maps to [`Polarity`]; `bit_order` is always
    ///   [`BitOrder::MsbFirst`].
    /// - `/DamagedRowsBeforeError` is not stored on [`Params`] (use
    ///   [`DecodeParms::damaged_rows`]).
    #[must_use]
    pub const fn to_params(&self) -> Params {
        Params {
            coding: coding_from_k(self.k),
            columns: within_u32(self.columns),
            rows: match within_u32(self.rows) {
                0 => None,
                rows => Some(rows),
            },
            polarity: Polarity::from_black_is_1(self.black_is_1),
            end_of_line: self.end_of_line,
            align: if self.encoded_byte_align {
                Align::RowStart
            } else {
                Align::Unaligned
            },
            end_of_block: self.end_of_block,
            bit_order: BitOrder::MsbFirst,
        }
    }

    /// Converts [`Params`] to PDF Table 11 `/DecodeParms` (`rows: None` → `0`,
    /// `damaged_rows_before_error: 0`).
    ///
    /// Round-trips cleanly through [`DecodeParms::to_params`] except for five
    /// cases that PDF Table 11 cannot represent:
    /// - `rows: Some(0)` → `rows: 0` → `None`.
    /// - `Coding::Group3Mixed { k: 0 }` → `/K 1` → `k: 1` ([`coding_k`]).
    /// - `Coding::Group3Mixed { k }` with `k > i32::MAX` → clamped to
    ///   `i32::MAX`.
    /// - [`Align::EndOfLine`] → `/EncodedByteAlign false` →
    ///   [`Align::Unaligned`] (decoders consume EOL fill automatically).
    /// - [`BitOrder::LsbFirst`] → [`BitOrder::MsbFirst`] (PDF has no bit-order
    ///   key).
    #[must_use]
    pub const fn from_params(params: &Params) -> DecodeParms {
        DecodeParms {
            k: coding_k(params.coding),
            end_of_line: params.end_of_line,
            encoded_byte_align: matches!(params.align, Align::RowStart),
            columns: params.columns as i64,
            rows: match params.rows {
                Some(rows) => rows as i64,
                None => 0,
            },
            end_of_block: params.end_of_block,
            black_is_1: params.polarity.black_is_1(),
            damaged_rows_before_error: 0,
        }
    }

    /// Clamps `/DamagedRowsBeforeError` into `0..=u32::MAX` for
    /// [`Options::with_damaged_rows`](crate::Options::with_damaged_rows).
    #[must_use]
    pub const fn damaged_rows(&self) -> u32 {
        within_u32(self.damaged_rows_before_error)
    }

    /// Resolves `/DecodeParms` for rendering an image of size `width` ×
    /// `height` under [`Reading::Pdfium`](crate::Reading::Pdfium) (as of
    /// chromium/8152).
    ///
    /// PDFium's parameter resolution rules:
    /// - `/K`, `/Columns`, and `/Rows` are read as signed 32-bit integers:
    ///   unsigned values in `2³¹..2³²` wrap negative (so `/K 2_147_483_648`
    ///   selects Group 4), and values outside `i32::MIN..=u32::MAX` become `0`.
    /// - `/Columns 0` falls back to `width`.
    /// - The returned `Params::rows` is always `Some(height)` (the rows PDFium
    ///   requests when drawing), while the decoder creation limit checks
    ///   `rows = if raw_rows == 0 || raw_rows > 65_535 { height } else { raw_rows }`
    ///   against `1..=PDFIUM_MAX_DIMENSION`.
    /// - `/DamagedRowsBeforeError` is ignored.
    ///
    /// **Caller responsibilities when matching PDFium's parser/image layer:**
    /// - When populating `DecodeParms`, PDFium reads integer keys with leading
    ///   `+` above `i32::MAX` as `0`, truncates reals toward `0`, and treats
    ///   non-zero numbers as `true` for boolean flags.
    /// - PDFium draws nothing on empty input or when decoded row stride is
    ///   narrower than the image; wider rows are clipped, narrower rows are
    ///   white-padded, and missing rows stay sample `0`.
    ///
    /// # Errors
    ///
    /// Returns [`Refused::Pdfium`] if resolved `columns` or decoder `rows` is
    /// `0` or exceeds [`PDFIUM_MAX_DIMENSION`].
    ///
    /// ```
    /// use ccitt::pdf::DecodeParms;
    /// use ccitt::{Coding, Refused};
    ///
    /// // /K 2147483648 wraps negative in 32 bits (Group 4); /Columns defaults
    /// // to 1728; /Rows 0 resolves to image height.
    /// let parms = DecodeParms { k: 1 << 31, ..DecodeParms::default() };
    /// let params = parms.pdfium_params(1728, 40).unwrap();
    /// assert_eq!(params.coding, Coding::Group4);
    /// assert_eq!((params.columns, params.rows), (1728, Some(40)));
    ///
    /// // An image of height 40 with /Rows 30 draws 40 rows, while inline
    /// // boundary scanning reads 30 rows.
    /// let short = DecodeParms { rows: 30, ..parms };
    /// assert_eq!(short.pdfium_params(1728, 40).unwrap().rows, Some(40));
    /// assert_eq!(short.pdfium_inline_params(1728, 40).unwrap().rows, Some(30));
    ///
    /// // /Columns 70000 exceeds PDFIUM_MAX_DIMENSION.
    /// let wide = DecodeParms { columns: 70_000, ..DecodeParms::default() };
    /// assert_eq!(wide.pdfium_params(70_000, 40), Err(Refused::Pdfium));
    /// ```
    pub const fn pdfium_params(&self, width: u32, height: u32) -> Result<Params, Refused> {
        match self.pdfium_inline_params(width, height) {
            Ok(params) => Ok(params.with_rows(height)),
            Err(refused) => Err(refused),
        }
    }

    /// Like [`DecodeParms::pdfium_params`], but sets `Params::rows` to the
    /// decoder's own row count (`/Rows`, or `height` if `0` or above
    /// [`PDFIUM_MAX_DIMENSION`]) for locating an inline image's byte end with
    /// [`scan`](crate::scan).
    ///
    /// Pass the slice starting after `ID` to [`scan`](crate::scan) under
    /// [`Reading::Pdfium`](crate::Reading::Pdfium) with
    /// [`Options::for_params`](crate::Options::for_params) (fitting
    /// `Limits::output` to the image's rows, at most 512 MiB, so the default
    /// 256 MiB cap does not stop early). Then find `EI` after
    /// [`Decoded::read`](crate::Decoded::read) and decode the kept bytes with
    /// [`DecodeParms::pdfium_params`].
    ///
    /// # Errors
    ///
    /// Returns [`Refused::Pdfium`] under the same conditions as
    /// [`DecodeParms::pdfium_params`].
    pub const fn pdfium_inline_params(&self, width: u32, height: u32) -> Result<Params, Refused> {
        let most = PDFIUM_MAX_DIMENSION as i64;
        let k = in_32_bits(self.k);
        let columns = match in_32_bits(self.columns) {
            0 => width as i64,
            columns => columns,
        };
        let rows = match in_32_bits(self.rows) {
            rows if rows == 0 || rows > most => height as i64,
            rows => rows,
        };
        if columns < 1 || columns > most || rows < 1 || rows > most {
            return Err(Refused::Pdfium);
        }
        Ok(Params {
            coding: if k < 0 {
                Coding::Group4
            } else if k == 0 {
                Coding::Group3
            } else {
                Coding::Group3Mixed { k: k as u32 }
            },
            columns: columns as u32,
            rows: Some(rows as u32),
            polarity: Polarity::from_black_is_1(self.black_is_1),
            end_of_line: self.end_of_line,
            align: if self.encoded_byte_align {
                Align::RowStart
            } else {
                Align::Unaligned
            },
            end_of_block: self.end_of_block,
            bit_order: BitOrder::MsbFirst,
        })
    }
}

impl Default for DecodeParms {
    /// Table 11's defaults: `/K` 0, no end-of-line codes, no padding,
    /// 1728 columns, rows not known, an end-of-block pattern, a 0 bit
    /// black, and no damaged row tolerated.
    fn default() -> DecodeParms {
        DecodeParms {
            k: 0,
            end_of_line: false,
            encoded_byte_align: false,
            columns: 1728,
            rows: 0,
            end_of_block: true,
            black_is_1: false,
            damaged_rows_before_error: 0,
        }
    }
}

impl From<DecodeParms> for Params {
    /// Calls [`DecodeParms::to_params`].
    fn from(parms: DecodeParms) -> Params {
        parms.to_params()
    }
}

impl From<Params> for DecodeParms {
    /// Calls [`DecodeParms::from_params`].
    fn from(params: Params) -> DecodeParms {
        DecodeParms::from_params(&params)
    }
}

/// `value` as PDFium holds a dictionary's integer, in 32 bits: as it is
/// from -2,147,483,648 to 2,147,483,647, 2³² less from 2,147,483,648 to
/// 4,294,967,295, and 0 past 32 bits either way.
const fn in_32_bits(value: i64) -> i64 {
    if value >= i32::MIN as i64 && value <= i32::MAX as i64 {
        value
    } else if value > i32::MAX as i64 && value <= u32::MAX as i64 {
        value - (1 << 32)
    } else {
        0
    }
}

/// `value` as a `u32`: 0 below 0, and `u32::MAX` past it.
const fn within_u32(value: i64) -> u32 {
    if value < 0 {
        0
    } else if value > u32::MAX as i64 {
        u32::MAX
    } else {
        value as u32
    }
}

#[cfg(test)]
mod tests {
    use super::{DecodeParms, coding_from_k, coding_k};
    use crate::{Align, BitOrder, Coding, Params, Polarity};

    /// Every coding, a `k` of each kind among them.
    const CODINGS: [Coding; 5] = [
        Coding::Group4,
        Coding::Group3,
        Coding::Group3Mixed { k: 1 },
        Coding::Group3Mixed { k: 4 },
        Coding::Group3Mixed { k: u32::MAX },
    ];

    /// The largest cadence `/K` says as it is: a signed 32-bit integer's
    /// most.
    const MOST_K: u32 = i32::MAX as u32;

    /// `coding` as it comes back from the `/K` said of it: a cadence past
    /// [`MOST_K`] as that, the rest as they are.
    fn comes_back(coding: Coding) -> Coding {
        match coding {
            Coding::Group3Mixed { k } if k > MOST_K => Coding::Group3Mixed { k: MOST_K },
            coding => coding,
        }
    }

    /// `value` with `change` made to it.
    fn changed<T: Copy>(value: T, change: impl FnOnce(&mut T)) -> T {
        let mut value = value;
        change(&mut value);
        value
    }

    /// Table 11's defaults, key by key, and the parameters they describe
    /// are what `Params::new` gives for the rest.
    #[test]
    fn the_defaults_are_table_11s() {
        let parms = DecodeParms::default();
        assert_eq!(parms.k, 0);
        assert!(!parms.end_of_line);
        assert!(!parms.encoded_byte_align);
        assert_eq!(parms.columns, 1728);
        assert_eq!(parms.rows, 0);
        assert!(parms.end_of_block);
        assert!(!parms.black_is_1);
        assert_eq!(parms.damaged_rows_before_error, 0);
        let params = Params::new(Coding::Group3, 1728, Polarity::WhiteIs1);
        assert_eq!(params.rows, None);
        assert!(!params.end_of_line);
        assert_eq!(params.align, Align::Unaligned);
        assert!(params.end_of_block);
        assert_eq!(Params::from(parms), params);
        assert_eq!(parms.to_params(), params);
        assert_eq!(DecodeParms::from_params(&params), parms);
        assert_eq!(DecodeParms::from(params), parms);
    }

    /// `/K` names the coding by its sign, and each flag, the width and the
    /// row count become their field and nothing else, a width or a count
    /// outside a `u32` kept at the end it is past;
    /// `/DamagedRowsBeforeError` changes nothing.
    #[test]
    fn decode_parms_make_the_params_they_say() {
        let base = DecodeParms::default();
        let default = Params::from(base);
        for (k, coding) in [
            (i64::MIN, Coding::Group4),
            (-1, Coding::Group4),
            (0, Coding::Group3),
            (1, Coding::Group3Mixed { k: 1 }),
            (4, Coding::Group3Mixed { k: 4 }),
            (i64::MAX, Coding::Group3Mixed { k: u32::MAX }),
        ] {
            let params = Params::from(changed(base, |d| d.k = k));
            assert_eq!(params, changed(default, |p| p.coding = coding), "/K {k}");
        }
        type Key = fn(&mut DecodeParms);
        type Field = fn(&mut Params);
        let keys: [(Key, Field); 19] = [
            (|d| d.end_of_line = true, |p| p.end_of_line = true),
            (
                |d| d.encoded_byte_align = true,
                |p| p.align = Align::RowStart,
            ),
            (|d| d.end_of_block = false, |p| p.end_of_block = false),
            (|d| d.black_is_1 = true, |p| p.polarity = Polarity::BlackIs1),
            (|d| d.columns = 2550, |p| p.columns = 2550),
            (|d| d.rows = 1, |p| p.rows = Some(1)),
            (|d| d.rows = 0xffff_ffff, |p| p.rows = Some(u32::MAX)),
            (|d| d.columns = 0, |p| p.columns = 0),
            (|d| d.columns = -1, |p| p.columns = 0),
            (|d| d.columns = i64::MIN, |p| p.columns = 0),
            (|d| d.columns = 0xffff_ffff, |p| p.columns = u32::MAX),
            (|d| d.columns = 0x1_0000_0000, |p| p.columns = u32::MAX),
            (|d| d.columns = i64::MAX, |p| p.columns = u32::MAX),
            (|d| d.rows = -1, |p| p.rows = None),
            (|d| d.rows = i64::MIN, |p| p.rows = None),
            (|d| d.rows = 0x1_0000_0000, |p| p.rows = Some(u32::MAX)),
            (|d| d.rows = i64::MAX, |p| p.rows = Some(u32::MAX)),
            (|d| d.damaged_rows_before_error = i64::MAX, |_| {}),
            (|d| d.damaged_rows_before_error = -1, |_| {}),
        ];
        for (key, field) in keys {
            assert_eq!(Params::from(changed(base, key)), changed(default, field));
        }
    }

    /// `/DamagedRowsBeforeError` as the decoder's options take it: below 0
    /// none tolerated, and past `u32::MAX` kept at it, as `/Columns` and
    /// `/Rows` are; the default none; and it goes into the options as it
    /// comes out.
    #[test]
    fn the_damaged_rows_tolerated_are_settled_as_the_widths_are() {
        for (key, rows) in [
            (i64::MIN, 0),
            (-1, 0),
            (0, 0),
            (1, 1),
            (100, 100),
            (0xffff_ffff, u32::MAX),
            (0x1_0000_0000, u32::MAX),
            (i64::MAX, u32::MAX),
        ] {
            let parms = DecodeParms {
                damaged_rows_before_error: key,
                ..DecodeParms::default()
            };
            assert_eq!(parms.damaged_rows(), rows, "{key}");
            let options = crate::Options::DEFAULT.with_damaged_rows(parms.damaged_rows());
            assert_eq!(options.damaged_rows, rows, "{key}");
        }
        assert_eq!(DecodeParms::default().damaged_rows(), 0);
        assert_eq!(crate::Options::DEFAULT.damaged_rows, 0);
        assert_eq!(crate::Options::new(crate::Limits::DEFAULT).damaged_rows, 0);
    }

    /// The way back says each field as Table 11's key, rows not known as
    /// `/Rows` 0 and no damaged row tolerated, and comes back as it was
    /// but for its named cases: the four here, and fill that ends each
    /// code on a byte, which has a test of its own.
    #[test]
    fn params_come_back_from_their_decode_parms() {
        let mut seen = 0;
        for coding in CODINGS {
            for columns in [0, 1, 1728, u32::MAX] {
                for rows in [None, Some(1), Some(3300), Some(u32::MAX)] {
                    for flags in 0..16 {
                        let params = Params {
                            coding,
                            columns,
                            rows,
                            polarity: Polarity::from_black_is_1(flags & 1 != 0),
                            end_of_line: flags & 2 != 0,
                            align: [Align::Unaligned, Align::RowStart][flags >> 2 & 1],
                            end_of_block: flags & 8 != 0,
                            bit_order: BitOrder::MsbFirst,
                        };
                        let parms = DecodeParms::from_params(&params);
                        assert_eq!(parms, DecodeParms::from(params));
                        assert_eq!(parms.k, coding_k(params.coding));
                        assert_eq!(parms.end_of_line, params.end_of_line);
                        assert_eq!(parms.encoded_byte_align, params.align == Align::RowStart);
                        assert_eq!(parms.columns, i64::from(params.columns));
                        assert_eq!(parms.rows, i64::from(params.rows.unwrap_or(0)));
                        assert_eq!(parms.end_of_block, params.end_of_block);
                        assert_eq!(parms.black_is_1, params.polarity == Polarity::BlackIs1);
                        assert_eq!(parms.damaged_rows_before_error, 0);
                        // The largest cadence is said as the largest `/K`.
                        let back = Params {
                            coding: comes_back(coding),
                            ..params
                        };
                        assert_eq!(Params::from(parms), back, "{params:?}");
                        seen += 1;
                    }
                }
            }
        }
        assert_eq!(seen, 5 * 4 * 4 * 16);
        // The four that don't come back as they were (plus Align::EndOfLine below).
        let stated_none = Params::group4(8, Polarity::WhiteIs1).with_rows(0);
        assert_eq!(DecodeParms::from_params(&stated_none).rows, 0);
        assert_eq!(
            Params::from(DecodeParms::from_params(&stated_none)).rows,
            None
        );
        let all_alone = Params::new(Coding::Group3Mixed { k: 0 }, 8, Polarity::WhiteIs1);
        assert_eq!(DecodeParms::from_params(&all_alone).k, 1);
        let back = Params::from(DecodeParms::from_params(&all_alone));
        assert_eq!(back.coding, Coding::Group3Mixed { k: 1 });
        let first_alone = Params::new(Coding::Group3Mixed { k: u32::MAX }, 8, Polarity::WhiteIs1);
        assert_eq!(DecodeParms::from_params(&first_alone).k, 2_147_483_647);
        let back = Params::from(DecodeParms::from_params(&first_alone));
        assert_eq!(back.coding, Coding::Group3Mixed { k: MOST_K });
        let lsb = Params::group4(8, Polarity::WhiteIs1).with_bit_order(BitOrder::LsbFirst);
        let back = Params::from(DecodeParms::from_params(&lsb));
        assert_eq!(back.bit_order, BitOrder::MsbFirst);
    }

    /// The `/K` said of a cadence is the cadence up to 2,147,483,647, the
    /// most a signed 32-bit integer holds, and that for every one past it:
    /// a `/K` of 2,147,483,648 or more is below 0 to a reader that holds it
    /// in 32 bits, which names Group 4. What comes back names the mixed
    /// coding at each.
    #[test]
    fn the_k_said_of_a_cadence_stays_within_a_signed_32_bit_integer() {
        for (k, said) in [
            (1, 1),
            (65_536, 65_536),
            (MOST_K - 1, 2_147_483_646),
            (MOST_K, 2_147_483_647),
            (MOST_K + 1, 2_147_483_647),
            (u32::MAX - 1, 2_147_483_647),
            (u32::MAX, 2_147_483_647),
        ] {
            let coding = Coding::Group3Mixed { k };
            assert_eq!(coding_k(coding), said, "k {k}");
            let params = Params::new(coding, 1728, Polarity::BlackIs1).with_end_of_line(true);
            let parms = DecodeParms::from_params(&params);
            assert_eq!(parms.k, said, "k {k}");
            assert!(i32::try_from(parms.k).is_ok_and(|k| k > 0), "k {k}");
            let back = Coding::Group3Mixed { k: k.min(MOST_K) };
            assert_eq!(comes_back(coding), back, "k {k}");
            assert_eq!(coding_from_k(parms.k), back, "k {k}");
            let back = Params {
                coding: back,
                ..params
            };
            assert_eq!(Params::from(parms), back, "k {k}");
        }
    }

    /// Fill that ends each end-of-line code on a byte is said as no
    /// alignment, `/EncodedByteAlign false`, whatever else the parameters
    /// say, and comes back as no alignment, the one field that moves but
    /// for the largest cadence, said as the largest `/K`.
    #[test]
    fn fill_that_ends_each_code_on_a_byte_is_said_as_no_alignment() {
        for coding in CODINGS {
            for flags in 0..8 {
                let params = Params::new(coding, 1728, Polarity::from_black_is_1(flags & 1 != 0))
                    .with_end_of_line(flags & 2 != 0)
                    .with_end_of_block(flags & 4 != 0)
                    .with_rows(3300)
                    .with_align(Align::EndOfLine);
                let parms = DecodeParms::from_params(&params);
                let unaligned = params.with_align(Align::Unaligned);
                assert_eq!(parms, DecodeParms::from_params(&unaligned), "{params:?}");
                assert!(!parms.encoded_byte_align);
                let back = Params {
                    coding: comes_back(coding),
                    ..unaligned
                };
                assert_eq!(Params::from(parms), back, "{params:?}");
            }
        }
    }

    /// `coding_from_k` at each sign and at the ends of `u32` and `i64`, and
    /// `coding_k` giving back a `/K` of the same sign.
    #[test]
    fn from_k_names_the_coding_by_the_sign() {
        let u32_max = i64::from(u32::MAX);
        for (k, coding) in [
            (i64::MIN, Coding::Group4),
            (-1, Coding::Group4),
            (0, Coding::Group3),
            (1, Coding::Group3Mixed { k: 1 }),
            (u32_max, Coding::Group3Mixed { k: u32::MAX }),
            (u32_max + 1, Coding::Group3Mixed { k: u32::MAX }),
            (i64::MAX, Coding::Group3Mixed { k: u32::MAX }),
        ] {
            assert_eq!(coding_from_k(k), coding, "/K {k}");
        }
        for (coding, k) in [
            (Coding::Group4, -1),
            (Coding::Group3, 0),
            (Coding::Group3Mixed { k: 0 }, 1),
            (Coding::Group3Mixed { k: 1 }, 1),
            (Coding::Group3Mixed { k: 7 }, 7),
            (Coding::Group3Mixed { k: u32::MAX }, i64::from(MOST_K)),
        ] {
            assert_eq!(coding_k(coding), k, "{coding:?}");
        }
        for coding in CODINGS {
            assert_eq!(coding_from_k(coding_k(coding)), comes_back(coding));
        }
    }

    /// `DecodeParms` can be sent and shared between threads, and copied.
    #[test]
    fn decode_parms_is_send_sync_and_copy() {
        fn holds<T: Send + Sync + Copy>() {}
        holds::<DecodeParms>();
    }
}
