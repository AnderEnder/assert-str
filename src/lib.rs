//! Macros for asserting multiline [`String`] and [`&str`] values.
//!
//! The API mirrors the standard library's [`assert_eq!`] / [`assert_ne!`], but
//! before comparing, both operands are normalized so that differences which are
//! usually noise get ignored. Every macro treats `\n` and `\r\n` as equivalent;
//! the `trim` and `trim_all` variants additionally normalize whitespace. The
//! left and right operands may be different types (`&str`, [`String`],
//! `&String`, …).
//!
//! # Macros
//!
//! Each `*_eq!` asserts equality and each `*_ne!` asserts inequality after
//! applying the normalization below. All accept an optional trailing format
//! message, like [`assert_eq!`].
//!
//! | Macros | Normalization applied before comparing |
//! | ------ | --------------------------------------- |
//! | [`assert_str_eq!`] / [`assert_str_ne!`] | Line endings only (`\n` ≡ `\r\n`). |
//! | [`assert_str_trim_eq!`] / [`assert_str_trim_ne!`] | Line endings, plus each line trimmed and blank lines dropped. |
//! | [`assert_str_collapse_eq!`] / [`assert_str_collapse_ne!`] | Whitespace runs collapsed to a single space (word boundaries kept). |
//! | [`assert_str_trim_all_eq!`] / [`assert_str_trim_all_ne!`] | All whitespace removed, anywhere in the string. |
//!
//! The same normalization is available directly via [`normalize`] and [`Mode`]
//! for reuse outside of assertions.
//!
//! By default this crate has no dependencies (the optional `diff` feature pulls
//! in `similar`) and contains no `unsafe` code (`#![forbid(unsafe_code)]`).
//!
//! [`String`]: https://doc.rust-lang.org/std/string/struct.String.html
//! [`&str`]: https://doc.rust-lang.org/std/primitive.str.html
#![forbid(unsafe_code)]

/// Normalization strategy shared by all of the assertion macros.
///
/// It is exposed so the exact same normalization the macros use can be reused
/// outside of assertions -- for example to pre-process snapshots, build
/// whitespace-insensitive hash/sort keys, or write your own comparison via
/// [`normalize`].
///
/// This enum is `#[non_exhaustive]`: additional modes may be added in future
/// releases without a breaking change.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mode {
    /// Compare line by line, treating `\n` and `\r\n` as equivalent. A single
    /// trailing newline is ignored (a consequence of [`str::lines`]).
    Lines,
    /// Like [`Mode::Lines`], but additionally trims each line and drops empty
    /// lines.
    Trim,
    /// Removes **all** whitespace anywhere in the string (spaces, tabs, and
    /// line breaks). Useful for comparing minified and pretty-printed formats.
    TrimAll,
    /// Collapses every run of whitespace to a single space and trims the ends,
    /// preserving word boundaries. Useful for reflowed prose or text where the
    /// amount of whitespace varies but words must not merge.
    TrimCollapse,
}

/// Normalizes `s` according to `mode`, returning the canonical form that the
/// assertion macros compare.
///
/// # Examples
///
/// ```
/// use assert_str::{normalize, Mode};
///
/// assert_eq!(normalize("a\r\nb", Mode::Lines), "a\nb");
/// assert_eq!(normalize("  a \n\n b ", Mode::Trim), "a\nb");
/// assert_eq!(normalize("a b\nc", Mode::TrimAll), "abc");
/// ```
pub fn normalize(s: &str, mode: Mode) -> String {
    match mode {
        Mode::Lines => s.lines().collect::<Vec<_>>().join("\n"),
        Mode::Trim => s
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
        Mode::TrimAll => s.split_whitespace().collect(),
        Mode::TrimCollapse => s.split_whitespace().collect::<Vec<_>>().join(" "),
    }
}

/// A string stored in its [`normalize`]d form, so equality, ordering and
/// hashing all respect the normalization. Build it once, then compare, sort,
/// or deduplicate freely — it composes with `assert_eq!`, `HashSet`/`HashMap`
/// keys, and the rest of the ecosystem.
///
/// Equality is over the *normalized* text: two values built with different
/// [`Mode`]s but equal normalized forms compare equal.
///
/// # Examples
///
/// ```
/// use assert_str::{Mode, NormalizedStr};
///
/// // Different line endings, same normalized value.
/// assert_eq!(
///     NormalizedStr::new("one\r\ntwo", Mode::Lines),
///     NormalizedStr::new("one\ntwo", Mode::Lines),
/// );
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NormalizedStr(String);

