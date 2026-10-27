use std::{fmt, io};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    InvalidHeader,
    UnexpectedEof {
        offset: usize,
        needed: usize,
        remaining: usize,
    },
    InvalidTag {
        offset: usize,
        expected: u64,
        actual: u64,
    },
    VaruintOverflow {
        offset: usize,
    },
    InvalidPointData {
        length: usize,
        point_size: usize,
    },
    InvalidUtf8(std::string::FromUtf8Error),
    LengthOverflow,
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidHeader => f.write_str("invalid reMarkable version 6 header"),
            Self::UnexpectedEof {
                offset,
                needed,
                remaining,
            } => write!(
                f,
                "unexpected end at byte {offset}: need {needed}, have {remaining}"
            ),
            Self::InvalidTag {
                offset,
                expected,
                actual,
            } => write!(
                f,
                "tag mismatch at byte {offset}: expected {expected:#x}, got {actual:#x}"
            ),
            Self::VaruintOverflow { offset } => write!(f, "varuint overflows u64 at byte {offset}"),
            Self::InvalidPointData { length, point_size } => write!(
                f,
                "point data length {length} is not divisible by {point_size}"
            ),
            Self::InvalidUtf8(e) => write!(f, "invalid scene string: {e}"),
            Self::LengthOverflow => f.write_str("encoded length exceeds the format limit"),
            Self::Io(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            Self::InvalidUtf8(e) => Some(e),
            _ => None,
        }
    }
}
impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}
impl From<std::string::FromUtf8Error> for Error {
    fn from(e: std::string::FromUtf8Error) -> Self {
        Self::InvalidUtf8(e)
    }
}
