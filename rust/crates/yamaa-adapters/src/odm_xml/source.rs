//! Source admission: XML versus TAR detection and TAR member selection.
//!
//! A local file is opened once through the local file resolver: detection,
//! both archive passes and a plain XML file's read stream that handle, so
//! nothing is held whole and no second open can name another file.
//!
//! The resolver protocol has no streaming read, so a resolver's source is held
//! whole, under the per-file source bound of ten gigabytes and its own
//! [`Limit::SourceBytes`], before anything detects it or checks
//! `max_expanded_bytes`.
use super::{
    archive::{self, Member, Source, Stream, Tar, BLOCK},
    items,
    xml::Xml,
    Error, Fault,
};
use crate::{column_table::ColumnTable, file_resources::Resources, public_table::PublicTable};
use flate2::read::MultiGzDecoder;
use std::{
    io::{self, BufReader, Seek},
    path::Path,
    sync::Arc,
};
use yamaa_core::odm_items::{self, Limit, Member as MemberRefusal, Options};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Compression {
    None,
    Gzip,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    Xml,
    Tar(Compression),
}

/// The name is the caller's own file name, not a written path, so it may hold
/// a `:` or, on Unix, a `\`. Options are checked once the file is found,
/// before any of it is read.
pub(super) fn read(path: &Path, options: &Options) -> Result<PublicTable, Error> {
    let written = path
        .to_str()
        .ok_or(Error::Resource(crate::file_resources::Error::InvalidPath))?;
    let (resources, name) = crate::file_configuration::resources(written)
        .map_err(|crate::file_configuration::Error::Path(error)| refusal(error, Limit::XmlBytes))?;
    let file = resources
        .open_named(&name)
        .map_err(|error| refusal(error, Limit::XmlBytes))?;
    options.validate()?;
    let io_error = |error: io::Error| -> Error { Fault::from_io(&error).into() };
    let length = file.metadata().map_err(io_error)?.len();
    let open = || -> io::Result<Source<'_>> {
        let mut handle = &file;
        handle.rewind()?;
        Ok(Source::File(BufReader::new(&file)))
    };
    match detect(open, &name)? {
        Format::Xml => {
            admit_xml(length, options)?;
            // The handle detection read, never the name opened again.
            xml(open().map_err(io_error)?, options)
        }
        Format::Tar(compression) => tar(open, compression, length, options),
    }
}

pub(super) fn read_with_resolver(
    resolver: Arc<dyn crate::host_resources::Resolver>,
    source: &str,
    options: &Options,
) -> Result<PublicTable, Error> {
    options.validate()?;
    let (bytes, _) = Resources::with_resolver(resolver, source)
        .capture(source)
        .map_err(|error| refusal(error, Limit::SourceBytes))?;
    let name = source.rsplit(['/', '\\']).next().unwrap_or(source);
    let length = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    let open = || -> io::Result<Source<'_>> { Ok(Source::Bytes(&bytes)) };
    match detect(open, name)? {
        Format::Xml => {
            admit_xml(length, options)?;
            xml(&bytes[..], options)
        }
        Format::Tar(compression) => tar(open, compression, length, options),
    }
}

/// The input's extension selected the profile, so nothing detects an archive,
/// and the bytes are held already, so only `max_expanded_bytes` bounds them
/// (ODM-1).
pub(super) fn read_input(bytes: &[u8]) -> Result<ColumnTable, Error> {
    let options = Options::default();
    admit_xml(u64::try_from(bytes.len()).unwrap_or(u64::MAX), &options)?;
    let table = xml(bytes, &options)?;
    // The reader fills the columns of the clinical-item schema, which the
    // engine's own table admits unchanged.
    ColumnTable::from_public(&table)
        .ok()
        .filter(|table| yamaa_core::table::TableAccess::schema(table) == &odm_items::schema())
        .ok_or(Error::Table(crate::public_table::TableError::Internal))
}

/// A failure other than a capture over its bound is the resolver's, which the
/// caller's path reports as any caller's path does (FILE-7, FILE-8).
fn refusal(error: crate::file_resources::Error, limit: fn(u64) -> Limit) -> Error {
    match error {
        crate::file_resources::Error::Limit(bound) => {
            odm_items::Error::Limit(limit(u64::try_from(bound.limit).unwrap_or(u64::MAX))).into()
        }
        error => Error::Resource(error),
    }
}

fn admit_xml(length: u64, options: &Options) -> Result<(), Error> {
    if options.archive_member.is_some() {
        return Err(odm_items::Error::Member(MemberRefusal::RequiresArchive).into());
    }
    if length > options.max_expanded_bytes {
        return Err(odm_items::Error::Limit(Limit::XmlBytes(options.max_expanded_bytes)).into());
    }
    Ok(())
}

fn xml(bytes: impl io::Read, options: &Options) -> Result<PublicTable, Error> {
    items::read(Xml::new(
        bytes,
        Some(options.max_expanded_bytes),
        options.max_xml_depth,
    ))
}