impl NormalizedStr {
    /// Normalizes `s` under `mode` and stores the result.
    pub fn new(s: impl AsRef<str>, mode: Mode) -> Self {
        NormalizedStr(normalize(s.as_ref(), mode))
    }

    /// Returns the normalized string slice.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl core::fmt::Display for NormalizedStr {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for NormalizedStr {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Composes orthogonal, opt-in normalization transforms on top of a base
/// [`Mode`]. Transforms are applied in a fixed order: strip BOM, then (if
/// enabled) treat additional characters as line breaks, then the base `Mode`
/// normalization, then (if enabled) case-folding.
///
/// Use this when a plain [`Mode`] is not enough; `normalize(s, mode)` is
/// equivalent to `Normalizer::new(mode).normalize(s)`.
///
/// # Examples
///
/// ```
/// use assert_str::{Mode, Normalizer};
///
/// let n = Normalizer::new(Mode::Trim)
///     .case_insensitive(true)
///     .universal_newlines(true);
/// assert_eq!(n.normalize("Foo\rBAR"), "foo\nbar");
/// ```
#[derive(Debug, Clone)]
pub struct Normalizer {
    mode: Mode,
    case_insensitive: bool,
    strip_bom: bool,
    universal_newlines: bool,
}

impl Normalizer {
    /// Creates a normalizer for `mode` with every optional transform disabled.
    pub fn new(mode: Mode) -> Self {
        Normalizer {
            mode,
            case_insensitive: false,
            strip_bom: false,
            universal_newlines: false,
        }
    }

    /// Lowercases the result (Unicode-aware) after normalization.
    pub fn case_insensitive(mut self, yes: bool) -> Self {
        self.case_insensitive = yes;
        self
    }

    /// Removes a single leading byte-order mark (`U+FEFF`) before normalizing.
    pub fn strip_bom(mut self, yes: bool) -> Self {
        self.strip_bom = yes;
        self
    }

    /// Also treats a bare `\r`, `U+2028`, `U+2029`, `U+0085` (NEL), `U+000B`
    /// (VT) and `U+000C` (FF) as line breaks, which [`str::lines`] does not.
    pub fn universal_newlines(mut self, yes: bool) -> Self {
        self.universal_newlines = yes;
        self
    }

