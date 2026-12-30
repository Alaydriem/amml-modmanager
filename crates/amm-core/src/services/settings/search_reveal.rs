use crate::structs::descriptor::{Descriptor, SettingField};
use crate::structs::settings::{SearchGroup, SearchResults};

/// Adds to the results of a search the settings that show since a `show_when` rule got another answer.
pub struct SearchReveal;

impl SearchReveal {
    /// Adds to `kept` what `found` has beyond it and takes nothing away, so the row in use stays. A new setting goes
    /// right after the setting that turned it on, so nothing above that one moves.
    pub fn add(descriptor: &Descriptor, kept: &mut SearchResults, found: SearchResults) {
        let mut new = Vec::new();
        for group in found.groups {
            if let SearchGroup::Settings { section, fields } = group {
                new.extend(fields.into_iter().map(|field| (section, field)));
            }
        }
        new.retain(|(section, field)| Self::place(kept, *section, *field).is_none());
        // the last first, so that several after one switch keep their order
        for (section, field) in new.into_iter().rev() {
            let switch = descriptor
                .settings
                .get(section)
                .and_then(|found| found.fields.get(field))
                .and_then(|found| Self::switch(descriptor, found))
                .and_then(|(section, field)| Some((section, Self::place(kept, section, field)?)));
            match switch {
                Some((switch_section, (group, at))) if switch_section == section => {
                    if let Some(SearchGroup::Settings { fields, .. }) = kept.groups.get_mut(group) {
                        fields.insert(at + 1, field);
                    }
                }
                _ => {
                    let after = switch.map_or(0, |(_, (group, _))| group + 1);
                    let own = kept.groups.iter_mut().skip(after).find_map(|group| match group {
                        SearchGroup::Settings { section: of, fields } if *of == section => Some(fields),
                        _ => None,
                    });
                    match own {
                        Some(fields) => fields.push(field),
                        None => {
                            let at = if switch.is_some() { after } else { kept.groups.len() };
                            kept.groups.insert(at, SearchGroup::Settings { section, fields: vec![field] });
                        }
                    }
                }
            }
        }
    }

    // the group and the position in it of a field in the results
    fn place(results: &SearchResults, section: usize, field: usize) -> Option<(usize, usize)> {
        results.groups.iter().enumerate().find_map(|(group, found)| match found {
            SearchGroup::Settings { section: of, fields } if *of == section => {
                Some((group, fields.iter().position(|at| *at == field)?))
            }
            _ => None,
        })
    }

    // the section and field of the setting that the `show_when` of `field` names
    fn switch(descriptor: &Descriptor, field: &SettingField) -> Option<(usize, usize)> {
        let rule = field.show_when.as_ref()?;
        descriptor.settings.iter().enumerate().find_map(|(section, found)| {
            Some((section, found.fields.iter().position(|other| other.path == rule.field)?))
        })
    }
}
