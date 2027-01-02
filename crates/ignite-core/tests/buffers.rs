// SPDX-License-Identifier: MPL-2.0
use ignite_core::{
    common_prefix, count_backend, count_byte, histogram, histogram_backend, prefix_is_native,
    Backend,
};

#[test]
fn policy() {
    if std::env::var_os("IGNITE_CORE_EXPECT_NATIVE").is_some() {
        assert!(matches!(
            count_backend(),
            Backend::Assembly | Backend::Avx2 | Backend::Neon
        ));
        assert_eq!(histogram_backend(), Backend::Assembly);
        assert!(prefix_is_native());
    }
    if std::env::var_os("IGNITE_CORE_EXPECT_BLOOD").is_some() {
        assert_eq!(count_backend(), Backend::Blood);
        assert_eq!(histogram_backend(), Backend::Blood);
        assert!(!prefix_is_native());
    }
}

#[test]
fn histograms_match_independent_counts() {
    let bytes: Vec<u8> = (0..8192).map(|i| (i % 251) as u8).collect();
    for size in [0, 1, 15, 16, 17, 255, 256, 257, 4097, 8192] {
        let data = &bytes[..size];
        let bins = histogram(data);
        assert_eq!(bins.iter().sum::<usize>(), size);
        for needle in 0..=255u8 {
            let expected = data.iter().filter(|&&b| b == needle).count();
            assert_eq!(bins[usize::from(needle)], expected);
            assert_eq!(count_byte(data, needle), expected);
        }
    }
}

#[test]
fn prefix_handles_empty_unequal_and_misaligned_slices() {
    for size in [0, 1, 15, 16, 17, 63, 64, 65, 257, 4097] {
        let a: Vec<u8> = (0..size + 3).map(|i| (i % 251) as u8).collect();
        let data = &a[3..];
        let mut b = data.to_vec();
        assert_eq!(common_prefix(data, &b), size);
        assert_eq!(common_prefix(data, &b[..size / 2]), size / 2);
        assert_eq!(common_prefix(&b[..size / 2], data), size / 2);
        for index in [0, size / 2, size.saturating_sub(1)] {
            if index < size {
                b[index] ^= 1;
                assert_eq!(common_prefix(data, &b), index);
                assert_eq!(common_prefix(&b, data), index);
                b[index] ^= 1;
            }
        }
    }
}

#[test]
fn prefix_mismatches_at_every_vector_lane() {
    let a: Vec<u8> = (0..160).map(|i| (i % 251) as u8).collect();
    let mut b = a.clone();
    for offset in 0..32 {
        for index in offset..a.len() {
            b[index] ^= 1;
            assert_eq!(common_prefix(&a[offset..], &b[offset..]), index - offset);
            b[index] ^= 1;
        }
    }
}