    /// Normalizes `s` according to this configuration.
    pub fn normalize(&self, s: &str) -> String {
        let s = if self.strip_bom {
            s.strip_prefix('\u{feff}').unwrap_or(s)
        } else {
            s
        };

        // Replace the CRLF pair *first*, otherwise turning a lone `\r` into
        // `\n` would convert `\r\n` into `\n\n` and invent a blank line.
        let owned;
        let s = if self.universal_newlines {
            owned = s.replace("\r\n", "\n").replace(
                [
                    '\r', '\u{2028}', '\u{2029}', '\u{0085}', '\u{000b}', '\u{000c}',
                ],
                "\n",
            );
            owned.as_str()
        } else {
            s
        };

        let out = normalize(s, self.mode);
        if self.case_insensitive {
            out.to_lowercase()
        } else {
            out
        }
    }
}

/// Implementation detail shared by the assertion macros. Not part of the
/// public API -- use the macros instead.
///
/// It is `pub` only so the exported macros can reach it as
/// `$crate::assert_str_impl`; `#[track_caller]` keeps panics pointing at the
/// call site rather than at this crate.
#[doc(hidden)]
#[track_caller]
pub fn assert_str_impl(
    left: impl AsRef<str>,
    right: impl AsRef<str>,
    mode: Mode,
    negated: bool,
    args: Option<core::fmt::Arguments<'_>>,
) {
    let left = normalize(left.as_ref(), mode);
    let right = normalize(right.as_ref(), mode);

    // `negated` selects the failing condition: `assert_str_eq!` fails when the
    // normalized forms differ, `assert_str_ne!` fails when they are equal.
    if (left == right) == negated {
        let op = if negated { "!=" } else { "==" };

        // With the `diff` feature, show a unified line diff of the *normalized*
        // forms (what was actually compared). Without it, keep the plain
        // two-value message and stay dependency-free.
        #[cfg(feature = "diff")]
        let body = format!(
            "assertion failed: `(left {op} right)`\n{}",
            similar::TextDiff::from_lines(left.as_str(), right.as_str())
                .unified_diff()
                .header("left", "right")
        );
        #[cfg(not(feature = "diff"))]
        let body =
            format!("assertion failed: `(left {op} right)`\n  left: `{left}`,\n right: `{right}`");

        match args {
            Some(args) => panic!("{body}: {args}"),
            None => panic!("{body}"),
        }
    }
}

/// Asserts that multiline strings([`&str`] or [`String`]) are identical. It
/// ignores different new line characters for different OSes: `\n` or `\r\n`.
///
/// # Examples
///
/// Test on equality of two strings generated on different OSes:
///
/// ```
/// use assert_str::assert_str_eq;
/// assert_str_eq!("This string\nEnd", "This string\r\nEnd", "Responses should be equal");
/// ```
///
/// [`String`]: https://doc.rust-lang.org/std/string/struct.String.html
/// [`&str`]: https://doc.rust-lang.org/std/primitive.str.html
#[macro_export]
macro_rules! assert_str_eq {
    ($left:expr, $right:expr $(,)?) => {
        $crate::assert_str_impl(&$left, &$right, $crate::Mode::Lines, false, ::core::option::Option::None)
    };
    ($left:expr, $right:expr, $($arg:tt)+) => {
        $crate::assert_str_impl(
            &$left,
            &$right,
            $crate::Mode::Lines,
            false,
            ::core::option::Option::Some(::core::format_args!($($arg)+)),
        )
    };
}

/// Asserts that multiline strings([`&str`] or [`String`]) are not identical. It
/// ignores different new line characters for different OSes: `\n` or `\r\n`.
///
/// # Examples
///
/// Test on inequality of two strings generated on different OSes:
///
/// ```
/// use assert_str::assert_str_ne;
/// assert_str_ne!("This string\nEnd", "This string\r\nFinalEnd", "Responses should not be equal");
/// ```
///
/// [`String`]: https://doc.rust-lang.org/std/string/struct.String.html
/// [`&str`]: https://doc.rust-lang.org/std/primitive.str.html
#[macro_export]
macro_rules! assert_str_ne {
    ($left:expr, $right:expr $(,)?) => {
        $crate::assert_str_impl(&$left, &$right, $crate::Mode::Lines, true, ::core::option::Option::None)
    };
    ($left:expr, $right:expr, $($arg:tt)+) => {
        $crate::assert_str_impl(
            &$left,
            &$right,
            $crate::Mode::Lines,
            true,
            ::core::option::Option::Some(::core::format_args!($($arg)+)),
        )
    };
}

/// Asserts that multiline strings([`&str`] or [`String`]) are identical when
/// every line is trimmed and empty lines are removed. It ignores different
/// new line characters for different OSes: `\n` or `\r\n`.
///
/// # Examples
///
/// Test on equality of two trimmed strings generated on different OSes:
///
/// ```
/// use assert_str::assert_str_trim_eq;
/// assert_str_trim_eq!("<html>\t \n\t<head> \n\t</head></html>",
///     "<html>\r\n<head>\r\n</head></html>", "Responses should be equal");
/// ```
///
/// [`String`]: https://doc.rust-lang.org/std/string/struct.String.html
/// [`&str`]: https://doc.rust-lang.org/std/primitive.str.html
#[macro_export]
macro_rules! assert_str_trim_eq {
    ($left:expr, $right:expr $(,)?) => {
        $crate::assert_str_impl(&$left, &$right, $crate::Mode::Trim, false, ::core::option::Option::None)
    };
    ($left:expr, $right:expr, $($arg:tt)+) => {
        $crate::assert_str_impl(
            &$left,
            &$right,
            $crate::Mode::Trim,
            false,
            ::core::option::Option::Some(::core::format_args!($($arg)+)),
        )
    };
}

/// Asserts that multiline strings([`&str`] or [`String`]) are not identical
/// when every line is trimmed and empty lines are removed. It ignores different
/// new line characters for different OSes: `\n` or `\r\n`.
///
/// # Examples
///
/// Test on inequality of two trimmed strings:
///
/// ```
/// use assert_str::assert_str_trim_ne;
/// assert_str_trim_ne!("<html>\t \n\t<head> \n\t</head></html>",
///     "<HTML><head></head></html>", "Responses should not be equal");
/// ```
///
/// [`String`]: https://doc.rust-lang.org/std/string/struct.String.html
/// [`&str`]: https://doc.rust-lang.org/std/primitive.str.html
#[macro_export]
macro_rules! assert_str_trim_ne {
    ($left:expr, $right:expr $(,)?) => {
        $crate::assert_str_impl(&$left, &$right, $crate::Mode::Trim, true, ::core::option::Option::None)
    };
    ($left:expr, $right:expr, $($arg:tt)+) => {
        $crate::assert_str_impl(
            &$left,
            &$right,
            $crate::Mode::Trim,
            true,
            ::core::option::Option::Some(::core::format_args!($($arg)+)),
        )
    };
}

/// Asserts that multiline strings([`&str`] or [`String`]) are identical after
/// removing **all** whitespace (spaces, tabs, and line breaks, anywhere in the
/// string). Useful for comparing minified and pretty-printed formats.
///
/// # Examples
///
/// Test on equality of two strings ignoring all whitespace:
///
/// ```
/// use assert_str::assert_str_trim_all_eq;
/// assert_str_trim_all_eq!("<html>\t \n\t<head> \n\t</head></html>",
///     "<html><head></head></html>", "Responses should be equal");
/// ```
///
/// [`String`]: https://doc.rust-lang.org/std/string/struct.String.html
/// [`&str`]: https://doc.rust-lang.org/std/primitive.str.html
#[macro_export]
macro_rules! assert_str_trim_all_eq {
    ($left:expr, $right:expr $(,)?) => {
        $crate::assert_str_impl(&$left, &$right, $crate::Mode::TrimAll, false, ::core::option::Option::None)
    };
    ($left:expr, $right:expr, $($arg:tt)+) => {
        $crate::assert_str_impl(
            &$left,
            &$right,
            $crate::Mode::TrimAll,
            false,
            ::core::option::Option::Some(::core::format_args!($($arg)+)),
        )
    };
}

/// Asserts that multiline strings([`&str`] or [`String`]) are not identical after
/// removing **all** whitespace (spaces, tabs, and line breaks, anywhere in the
/// string). Useful for comparing minified and pretty-printed formats.
///
/// # Examples
///
/// Test on inequality of two strings ignoring all whitespace:
///
/// ```
/// use assert_str::assert_str_trim_all_ne;
/// assert_str_trim_all_ne!("<html>\t \n\t<head> \n\t</head></html>",
///     "<HTML><head></head></html>", "Responses should not be equal");
/// ```
///
/// [`String`]: https://doc.rust-lang.org/std/string/struct.String.html
/// [`&str`]: https://doc.rust-lang.org/std/primitive.str.html
#[macro_export]
macro_rules! assert_str_trim_all_ne {
    ($left:expr, $right:expr $(,)?) => {
        $crate::assert_str_impl(&$left, &$right, $crate::Mode::TrimAll, true, ::core::option::Option::None)
    };
    ($left:expr, $right:expr, $($arg:tt)+) => {
        $crate::assert_str_impl(
            &$left,
            &$right,
            $crate::Mode::TrimAll,
            true,
            ::core::option::Option::Some(::core::format_args!($($arg)+)),
        )
    };
}

/// Asserts that multiline strings([`&str`] or [`String`]) are identical after
/// collapsing every run of whitespace (spaces, tabs, and line breaks) to a
/// single space. Word boundaries are preserved, so `"a b"` and `"ab"` are *not*
/// equal — use [`assert_str_trim_all_eq!`] for that.
///
/// # Examples
///
/// ```
/// use assert_str::assert_str_collapse_eq;
/// assert_str_collapse_eq!("Hello,\n\tworld", "Hello, world", "spacing may vary");
/// ```
///
/// [`String`]: https://doc.rust-lang.org/std/string/struct.String.html
/// [`&str`]: https://doc.rust-lang.org/std/primitive.str.html
#[macro_export]
macro_rules! assert_str_collapse_eq {
    ($left:expr, $right:expr $(,)?) => {
        $crate::assert_str_impl(&$left, &$right, $crate::Mode::TrimCollapse, false, ::core::option::Option::None)
    };
    ($left:expr, $right:expr, $($arg:tt)+) => {
        $crate::assert_str_impl(
            &$left,
            &$right,
            $crate::Mode::TrimCollapse,
            false,
            ::core::option::Option::Some(::core::format_args!($($arg)+)),
        )
    };
}

/// Asserts that multiline strings([`&str`] or [`String`]) are not identical
/// after collapsing every run of whitespace (spaces, tabs, and line breaks) to
/// a single space. Word boundaries are preserved.
///
/// # Examples
///
/// ```
/// use assert_str::assert_str_collapse_ne;
/// assert_str_collapse_ne!("a b", "ab", "words must not merge");
/// ```
///
/// [`String`]: https://doc.rust-lang.org/std/string/struct.String.html
/// [`&str`]: https://doc.rust-lang.org/std/primitive.str.html
#[macro_export]
macro_rules! assert_str_collapse_ne {
    ($left:expr, $right:expr $(,)?) => {
        $crate::assert_str_impl(&$left, &$right, $crate::Mode::TrimCollapse, true, ::core::option::Option::None)
    };
    ($left:expr, $right:expr, $($arg:tt)+) => {
        $crate::assert_str_impl(
            &$left,
            &$right,
            $crate::Mode::TrimCollapse,
            true,
            ::core::option::Option::Some(::core::format_args!($($arg)+)),
        )
    };
}

#[cfg(test)]
mod tests {
    // Several tests pass `.to_owned()` values on purpose: they exercise that the
    // macros accept owned `String`s as well as `&str`/`&String`. That is part of
    // the contract, so the conversions are intentional rather than redundant.
    #![allow(clippy::unnecessary_to_owned)]

