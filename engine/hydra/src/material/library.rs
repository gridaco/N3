//! The library of MaterialX: which nodes there are, what goes into them, and how most of
//! them are made of simpler ones.
//!
//! OpenUSD brings it as files. MaterialX itself could take nodes apart as well, but only by
//! changing whole documents, and Hydra's way into such a document writes numbers as text and
//! loses where pictures were found.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use roxmltree::{Document, Node as Element};

use super::value::{Kind, Value};

#[derive(Debug, Default)]
pub struct Library {
    definitions: HashMap<String, Definition>,
    /// The names of the definitions of each node, in the order of the files.
    by_node: HashMap<String, Vec<String>>,
    /// What stands for the surface at the place that is looked at, such as `Nworld`.
    surroundings: HashMap<String, Surrounding>,
}

/// One node of the library, for certain types of values.
#[derive(Debug, Clone)]
pub struct Definition {
    /// As files name it: `ND_add_float`.
    pub name: String,
    /// What it does: `add`.
    pub node: String,
    pub inputs: Vec<Input>,
    pub outputs: Vec<Output>,
    /// What it is made of. `None` for those that MaterialX has code for.
    pub graph: Option<Arc<Graph>>,
}

#[derive(Debug, Clone)]
pub struct Input {
    pub name: String,
    pub kind: Kind,
    pub otherwise: Otherwise,
}

/// What to take when a file says nothing.
#[derive(Debug, Clone)]
pub enum Otherwise {
    Value(Value),
    /// Something about the surface: the name is one of the library's.
    Surroundings(String),
    Nothing,
}

#[derive(Debug, Clone)]
pub struct Output {
    pub name: String,
    pub kind: Kind,
    /// What renderers that cannot do the node are asked to show.
    pub instead: Instead,
}

#[derive(Debug, Clone)]
pub enum Instead {
    /// What comes in here.
    Input(String),
    Value(Value),
    Nothing,
}

/// Something about the surface: `texcoord` with the index 0, or `normal` in the world.
#[derive(Debug, Clone)]
pub struct Surrounding {
    pub node: String,
    pub space: String,
    pub index: usize,
}

#[derive(Debug)]
pub struct Graph {
    pub nodes: Vec<Node>,
    pub outputs: Vec<(String, Source)>,
}

/// A node within a graph.
#[derive(Debug)]
pub struct Node {
    pub node: String,
    pub kind: Kind,
    /// The name of its definition, where only that makes it clear.
    pub definition: Option<String>,
    pub inputs: Vec<Given>,
}

#[derive(Debug)]
pub struct Given {
    pub name: String,
    pub kind: Kind,
    pub source: Source,
}

/// Where a value within a graph comes from.
#[derive(Debug, Clone)]
pub enum Source {
    Value(Value),
    /// Another node of the same graph, and the name of its output if it has several.
    Node(usize, Option<String>),
    /// What goes into the node that the graph is for.
    Input(String),
}

impl Definition {
    pub fn input(&self, name: &str) -> Option<&Input> {
        self.inputs.iter().find(|input| input.name == name)
    }

    /// The output with this name, or the first one.
    pub fn output(&self, name: Option<&str>) -> Option<&Output> {
        let named = |name| self.outputs.iter().find(|output| output.name == name);
        name.and_then(named).or(self.outputs.first())
    }

    fn kind(&self) -> Kind {
        match self.outputs.as_slice() {
            [one] => one.kind,
            _ => Kind::Several,
        }
    }
}

impl Library {
    /// Reads all files in these folders, those in the first ones first.
    pub fn read(folders: &[PathBuf]) -> Result<Self, String> {
        let mut files = Vec::new();
        for folder in folders {
            let before = files.len();
            find_files(folder, &mut files);
            files[before..].sort();
        }
        let mut library = Self::default();
        let mut parts = Parts::default();
        for file in &files {
            let text = fs::read_to_string(file)
                .map_err(|error| format!("{} cannot be read: {error}", file.display()))?;
            let document = Document::parse(&text)
                .map_err(|error| format!("{} is damaged: {error}", file.display()))?;
            library.collect(document.root_element(), &mut parts);
        }
        if library.definitions.is_empty() {
            return Err(format!("there is no library of MaterialX in {folders:?}"));
        }
        library.finish(parts);
        Ok(library)
    }

    pub fn definition(&self, name: &str) -> Option<&Definition> {
        self.definitions.get(name)
    }

    #[cfg(test)]
    pub fn definitions(&self) -> impl Iterator<Item = &Definition> {
        self.definitions.values()
    }

