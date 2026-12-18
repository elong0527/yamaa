//! The header a yamaa document's root declares: the language version the
//! document needs and its file type (SCHEMA-2, LAYER-4, P-VER-1).
//!
//! The engine reads language version 1.0 ([`LANGUAGE_VERSION`], #3030 D76). A
//! root that declares `schema_version` is written in language version 0.5,
//! which the engine does not read: every reader refuses it as
//! `unsupported_language_version`, naming 0.5.
use crate::diagnostic::{ConditionCode, Context, Diagnostic};
use crate::json::Value as JsonValue;
use crate::schema::{Document, DocumentNode as N, SchemaContext as C, SchemaDiagnostic};
use std::fmt;

/// A yamaa language version, written `"1.N"`; only major version 1 exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LanguageVersion {
    minor: u32,
}

impl LanguageVersion {
    pub const fn new(minor: u32) -> Self {
        Self { minor }
    }
    pub fn parse(text: &str) -> Option<Self> {
        let minor = text.strip_prefix("1.")?;
        let canonical =
            minor == "0" || (minor.bytes().all(|b| b.is_ascii_digit()) && !minor.starts_with('0'));
        if minor.is_empty() || !canonical {
            return None;
        }
        minor.parse().ok().map(Self::new)
    }
    pub fn minor(self) -> u32 {
        self.minor
    }
    pub fn readable(self) -> impl Iterator<Item = LanguageVersion> {
        (0..=self.minor).map(Self::new)
    }
}

impl fmt::Display for LanguageVersion {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "1.{}", self.minor)
    }
}

/// A 1.M engine reads every 1.x file up to 1.M (SCHEMA-2); `info()` lists
/// those versions, oldest first, as `language_versions` (P-INFO-1).
pub const LANGUAGE_VERSION: LanguageVersion = LanguageVersion::new(0);

pub fn language_versions(reads: Option<LanguageVersion>) -> Vec<String> {
    reads
        .into_iter()
        .flat_map(LanguageVersion::readable)
        .map(|version| version.to_string())
        .collect()
}

/// The type a yamaa document declares in `type` (D4, P-TYPE-1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FileType {
    Spec,
    Project,
    Codelists,
    AnalysisResults,
    Function,
}

impl FileType {
    pub const ALL: [Self; 5] = [
        Self::Spec,
        Self::Project,
        Self::Codelists,
        Self::AnalysisResults,
        Self::Function,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Spec => "spec",
            Self::Project => "project",
            Self::Codelists => "codelists",
            Self::AnalysisResults => "analysis_results",
            Self::Function => "function",
        }
    }
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == text)
    }
    pub fn root_class(self) -> &'static str {
        match self {
            Self::Spec => "root_class",
            Self::Project => "project_class",
            Self::Codelists => "codelist_file_class",
            Self::AnalysisResults => "analysis_results_file_class",
            Self::Function => "function_definition_class",
        }
    }
}