    #[test]
    fn cross_str_equal_simple() {
        assert_str_eq!("Line\nLine2", "Line\r\nLine2");
        assert_str_eq!("Line\nLine2".to_owned(), "Line\r\nLine2");
        assert_str_eq!("Line\nLine2", "Line\r\nLine2".to_owned());
        assert_str_eq!("Line\nLine2".to_owned(), "Line\r\nLine2".to_owned());
        assert_str_eq!("Line\nLine2", "Line\r\nLine2",);
    }

    #[test]
    fn cross_str_equal_message() {
        assert_str_eq!("Line\nLine2".to_owned(), "Line\r\nLine2", "Message");
        assert_str_eq!("Line\nLine2", "Line\r\nLine2".to_owned(), "Message");
        assert_str_eq!("L\nLine2".to_owned(), "L\r\nLine2".to_owned(), "Message");
        assert_str_eq!("Line\nLine2", "Line\r\nLine2", "Message");
    }

    #[test]
    fn cross_str_not_equal_simple() {
        assert_str_ne!("Line\nLine2", "Line\r\nLine");
        assert_str_ne!("Line\nLine2".to_owned(), "Line\r\nLine");
        assert_str_ne!("Line\nLine2", "Line\r\nLine".to_owned());
        assert_str_ne!("Line\nLine2", "Line\r\nLine",);
    }