    pub fn surrounding(&self, name: &str) -> Option<&Surrounding> {
        self.surroundings.get(name)
    }

    /// The definition of a node inside a graph.
    pub fn definition_of(&self, node: &Node) -> Option<&Definition> {
        if let Some(name) = &node.definition {
            return self.definition(name);
        }
        let candidates = self.by_node.get(&node.node)?;
        let mut candidates = candidates.iter().map(|name| &self.definitions[name]);
        candidates.find(|definition| {
            let fits = |given: &Given| {
                let known = definition.input(&given.name);
                known.is_some_and(|input| input.kind == given.kind)
            };
            definition.kind() == node.kind && node.inputs.iter().all(fits)
        })
    }

    fn collect(&mut self, root: Element, parts: &mut Parts) {
        for element in root.children().filter(Element::is_element) {
            let text = |name| element.attribute(name).map(str::to_owned);
            let Some(name) = text("name") else { continue };
            match element.tag_name().name() {
                "nodedef" => {
                    let definition = Definition {
                        node: text("node").unwrap_or_default(),
                        inputs: children(element, "input").map(input).collect(),
                        outputs: children(element, "output").map(output).collect(),
                        graph: None,
                        name: name.clone(),
                    };
                    // The first folder wins, as in OpenUSD.
                    if self.definitions.contains_key(&name) {
                        continue;
                    }
                    if let Some(from) = text("inherit") {
                        parts.inherits.push((name.clone(), from));
                    }
                    let names = self.by_node.entry(definition.node.clone()).or_default();
                    names.push(name.clone());
                    self.definitions.insert(name, definition);
                }
                "nodegraph" => {
                    if let Some(definition) = text("nodedef") {
                        parts.uses.push((definition, name.clone()));
                    }
                    parts.graphs.insert(name, Arc::new(graph(element)));
                }
                "implementation" => {
                    if let (Some(definition), Some(graph)) = (text("nodedef"), text("nodegraph")) {
                        parts.uses.push((definition, graph));
                    }
                }
                "geompropdef" => {
                    let surrounding = Surrounding {
                        node: text("geomprop").unwrap_or_default(),
                        space: text("space").unwrap_or_default(),
                        index: text("index").and_then(|i| i.parse().ok()).unwrap_or(0),
                    };
                    self.surroundings.insert(name, surrounding);
                }
                _ => {}
            }
        }
    }

    /// Joins what can be in different files.
    fn finish(&mut self, parts: Parts) {
        for (name, from) in parts.inherits {
            let Some(from) = self.definitions.get(&from).cloned() else {
                continue;
            };
            let heir = self.definitions.get_mut(&name).expect("it was just read");
            for input in from.inputs {
                if heir.input(&input.name).is_none() {
                    heir.inputs.push(input);
                }
            }
            for output in from.outputs {
                if !heir.outputs.iter().any(|known| known.name == output.name) {
                    heir.outputs.push(output);
                }
            }
        }
        for (definition, graph) in parts.uses {
            let Some(graph) = parts.graphs.get(&graph) else {
                continue;
            };
            if let Some(definition) = self.definitions.get_mut(&definition) {
                definition.graph.get_or_insert_with(|| graph.clone());
            }
        }
    }
}

/// What has to wait until all files are read.
#[derive(Default)]
struct Parts {
    graphs: HashMap<String, Arc<Graph>>,
    /// Definitions and the graphs that they are made of.
    uses: Vec<(String, String)>,
    /// Definitions and those that they extend.
    inherits: Vec<(String, String)>,
}

fn find_files(folder: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for path in entries.flatten().map(|entry| entry.path()) {
        if path.is_dir() {
            find_files(&path, files);
        } else if path
            .extension()
            .is_some_and(|extension| extension == "mtlx")
        {
            files.push(path);
        }
    }
}

fn children<'a, 'input>(
    element: Element<'a, 'input>,
    tag: &'static str,
) -> impl Iterator<Item = Element<'a, 'input>> {
    let children = element.children();
    children.filter(move |child| child.has_tag_name(tag))
}

fn kind(element: Element) -> Kind {
    Kind::named(element.attribute("type").unwrap_or_default())
}

fn name(element: Element) -> String {
    element.attribute("name").unwrap_or_default().to_owned()
}

