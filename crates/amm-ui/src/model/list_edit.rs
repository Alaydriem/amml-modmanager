use amm_core::structs::descriptor::ListItemField;

/// Edits of a list field's value: an HCL array of records. Each edit returns the new array and leaves
/// the one given as it was; an index outside the list returns the list unchanged.
pub struct ListEdit;

impl ListEdit {
    /// The list with one more record at the end, each key at its item field's default.
    pub fn add(list: &hcl::Value, item: &[ListItemField]) -> hcl::Value {
        let mut records = Self::records(list);
        let mut record = hcl::Map::new();
        for field in item {
            record.insert(field.name.clone(), field.default.clone());
        }
        records.push(hcl::Value::Object(record));
        hcl::Value::Array(records)
    }

    pub fn remove(list: &hcl::Value, index: usize) -> hcl::Value {
        let mut records = Self::records(list);
        if index < records.len() {
            records.remove(index);
        }
        hcl::Value::Array(records)
    }

    /// The record at `index` swapped with the one before it.
    pub fn move_up(list: &hcl::Value, index: usize) -> hcl::Value {
        let mut records = Self::records(list);
        if index > 0 && index < records.len() {
            records.swap(index - 1, index);
        }
        hcl::Value::Array(records)
    }

    /// The record at `index` swapped with the one after it.
    pub fn move_down(list: &hcl::Value, index: usize) -> hcl::Value {
        let mut records = Self::records(list);
        if index + 1 < records.len() {
            records.swap(index, index + 1);
        }
        hcl::Value::Array(records)
    }

    /// The record at `from` taken out and put back at `to`, the records between shifting by one. An index outside the
    /// list returns the list unchanged.
    pub fn move_to(list: &hcl::Value, from: usize, to: usize) -> hcl::Value {
        let mut records = Self::records(list);
        if from < records.len() && to < records.len() && from != to {
            let moved = records.remove(from);
            records.insert(to, moved);
        }
        hcl::Value::Array(records)
    }

    /// The list with key `name` of the record at `index` set to `value`.
    pub fn set(list: &hcl::Value, index: usize, name: &str, value: hcl::Value) -> hcl::Value {
        let mut records = Self::records(list);
        if let Some(hcl::Value::Object(record)) = records.get_mut(index) {
            record.insert(name.to_owned(), value);
        }
        hcl::Value::Array(records)
    }

    fn records(list: &hcl::Value) -> Vec<hcl::Value> {
        match list {
            hcl::Value::Array(records) => records.clone(),
            _ => Vec::new(),
        }
    }
}