    #[test]
    fn cross_str_not_equal_message() {
        assert_str_ne!("Line\nLine2".to_owned(), "Line\r\nLine", "Message");
        assert_str_ne!("Line\nLine2", "Line\r\nLine".to_owned(), "Message");
        assert_str_ne!("L\nLine2".to_owned(), "L\r\nLine".to_owned(), "Message");
        assert_str_ne!("Line\nLine2", "Line\r\nLine", "Message");
    }

    #[test]
    fn cross_str_trim_equal() {
        let left = "String  \n Line ".to_owned();
        let right = "String\r\nLine".to_owned();
        assert_str_trim_eq!(left, right);
        assert_str_trim_eq!(&left, right);
        assert_str_trim_eq!(left, &right);
        assert_str_trim_eq!(&left, &right);
        assert_str_trim_eq!(left, right,);
    }

    #[test]
    fn cross_str_trim_equal_message() {
        let left = "String  \n Line ".to_owned();
        let right = "String\r\nLine".to_owned();
        assert_str_trim_eq!(&left, right, "Message");
        assert_str_trim_eq!(left, &right, "Message");
        assert_str_trim_eq!(left, right, "Message");
        assert_str_trim_eq!(&left, &right, "Message");
    }

    #[test]
    fn cross_str_trim_not_equal() {
        let left = "String  \n Line ".to_owned();
        let right = "String\r\n12".to_owned();
        assert_str_trim_ne!(left, right);
        assert_str_trim_ne!(&left, right);
        assert_str_trim_ne!(left, &right);
        assert_str_trim_ne!(&left, &right);
        assert_str_trim_ne!(left, right,);
    }

