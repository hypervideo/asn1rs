use asn1rs_model::asn::Charset;
#[cfg(not(target_arch = "wasm32"))]
use backtrace::Backtrace;
use std::string::FromUtf8Error;

#[derive(Debug, Clone, PartialEq)]
pub struct Error(pub(crate) Box<Inner>);

impl Error {
    #[inline]
    pub fn kind(&self) -> &ErrorKind {
        &self.0.kind
    }

    #[cfg(feature = "descriptive-deserialize-errors")]
    pub fn scope_description(&self) -> &[crate::prelude::ScopeDescription] {
        &self.0.description[..]
    }
}

impl From<ErrorKind> for Error {
    #[cold]
    #[inline(never)]
    fn from(kind: ErrorKind) -> Self {
        Self(Box::new(Inner {
            kind,
            #[cfg(feature = "descriptive-deserialize-errors")]
            description: Vec::new(),
        }))
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0.kind)?;
        #[cfg(feature = "descriptive-deserialize-errors")]
        {
            use crate::prelude::ScopeDescription;

            writeln!(f)?;
            let mut depth = 0;
            for desc in &self.0.description {
                let c = match desc {
                    ScopeDescription::Sequence { .. }
                    | ScopeDescription::SequenceOf { .. }
                    | ScopeDescription::Enumerated { .. }
                    | ScopeDescription::Choice { .. } => '+',
                    ScopeDescription::End(_) => {
                        depth -= 1;
                        '-'
                    }
                    _ => ' ',
                };

                writeln!(f, " {}{c} {desc:?}", "  ".repeat(depth))?;
                match desc {
                    ScopeDescription::Sequence { .. }
                    | ScopeDescription::SequenceOf { .. }
                    | ScopeDescription::Enumerated { .. }
                    | ScopeDescription::Choice { .. } => {
                        depth += 1;
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }
}

impl std::error::Error for Error {
    fn description(&self) -> &str {
        "encoding or decoding UPER failed"
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Inner {
    pub(crate) kind: ErrorKind,
    #[cfg(feature = "descriptive-deserialize-errors")]
    pub(crate) description: Vec<crate::rw::ScopeDescription>,
}

#[derive(Debug, Clone)]
pub enum ErrorKind {
    FromUtf8Error(FromUtf8Error),
    InvalidString(Charset, char, usize),
    UnsupportedOperation(String),
    InsufficientSpaceInDestinationBuffer(#[cfg(not(target_arch = "wasm32"))] Backtrace),
    InsufficientDataInSourceBuffer(#[cfg(not(target_arch = "wasm32"))] Backtrace),
    LengthDeterminantExceedsLimit {
        length: usize,
        limit: usize,
        #[cfg(not(target_arch = "wasm32"))]
        backtrace: Backtrace,
    },
    InvalidChoiceIndex(u64, u64),
    ExtensionFieldsInconsistent(String),
    ValueNotInRange(i64, i64, i64),
    ValueExceedsMaxInt,
    ValueIsNegativeButExpectedUnsigned(i64),
    SizeNotInRange(u64, u64, u64),
    BitLenNotInRange(u64, u64, u64),
    OptFlagsExhausted,
    EndOfStream,
    /// A value was written after an OCTET STRING with the PER encoding instruction
    /// `[PER: TRAILING]`, which has to be the last thing in the encoding
    TrailingOctetStringNotLast,
    /// An OCTET STRING with the PER encoding instruction `[PER: TRAILING]` is part of an open type,
    /// such as an extension addition, which is not supported
    TrailingOctetStringInOpenType,
}

impl Error {
    #[cold]
    #[inline(never)]
    pub fn ensure_string_valid(charset: Charset, str: &str) -> Result<(), Self> {
        match charset.find_invalid(str) {
            None => Ok(()),
            Some((index, char)) => Err(ErrorKind::InvalidString(charset, char, index).into()),
        }
    }

    #[cold]
    #[inline(never)]
    pub fn insufficient_space_in_destination_buffer() -> Self {
        ErrorKind::InsufficientSpaceInDestinationBuffer(
            #[cfg(not(target_arch = "wasm32"))]
            Backtrace::new_unresolved(),
        )
        .into()
    }

    #[cold]
    #[inline(never)]
    pub fn insufficient_data_in_source_buffer() -> Self {
        ErrorKind::InsufficientDataInSourceBuffer(
            #[cfg(not(target_arch = "wasm32"))]
            Backtrace::new_unresolved(),
        )
        .into()
    }

    #[cold]
    #[inline(never)]
    pub fn length_determinant_exceeds_limit(length: usize, limit: usize) -> Self {
        ErrorKind::LengthDeterminantExceedsLimit {
            length,
            limit,
            #[cfg(not(target_arch = "wasm32"))]
            backtrace: Backtrace::new_unresolved(),
        }
        .into()
    }
}

impl std::fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::FromUtf8Error(err) => {
                write!(f, "Failed to call String::from_utf8: ")?;
                err.fmt(f)
            }
            Self::InvalidString(charset, char, index) => {
                write!(
                    f,
                    "Invalid character for a string with the charset {:?} at index {}: {}",
                    charset, index, char
                )
            }
            Self::UnsupportedOperation(o) => write!(f, "The operation is not supported: {}", o),
            #[cfg(not(target_arch = "wasm32"))]
            Self::InsufficientSpaceInDestinationBuffer(backtrace) => write!(
                f,
                "There is insufficient space in the destination buffer for this operation:\n{:?}",
                {
                    let mut b = backtrace.clone();
                    b.resolve();
                    b
                }
            ),
            #[cfg(target_arch = "wasm32")]
            Self::InsufficientSpaceInDestinationBuffer() => write!(
                f,
                "There is insufficient space in the destination buffer for this operation"
            ),
            #[cfg(not(target_arch = "wasm32"))]
            Self::InsufficientDataInSourceBuffer(backtrace) => write!(
                f,
                "There is insufficient data in the source buffer for this operation:\n{:?}",
                {
                    let mut b = backtrace.clone();
                    b.resolve();
                    b
                }
            ),
            #[cfg(target_arch = "wasm32")]
            Self::InsufficientDataInSourceBuffer() => write!(
                f,
                "There is insufficient data in the source buffer for this operation"
            ),
            #[cfg(not(target_arch = "wasm32"))]
            ErrorKind::LengthDeterminantExceedsLimit {
                length,
                limit,
                backtrace,
            } => {
                write!(
                    f,
                    "The read length determinant exceeds the byte limit of {} with the value {}:\n{:?}",
                    limit, length,
                    {
                        let mut b = backtrace.clone();
                        b.resolve();
                        b
                    }
                )
            }
            #[cfg(target_arch = "wasm32")]
            ErrorKind::LengthDeterminantExceedsLimit { length, limit } => {
                write!(
                    f,
                    "The read length determinant exceeds the byte limit of {} with the value {}",
                    limit, length,
                )
            }
            Self::InvalidChoiceIndex(index, variant_count) => write!(
                f,
                "Unexpected choice-index {} with variant count {}",
                index, variant_count
            ),
            Self::ExtensionFieldsInconsistent(name) => {
                write!(
                    f,
                    "The extension fields of {} are inconsistent, either all or none must be present",
                    name
                )
            }
            Self::ValueNotInRange(value, min, max) => write!(
                f,
                "The value {} is not within the inclusive range of {} and {}",
                value, min, max
            ),
            Self::ValueExceedsMaxInt => {
                write!(f, "The value exceeds the maximum supported integer size",)
            }
            Self::ValueIsNegativeButExpectedUnsigned(value) => write!(
                f,
                "The value {} is negative, but expected an unsigned/positive value",
                value
            ),
            Self::SizeNotInRange(size, min, max) => write!(
                f,
                "The size {} is not within the inclusive range of {} and {}",
                size, min, max
            ),
            Self::BitLenNotInRange(size, min, max) => write!(
                f,
                "The length {} is not within the inclusive range of {} and {} for a bit field",
                size, min, max
            ),
            Self::OptFlagsExhausted => write!(f, "All optional flags have already been exhausted"),
            Self::EndOfStream => write!(
                f,
                "Can no longer read or write any bytes from the underlying dataset"
            ),
            Self::TrailingOctetStringNotLast => write!(
                f,
                "A value follows an OCTET STRING with [PER: TRAILING], which has to be the last value"
            ),
            Self::TrailingOctetStringInOpenType => write!(
                f,
                "An OCTET STRING with [PER: TRAILING] is not supported within an open type"
            ),
        }
    }
}

impl PartialEq for ErrorKind {
    fn eq(&self, other: &Self) -> bool {
        match self {
            Self::FromUtf8Error(a) => matches!(other, Self::FromUtf8Error(oa) if a == oa),
            Self::InvalidString(a, b, c) => {
                matches!(other, Self::InvalidString(oa, ob, oc) if (a, b, c) == (oa, ob, oc))
            }
            Self::UnsupportedOperation(a) => {
                matches!(other, Self::UnsupportedOperation(oa) if a == oa)
            }
            Self::InsufficientSpaceInDestinationBuffer(..) => {
                matches!(other, Self::InsufficientSpaceInDestinationBuffer(..))
            }
            Self::InsufficientDataInSourceBuffer(..) => {
                matches!(other, Self::InsufficientDataInSourceBuffer(..))
            }
            Self::LengthDeterminantExceedsLimit { length, limit, .. } => {
                matches!(other, Self::LengthDeterminantExceedsLimit { length: other_length, limit: other_limit, .. } if length == other_length && limit == other_limit)
            }
            Self::InvalidChoiceIndex(a, b) => {
                matches!(other, Self::InvalidChoiceIndex(oa, ob) if (a, b) == (oa, ob))
            }
            Self::ExtensionFieldsInconsistent(a) => {
                matches!(other, Self::ExtensionFieldsInconsistent(oa) if a == oa)
            }
            Self::ValueNotInRange(a, b, c) => {
                matches!(other, Self::ValueNotInRange(oa, ob, oc) if (a, b, c) == (oa, ob, oc))
            }
            Self::ValueExceedsMaxInt => matches!(other, Self::ValueExceedsMaxInt),
            Self::ValueIsNegativeButExpectedUnsigned(a) => {
                matches!(other, Self::ValueIsNegativeButExpectedUnsigned(oa) if a == oa)
            }
            Self::SizeNotInRange(a, b, c) => {
                matches!(other, Self::SizeNotInRange(oa, ob, oc) if (a,b ,c) == (oa, ob,oc))
            }
            Self::BitLenNotInRange(a, b, c) => {
                matches!(other, Self::BitLenNotInRange(oa, ob, oc) if (a,b ,c) == (oa, ob,oc))
            }
            Self::OptFlagsExhausted => matches!(other, Self::OptFlagsExhausted),
            Self::EndOfStream => matches!(other, Self::EndOfStream),
            Self::TrailingOctetStringNotLast => matches!(other, Self::TrailingOctetStringNotLast),
            Self::TrailingOctetStringInOpenType => {
                matches!(other, Self::TrailingOctetStringInOpenType)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Error, ErrorKind};

    #[test]
    fn buffer_and_length_errors_display_and_compare() {
        let space = Error::insufficient_space_in_destination_buffer();
        let data = Error::insufficient_data_in_source_buffer();
        let limit = Error::length_determinant_exceeds_limit(10, 4);

        assert_eq!(space, Error::insufficient_space_in_destination_buffer());
        assert_eq!(data, Error::insufficient_data_in_source_buffer());
        assert_eq!(limit, Error::length_determinant_exceeds_limit(10, 4));
        assert_ne!(limit, Error::length_determinant_exceeds_limit(11, 4));
        assert_ne!(space, data);

        assert!(matches!(
            space.kind(),
            ErrorKind::InsufficientSpaceInDestinationBuffer(..)
        ));
        assert!(matches!(
            data.kind(),
            ErrorKind::InsufficientDataInSourceBuffer(..)
        ));
        assert!(matches!(
            limit.kind(),
            ErrorKind::LengthDeterminantExceedsLimit {
                length: 10,
                limit: 4,
                ..
            }
        ));

        let space_msg = space.kind().to_string();
        let data_msg = data.kind().to_string();
        let limit_msg = limit.kind().to_string();
        assert!(space_msg.starts_with(
            "There is insufficient space in the destination buffer for this operation"
        ));
        assert!(data_msg
            .starts_with("There is insufficient data in the source buffer for this operation"));
        assert!(limit_msg.starts_with(
            "The read length determinant exceeds the byte limit of 4 with the value 10"
        ));

        #[cfg(not(target_arch = "wasm32"))]
        {
            assert!(space_msg.contains(":\n"));
            assert!(data_msg.contains(":\n"));
            assert!(limit_msg.contains(":\n"));
        }
        #[cfg(target_arch = "wasm32")]
        {
            assert_eq!(
                space_msg,
                "There is insufficient space in the destination buffer for this operation"
            );
            assert_eq!(
                data_msg,
                "There is insufficient data in the source buffer for this operation"
            );
            assert_eq!(
                limit_msg,
                "The read length determinant exceeds the byte limit of 4 with the value 10"
            );
        }
    }
}
