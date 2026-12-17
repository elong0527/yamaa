use super::{ConditionCode as C, Diagnostic, ProjectionError};
use crate::inheritance::Named;
use crate::json::Value as JsonValue;

pub enum InheritanceFinding<'a> {
    InvalidParent {
        declaring: &'a str,
        path: &'a str,
    },
    ParentUnavailable {
        declaring: &'a str,
        path: &'a str,
    },
    /// The layer `source` lies on the network share `parent_root` and writes
    /// `path` relative to itself, while the entry lies below `entry_root`: no
    /// written path names that location from the entry (LAYER-10, FILE-4).
    ParentOnAnotherShare {
        source: &'a str,
        path: &'a str,
        parent_root: &'a str,
        entry_root: &'a str,
    },
    /// The field `named` reaches a layer still being composed (LAYER-3).
    Cycle {
        path: &'a [String],
        returns_to_entry: bool,
        named: Named,
    },
    Repeated {
        declaring: &'a str,
        index: usize,
        path: &'a str,
        layer: &'a str,
    },
    Fragment {
        source: &'a str,
        entry: &'a str,
        field: &'a str,
    },
    /// A caller named a parent for an entry that declares `field`, `parent`
    /// or `include`, so the entry is no fragment (LAYER-4, #3694).
    NotFragment {
        field: &'a str,
        value: &'a str,
    },
    /// A layer declares a language version the engine does not read (SCHEMA-2).
    LanguageVersion {
        source: &'a str,
        entry: &'a str,
        version: &'a str,
        reads: &'a [String],
        named: Named,
        declaring: Option<&'a str>,
    },
    /// A layer declares a type other than `expected`, the one every layer of
    /// its chain declares (SCHEMA-2, LAYER-4, PROJECT-16).
    FileType {
        source: &'a str,
        entry: &'a str,
        file_type: &'a str,
        expected: crate::language::FileType,
        named: Named,
        declaring: Option<&'a str>,
    },
}

fn text(value: &str) -> JsonValue {
    JsonValue::String(value.into())
}

/// The `parent` or `include[i]` that names a refused layer, with the layer
/// that writes it recorded as `declaring_source`, which locates the issue in
/// that layer (P-ISSUE-1); none for the entry, which no field names.
fn naming_field(
    context: &mut super::Context,
    named: Named,
    declaring: Option<&str>,
) -> Result<Option<String>, ProjectionError> {
    match (named.field(), declaring) {
        (None, None) => Ok(None),
        (Some(field), Some(declaring)) => {
            context.insert("declaring_source".into(), text(declaring));
            Ok(Some(field))
        }
        _ => Err(ProjectionError::InvalidContext),
    }
}

impl InheritanceFinding<'_> {
    pub fn diagnostic(self) -> Result<Diagnostic, ProjectionError> {
        let mut context = super::Context::new();
        let parent = || String::from("parent");
        let (code, path) = match self {
            Self::InvalidParent { declaring, path } => {
                context.insert("reason".into(), text("remote_reference"));
                context.insert("source".into(), text(declaring));
                context.insert("parent".into(), text(path));
                (C::InheritanceInvalidParent, parent())
            }
            Self::ParentUnavailable { declaring, path } => {
                context.insert("path".into(), text(path));
                context.insert("source".into(), text(declaring));
                (C::InheritanceParentUnavailable, parent())
            }
            Self::ParentOnAnotherShare {
                source,
                path,
                parent_root,
                entry_root,
            } => {
                context.insert("source".into(), text(source));
                context.insert("path".into(), text(path));
                context.insert("parent_root".into(), text(parent_root));
                context.insert("entry_root".into(), text(entry_root));
                (C::InheritanceParentOnAnotherShare, parent())
            }
            Self::Cycle {
                path,
                returns_to_entry,
                named,
            } => {
                // A parent a caller names that is the entry itself closes
                // the cycle at the argument that names it.
                let field = match named {
                    Named::CallerParent => String::from("parent"),
                    named => named.field().ok_or(ProjectionError::InvalidContext)?,
                };
                if path.len() < 2 || path.first() != path.last() {
                    return Err(ProjectionError::InvalidContext);
                }
                context.insert(
                    "reason".into(),
                    text(if returns_to_entry {
                        "parent_chain_returns_to_entry"
                    } else {
                        "parent_chain_returns_to_active_layer"
                    }),
                );
                context.insert(
                    "cycle".into(),
                    JsonValue::Array(path.iter().map(|s| text(s)).collect()),
                );
                context.insert("source".into(), text(&path[path.len() - 2]));
                (C::InheritanceCycle, field)
            }
            Self::Repeated {
                declaring,
                index,
                path,
                layer,
            } => {
                context.insert("layer".into(), text(layer));
                context.insert("path".into(), text(path));
                context.insert("source".into(), text(declaring));
                let field = Named::Include(index).field().expect("an include entry");
                (C::InheritanceRepeatedLayer, field)
            }
            Self::Fragment {
                source,
                entry,
                field,
            } => {
                context.insert("construct".into(), text(field));
                context.insert("entry".into(), text(entry));
                context.insert("source".into(), text(source));
                (C::InheritanceFragmentField, field.into())
            }
            Self::NotFragment { field, value } => {
                context.insert("construct".into(), text(field));
                context.insert("value".into(), text(value));
                (C::InheritanceNotFragment, String::from("parent"))
            }
            Self::LanguageVersion {
                source,
                entry,
                version,
                reads,
                named,
                declaring,
            } => {
                context.insert("source".into(), text(source));
                context.insert("entry".into(), text(entry));
                crate::language::version_context(&mut context, version, reads);
                match naming_field(&mut context, named, declaring)? {
                    None => (C::HeaderLanguageVersion, "yamaa".into()),
                    Some(field) => (C::InheritanceParentLanguageVersion, field),
                }
            }
            Self::FileType {
                source,
                entry,
                file_type,
                expected,
                named,
                declaring,
            } => {
                context.insert("source".into(), text(source));
                context.insert("entry".into(), text(entry));
                crate::language::file_type_context(&mut context, file_type, expected);
                match naming_field(&mut context, named, declaring)? {
                    None => (C::HeaderFileType, "type".into()),
                    Some(field) => (C::InheritanceParentFileType, field),
                }
            }
        };
        Ok(Diagnostic::new(code, vec![path], context))
    }
}