    #[test]
    fn cross_str_trim_not_equal_message() {
        let left = "String  \n Line ".to_owned();
        let right = "String\r\n12".to_owned();
        assert_str_trim_ne!(left, right, "Message");
        assert_str_trim_ne!(&left, right, "Message");
        assert_str_trim_ne!(left, &right, "Message");
        assert_str_trim_ne!(&left, &right, "Message");
    }

    #[test]
    fn cross_str_trim_all_equal() {
        let left = "String  \n Line ".to_owned();
        let right = "String\r\nLine".to_owned();
        assert_str_trim_all_eq!(left, right);
        assert_str_trim_all_eq!(&left, right);
        assert_str_trim_all_eq!(left, &right);
        assert_str_trim_all_eq!(&left, &right);
        assert_str_trim_all_eq!(left, right,);
    }

    #[test]
    fn cross_str_trim_all_equal_message() {
        let left = "String  \n Line ".to_owned();
        let right = "StringLine".to_owned();
        assert_str_trim_all_eq!(&left, right, "Message");
        assert_str_trim_all_eq!(left, &right, "Message");
        assert_str_trim_all_eq!(left, right, "Message");
        assert_str_trim_all_eq!(&left, &right, "Message");
    }

    #[test]
    fn cross_str_trim_all_not_equal() {
        let left = "String  \n Line ".to_owned();
        let right = "Stringline".to_owned();
        assert_str_trim_all_ne!(left, right);
        assert_str_trim_all_ne!(&left, right);
        assert_str_trim_all_ne!(left, &right);
        assert_str_trim_all_ne!(&left, &right);
        assert_str_trim_all_ne!(left, right,);
    }

    #[test]
    fn cross_str_trim_all_not_equal_message() {
        let left = "String  \n Line ".to_owned();
        let right = "String12".to_owned();
        assert_str_trim_all_ne!(left, right, "Message");
        assert_str_trim_all_ne!(&left, right, "Message");
        assert_str_trim_all_ne!(left, &right, "Message");
        assert_str_trim_all_ne!(&left, &right, "Message");
    }

    // Regression tests for the `trim_all` semantics bugs.
    //
    // `trim_all` must remove ALL whitespace (its documented contract: "removes all
    // whitespace including between tags"). Previously the 2-arg and trailing-comma
    // arms used `trim_eq` semantics (line-based, internal whitespace preserved) and
    // the trailing-comma arm even delegated to the wrong macro, so these inputs --
    // which differ only by internal whitespace -- were wrongly reported unequal.
    #[test]
    fn trim_all_eq_ignores_internal_whitespace() {
        assert_str_trim_all_eq!("a b", "ab");
        assert_str_trim_all_eq!("a b", "ab",);
        assert_str_trim_all_eq!("a b", "ab", "internal whitespace must be ignored");
    }

    // `trim_all_ne` must use `trim_all` semantics on every arm too (the trailing-comma
    // arm previously delegated to `assert_str_trim_ne!`).
    #[test]
    fn trim_all_ne_uses_trim_all_semantics() {
        assert_str_trim_all_ne!("abc", "x y z");
        assert_str_trim_all_ne!("abc", "x y z",);
        assert_str_trim_all_ne!("abc", "x y z", "content differs after removing whitespace");
    }

    // `collapse` normalizes whitespace *runs* to a single space but keeps word
    // boundaries, so it sits between `trim` and `trim_all`.
    #[test]
    fn collapse_eq_ignores_whitespace_runs() {
        assert_str_collapse_eq!("a   b", "a b");
        assert_str_collapse_eq!("Hello,\n\tworld", "Hello, world",);
        assert_str_collapse_eq!("  a  b  ", "a b", "runs collapse, ends trim");
    }

