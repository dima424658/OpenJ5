//! Read and edit Janvar 5.1 calibration data in supported BIN images.
//!
//! The library provides firmware profiles, calibration encoding, checksum
//! calculation, and CTM parsers. It can be used without a desktop environment.
//!
//! ```no_run
//! use janvar_editor::{firmware::{Image, SaveMode}, ctm::Catalog};
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let bytes = std::fs::read("original.bin")?;
//! let mut image = Image::new(bytes)?;
//! let map = Catalog::parse(&std::fs::read("calibrations.j5")?)?;
//! let index = map.find([0x03, 0xD9, 0xCA, 0x09]).ok_or("Fan-on threshold missing")?;
//! map.entries()[index].numeric(&image)?.set(&mut image, 0, 102.0)?;
//! image.save("edited.bin".as_ref(), SaveMode::Create)?;
//! # Ok(())
//! # }
//! ```

pub mod ctm;
pub mod firmware;
#[doc(hidden)]
pub use ctm as j5;

pub mod lin;

#[cfg(test)]
#[path = "tests/fixtures.rs"]
mod test_fixtures;
