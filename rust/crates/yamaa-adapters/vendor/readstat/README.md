# ReadStat source integration

This directory vendors the MIT-licensed SAS reader subset of ReadStat 1.1.9,
upstream commit `104ba03a8da116eb8c094abc18bc2530b733eda9` from
<https://github.com/WizardMac/ReadStat>, with the later upstream fixes listed
under [Upstream changes after 1.1.9](#upstream-changes-after-119), ported by
hand. Upstream `dev` was last reviewed through commit
`392c1530729049f557c24e6d7873ca511b0981f3` (2026-12-22), the review baseline:
every upstream commit up to it that changes a vendored file is listed there.
The upstream license is in `LICENSE`.
SAS writer/header-construction helpers are omitted from the shared upstream
header reader unit. The adapter exports only a read-only memory bridge and
builds no writer or hash-table code.

`build.rs` compiles this fixed source inventory into a static library through
`cc` when the default `readstat` feature is enabled. Disabling that feature
omits this native backend and the adapter's direct `cc` build dependency.
Linux, macOS, MSVC Windows, and MinGW Windows use the same C/Rust
bridge; C owns ReadStat unions and bitfields. No dynamic ReadStat library,
Python/R reader package, generated bindings, configure program, platform iconv,
or network access is needed during package builds. The iconv shim fails closed;
Rust strictly decodes the explicitly declared source encoding.

## Local changes

`local-changes.patch` is the complete delta: applied to the upstream files at
commit `104ba03a` that this directory vendors, each laid out at its path here
(`src/` dropped), it gives every file in this directory but this README and the
patch byte for byte, the integration bridge and iconv shim included. The ported
upstream fixes below are part of it. `python -m tools.ci.readstat patch` checks
that in `make check-repository`, fetching the upstream commit, and
`python -m tools.ci.readstat patch --write` regenerates the patch after a
deliberate change here; describe the change below in the same pull request.

`build.rs` compiles this C quietly, with a stack protector and, in an optimized
build, `_FORTIFY_SOURCE=2` wherever GCC or Clang builds for a Unix target (MSVC
compiles with `/GS` by default; MinGW would need `libssp`), unless `CC` or
`CFLAGS` holds `-fsanitize`: a fortified call hides its access from
AddressSanitizer. `make check-lint`
and the pull request Rust lane build it again with `-Wall -Wextra
-Wformat-security` as errors, under GCC and under Clang, through
`python -m tools.ci.readstat warnings`, so a change that adds a warning fails
there. To make that build clean, signed and unsigned comparisons convert
explicitly, as C converted them implicitly, except that a short read is now
compared with the requested length as a signed count, so a failed read (`-1`)
is refused rather than taken for a complete one (the bridge's reads never
fail); the transport reader keeps the seek result signed before storing the
file size, and marks its unused row-length parameter (#4871).

Local changes are limited to removal of writer helpers, the integration bridge
and iconv shim, checked
allocation initialization, byte-preserving conversion rejecting embedded NUL
(a refused value recorded by its record and field for the bridge),
source-authority encoding metadata treatment, early admission of a declared
column count against the file's bytes, SAS physical extent validation, shared ownership of column-text
metadata pages, unsupported compression signature
rejection, transport physical type/offset and partial-row validation, transport
version 8 observation count admission, refusal of a transport member of more
records than an `int` counts, overlapping RDC back-reference
propagation, accounting for records deleted in place, row length consistency
once columns are submitted, bounded work for moved-record references,
admission of the bytes that decompression writes, column
subheader length checks, and exact IBM numeric precision facts used by
narrowing. The row text scratch buffer is
sized from the validated submitted columns rather than from every column
attribute slot. A transport member that declares no variables (or a negative count) reaches
the metadata handler, as a SAS file without columns does, instead of failing
as an empty allocation. The transport row buffers hold the declared row length
or one byte more than the member has left, whichever is less, so a row wider
than the rest of the member reads short at once, as trailing padding or a
partial record, instead of allocating the declared width (#5073). A library
timestamp record that does not scan as a timestamp leaves the timestamp
unknown rather than comparing a month that was never scanned, and a SAS
compression literal shorter than a signature is compared from a zeroed buffer,
so either is read without an uninitialized byte. A SAS file of no pages reads
no page from its header: the search for metadata pages at the end starts after
the last page the first search examined, and `page_count - 1` no longer wraps. SAS metadata still records the embedded encoding but
does not override the explicit declaration. The bridge contains snapshot memory
IO callbacks and never initializes filesystem IO. Rust contains every callback
panic before it reaches C. The parent parser lifetime contains all callbacks.

Records deleted in place are skipped, never returned as rows, as upstream
reads them: a bit in the deleted-row bitmap of a data or mix page that carries
the deleted-rows flag `0x0080`, or the subheader compression code `0x05` of a
compressed row. A moved record that no reference reaches (code `0x09` or
`0x0d`) also counts as deleted here. The row-size subheader counts the deleted
records (offset 56 in 64-bit files and 28 otherwise). Upstream trusts that
count; locally the check is a count check: the number of records found marked
deleted must equal it. The second pass therefore reads past the last live
record, through flagged pages and later pages, until it has found as many marks
as the count says. It stops after the page on which it has found every live
record and that many marks, but reads every page of a dataset with no live
records, whose column metadata may follow, so a mark on a page it does not reach
is not read. A count left unmatched at the end stops the parse. A count above
the stored records, a mark beyond the count that the pass reaches, a bitmap that
does not fit its page and a page row beyond its bitmap also stop it. Each of these stops
goes through the bridge's `yamaa_readstat_deleted_records` hook, so it reports
cause `deleted_records`. The bitmap extent is checked term by term against the
rest of the page, so no 64-bit sum can wrap. The bridge never sets a row limit
or offset, so the accounting covers every stored record. Only the live records
become table rows, and a stored count above 32 bits is malformed.

A reference to a moved record (code `0x03`) reads the moved record's page
header, its subheader pointer and its stored bytes, not its whole page, so the
work of a reference does not grow with the page size. The stored bytes read
through all references may not exceed the bytes of the file's pages. A valid
file stays within them, since it reaches each moved record once; a file that
does not, such as one whose references reach the same record again and again,
is malformed. Each reference has a pointer of its own, so the headers and
pointers read stay within a multiple of the file size. A reference whose page
or subheader index is zero is malformed, not skipped.

Rust checks the fixed source-byte boundary from the shared `Limits` policy;
a table's rows, columns and cells have no fixed maximum (#4773). The C readers
admit a declared column count against the file's own bytes, eight per column,
before table-sized metadata allocation, and a count past them is a malformed
header. Allocation arithmetic and source page/header
extents are checked. The transport reader counts each record it parses in an
`int`, which the value handler takes as the record's position, so a member
holds no more records than the bridge's `yamaa_readstat_admit_record` admits:
the limit `yamaa_readstat_parse` is given, and never more than `INT_MAX`. A
file of one-byte records can hold more within the source-byte boundary; its
first record past the limit is malformed, before the count overflows (#4782).
Blank records held back are counted in 64 bits, so trailing padding of any
length is not a record. A SAS page count with its high bit set is malformed:
upstream reads it into a signed field, where it passes the upper bound and
overflows the check that the pages fill the file. Only live records are
decompressed: a compressed record after them is not read, in RDC as in RLE
(upstream decompresses each RDC record it reaches). Each decompresses to the
row length, and a two-byte RLE command writes up to 4,112 bytes, so the live
records times the row length are admitted as source bytes, through the
bridge's `yamaa_readstat_admit_bytes`, before a record is decompressed. The
compressed SAS row buffer is allocated after that admission, at the first
record decompressed, so after columns are submitted and their physical scalar
widths and offsets pass. The buffer records its length. Once columns are submitted, a row-size
subheader may repeat the row length but not change it, and each decompressor
refuses a row length that its buffer does not hold. Columns are submitted only
once every declared column has attributes and a name: a column without
attributes would otherwise read as a zero-width character column. A
column-name or column-attributes subheader shorter than its fixed part, 28
bytes in a 64-bit file and 20 otherwise, is malformed, and its length is
checked before its entry count is derived from it. Snapshot reads and seeks
validate their ranges against the held input.
The SAS header/page sizes are bounded by the captured snapshot framing, rather
than a separate 16 MiB threshold. Their minimum framing sizes still apply.
Text-blob count follows the 65,536 slots addressable by source uint16 references.
Each metadata page containing text is retained once. Text-blob slots borrow
their validated ranges from that owner, so repeated and overlapping subheader
pointers preserve their physical indices without allocating another copy of
the referenced bytes. The parser owns these pages until all metadata and rows
have been consumed.
A small independently repacked haven fixture with 4,097 valid text
blobs preserves all twenty numeric cells and is accepted by the independent
pandas SAS reader; no lower 4,096-blob ceiling is applied.

## Upstream changes after 1.1.9

Each upstream commit after `104ba03a`, through the review baseline, that
changes a vendored file is ported by hand, inside the local changes above, or
not ported, with its reason. The release checklist in `CONTRIBUTING.md`
reviews the commits after the baseline and moves it.

| Upstream commits | Change | Status |
| --- | --- | --- |
| `365c743e`, `78bb8a94` | A 64-bit subheader's eight-byte signature is compared in full, so a row stored uncompressed in a compressed dataset is not read as metadata when its first four bytes match a signature. Big-endian files keep their four-byte layout. | Ported |
| `d19f262e`, `634f40a8`, `5850fb57` (bitmap) | Records deleted in place are skipped: bitmap bits on flagged data and mix pages, and compression code `0x05`. The live count excludes them, including when a row offset applies, and the bitmap offset and the rows it covers are bounded. | Ported, with the deleted-record accounting above |
| `0a1771f7` | A compressed record SAS moved to another page is read at its reference (code `0x03`), from its moved slot (code `0x02` or `0x06`); a moved record no reference reaches (code `0x09` or `0x0d`) is skipped. | Ported; locally, a record no reference reaches counts as deleted, so the row-size subheader must count it, and a reference reads only the record it reaches, within the file's page bytes |
| `39027f57`, `b05b6456` | A version 8 transport file reads exactly the observations its `OBSV8` header counts, so trailing all-blank records are data. A zero count stays unknown. | Ported; locally the count is decimal digits that blanks may surround, and anything else is malformed. It must be met, and may be followed only by blank padding |
| `0dc2aeee` | Without a count, a trailing all-blank record at least 80 bytes wide is data, since padding is always shorter than one 80-byte record. This applies to version 5 files too. | Declined for version 5, and for a version 8 count of zero: it contradicts SAS-7, under which a trailing all-blank record may be padding when no count is recorded, and XPT-10, which refuses to write a trailing all-blank observation because a reader drops it. With a count, `39027f57` keeps such records. |
| `da9fcaa4` | A numeric value whose column width is outside 1 to 8 bytes fails instead of shifting by an undefined amount. | Ported. Every column has attributes when columns are submitted. An attributes subheader too short for its fixed part is refused before its entry count is derived, in both layouts, so the count of attribute slots never moves back and later subheaders describe further slots only. A submitted width cannot change, and the guard is defensive. |
| `5850fb57` (release field) | The header's release field is copied into a terminated buffer before `sscanf` reads it. | Ported |
| `3c68974f` | Allocation failures are checked. | Already covered by the local checked allocations |
| `73a35397` | Transport label buffers keep their memory when `realloc` fails. | Already covered by the local checked reallocations |
| `a0aa9f31` | RDC decompresses into the dataset's row buffer instead of allocating one per row. | Ported |
| `a2fcaa91` | A dataset with no records reads every page, so column metadata on a later page is not lost. | Ported |
| `4d3c7f77` | A zero-width character column is accepted; its values are empty text. | Ported. A column that has no attributes is not a zero-width column: submission waits for every column's attributes and name. |
| `b2d5407d`, `bb29605a`, `95aee731` | The release field accepts revision tags `J` and `TK` for SAS 8 and 9, any tag for other majors such as SAS 7, and the alternative magic number whose first 28 bytes are zero. | Ported |
| `d6ffcec1`, `73756b20` | Encoding code 136 names CP932 and code 38 names ISO-8859-10. | Ported. The name is recorded metadata only; the declared encoding decodes text. |
| `fdf4e1e0`, `5c446781`, `4010db5e`, `6f2bcc65`, `6443b805`, `1badba77`, `fa08c079` | Display format digits, widths and informats are read into each variable's format strings, in SAS datasets and version 8 transport files. | Not ported: the bridge passes on only names, widths and storage types, and display formats never select types, so these change no result. Reading informat text references would also refuse a file whose unused informat reference is out of range. |
| `1434a077` | SAS7BDAT display formats are rebuilt with a final period and malformed format widths or digits are refused; XPT format names grow to 32 characters for the SAS writer. | Not ported: the bridge passes on only names, widths and storage types, and display formats never select types. The format parser and SAS writer are not built; adding format refusals would reject unused metadata. |
| `d0e36ecb` | A transport file's format string keeps the period after its width when the format has no decimals, so `DATE9.` is no longer read as `DATE9`. | Not ported: the bridge passes on only names, widths and storage types, and display formats never select types, so this changes no result. |
| `38d4418e` | Header timestamps subtract their recorded time-zone offsets. | Not ported: the bridge does not pass header timestamps on. |
| `a1496e2c` | An unspecified encoding (code 0) is reported as none, and text converts from Windows-1252 by default. | Not ported: an unknown encoding is recorded as empty text, and the declared encoding always decodes text. |
| `725bb907` | `readstat_double_value` returns NaN for a tagged missing value, and a non-trimming conversion is added for Stata. | Not ported: the bridge reads missingness separately, and the SAS readers trim padding. |
| `6ed4ccda`, `98813868`, `ba4392e9`, `a4984d52`, `558aa896`, `913267ed`, `47579684` | Declarations, documentation, error codes and metadata in the shared files for the writers and the SPSS and Stata readers. | Not ported: the vendored subset builds neither, and the SAS readers do not use them. |
| `8884b6b3`, `2d942c31`, `1984af8e`, `95adba94`, `4d7587ea` | SAS writer changes in the shared SAS unit. | Not ported: the writer helpers are omitted. |
| `211c342a`, `f6a54c24` | `(void)` prototypes and comment typos. | Not ported: no behavior change. |
| `d8ed8fa9` | The SAS RLE compressor computes its output pointer only after its null check. | Not ported: it changes only the compressor, which the vendored subset does not build. |
| `f1f68265` | RDC decompression moves out of the SAS7BDAT reader into a shared RDC unit beside a new RDC compressor for the SAS writer; `readstat.h` documents the writer's RDC option. | Not ported: the move preserves the decompressor's behaviour, and the compressor and writer are not built. |
| `758a6b68` | SAS writer fixes for 32-bit files and row compression, with a new error code, its message and an index-leaf page type in the shared headers. | Not ported: the writer helpers are omitted, and the SAS readers use neither the error code nor the page type. |
| `dec82a9d` | In a 64-bit file, a page's unused-byte count or row bytes beyond the page size is refused before the deleted-row bitmap's offset is summed, so the sum cannot wrap. | Already covered by the local bounds, which hold each term to what remains of the page |
| `3c56562f` | A double outside an integer type's range, or a NaN, is clamped before a value is read as an 8-, 16- or 32-bit integer, where the cast was undefined. | Not ported: the bridge reads every number as a double, and nothing in the vendored subset calls the integer conversions; the writer change is in a file it does not hold. |

## Tests

The independent adapter controls cover XPT v5/v8, version 8 observation
counts, long field names, multiple members, numeric missing tags, declared
Unicode decoding, exact narrowing and 1960 epochs, SAS uncompressed/RLE/RDC
storage, records deleted in place, moved records, malformed/truncated input,
compressed-data corruption, and source limits. Files for the ported upstream
changes are assembled at test time from the documented layouts by
`tests/support/sas7bdat.rs` and `tests/support/xport.rs`.
Source fixtures and licenses are cataloged separately; expected values are
never generated with this reader.