    #[test]
    fn collapse_ne_keeps_word_boundaries() {
        // Distinct from trim_all: "a b" must NOT equal "ab".
        assert_str_collapse_ne!("a b", "ab");
        assert_str_collapse_ne!("a b", "ab",);
        assert_str_collapse_ne!("a b", "ab", "words must not merge");
    }

    // Failure paths: verify each macro panics when the assertion is violated and
    // that the panic message keeps the documented format on every arm.
    #[test]
    #[should_panic(expected = "assertion failed: `(left == right)`")]
    fn eq_panics_when_different() {
        assert_str_eq!("a", "b");
    }

    // Format-agnostic: the custom message is appended regardless of whether the
    // `diff` feature reshapes the body.
    #[test]
    #[should_panic(expected = "custom 42")]
    fn eq_panics_with_custom_message() {
        assert_str_eq!("a", "b", "custom {}", 42);
    }

    // The default (no-`diff`) build uses the plain two-value layout.
    #[cfg(not(feature = "diff"))]
    #[test]
    #[should_panic(expected = " right: `b`: custom 42")]
    fn eq_default_message_layout() {
        assert_str_eq!("a", "b", "custom {}", 42);
    }

    #[test]
    #[should_panic(expected = "assertion failed: `(left != right)`")]
    fn ne_panics_when_equal() {
        assert_str_ne!("a\nb", "a\r\nb");
    }

    #[test]
    #[should_panic(expected = "assertion failed: `(left == right)`")]
    fn trim_eq_panics_when_different() {
        assert_str_trim_eq!(" a \n b ", "a\nc");
    }

    // Regression (needs `should_panic`, so it could not live in the bug-fix PR):
    // the trailing-comma `trim_all_ne` arm used to delegate to `assert_str_trim_ne!`
    // and would NOT panic here. With correct `trim_all` semantics `"a b"` and `"ab"`
    // are equal, so `ne` must panic.
    #[test]
    #[should_panic(expected = "assertion failed: `(left != right)`")]
    fn trim_all_ne_trailing_comma_panics_on_whitespace_only_difference() {
        assert_str_trim_all_ne!("a b", "ab",);
    }

    // With the `diff` feature, a failed assertion renders a unified line diff of
    // the normalized forms. The `@@` hunk header proves the diff path ran.
    #[cfg(feature = "diff")]
    #[test]
    #[should_panic(expected = "@@")]
    fn diff_feature_emits_unified_diff() {
        assert_str_eq!("a\nb\nc", "a\nX\nc");
    }

    /// Direct unit tests for the public [`normalize`](crate::normalize) function.
    mod normalize_fn {
        use crate::{Mode, normalize};

        #[test]
        fn lines_treats_lf_and_crlf_as_equal() {
            assert_eq!(normalize("a\r\nb", Mode::Lines), "a\nb");
            assert_eq!(normalize("a\nb", Mode::Lines), "a\nb");
        }

        #[test]
        fn lines_absorbs_a_single_trailing_newline() {
            assert_eq!(normalize("a\nb\n", Mode::Lines), "a\nb");
            assert_eq!(normalize("a\nb", Mode::Lines), "a\nb");
        }

        #[test]
        fn trim_strips_line_edges_and_drops_blank_lines() {
            assert_eq!(normalize("  a  \n\n\t b \t", Mode::Trim), "a\nb");
        }

        #[test]
        fn trim_all_removes_every_whitespace_run() {
            assert_eq!(normalize("a b\tc\n d ", Mode::TrimAll), "abcd");
        }

        #[test]
        fn trim_collapse_collapses_runs_to_single_space() {
            assert_eq!(normalize("a  b\n c ", Mode::TrimCollapse), "a b c");
            assert_eq!(normalize("a b", Mode::TrimCollapse), "a b"); // word boundary kept
        }

        #[test]
        fn empty_input_normalizes_to_empty() {
            assert_eq!(normalize("", Mode::Lines), "");
            assert_eq!(normalize("", Mode::Trim), "");
            assert_eq!(normalize("", Mode::TrimAll), "");
        }
    }

