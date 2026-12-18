//! parquet 55.2.0's decoding of the admitted footer: the differential
//! harness's oracle for the native footer (#3878).
use super::reader::Error;
use super::{compact, wire};
use parquet::file::metadata::{ParquetMetaData, ParquetMetaDataReader};

pub(super) fn decode(held: &[u8], shown: &wire::Presentation) -> Result<ParquetMetaData, Error> {
    let native = shown.apply(compact::native_metadata(held)?);
    super::physical::native(|| ParquetMetaDataReader::decode_metadata(&native))
}
