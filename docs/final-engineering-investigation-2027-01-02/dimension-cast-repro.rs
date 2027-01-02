// Minimal reproduction of the original synthesized asset dimension conversion.
#[test]
fn oversized_dimension_is_not_silently_truncated() {
    let width = serde_free_original_conversion(4_294_967_297);
    assert_eq!(width, None);
}

fn serde_free_original_conversion(value: u64) -> Option<u32> {
    Some(value).map(|n| n as u32)
}

#[test]
fn checked_conversion_preserves_only_representable_dimensions() {
    let convert = |value: u64| u32::try_from(value).ok();
    assert_eq!(convert(4_294_967_297), None);
    assert_eq!(convert(1080), Some(1080));
}