fn input(element: Element) -> Input {
    let kind = kind(element);
    let otherwise = if let Some(value) = element.attribute("value") {
        Value::parse(kind, value).map(Otherwise::Value)
    } else if let Some(name) = element.attribute("defaultgeomprop") {
        Some(Otherwise::Surroundings(name.to_owned()))
    } else {
        Value::zero(kind).map(Otherwise::Value)
    };
    Input {
        name: name(element),
        kind,
        otherwise: otherwise.unwrap_or(Otherwise::Nothing),
    }
}

fn output(element: Element) -> Output {
    let kind = kind(element);
    let instead = if let Some(input) = element.attribute("defaultinput") {
        Instead::Input(input.to_owned())
    } else {
        let value = element.attribute("default");
        let value = value.and_then(|value| Value::parse(kind, value));
        value
            .or(Value::zero(kind))
            .map_or(Instead::Nothing, Instead::Value)
    };
    Output {
        name: name(element),
        kind,
        instead,
    }
}

fn graph(element: Element) -> Graph {
    let is_node = |child: &Element| child.is_element() && !child.has_tag_name("output");
    let nodes: Vec<Element> = element.children().filter(is_node).collect();
    let places: HashMap<&str, usize> = nodes
        .iter()
        .enumerate()
        .filter_map(|(place, node)| Some((node.attribute("name")?, place)))
        .collect();
    let source = |given: Element| {
        if let Some(name) = given.attribute("interfacename") {
            return Some(Source::Input(name.to_owned()));
        }
        if let Some(name) = given.attribute("nodename") {
            let output = given.attribute("output").map(str::to_owned);
            return Some(Source::Node(*places.get(name)?, output));
        }
        Value::parse(kind(given), given.attribute("value")?).map(Source::Value)
    };
    let given = |child: Element| {
        Some(Given {
            name: name(child),
            kind: kind(child),
            source: source(child)?,
        })
    };
    Graph {
        nodes: nodes
            .iter()
            .map(|&node| Node {
                node: node.tag_name().name().to_owned(),
                kind: kind(node),
                definition: node.attribute("nodedef").map(str::to_owned),
                inputs: children(node, "input").filter_map(given).collect(),
            })
            .collect(),
        outputs: children(element, "output")
            .filter_map(|output| Some((name(output), source(output)?)))
            .collect(),
    }
}

/// The one that `openusd.py` builds, for tests.
#[cfg(test)]
pub fn library() -> &'static Library {
    use std::sync::LazyLock;

    static LIBRARY: LazyLock<Library> = LazyLock::new(|| {
        let folder = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../.cache/engine/openusd/26.11.1/libraries"
        );
        Library::read(&[folder.into()]).unwrap()
    });
    &LIBRARY
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn definitions_have_inputs_with_what_to_take_otherwise() {
        let image = library().definition("ND_image_color3").unwrap();
        assert_eq!(image.node, "image");
        assert_eq!(image.kind(), Kind::Color3);
        assert!(image.graph.is_none());
        let otherwise = |name| &image.input(name).unwrap().otherwise;
        let Otherwise::Value(Value::Text(mode)) = otherwise("uaddressmode") else {
            panic!("the mode is a word");
        };
        assert_eq!(&**mode, "periodic");
        let Otherwise::Surroundings(place) = otherwise("texcoord") else {
            panic!("the place comes from the shape");
        };
        let place = library().surrounding(place).unwrap();
        assert_eq!((&place.node[..], place.index), ("texcoord", 0));
    }

    #[test]
    fn definitions_that_extend_others_have_all_they_have() {
        let new = library()
            .definition("ND_standard_surface_surfaceshader")
            .unwrap();
        for input in ["base_color", "subsurface_radius", "opacity", "normal"] {
            assert!(new.input(input).is_some(), "{input}");
        }
        assert_eq!(new.kind(), Kind::Surface);
        assert!(new.graph.is_some());
    }

    /// A few nodes have several definitions that would do. Those have been compared with the
    /// ones that MaterialX itself finds.
    #[test]
    fn every_node_of_every_graph_has_a_definition() {
        let mut count = 0;
        for definition in library().definitions.values() {
            let Some(graph) = &definition.graph else {
                continue;
            };
            assert!(!graph.outputs.is_empty(), "{}", definition.name);
            for node in &graph.nodes {
                let found = library().definition_of(node);
                assert!(found.is_some(), "{} in {}", node.node, definition.name);
                count += 1;
            }
        }
        assert!(count > 1900, "{count}");
    }

    #[test]
    fn a_folder_without_a_library_is_an_error() {
        let error = Library::read(&["/nowhere".into()]).unwrap_err();
        assert!(error.contains("/nowhere"), "{error}");
    }
}
