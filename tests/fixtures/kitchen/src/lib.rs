//! Code that behaves in every way a program on a device can.

/// Doubles.
///
/// ```
/// assert_eq!(kitchen::double(2), 4);
/// ```
pub fn double(number: u32) -> u32 {
    number * 2
}

/// Something from the shared C++ library, so that the program needs it.
#[cfg(target_os = "android")]
pub fn from_cpp() -> usize {
    #[link(name = "c++_shared")]
    extern "C" {
        #[link_name = "_ZSt9terminatev"]
        fn terminate();
    }
    terminate as *const () as usize
}