    /// Characterization tests documenting current normalization behaviour on
    /// tricky Unicode / whitespace inputs. These pin down *what the crate does
    /// today* (not necessarily what it should ideally do) so any future change
    /// is a deliberate one.
    mod behaviour_edge_cases {
        use crate::{Mode, normalize};

        // `str::lines()` only splits on `\n` and `\r\n`. A classic-Mac bare `\r`
        // is therefore NOT treated as a line break and is preserved.
        #[test]
        fn bare_carriage_return_is_not_a_line_break() {
            assert_eq!(normalize("a\rb", Mode::Lines), "a\rb");
        }

        // Unicode LINE SEPARATOR (U+2028) is likewise not split by `lines()`.
        #[test]
        fn unicode_line_separator_is_not_split_by_lines() {
            assert_eq!(normalize("a\u{2028}b", Mode::Lines), "a\u{2028}b");
        }

        // A byte-order mark is not whitespace, so no mode strips it.
        #[test]
        fn byte_order_mark_is_preserved() {
            assert_eq!(normalize("\u{feff}hi", Mode::TrimAll), "\u{feff}hi");
        }

        // `trim`/`split_whitespace` use the full Unicode `White_Space` set, so a
        // non-breaking space IS treated as whitespace and removed by `TrimAll`.
        #[test]
        fn non_breaking_space_is_whitespace() {
            assert_eq!(normalize("a\u{a0}b", Mode::TrimAll), "ab");
        }

        // A zero-width space is NOT `White_Space`, so it survives normalization.
        #[test]
        fn zero_width_space_is_preserved() {
            assert_eq!(normalize("a\u{200b}b", Mode::TrimAll), "a\u{200b}b");
        }
    }

    mod normalized_str {
        use crate::{Mode, NormalizedStr};

        #[test]
        fn equal_after_normalization() {
            let a = NormalizedStr::new("a\r\nb\n", Mode::Lines);
            let b = NormalizedStr::new("a\nb", Mode::Lines);
            assert_eq!(a, b);
        }

        #[test]
        fn usable_as_hashset_key_for_dedup() {
            use std::collections::HashSet;
            let mut set = HashSet::new();
            set.insert(NormalizedStr::new("  x \n", Mode::Trim));
            set.insert(NormalizedStr::new("x", Mode::Trim));
            assert_eq!(set.len(), 1);
        }

        #[test]
        fn ord_sorts_by_normalized_form() {
            let mut v = [
                NormalizedStr::new(" b ", Mode::Trim),
                NormalizedStr::new("a", Mode::Trim),
                NormalizedStr::new("\tc", Mode::Trim),
            ];
            v.sort();
            let sorted: Vec<&str> = v.iter().map(NormalizedStr::as_str).collect();
            assert_eq!(sorted, ["a", "b", "c"]);
        }
    }

    mod normalizer {
        use crate::{Mode, Normalizer};

        #[test]
        fn case_insensitive_folds_case() {
            assert_eq!(
                Normalizer::new(Mode::TrimAll)
                    .case_insensitive(true)
                    .normalize("ABC"),
                "abc"
            );
        }

        #[test]
        fn strip_bom_removes_leading_feff() {
            assert_eq!(
                Normalizer::new(Mode::Lines)
                    .strip_bom(true)
                    .normalize("\u{feff}hi"),
                "hi"
            );
        }

        #[test]
        fn universal_newlines_splits_bare_cr_and_u2028() {
            let n = Normalizer::new(Mode::Lines).universal_newlines(true);
            assert_eq!(n.normalize("a\rb"), "a\nb");
            assert_eq!(n.normalize("a\u{2028}b"), "a\nb");
        }

        #[test]
        fn universal_newlines_preserves_blank_lines() {
            let n = Normalizer::new(Mode::Lines).universal_newlines(true);
            assert_eq!(n.normalize("a\r\n\r\nb"), "a\n\nb"); // blank line kept
        }

        #[test]
        fn default_normalizer_matches_free_function() {
            assert_eq!(
                Normalizer::new(Mode::Trim).normalize("  a \n\n b "),
                crate::normalize("  a \n\n b ", Mode::Trim)
            );
        }
    }
}