pub fn declares_header(document: &Document) -> bool {
    let root = document.root();
    document.field(root, "yamaa").is_some() && document.field(root, "schema_version").is_none()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    pub version: LanguageVersion,
    pub file_type: FileType,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HeaderFault {
    Shape(SchemaDiagnostic),
    Legacy {
        reads: Vec<String>,
    },
    Version {
        node: usize,
        version: String,
        reads: Vec<String>,
    },
    FileType {
        node: usize,
        file_type: String,
        expected: FileType,
    },
}

fn shape(path: &str, code: ConditionCode, context: Vec<(&'static str, C)>) -> HeaderFault {
    HeaderFault::Shape(SchemaDiagnostic {
        path: path.into(),
        code,
        context,
    })
}

fn header_field<'a>(
    document: &'a Document,
    name: &'static str,
    expected: &str,
    class: Option<&str>,
) -> Result<(usize, &'a str), HeaderFault> {
    let Some(node) = document.field(document.root(), name) else {
        let mut context = vec![("field", C::Text(name.into()))];
        context.extend(class.map(|class| ("class", C::Text(class.into()))));
        return Err(shape(
            name,
            ConditionCode::SchemaMissingRequiredField,
            context,
        ));
    };
    match &document.nodes()[node] {
        N::Text(text) => Ok((node, text)),
        other => Err(shape(
            name,
            ConditionCode::SchemaInvalidFieldType,
            vec![
                ("expected", C::Text(expected.into())),
                ("actual", C::ValueKind(other.kind())),
            ],
        )),
    }
}

fn root_mapping(document: &Document, class: Option<&str>) -> Result<(), HeaderFault> {
    let root = &document.nodes()[document.root()];
    if matches!(root, N::Mapping(entries) if !entries.is_empty()) {
        return Ok(());
    }
    let context = vec![
        (
            "expected",
            C::Text(class.unwrap_or("non-empty dict").into()),
        ),
        ("actual", C::ValueKind(root.kind())),
    ];
    Err(shape("$", ConditionCode::SchemaInvalidFieldType, context))
}

fn read_version(
    document: &Document,
    reads: Option<LanguageVersion>,
    class: Option<&str>,
) -> Result<LanguageVersion, HeaderFault> {
    let (node, written) = header_field(document, "yamaa", "language_version", class)?;
    LanguageVersion::parse(written)
        .filter(|version| reads.is_some_and(|newest| *version <= newest))
        .ok_or_else(|| HeaderFault::Version {
            node,
            version: written.into(),
            reads: language_versions(reads),
        })
}

/// Read the header of a 1.x document before its schema closure is chosen.
/// An unquoted `1.0` is a float and fails as `invalid_field_type` (SCHEMA-2,
/// SCHEMA-4).
pub fn read_header(
    document: &Document,
    reads: Option<LanguageVersion>,
    expected: FileType,
) -> Result<Header, HeaderFault> {
    let class = expected.root_class();
    root_mapping(document, Some(class))?;
    if document.field(document.root(), "schema_version").is_some() {
        return Err(HeaderFault::Legacy {
            reads: language_versions(reads),
        });
    }
    let version = read_version(document, reads, Some(class))?;
    let (node, written) = header_field(document, "type", "str", Some(class))?;
    let file_type = FileType::parse(written)
        .filter(|declared| *declared == expected)
        .ok_or_else(|| HeaderFault::FileType {
            node,
            file_type: written.into(),
            expected,
        })?;
    Ok(Header { version, file_type })
}

impl HeaderFault {
    /// The finding in the document a call reads. Context values address that document.
    pub fn finding(&self) -> SchemaDiagnostic {
        match self {
            Self::Shape(finding) => finding.clone(),
            Self::Legacy { reads } => SchemaDiagnostic {
                path: "schema_version".into(),
                code: ConditionCode::HeaderLanguageVersion,
                context: vec![
                    ("version", C::Text(LEGACY_LANGUAGE_VERSION.into())),
                    ("language_versions", C::TextList(reads.clone())),
                ],
            },
            Self::Version { node, reads, .. } => SchemaDiagnostic {
                path: "yamaa".into(),
                code: ConditionCode::HeaderLanguageVersion,
                context: vec![
                    ("version", C::InputValue(*node)),
                    ("language_versions", C::TextList(reads.clone())),
                ],
            },
            Self::FileType { node, expected, .. } => SchemaDiagnostic {
                path: "type".into(),
                code: ConditionCode::HeaderFileType,
                context: vec![
                    ("type", C::InputValue(*node)),
                    ("expected", C::Text(expected.name().into())),
                ],
            },
        }
    }
}

/// The language at the `yamaa-v0.5.0` tag, which declares no type.
pub const LEGACY_LANGUAGE_VERSION: &str = "0.5";

/// The finding of [`HeaderFault::Legacy`], for a reader that holds no schema
/// closure, such as the lint.
pub fn legacy_refusal(reads: LanguageVersion) -> Diagnostic {
    let mut context = Context::new();
    version_context(
        &mut context,
        LEGACY_LANGUAGE_VERSION,
        &language_versions(Some(reads)),
    );
    Diagnostic::new(
        ConditionCode::HeaderLanguageVersion,
        vec!["schema_version".into()],
        context,
    )
}

pub fn declared_type(document: &Document) -> Option<FileType> {
    match &document.nodes()[document.field(document.root(), "type")?] {
        N::Text(text) => FileType::parse(text),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypeFault {
    Header(HeaderFault),
    Unknown { node: usize, file_type: String },
}

impl TypeFault {
    pub fn finding(&self) -> SchemaDiagnostic {
        match self {
            Self::Header(fault) => fault.finding(),
            Self::Unknown { node, .. } => SchemaDiagnostic {
                path: "type".into(),
                code: ConditionCode::HeaderFileType,
                context: vec![
                    ("type", C::InputValue(*node)),
                    (
                        "expected",
                        C::TextList(FileType::ALL.map(|kind| kind.name().into()).into()),
                    ),
                ],
            },
        }
    }
}

/// Read the type a document declares, expecting none: what the command line
/// dispatches on before any call reads the file (#3030 D122).
///
/// A root that declares one of the file types is read as [`read_header`] reads
/// that type. Any other root is read in the same order, `yamaa` first, then
/// `type`, with findings that name no class, since no closure is chosen.
pub fn read_declared_header(
    document: &Document,
    reads: LanguageVersion,
) -> Result<Header, TypeFault> {
    if document.field(document.root(), "schema_version").is_some() {
        return Err(TypeFault::Header(HeaderFault::Legacy {
            reads: language_versions(Some(reads)),
        }));
    }
    if let Some(declared) = declared_type(document) {
        return read_header(document, Some(reads), declared).map_err(TypeFault::Header);
    }
    root_mapping(document, None).map_err(TypeFault::Header)?;
    read_version(document, Some(reads), None).map_err(TypeFault::Header)?;
    let (node, written) = header_field(document, "type", "str", None).map_err(TypeFault::Header)?;
    Err(TypeFault::Unknown {
        node,
        file_type: written.into(),
    })
}

/// The finding for a file type a call takes as its argument, `written`, that
/// names none of the file types, as the type whose JSON Schema `schema` gives
/// (#3030 D149). The call reads no file, so the finding has no spec path.
pub fn unknown_file_type(written: &str) -> Diagnostic {
    Diagnostic::new(
        ConditionCode::ArgumentFileType,
        Vec::new(),
        Context::from([
            ("type".into(), text(written)),
            (
                "expected".into(),
                JsonValue::Array(FileType::ALL.map(|kind| text(kind.name())).into()),
            ),
        ]),
    )
}

fn text(value: &str) -> JsonValue {
    JsonValue::String(value.into())
}

pub(crate) fn version_context(context: &mut Context, version: &str, reads: &[String]) {
    context.insert("version".into(), text(version));
    context.insert(
        "language_versions".into(),
        JsonValue::Array(reads.iter().map(|version| text(version)).collect()),
    );
}

pub(crate) fn file_type_context(context: &mut Context, file_type: &str, expected: FileType) {
    context.insert("type".into(), text(file_type));
    context.insert("expected".into(), text(expected.name()));
}

/// A field of a 1.x document that names another yamaa file, and the type that
/// file must declare (SCHEMA-2). A layer's `parent` is read by the inheritance
/// traversal (LAYER-4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    pub field: String,
    pub written: String,
    pub expected: FileType,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ReferenceFault {
    Finding(SchemaDiagnostic),
    Field(Diagnostic),
}

fn text_items(document: &Document, node: Option<usize>) -> Vec<(usize, &str)> {
    let Some(N::Sequence(items)) = node.map(|node| &document.nodes()[node]) else {
        return Vec::new();
    };
    items
        .iter()
        .enumerate()
        .filter_map(|(index, &item)| match &document.nodes()[item] {
            N::Text(written) => Some((index, written.as_str())),
            _ => None,
        })
        .collect()
}

fn entries(document: &Document, node: usize) -> &[(usize, usize)] {
    match &document.nodes()[node] {
        N::Mapping(entries) => entries,
        _ => &[],
    }
}

fn listed(
    document: &Document,
    items: Option<usize>,
    prefix: &str,
    expected: FileType,
) -> Vec<Reference> {
    text_items(document, items)
        .into_iter()
        .map(|(index, written)| Reference {
            field: format!("{prefix}[{index}]"),
            written: written.into(),
            expected,
        })
        .collect()
}

/// The referencing fields a 1.x project file writes, in the order they are
/// written, which decides the refused file a check reports first. Only
/// written paths are references: an inline codelist or analysis results
/// source is not.
pub fn project_references(document: &Document) -> Vec<Reference> {
    let mut references = Vec::new();
    for &(key, value) in entries(document, document.root()) {
        let N::Text(field) = &document.nodes()[key] else {
            continue;
        };
        references.extend(match field.as_str() {
            "functions" => listed(document, Some(value), field, FileType::Function),
            "codelists" => listed(document, Some(value), field, FileType::Codelists),
            section @ ("sdtm" | "adam" | "send") => {
                let mut named = listed(
                    document,
                    document.field(value, "specs"),
                    &format!("{section}.specs"),
                    FileType::Spec,
                );
                // Only an `adam` section lists analysis results files
                // (DEFINE-32).
                if section == "adam" {
                    named.extend(listed(
                        document,
                        document.field(value, "analysis_results"),
                        "adam.analysis_results",
                        FileType::AnalysisResults,
                    ));
                }
                named
            }
            _ => Vec::new(),
        });
    }
    references
}

impl Reference {
    pub fn check(
        &self,
        source: &str,
        document: &Document,
        reads: LanguageVersion,
    ) -> Result<Header, ReferenceFault> {
        read_header(document, Some(reads), self.expected)
            .map_err(|fault| self.refuse(source, &fault))
    }

    pub fn refuse(&self, source: &str, fault: &HeaderFault) -> ReferenceFault {
        let mut context = Context::new();
        context.insert("source".into(), text(source));
        let code = match fault {
            HeaderFault::Shape(finding) => return ReferenceFault::Finding(finding.clone()),
            HeaderFault::Legacy { reads } => {
                version_context(&mut context, LEGACY_LANGUAGE_VERSION, reads);
                ConditionCode::ReferenceLanguageVersion
            }
            HeaderFault::Version { version, reads, .. } => {
                version_context(&mut context, version, reads);
                ConditionCode::ReferenceLanguageVersion
            }
            HeaderFault::FileType {
                file_type,
                expected,
                ..
            } => {
                file_type_context(&mut context, file_type, *expected);
                ConditionCode::ReferenceFileType
            }
        };
        ReferenceFault::Field(Diagnostic::new(code, vec![self.field.clone()], context))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_document::Tree as T;

    fn document(tree: T) -> Document {
        tree.document()
    }

    #[test]
    fn versions_are_written_1_n_and_order_by_their_minor_number() {
        for (text, minor) in [
            ("1.0", 0),
            ("1.1", 1),
            ("1.10", 10),
            ("1.4294967295", u32::MAX),
        ] {
            let version = LanguageVersion::parse(text).unwrap();
            assert_eq!(version.minor(), minor);
            assert_eq!(version.to_string(), text);
        }
        for text in [
            "",
            "1",
            "1.",
            "1.00",
            "1.01",
            "01.0",
            "2.0",
            "0.5",
            "1.0 ",
            " 1.0",
            "1.-1",
            "1.+1",
            "1.1.0",
            "1.4294967296",
            "v1.0",
        ] {
            assert_eq!(LanguageVersion::parse(text), None, "{text:?}");
        }
        assert!(LanguageVersion::new(9) < LanguageVersion::new(10));
        assert_eq!(language_versions(None), Vec::<String>::new());
        assert_eq!(language_versions(Some(LANGUAGE_VERSION)), ["1.0"]);
        assert_eq!(
            language_versions(Some(LanguageVersion::new(2))),
            ["1.0", "1.1", "1.2"]
        );
    }

    #[test]
    fn file_types_spell_their_type_and_name_their_root_class() {
        for (kind, name, class) in [
            (FileType::Spec, "spec", "root_class"),
            (FileType::Project, "project", "project_class"),
            (FileType::Codelists, "codelists", "codelist_file_class"),
            (
                FileType::AnalysisResults,
                "analysis_results",
                "analysis_results_file_class",
            ),
            (FileType::Function, "function", "function_definition_class"),
        ] {
            assert_eq!((kind.name(), kind.root_class()), (name, class));
            assert_eq!(FileType::parse(name), Some(kind));
        }
        assert_eq!(FileType::parse("environment"), None);
    }

    #[test]
    fn only_yamaa_without_schema_version_declares_the_header() {
        let both = document(T::map(vec![
            ("schema_version", T::text("1.0")),
            ("yamaa", T::text("1.0")),
        ]));
        assert!(!declares_header(&both));
        let legacy = document(T::map(vec![("schema_version", T::text("1.0"))]));
        assert!(!declares_header(&legacy));
        // A header-less 0.5 function or codelist file, or a scalar root.
        assert!(!declares_header(&document(T::map(vec![(
            "name",
            T::text("f")
        )]))));
        assert!(!declares_header(&document(T::text("yamaa"))));
        let versioned = document(T::map(vec![("yamaa", T::text("1.0"))]));
        assert!(declares_header(&versioned));
    }

    #[test]
    fn the_header_is_read_in_order_before_any_closure() {
        let header = |tree: T, reads, expected| read_header(&document(tree), reads, expected);
        let file = |version: T, kind: T| T::map(vec![("yamaa", version), ("type", kind)]);
        assert_eq!(
            header(
                file(T::text("1.0"), T::text("spec")),
                Some(LANGUAGE_VERSION),
                FileType::Spec
            ),
            Ok(Header {
                version: LanguageVersion::new(0),
                file_type: FileType::Spec,
            })
        );
        // A newer version than the engine reads, and any version when it reads none.
        for (version, reads, listed) in [
            ("1.1", Some(LANGUAGE_VERSION), vec!["1.0"]),
            ("1.0", None, vec![]),
            (
                "2.0",
                Some(LanguageVersion::new(3)),
                vec!["1.0", "1.1", "1.2", "1.3"],
            ),
            ("one", Some(LANGUAGE_VERSION), vec!["1.0"]),
        ] {
            let Err(HeaderFault::Version {
                version: declared,
                reads: read,
                ..
            }) = header(
                file(T::text(version), T::text("project")),
                reads,
                FileType::Spec,
            )
            else {
                panic!("{version} is not read");
            };
            assert_eq!(declared, version);
            assert_eq!(read, listed);
        }
        assert!(matches!(
            header(
                T::map(vec![("yamaa", T::text("1.9"))]),
                Some(LANGUAGE_VERSION),
                FileType::Spec
            ),
            Err(HeaderFault::Version { .. })
        ));
        let Err(HeaderFault::FileType {
            file_type,
            expected,
            ..
        }) = header(
            file(T::text("1.0"), T::text("project")),
            Some(LANGUAGE_VERSION),
            FileType::Spec,
        )
        else {
            panic!("a project file where a spec is expected");
        };
        assert_eq!((file_type.as_str(), expected), ("project", FileType::Spec));
        assert!(matches!(
            header(
                file(T::text("1.0"), T::text("codelist")),
                Some(LANGUAGE_VERSION),
                FileType::Codelists
            ),
            Err(HeaderFault::FileType { .. })
        ));
        let shapes = [
            (T::list(vec![]), "$", ConditionCode::SchemaInvalidFieldType),
            (T::map(vec![]), "$", ConditionCode::SchemaInvalidFieldType),
            (
                T::map(vec![("type", T::text("spec"))]),
                "yamaa",
                ConditionCode::SchemaMissingRequiredField,
            ),
            (
                file(T::float(1.0), T::text("spec")),
                "yamaa",
                ConditionCode::SchemaInvalidFieldType,
            ),
            (
                T::map(vec![("yamaa", T::text("1.0"))]),
                "type",
                ConditionCode::SchemaMissingRequiredField,
            ),
            (
                file(T::text("1.0"), T::list(vec![])),
                "type",
                ConditionCode::SchemaInvalidFieldType,
            ),
        ];
        for (tree, path, code) in shapes {
            let Err(HeaderFault::Shape(finding)) =
                header(tree, Some(LANGUAGE_VERSION), FileType::Function)
            else {
                panic!("{path}: a malformed header");
            };
            assert_eq!((finding.path.as_str(), finding.code), (path, code));
        }
        let Err(HeaderFault::Shape(finding)) = header(
            file(T::float(1.0), T::text("spec")),
            Some(LANGUAGE_VERSION),
            FileType::Spec,
        ) else {
            panic!("an unquoted version");
        };
        assert_eq!(
            finding.context,
            [
                ("expected", C::Text("language_version".into())),
                ("actual", C::ValueKind(crate::schema::DocumentKind::Float)),
            ]
        );
    }

    #[test]
    fn an_engine_reads_1_0_and_refuses_a_newer_version_at_yamaa() {
        // The engine reads 1.0 (D76): a 1.0 file of any type is read, and a
        // newer version fails at its own `yamaa`, naming the versions read.
        for kind in FileType::ALL {
            let read = document(T::map(vec![
                ("yamaa", T::text("1.0")),
                ("type", T::text(kind.name())),
            ]));
            assert_eq!(
                read_header(&read, Some(LANGUAGE_VERSION), kind),
                Ok(Header {
                    version: LanguageVersion::new(0),
                    file_type: kind,
                })
            );
        }
        let newer = document(T::map(vec![("yamaa", T::text("1.7"))]));
        let finding = read_header(&newer, Some(LANGUAGE_VERSION), FileType::Spec)
            .unwrap_err()
            .finding();
        assert_eq!(finding.code, ConditionCode::HeaderLanguageVersion);
        assert_eq!(finding.path, "yamaa");
        let node = newer.field(newer.root(), "yamaa").unwrap();
        assert_eq!(
            finding.context,
            [
                ("version", C::InputValue(node)),
                ("language_versions", C::TextList(vec!["1.0".into()])),
            ]
        );
    }

    #[test]
    fn a_schema_version_root_is_language_version_0_5_wherever_it_is_read() {
        // SCHEMA-2: the engine reads 1.0, so a root that declares
        // `schema_version`, with `yamaa` beside it or not, fails as
        // `unsupported_language_version` naming 0.5 (D125, D139): at its own
        // `schema_version` where a call reads it, and at the field that names
        // it where a referencing field does.
        for expected in FileType::ALL {
            for tree in [
                T::map(vec![
                    ("schema_version", T::text("1.0")),
                    ("yamaa", T::text("1.0")),
                    ("type", T::text(expected.name())),
                ]),
                T::map(vec![("schema_version", T::text("1.0"))]),
            ] {
                let legacy = document(tree);
                let fault = read_header(&legacy, Some(LANGUAGE_VERSION), expected).unwrap_err();
                assert_eq!(
                    fault,
                    HeaderFault::Legacy {
                        reads: vec!["1.0".into()]
                    },
                    "{expected:?}"
                );
                assert_eq!(
                    fault.finding(),
                    SchemaDiagnostic {
                        path: "schema_version".into(),
                        code: ConditionCode::HeaderLanguageVersion,
                        context: vec![
                            ("version", C::Text("0.5".into())),
                            ("language_versions", C::TextList(vec!["1.0".into()])),
                        ],
                    },
                    "{expected:?}"
                );
                let reference = Reference {
                    field: "sdtm.specs[0]".into(),
                    written: "dm.yaml".into(),
                    expected,
                };
                assert_eq!(
                    reference.check("/study/dm.yaml", &legacy, LANGUAGE_VERSION),
                    Err(ReferenceFault::Field(Diagnostic::new(
                        ConditionCode::ReferenceLanguageVersion,
                        vec!["sdtm.specs[0]".into()],
                        Context::from([
                            ("source".into(), text("/study/dm.yaml")),
                            ("version".into(), text("0.5")),
                            (
                                "language_versions".into(),
                                JsonValue::Array(vec![text("1.0")])
                            ),
                        ])
                    ))),
                    "{expected:?}"
                );
            }
        }
    }

    #[test]
    fn a_1_x_document_declares_its_type_and_a_0_5_document_none() {
        use crate::schema::DocumentKind as K;
        let file = |version: T, kind: T| T::map(vec![("yamaa", version), ("type", kind)]);
        let read = |tree: T| {
            let document = document(tree);
            (read_declared_header(&document, LANGUAGE_VERSION), document)
        };
        // Each type a 1.0 document declares is read without expecting it.
        for kind in FileType::ALL {
            let (header, document) = read(file(T::text("1.0"), T::text(kind.name())));
            assert_eq!(declared_type(&document), Some(kind));
            assert_eq!(
                header,
                Ok(Header {
                    version: LanguageVersion::new(0),
                    file_type: kind,
                })
            );
        }
        for tree in [
            T::map(vec![
                ("schema_version", T::text("1.0")),
                ("domain", T::text("DM")),
            ]),
            T::map(vec![
                ("schema_version", T::text("1.0")),
                ("yamaa", T::text("1.0")),
                ("type", T::text("spec")),
            ]),
        ] {
            let (header, _) = read(tree);
            let fault = header.unwrap_err();
            assert_eq!(
                fault,
                TypeFault::Header(HeaderFault::Legacy {
                    reads: vec!["1.0".into()]
                })
            );
            let finding = fault.finding();
            assert_eq!(
                (finding.path.as_str(), finding.code),
                ("schema_version", ConditionCode::HeaderLanguageVersion)
            );
            assert_eq!(
                finding.context,
                [
                    ("version", C::Text("0.5".into())),
                    ("language_versions", C::TextList(vec!["1.0".into()])),
                ]
            );
        }
        for tree in [
            file(T::text("1.1"), T::text("project")),
            file(T::float(1.0), T::text("function")),
            T::map(vec![("type", T::text("codelists"))]),
        ] {
            let document = document(tree);
            let kind = declared_type(&document).unwrap();
            assert_eq!(
                read_declared_header(&document, LANGUAGE_VERSION).unwrap_err(),
                TypeFault::Header(
                    read_header(&document, Some(LANGUAGE_VERSION), kind).unwrap_err()
                )
            );
        }
        let (header, _) = read(T::map(vec![("type", T::text("project"))]));
        assert_eq!(
            header.unwrap_err().finding().context,
            [
                ("field", C::Text("yamaa".into())),
                ("class", C::Text("project_class".into())),
            ]
        );
        let (header, document) = read(file(T::text("1.0"), T::text("environment")));
        let node = document.field(document.root(), "type").unwrap();
        let fault = header.unwrap_err();
        assert_eq!(
            fault,
            TypeFault::Unknown {
                node,
                file_type: "environment".into(),
            }
        );
        let finding = fault.finding();
        assert_eq!(
            (finding.path.as_str(), finding.code),
            ("type", ConditionCode::HeaderFileType)
        );
        assert_eq!(
            finding.context,
            [
                ("type", C::InputValue(node)),
                (
                    "expected",
                    C::TextList(vec![
                        "spec".into(),
                        "project".into(),
                        "codelists".into(),
                        "analysis_results".into(),
                        "function".into(),
                    ])
                ),
            ]
        );
        let (header, _) = read(file(T::text("1.4"), T::text("codelist")));
        assert!(matches!(
            header,
            Err(TypeFault::Header(HeaderFault::Version { .. }))
        ));
        let shapes = [
            (
                T::list(vec![]),
                "$",
                ConditionCode::SchemaInvalidFieldType,
                vec![
                    ("expected", C::Text("non-empty dict".into())),
                    ("actual", C::ValueKind(K::Sequence)),
                ],
            ),
            (
                T::map(vec![]),
                "$",
                ConditionCode::SchemaInvalidFieldType,
                vec![
                    ("expected", C::Text("non-empty dict".into())),
                    ("actual", C::ValueKind(K::Mapping)),
                ],
            ),
            (
                T::map(vec![("domain", T::text("DM"))]),
                "yamaa",
                ConditionCode::SchemaMissingRequiredField,
                vec![("field", C::Text("yamaa".into()))],
            ),
            (
                file(T::float(1.0), T::text("specification")),
                "yamaa",
                ConditionCode::SchemaInvalidFieldType,
                vec![
                    ("expected", C::Text("language_version".into())),
                    ("actual", C::ValueKind(K::Float)),
                ],
            ),
            (
                T::map(vec![("yamaa", T::text("1.0"))]),
                "type",
                ConditionCode::SchemaMissingRequiredField,
                vec![("field", C::Text("type".into()))],
            ),
            (
                file(T::text("1.0"), T::list(vec![])),
                "type",
                ConditionCode::SchemaInvalidFieldType,
                vec![
                    ("expected", C::Text("str".into())),
                    ("actual", C::ValueKind(K::Sequence)),
                ],
            ),
        ];
        for (tree, path, code, context) in shapes {
            let (header, _) = read(tree);
            let Err(TypeFault::Header(HeaderFault::Shape(finding))) = header else {
                panic!("{path}: a malformed header");
            };
            assert_eq!((finding.path.as_str(), finding.code), (path, code));
            assert_eq!(finding.context, context, "{path}");
        }
    }

    #[test]
    fn referencing_fields_name_the_type_their_file_declares() {
        let project = document(T::map(vec![
            (
                "functions",
                T::list(vec![T::text("f.yaml"), T::text("g.yaml")]),
            ),
            (
                "codelists",
                T::list(vec![
                    T::map(vec![("codelists", T::list(vec![]))]),
                    T::text("ct.yaml"),
                ]),
            ),
            (
                "adam",
                T::map(vec![
                    ("specs", T::list(vec![T::text("adsl.yaml")])),
                    (
                        "analysis_results",
                        T::list(vec![
                            T::map(vec![("displays", T::list(vec![]))]),
                            T::text("arm.yaml"),
                        ]),
                    ),
                ]),
            ),
            (
                "sdtm",
                T::map(vec![
                    ("specs", T::list(vec![T::text("dm.yaml")])),
                    // Only an `adam` section lists analysis results files.
                    ("analysis_results", T::list(vec![T::text("no.yaml")])),
                ]),
            ),
        ]));
        let found = project_references(&project)
            .into_iter()
            .map(|reference| (reference.field, reference.written, reference.expected))
            .collect::<Vec<_>>();
        assert_eq!(
            found,
            [
                ("functions[0]".into(), "f.yaml".into(), FileType::Function),
                ("functions[1]".into(), "g.yaml".into(), FileType::Function),
                ("codelists[1]".into(), "ct.yaml".into(), FileType::Codelists),
                ("adam.specs[0]".into(), "adsl.yaml".into(), FileType::Spec),
                (
                    "adam.analysis_results[1]".into(),
                    "arm.yaml".into(),
                    FileType::AnalysisResults,
                ),
                ("sdtm.specs[0]".into(), "dm.yaml".into(), FileType::Spec),
            ]
        );
        let reordered = document(T::map(vec![
            (
                "send",
                T::map(vec![("specs", T::list(vec![T::text("tx.yaml")]))]),
            ),
            ("codelists", T::list(vec![T::text("ct.yaml")])),
            ("functions", T::list(vec![T::text("f.yaml")])),
        ]));
        let fields = project_references(&reordered)
            .into_iter()
            .map(|reference| reference.field)
            .collect::<Vec<_>>();
        assert_eq!(fields, ["send.specs[0]", "codelists[0]", "functions[0]"]);
    }
}
