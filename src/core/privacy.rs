pub fn should_record(exclude_present: bool, can_include: Option<u32>) -> bool {
    #[cfg(feature = "break-invariant")]
    {
        let _ = (exclude_present, can_include);
        return true;
    }
    #[cfg(not(feature = "break-invariant"))]
    {
        !exclude_present && !matches!(can_include, Some(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_monitoring_privacy_policy() {
        let cases = [
            (false, None, true),
            (false, Some(0), false),
            (false, Some(1), true),
            (false, Some(42), true),
            (true, None, false),
            (true, Some(0), false),
            (true, Some(1), false),
            (true, Some(42), false),
        ];
        for (exclude_present, can_include, expected) in cases {
            assert_eq!(should_record(exclude_present, can_include), expected);
        }
    }
}