fn tar<'f>(
    open: impl Fn() -> io::Result<Source<'f>>,
    compression: Compression,
    length: u64,
    options: &Options,
) -> Result<PublicTable, Error> {
    let io_error = |error: io::Error| -> Error { Fault::from_io(&error).into() };
    let changed = || odm_items::Error::Archive {
        reason: "TAR member changed between reads",
    };
    let limit = options.max_expanded_bytes;
    let mut first = open_tar(open().map_err(io_error)?, compression, length, limit);
    let (index, selected) = select(&mut first, options)?;
    let mut tar = open_tar(open().map_err(io_error)?, compression, length, limit);
    for position in 0..=index {
        let member = tar.next_member().map_err(io_error)?.ok_or_else(changed)?;
        if position == index && (member.name != selected.name || member.size != selected.size) {
            return Err(changed().into());
        }
    }
    items::read(Xml::new(
        tar.into_member(selected.size),
        None,
        options.max_xml_depth,
    ))
}

fn open_tar(source: Source<'_>, compression: Compression, length: u64, limit: u64) -> Tar<'_> {
    Tar::new(match compression {
        Compression::None => Stream::plain(source, length),
        Compression::Gzip => Stream::gzip(source, limit),
    })
}

fn detect<'f>(open: impl Fn() -> io::Result<Source<'f>>, name: &str) -> Result<Format, Error> {
    let io_error = |error: io::Error| -> Error { Fault::from_io(&error).into() };
    let archive = |reason| -> Error { odm_items::Error::Archive { reason }.into() };
    let mut head = [0_u8; BLOCK];
    let read = archive::read_up_to(&mut open().map_err(io_error)?, &mut head).map_err(io_error)?;
    let head = &head[..read];
    let name = name.to_ascii_lowercase();
    let suffix = [".tar", ".tar.gz", ".tgz"]
        .iter()
        .any(|suffix| name.ends_with(suffix));
    let not_archive = || {
        if suffix {
            Err(archive("not a TAR archive"))
        } else {
            Ok(Format::Xml)
        }
    };
    if head.starts_with(&[0x1F, 0x8B]) {
        let mut decoder = MultiGzDecoder::new(open().map_err(io_error)?);
        let mut block = [0_u8; BLOCK];
        let expanded = archive::read_up_to(&mut decoder, &mut block)
            .map_err(|_| archive("invalid gzip data"))?;
        return if expanded == BLOCK && archive::is_header(&block) {
            Ok(Format::Tar(Compression::Gzip))
        } else {
            not_archive()
        };
    }
    if let Ok(block) = <&[u8; BLOCK]>::try_from(head) {
        if archive::is_header(block) {
            return Ok(Format::Tar(Compression::None));
        }
    }
    let compressed: [(&[u8], &str); 3] = [
        (b"BZh", "bzip2"),
        (&[0xFD, b'7', b'z', b'X', b'Z', 0x00], "xz"),
        (&[0x28, 0xB5, 0x2F, 0xFD], "zstd"),
    ];
    for (magic, format) in compressed {
        if head.starts_with(magic) {
            return Err(odm_items::Error::Compression { format }.into());
        }
    }
    not_archive()
}

fn select(tar: &mut Tar<'_>, options: &Options) -> Result<(usize, Member), Error> {
    let mut count = 0_usize;
    let mut candidates = 0_usize;
    let mut selected = None;
    while let Some(member) = tar
        .next_member()
        .map_err(|error| -> Error { Fault::from_io(&error).into() })?
    {
        count += 1;
        if count > options.max_archive_members {
            return Err(odm_items::Error::Limit(Limit::ArchiveMembers(
                options.max_archive_members,
            ))
            .into());
        }
        let candidate = match &options.archive_member {
            None => archive::is_xml_name(&member.name) && !archive::is_os_metadata(&member.name),
            Some(name) => member.name == name.as_bytes(),
        };
        if candidate {
            candidates += 1;
            if selected.is_none() {
                selected = Some((count - 1, member));
            }
        }
    }
    let refusal = match &options.archive_member {
        None => MemberRefusal::Candidates { count: candidates },
        Some(name) => MemberRefusal::Matches {
            name: name.clone(),
            count: candidates,
        },
    };
    let (index, member) = match selected {
        Some(selected) if candidates == 1 => selected,
        _ => return Err(odm_items::Error::Member(refusal).into()),
    };
    let name = String::from_utf8_lossy(&member.name).into_owned();
    if !archive::is_safe_name(&member.name) {
        return Err(odm_items::Error::Member(MemberRefusal::Unsafe { name }).into());
    }
    if !member.regular {
        return Err(odm_items::Error::Member(MemberRefusal::Irregular { name }).into());
    }
    if member.sparse {
        return Err(odm_items::Error::Member(MemberRefusal::Sparse { name }).into());
    }
    if member.size > options.max_expanded_bytes {
        return Err(odm_items::Error::Limit(Limit::MemberBytes(options.max_expanded_bytes)).into());
    }
    Ok((index, member))
}
