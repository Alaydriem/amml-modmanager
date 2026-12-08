use hcl::Value;

use crate::services::settings::{ChordText, ColorCodec};
use crate::structs::descriptor::{ColorEncoding, FieldKind, ListItemField, SettingField, SettingsSection, TextFormat};
use crate::structs::settings::{CheckedConfig, ConfigWarning, HclDocument, ValueFault};

/// Checks config values against a descriptor's settings schema. A number outside its range is clamped; any
/// other bad or missing value takes the field's default. A list keeps the records that are objects and repairs
/// each item key of a kept record on its own; a record that is not an object is dropped.
pub struct SchemaChecker;

impl SchemaChecker {
    pub fn check(sections: &[SettingsSection], doc: HclDocument) -> CheckedConfig {
        let mut document = doc;
        let mut warnings = Vec::new();
        for field in sections.iter().flat_map(|section| &section.fields) {
            let (replacement, found) = match document.get(&field.path) {
                Some(value) => match Self::resolve_all(field, &value) {
                    (_, found) if found.is_empty() => continue,
                    resolved => resolved,
                },
                None => (field.default.clone(), vec![ConfigWarning::Defaulted { path: field.path.clone() }]),
            };
            document = document.with(&field.path, &replacement);
            warnings.extend(found);
        }
        CheckedConfig { document, warnings }
    }

    /// The value when it fits the field as it is, or the warning that says how the check would replace it.
    pub fn check_value(field: &SettingField, v: &Value) -> Result<Value, ConfigWarning> {
        match Self::resolve(field, v) {
            (value, None) => Ok(value),
            (_, Some(warning)) => Err(warning),
        }
    }

    /// The value to keep for the field and, when it is not `v` itself, the warning that says why. A list that
    /// needed several repairs gives the first warning only: `resolve_all` has them all.
    pub fn resolve(field: &SettingField, v: &Value) -> (Value, Option<ConfigWarning>) {
        let (value, warnings) = Self::resolve_all(field, v);
        (value, warnings.into_iter().next())
    }

    /// The value to keep for the field and every warning of its repair. A list gives one warning per dropped
    /// record (`<path>[<index>]`) and one per repaired item key (`<path>[<index>].<key>`); any other field at
    /// most one. Its length is bounded by the length of the list in the file.
    pub fn resolve_all(field: &SettingField, v: &Value) -> (Value, Vec<ConfigWarning>) {
        if let (FieldKind::List { item, .. }, Some(records)) = (&field.kind, v.as_array()) {
            return Self::repair_list(&field.path, item, records);
        }
        match Self::coerce(&field.kind, &field.default, &field.path, v) {
            (value, Some(warning)) => (value, vec![warning]),
            (value, None) => (value, Vec::new()),
        }
    }

    /// Why a value does not fit the field, or `None` when it does.
    pub fn fault(field: &SettingField, v: &Value) -> Option<ValueFault> {
        Self::kind_fault(&field.kind, v)
    }

    /// Why a value does not fit a kind, or `None` when it does.
    pub fn kind_fault(kind: &FieldKind, v: &Value) -> Option<ValueFault> {
        let in_range = match kind {
            FieldKind::Bool => return if v.as_bool().is_some() { None } else { Some(ValueFault::WrongType) },
            FieldKind::Int { min, max, .. } => {
                let Some(number) = Self::integer(v) else {
                    return Some(ValueFault::WrongType);
                };
                (i128::from(*min)..=i128::from(*max)).contains(&number)
            }
            FieldKind::Float { min, max, .. } => {
                let Some(number) = v.as_f64() else {
                    return Some(ValueFault::WrongType);
                };
                (*min..=*max).contains(&number)
            }
            FieldKind::Enum { options, .. } => options.iter().any(|option| &option.value == v),
            FieldKind::Color { alpha, encoding } => return Self::color_fault(v, *alpha, *encoding),
            FieldKind::Chord => {
                let is_chord = v.as_str().is_some_and(|text| ChordText::parse(text).is_some());
                return if is_chord { None } else { Some(ValueFault::WrongType) };
            }
            FieldKind::Text { format, .. } => {
                let fits = v.as_str().is_some_and(|text| match format {
                    Some(TextFormat::Url) => Self::is_url(text),
                    None => true,
                });
                return if fits { None } else { Some(ValueFault::WrongType) };
            }
            FieldKind::Image => {
                let fits = v.as_str().is_some_and(Self::is_bare_file_name);
                return if fits { None } else { Some(ValueFault::WrongType) };
            }
            FieldKind::List { item, .. } => {
                let fits = v.as_array().is_some_and(|records| records.iter().all(|r| Self::record_fits(item, r)));
                return if fits { None } else { Some(ValueFault::WrongType) };
            }
        };
        if in_range { None } else { Some(ValueFault::OutOfRange) }
    }

