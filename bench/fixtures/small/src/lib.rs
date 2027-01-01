//! One small test program: what a run costs when there is almost nothing to copy or to do.

pub fn checksum(bytes: &[u8]) -> u32 {
    bytes.iter().fold(1, |sum, byte| sum.rotate_left(5) ^ u32::from(*byte))
}

#[cfg(test)]
mod tests {
    use super::checksum;

    #[test]
    fn empty_input_keeps_the_seed() {
        assert_eq!(checksum(b""), 1);
    }

    #[test]
    fn order_matters() {
        assert_ne!(checksum(b"ab"), checksum(b"ba"));
    }

    #[test]
    fn one_byte_is_mixed_in() {
        assert_eq!(checksum(&[2]), 34);
    }
}
