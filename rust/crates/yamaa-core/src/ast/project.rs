//! The roots of a project's own files: the project file, a function file, a
//! codelist file and an analysis results file (#2844, design section 2).
//!
//! Each root owns the path arena of its file. An inline codelist source, and
//! an inline analysis results source, is a root of its own, with its own
//! arena, inside its declaration. Values are held as the engine reads them:
//! a front end converts each written scalar of a definition or a codelist
//! and reports one it cannot.

use super::{Comment, DocumentRef, Header, Meta, Named, Paths, Text, WhereClause};
use crate::cdisc_vocabulary::{DefineContext, GuideStatus};
use crate::project_environment::Submission;
use crate::project_function::Language;
use crate::value::{ColumnType, Value, ValueType};

/// A project file (PROJECT-1).
#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    pub header: Header,
    /// The function files of the project functions specifications may call
    /// (FUNC-1, FUNC-4).
    pub functions: Option<Vec<FunctionDeclaration>>,
    pub environments: Vec<HostEnvironment>,
    pub codelists: Vec<CodelistDeclaration>,
    /// A run reads a section's specifications; only Define-XML composition
    /// requires the rest.
    pub submission: Result<SubmissionDeclarations, SubmissionRefused>,
    pub paths: Paths,
    pub meta: Meta,
}

