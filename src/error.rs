#[derive(Clone, Debug)]
pub enum WgpuError {
    GeneralError(String),
    UnsupportedFeature(&'static str),
    SingleValueOnly,
    IndexOutOfBounds(usize),
    InvalidRange(usize, usize),
    RangeOutOfBounds(usize, usize),
}
impl std::error::Error for WgpuError {}
impl std::fmt::Display for WgpuError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WgpuError::GeneralError(msg) => {
                write!(f, "Error: {}", msg)
            }
            WgpuError::UnsupportedFeature(feature) => {
                write!(
                    f,
                    "The feature '{}' is not supported by the Wgpu backend.",
                    feature
                )
            }
            WgpuError::SingleValueOnly => {
                write!(
                    f,
                    "This operation only supports a single value, but multiple were provided."
                )
            }
            WgpuError::IndexOutOfBounds(index) => {
                write!(f, "The specified index {} is out of bounds.", index)
            }
            WgpuError::RangeOutOfBounds(offset, len) => {
                write!(
                    f,
                    "The specified range (offset: {}, length: {}) is out of bounds.",
                    offset, len
                )
            }
            WgpuError::InvalidRange(start, end) => {
                write!(
                    f,
                    "The specified range (start: {}, end: {}) is invalid.",
                    start, end
                )
            }
        }
    }
}
