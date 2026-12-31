mod test_utils;

use asn1rs::descriptor::{ReadableType, WritableType};
use asn1rs::macros::asn;
use test_utils::{deserialize_uper, serialize_and_deserialize_uper, serialize_uper};
#[cfg(feature = "protobuf")]
use test_utils::{serialize_and_deserialize_protobuf, serialize_protobuf};

#[asn(sequence)]
#[derive(Debug, Default, PartialEq)]
pub struct WithSkippedField {
    #[asn(integer(0..255))]
    pub first: u8,
    #[asn(skip(String))]
    pub skipped: String,
    #[asn(boolean)]
    pub last: bool,
}

#[asn(sequence, extensible_after(skipped))]
#[derive(Debug, Default, PartialEq)]
pub struct ExtensibleAfterSkippedField {
    #[asn(boolean)]
    pub flag: bool,
    #[asn(skip(String))]
    pub skipped: String,
}

#[asn(sequence, extensible_after(skipped))]
#[derive(Debug, Default, PartialEq)]
pub struct ExtendedAfterSkippedField {
    #[asn(boolean)]
    pub flag: bool,
    #[asn(skip(String))]
    pub skipped: String,
    #[asn(optional(boolean))]
    pub first: Option<bool>,
}

#[test]
fn skipped_field_is_not_encoded_with_uper() {
    let value = WithSkippedField {
        first: 42,
        skipped: String::new(),
        last: true,
    };
    serialize_and_deserialize_uper(9, &[42, 0b1000_0000], &value);
    assert_eq!(
        serialize_uper(&value),
        serialize_uper(&WithSkippedField {
            skipped: "not encoded".to_string(),
            ..value
        })
    );
}

#[test]
#[cfg(feature = "protobuf")]
fn skipped_field_takes_no_protobuf_field_number() {
    let value = WithSkippedField {
        first: 42,
        skipped: String::new(),
        last: true,
    };
    // `last` is field 2, not 3
    serialize_and_deserialize_protobuf(&[8, 42, 16, 1], &value);
    assert_eq!(
        serialize_protobuf(&value),
        serialize_protobuf(&WithSkippedField {
            skipped: "not encoded".to_string(),
            ..value
        })
    );
}

#[test]
fn skipped_field_before_the_extension_marker_is_not_counted_with_uper() {
    let data = [0xc0, 0x40, 0x60, 0x00];
    serialize_and_deserialize_uper(
        26,
        &data,
        &ExtendedAfterSkippedField {
            flag: true,
            skipped: String::new(),
            first: Some(true),
        },
    );
    // A reader that does not know the addition skips it.
    assert!(deserialize_uper::<ExtensibleAfterSkippedField>(&data, 26).flag);
}