impl Project {
    pub fn environment(&self, language: Language) -> Option<&HostEnvironment> {
        self.environments
            .iter()
            .find(|environment| environment.language == language)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SubmissionDeclarations {
    pub study: Option<Study>,
    /// In written order (PROJECT-3).
    pub sections: Vec<Section>,
}

/// The schema admits only complete declarations, so only a document
/// admitted without it can be refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SubmissionRefused;

/// One host language's environment (PROJECT-2).
#[derive(Clone, Debug, PartialEq)]
pub struct HostEnvironment {
    pub language: Language,
    /// The packaging lock the installed called packages are verified
    /// against (FUNC-3), relative to the project file.
    pub lock: Option<Text>,
    pub meta: Meta,
}

/// Relative to the project file (D8). The file names its own function.
#[derive(Clone, Debug, PartialEq)]
pub struct FunctionDeclaration {
    pub file: Text,
    pub meta: Meta,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CodelistDeclaration {
    pub source: CodelistSource,
    pub meta: Meta,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CodelistSource {
    Inline(Box<Codelists>),
    /// A codelist file, relative to the project file.
    File(Text),
}

/// One project function (FUNC-4): a function file.
#[derive(Clone, Debug, PartialEq)]
pub struct Function {
    pub header: Header,
    pub name: Named,
    pub description: Text,
    /// Closed and ordered (FUNC-5).
    pub params: Vec<Parameter>,
    pub returns: ColumnType,
    pub may_return_missing: bool,
    /// Decimal places at which numeric test results are compared (FUNC-13).
    pub comparison_decimals: i64,
    pub implementations: Vec<Implementation>,
    /// Activation runs these before any study data is read (FUNC-11).
    pub tests: Vec<FunctionTest>,
    pub paths: Paths,
    pub meta: Meta,
}

impl Function {
    pub fn implementation(&self, language: Language) -> Option<&Implementation> {
        self.implementations
            .iter()
            .find(|implementation| implementation.language == language)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Parameter {
    pub name: Named,
    pub kind: ValueType,
    pub required: bool,
    /// The value an omitted optional argument takes (FUNC-7).
    pub default: Option<Value>,
    pub accepts_missing: bool,
    pub meta: Meta,
}

/// A statically written fully qualified callable (FUNC-8).
#[derive(Clone, Debug, PartialEq)]
pub struct Implementation {
    pub language: Language,
    pub callable: Text,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FunctionTest {
    pub id: Text,
    pub covers: Vec<Text>,
    pub args: Vec<(Named, Value)>,
    pub result: Value,
    pub meta: Meta,
}

/// One codelist source (CT-1).
#[derive(Clone, Debug, PartialEq)]
pub struct Codelists {
    /// A codelist file's own header; a source written in a project file has
    /// none.
    pub header: Option<Header>,
    /// The published terminology the codelists are drawn from; a source
    /// without one is sponsor-defined (CT-2).
    pub standard: Option<TerminologyStandard>,
    pub codelists: Vec<Codelist>,
    pub paths: Paths,
    pub meta: Meta,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TerminologyStandard {
    pub name: Text,
    pub publishing_set: Text,
    pub version: Text,
    pub meta: Meta,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Codelist {
    pub id: Named,
    pub name: Text,
    pub data_type: CodelistType,
    /// Whether the published list admits sponsor items marked extended (CT-6).
    pub extensible: bool,
    pub alias: Option<Text>,
    /// A transport format name (CT-12).
    pub format_name: Option<Text>,
    /// The whole value set of a bound column, in written order (CT-7).
    pub items: Option<Vec<CodelistItem>>,
    pub external: Option<ExternalDictionary>,
    pub meta: Meta,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodelistType {
    Text,
    Integer,
    Float,
}

impl CodelistType {
    pub fn column_type(self) -> ColumnType {
        match self {
            Self::Text => ColumnType::Str,
            Self::Integer => ColumnType::Int,
            Self::Float => ColumnType::Float,
        }
    }
    /// The type as `data_type` writes it, and as Define-XML writes a code
    /// list's `DataType`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Integer => "integer",
            Self::Float => "float",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CodelistItem {
    pub value: Value,
    pub decode: Option<Text>,
    pub rank: Option<i64>,
    /// The `OrderNumber` a document writes for the item (DEFINE-20).
    pub order: Option<i64>,
    pub alias: Option<Text>,
    pub extended: bool,
    pub meta: Meta,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExternalDictionary {
    pub dictionary: Text,
    pub version: Text,
    pub href: Option<Text>,
    pub meta: Meta,
}

/// The study the specifications belong to (DEFINE-1).
#[derive(Clone, Debug, PartialEq)]
pub struct Study {
    pub id: Named,
    pub name: Text,
    pub description: Text,
    pub protocol_name: Text,
    pub meta: Meta,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefineVersion {
    V2_0,
    V2_1(&'static str),
}
impl Default for DefineVersion {
    fn default() -> Self {
        Self::V2_1("2.1.11")
    }
}
impl DefineVersion {
    pub const VALUES: &'static [(&'static str, Self)] = &[
        ("2.0.0", Self::V2_0),
        ("2.1.0", Self::V2_1("2.1.0")),
        ("2.1.1", Self::V2_1("2.1.1")),
        ("2.1.2", Self::V2_1("2.1.2")),
        ("2.1.3", Self::V2_1("2.1.3")),
        ("2.1.4", Self::V2_1("2.1.4")),
        ("2.1.5", Self::V2_1("2.1.5")),
        ("2.1.6", Self::V2_1("2.1.6")),
        ("2.1.7", Self::V2_1("2.1.7")),
        ("2.1.8", Self::V2_1("2.1.8")),
        ("2.1.9", Self::V2_1("2.1.9")),
        ("2.1.10", Self::V2_1("2.1.10")),
        ("2.1.11", Self::V2_1("2.1.11")),
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::V2_0 => "2.0.0",
            Self::V2_1(release) => release,
        }
    }
    pub fn namespace(self) -> &'static str {
        match self {
            Self::V2_0 => "http://www.cdisc.org/ns/def/v2.0",
            Self::V2_1(_) => "http://www.cdisc.org/ns/def/v2.1",
        }
    }
    pub fn family(self) -> &'static str {
        match self {
            Self::V2_0 => "2.0",
            Self::V2_1(_) => "2.1",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub family: Submission,
    /// The ordered specifications; the only field a run needs.
    pub specs: Vec<Text>,
    /// The implementation guides binding the datasets (DEFINE-6), the first
    /// the default (D16).
    pub standards: Vec<ImplementationGuide>,
    /// The Define-XML target, relative to the project file (DEFINE-2).
    pub define: Option<Text>,
    pub define_version: DefineVersion,
    pub documents: Vec<SupportingDocument>,
    /// The transport file written for each composed dataset (JSON-1,
    /// XPT-1).
    pub transport: Option<Transport>,
    /// `def:Context` of the generated document (DEFINE-4).
    pub context: DefineContext,
    /// `en` when omitted.
    pub xml_lang: Text,
    pub xml_lang_scope: XmlLangScope,
    pub file_oid: Option<Text>,
    /// An authored `Study` OID; omission generates `STDY.<study.id>`
    /// (DEFINE-9).
    pub study_oid: Option<Text>,
    pub metadata_version: Option<MetadataVersion>,
    pub originator: Option<Text>,
    pub stylesheet: Option<Text>,
    /// An authored source-system name; omission names `yamaa` (DEFINE-12).
    pub source_system: Option<Text>,
    /// Omission selects the installed package version.
    pub source_system_version: Option<Text>,
    /// The analysis results sources an `adam` section declares, in written
    /// order (DEFINE-32); no other section declares any.
    pub analysis_results: Vec<AnalysisResultsDeclaration>,
    pub meta: Meta,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AnalysisResultsDeclaration {
    pub source: AnalysisResultsSource,
    pub meta: Meta,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AnalysisResultsSource {
    Inline(Box<AnalysisResults>),
    File(Text),
}

#[derive(Clone, Debug, PartialEq)]
pub struct AnalysisResults {
    pub header: Option<Header>,
    pub displays: Vec<ResultDisplay>,
    pub paths: Paths,
    pub meta: Meta,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResultDisplay {
    pub id: Named,
    pub oid: Option<Text>,
    pub name: Text,
    pub description: Text,
    pub documents: Vec<DocumentRef>,
    pub results: Vec<AnalysisResult>,
    pub meta: Meta,
}

/// One analysis result of a display (DEFINE-31). Its reason and purpose are
/// closed vocabularies, which stay text: the schema admits their values
/// (P-VOC-1).
#[derive(Clone, Debug, PartialEq)]
pub struct AnalysisResult {
    pub id: Named,
    pub oid: Option<Text>,
    pub description: Text,
    pub reason: Text,
    pub purpose: Text,
    pub datasets: Vec<AnalysisDataset>,
    /// How the datasets are joined, the comment of `arm:AnalysisDatasets`.
    pub join: Option<Comment>,
    pub documentation: Option<Comment>,
    pub programming_code: Option<ProgrammingCode>,
    pub meta: Meta,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AnalysisDataset {
    pub dataset: Named,
    pub conditions: Option<Vec<WhereClause>>,
    /// The received `WhereClauseDef` OID of the where clause, which only a
    /// reproduced dataset's clause declares.
    pub where_oid: Option<Text>,
    pub variables: Vec<Named>,
    pub meta: Meta,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProgrammingCode {
    pub context: Option<Text>,
    pub code: Option<Text>,
    pub documents: Vec<DocumentRef>,
    pub meta: Meta,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImplementationGuide {
    pub name: Text,
    pub version: Text,
    pub status: GuideStatus,
    pub meta: Meta,
}

/// The `TranslatedText` elements that carry `xml:lang` (DEFINE-21).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum XmlLangScope {
    #[default]
    All,
    OutsideAnalysisResults,
    None,
}

impl XmlLangScope {
    /// In the schema's order.
    pub const VALUES: &'static [(&'static str, Self)] = &[
        ("all", Self::All),
        ("outside_analysis_results", Self::OutsideAnalysisResults),
        ("none", Self::None),
    ];
    pub fn document(self) -> bool {
        self != Self::None
    }
    pub fn analysis_results(self) -> bool {
        self == Self::All
    }
}

/// The one transport file a section writes for each composed dataset
/// (JSON-4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transport {
    Xpt,
    DatasetJson,
    DatasetNdjson,
}

impl Transport {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Xpt => "xpt",
            Self::DatasetJson => "json",
            Self::DatasetNdjson => "ndjson",
        }
    }
}

/// A document a section's datasets may reference (DEFINE-13).
#[derive(Clone, Debug, PartialEq)]
pub struct SupportingDocument {
    pub id: Named,
    pub kind: DocumentKind,
    pub link: Text,
    pub title: Text,
    pub meta: Meta,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocumentKind {
    AnnotatedCrf,
    Supplemental,
    /// Listed only where it is referenced.
    Other,
}

/// Overrides of the generated metadata version (DEFINE-3).
#[derive(Clone, Debug, PartialEq)]
pub struct MetadataVersion {
    pub id: Named,
    /// Written as declared in place of `MDV.<id>`; only a section that lists
    /// reproduced metadata declares it (DEFINE-9, DEFINE-30).
    pub oid: Option<Text>,
    pub name: Text,
    pub description: Option<Text>,
    pub meta: Meta,
}
