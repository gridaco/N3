use std::collections::BTreeMap;

/// Numbers for the names of values, because the card compares numbers and not words. Few
/// names are ever used, so none is forgotten.
#[derive(Debug, Default)]
pub(super) struct Names(BTreeMap<Box<str>, u32>);

impl Names {
    pub fn number_of(&mut self, name: &str) -> u32 {
        if let Some(number) = self.0.get(name) {
            return *number;
        }
        let number = self.0.len() as u32;
        self.0.insert(name.into(), number);
        number
    }
}