    // the value to keep for one kind and the warning for the change, if any: a number out of range is clamped,
    // any other fault takes `default`
    fn coerce(kind: &FieldKind, default: &Value, path: &str, v: &Value) -> (Value, Option<ConfigWarning>) {
        let Some(fault) = Self::kind_fault(kind, v) else {
            return (v.clone(), None);
        };
        let clamped = match (fault, kind) {
            (ValueFault::OutOfRange, FieldKind::Int { min, max, .. }) => {
                let number = Self::integer(v).map(|number| number.clamp(i128::from(*min), i128::from(*max)));
                number.and_then(|number| i64::try_from(number).ok()).map(Value::from)
            }
            (ValueFault::OutOfRange, FieldKind::Float { min, max, .. }) => {
                v.as_f64().map(|number| Value::from(number.clamp(*min, *max)))
            }
            _ => None,
        };
        match clamped {
            Some(value) => (value, Some(ConfigWarning::Clamped { path: path.to_string() })),
            None => (default.clone(), Some(ConfigWarning::Defaulted { path: path.to_string() })),
        }
    }

    fn repair_list(path: &str, item: &[ListItemField], records: &[Value]) -> (Value, Vec<ConfigWarning>) {
        let mut kept = Vec::with_capacity(records.len());
        let mut warnings = Vec::new();
        for (index, record) in records.iter().enumerate() {
            let Some(object) = record.as_object() else {
                warnings.push(ConfigWarning::Defaulted { path: format!("{path}[{index}]") });
                continue;
            };
            let mut repaired = object.clone();
            for field in item {
                let key_path = format!("{path}[{index}].{}", field.name);
                let (value, warning) = match object.get(&field.name) {
                    Some(value) => Self::coerce(&field.kind, &field.default, &key_path, value),
                    None => (field.default.clone(), Some(ConfigWarning::Defaulted { path: key_path })),
                };
                if let Some(warning) = warning {
                    repaired.insert(field.name.clone(), value);
                    warnings.push(warning);
                }
            }
            kept.push(Value::Object(repaired));
        }
        (Value::Array(kept), warnings)
    }

    fn record_fits(item: &[ListItemField], record: &Value) -> bool {
        let Some(object) = record.as_object() else {
            return false;
        };
        item.iter()
            .all(|field| object.get(&field.name).is_some_and(|value| Self::kind_fault(&field.kind, value).is_none()))
    }

    // empty means no address
    fn is_url(text: &str) -> bool {
        if text.is_empty() {
            return true;
        }
        let rest = text.strip_prefix("https://").or_else(|| text.strip_prefix("http://"));
        rest.is_some_and(|rest| !rest.is_empty() && !rest.contains(char::is_whitespace))
    }

    // empty means no image
    fn is_bare_file_name(text: &str) -> bool {
        !text.contains(['/', '\\', ':']) && !text.contains("..") && text != "." && !text.chars().any(char::is_control)
    }

    /// A whole number. A float such as 2.0 is not one.
    pub(crate) fn integer(value: &Value) -> Option<i128> {
        let number = value.as_number()?;
        if number.is_f64() {
            return None;
        }
        number.as_i64().map(i128::from).or_else(|| number.as_u64().map(i128::from))
    }

    fn color_fault(v: &Value, alpha: bool, encoding: ColorEncoding) -> Option<ValueFault> {
        let has_unused_alpha =
            !alpha && encoding == ColorEncoding::HexString && v.as_str().is_some_and(|t| t.len() > 7);
        if ColorCodec::to_rgba(v, encoding).is_some() && !has_unused_alpha {
            return None;
        }
        let has_shape = match encoding {
            ColorEncoding::PackedRgbaU32 => Self::integer(v).is_some(),
            ColorEncoding::FloatArray4 => {
                Self::array4(v).is_some_and(|parts| parts.iter().all(|p| p.as_f64().is_some()))
            }
            ColorEncoding::ByteArray4 => {
                Self::array4(v).is_some_and(|parts| parts.iter().all(|p| Self::integer(p).is_some()))
            }
            ColorEncoding::HexString => false,
        };
        if has_shape { Some(ValueFault::OutOfRange) } else { Some(ValueFault::WrongType) }
    }

    fn array4(value: &Value) -> Option<&Vec<Value>> {
        value.as_array().filter(|parts| parts.len() == 4)
    }
}
