//! Changes to a scene, written as the text of a USD layer that lies over the file.

use std::collections::BTreeMap;

/// What is changed about one thing, and about those below it.
#[derive(Debug, Clone, Default)]
pub struct Edits {
    /// One statement for each topic, so that a newer one replaces the one before.
    said: BTreeMap<&'static str, String>,
    below: BTreeMap<String, Edits>,
}

/// The topic that says what a thing is, such as `def Cube`. Without it the thing has to be in
/// the file.
pub const KIND: &str = "kind";
/// Topics that stand in front of the properties.
pub const METADATA: [&str; 6] = [
    "active",
    "apiSchemas",
    "inactiveIds",
    "instanceable",
    "references",
    "variants",
];

impl Edits {
    pub fn say(&mut self, path: &str, topic: &'static str, what: impl Into<String>) {
        self.at(path).said.insert(topic, what.into());
    }

    /// Says nothing any more about a thing and all below it.
    pub fn forget(&mut self, path: &str) {
        *self.at(path) = Self::default();
    }

    fn at(&mut self, path: &str) -> &mut Self {
        let names = path.split('/').filter(|name| !name.is_empty());
        names.fold(self, |thing, name| {
            thing.below.entry(name.to_owned()).or_default()
        })
    }

    pub fn text(&self) -> String {
        let about_all = self.said.values().map(|what| format!("{what}\n"));
        about_all.collect::<String>() + &self.text_below()
    }

    fn text_below(&self) -> String {
        self.below
            .iter()
            .map(|(name, thing)| thing.text_of(name))
            .collect()
    }

    fn text_of(&self, name: &str) -> String {
        let kind = self.said.get(KIND).map_or("over", String::as_str);
        let said = |is_wanted: fn(&str) -> bool| {
            let said = self.said.iter().filter(|(topic, _)| is_wanted(topic));
            said.map(|(_, what)| format!("{what}\n"))
                .collect::<String>()
        };
        let metadata = said(|topic| METADATA.contains(&topic));
        let properties = said(|topic| topic != KIND && !METADATA.contains(&topic));
        let below = self.text_below();
        format!("{kind} \"{name}\" (\n{metadata})\n{{\n{properties}{below}}}\n")
    }
}
