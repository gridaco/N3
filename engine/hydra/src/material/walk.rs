//! Follows a network from what is seen back to where its values come from, and puts the
//! steps together that make them.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use glam::{DAffine3, Vec4};

use super::library::{Definition, Graph, Instead, Library, Node as Inner, Otherwise, Source};
use super::network::{Given, Link, Network, Node, value_of};
use super::nodes;
use super::pictures::Pictures;
use super::value::{Kind, Value};
use super::wiring::{Numbers, Wiring};

/// Deeper than any network that a person can follow. Each level takes about 6 KB of the stack,
/// and most threads have 2 MB.
const MOST_DEPTH: usize = 200;

pub struct Walk<'a> {
    network: &'a Network,
    library: &'a Library,
    pub pictures: &'a mut dyn Pictures,
    pub axes: Axes,
    pub wiring: Wiring,
    /// What comes out of the file's nodes.
    made: HashMap<(usize, &'a str), Made>,
    depth: usize,
    /// What cannot be shown, in plain sentences.
    pub missing: Vec<String>,
}

enum Made {
    /// It is being worked out right now.
    Waiting,
    Done(Option<Value>),
}

/// Leads from the renderer's world to the file's, and back.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Axes {
    pub place: [Vec4; 3],
    pub direction: [Vec4; 3],
    pub direction_back: [Vec4; 3],
}

impl Axes {
    /// From what leads from the file's world to the renderer's.
    pub fn new(to_ours: DAffine3) -> Self {
        let rows = |to: DAffine3| {
            let columns = to.matrix3.transpose();
            let row = |i: usize| columns.col(i).extend(to.translation[i]).as_vec4();
            [row(0), row(1), row(2)]
        };
        let mut turn = to_ours.inverse();
        turn.translation = Default::default();
        let columns = &mut turn.matrix3;
        for column in [
            &mut columns.x_axis,
            &mut columns.y_axis,
            &mut columns.z_axis,
        ] {
            *column = column.normalize();
        }
        Self {
            place: rows(to_ours.inverse()),
            direction: rows(turn),
            direction_back: rows(turn.inverse()),
        }
    }
}

/// Where a node is, and so where to look for its inputs.
#[derive(Clone, Copy)]
pub enum Scope<'s, 'a> {
    File(&'a Node),
    /// In the graph that the library has for another node.
    Graph(&'s Inside<'s, 'a>, &'a Inner),
}

/// By the number of a node and the name of its output.
type Results<'a> = HashMap<(usize, Option<&'a str>), Option<Value>>;

pub struct Inside<'s, 'a> {
    definition: &'a Definition,
    graph: &'a Graph,
    /// Where the node is that the graph is for.
    around: Scope<'s, 'a>,
    made: RefCell<Results<'a>>,
}

/// A node whose result is asked for.
pub struct Call<'c, 's, 'a> {
    pub walk: &'c mut Walk<'a>,
    pub scope: Scope<'s, 'a>,
    /// `None` for the nodes that only USD has.
    pub definition: Option<&'a Definition>,
}

impl<'a> Walk<'a> {
    pub fn new(
        network: &'a Network,
        library: &'a Library,
        pictures: &'a mut dyn Pictures,
        axes: Axes,
    ) -> Self {
        Self {
            network,
            library,
            pictures,
            axes,
            wiring: Wiring::default(),
            made: HashMap::new(),
            depth: 0,
            missing: Vec::new(),
        }
    }

    pub fn misses(&mut self, what: impl Into<String>) {
        let what = what.into();
        if !self.missing.contains(&what) {
            self.missing.push(what);
        }
    }

    /// A node of the file, ready to be asked for its inputs.
    pub fn call<'c>(&'c mut self, node: usize) -> Call<'c, 'c, 'a> {
        let node = &self.network.nodes[node];
        let identifier = match &node.identifier[..] {
            // What it was called before version 1.39.
            "ND_normalmap" => "ND_normalmap_float",
            same => same,
        };
        Call {
            definition: self.library.definition(identifier),
            walk: self,
            scope: Scope::File(node),
        }
    }

    /// What comes out of a node of the file.
    fn linked(&mut self, link: &'a Link) -> Option<Value> {
        let key = (link.node, &link.output[..]);
        match self.made.get(&key) {
            Some(Made::Done(value)) => return value.clone(),
            Some(Made::Waiting) => {
                self.misses("Some of its nodes wait for each other. They are left out.");
                return None;
            }
            None => {}
        }
        self.made.insert(key, Made::Waiting);
        let value = self.call(link.node).result(&link.output);
        self.made.insert(key, Made::Done(value.clone()));
        value
    }

    /// What comes out of a node inside a graph of the library.
    fn made_inside(
        &mut self,
        inside: &Inside<'_, 'a>,
        node: usize,
        output: Option<&'a str>,
    ) -> Option<Value> {
        if let Some(made) = inside.made.borrow().get(&(node, output)) {
            return made.clone();
        }
        let inner = &inside.graph.nodes[node];
        let definition = self.library.definition_of(inner);
        let value = Call {
            walk: self,
            scope: Scope::Graph(inside, inner),
            definition,
        }
        .result(output.unwrap_or_default());
        inside
            .made
            .borrow_mut()
            .insert((node, output), value.clone());
        value
    }

    /// What goes into a node, if anybody says so.
    fn given(&mut self, scope: Scope<'_, 'a>, name: &str, kind: Kind) -> Option<Value> {
        let value = match scope {
            Scope::File(node) => match node.given(name)? {
                Given::Numbers(numbers) => value_of(numbers, kind),
                Given::Text(text) => Some(Value::Text(text.clone())),
                Given::File(file) => Some(Value::File(file.clone())),
                Given::Link(link) => self.linked(link),
            },
            Scope::Graph(inside, node) => {
                let given = node.inputs.iter().find(|given| given.name == name)?;
                match &given.source {
                    Source::Value(value) => Some(value.clone()),
                    Source::Node(node, output) => {
                        self.made_inside(inside, *node, output.as_deref())
                    }
                    Source::Input(name) => self.input(inside.around, inside.definition, name),
                }
            }
        }?;
        self.fitting(value, kind)
    }

    /// Whether somebody says what goes into a node.
    fn is_given(&self, scope: Scope<'_, 'a>, name: &str) -> bool {
        match scope {
            Scope::File(node) => node.given(name).is_some(),
            Scope::Graph(inside, node) => {
                let given = node.inputs.iter().find(|given| given.name == name);
                given.is_some_and(|given| match &given.source {
                    Source::Input(name) => self.is_given(inside.around, name),
                    _ => true,
                })
            }
        }
    }

    /// What goes into a node, or what its definition has for it.
    fn input(
        &mut self,
        scope: Scope<'_, 'a>,
        definition: &'a Definition,
        name: &str,
    ) -> Option<Value> {
        let input = definition.input(name)?;
        if let Some(given) = self.given(scope, name, input.kind) {
            return Some(given);
        }
        match &input.otherwise {
            Otherwise::Value(value) => Some(value.clone()),
            Otherwise::Surroundings(name) => {
                let surrounding = self.library.surrounding(name)?;
                let definition = Some(definition);
                let mut call = Call {
                    walk: self,
                    scope,
                    definition,
                };
                nodes::surrounding(&mut call, surrounding).map(Value::Numbers)
            }
            Otherwise::Nothing => None,
        }
    }

    /// Files are not always strict about how many numbers go where.
    fn fitting(&mut self, value: Value, kind: Kind) -> Option<Value> {
        let (Value::Numbers(numbers), Some(count)) = (&value, kind.count()) else {
            return Some(value);
        };
        let numbers = *numbers;
        Some(Value::Numbers(match numbers.count() {
            same if same == count => return Some(value),
            1 => self.wiring.combine(&vec![numbers; count]),
            more if more > count => {
                let first: Vec<usize> = (0..count).collect();
                self.wiring.pick(numbers, &first)
            }
            2 => {
                let rest = Numbers::new(&[0.0, 1.0][..count - 2]);
                self.wiring.append(numbers, rest)
            }
            _ => self.wiring.append(numbers, Numbers::one(1.0)),
        }))
    }
}

impl<'c, 's, 'a> Call<'c, 's, 'a> {
    /// What the node does: `add`. Those that only USD has end with the type of the value.
    pub fn node(&self) -> &'a str {
        match (self.definition, self.scope) {
            (Some(definition), _) => &definition.node,
            (None, Scope::Graph(_, node)) => &node.node,
            (None, Scope::File(node)) => {
                let identifier = &node.identifier[..];
                let name = identifier.strip_prefix("ND_").unwrap_or(identifier);
                name.split_once('_').map_or(name, |(name, _)| name)
            }
        }
    }

    /// The full name, which ends with the types that it takes.
    pub fn identifier(&self) -> &'a str {
        match (self.definition, self.scope) {
            (Some(definition), _) => &definition.name,
            (None, Scope::File(node)) => &node.identifier,
            (None, Scope::Graph(_, node)) => &node.node,
        }
    }

    /// What the only output is.
    pub fn kind(&self) -> Option<Kind> {
        Some(self.definition?.output(None)?.kind)
    }

    /// Says that something about the node is not as it should be, with its name in the file.
    pub fn complaint(&self, what: &str) -> String {
        let mut scope = self.scope;
        while let Scope::Graph(inside, _) = scope {
            scope = inside.around;
        }
        let Scope::File(node) = scope else {
            unreachable!("every graph is there for a node of the file");
        };
        match self.scope {
            Scope::File(_) => format!("Its node `{}` {what}", node.identifier),
            Scope::Graph(_, inner) => {
                format!(
                    "Its node `{}` uses `{}`, which {what}",
                    node.identifier, inner.node
                )
            }
        }
    }

    /// What comes out of the node. Whatever cannot be shown is listed, and its place is
    /// taken by what its definition has for that.
    pub fn result(mut self, output: &str) -> Option<Value> {
        if self.walk.depth == MOST_DEPTH {
            self.walk
                .misses("Its nodes are too deep. The deepest ones are left out.");
            return None;
        }
        self.walk.depth += 1;
        let result = self.try_result(output);
        let value = result.unwrap_or_else(|what| {
            self.walk.misses(what);
            self.instead(output)
        });
        self.walk.depth -= 1;
        value
    }

    fn try_result(&mut self, output: &str) -> Result<Option<Value>, String> {
        if let Some(result) = nodes::result(self, output) {
            return result.map(Some);
        }
        let definition = self.definition;
        let definition = definition.ok_or_else(|| self.complaint("is not known."))?;
        let graph = definition.graph.as_ref();
        let graph = graph.ok_or_else(|| self.complaint("is not supported."))?;
        let inside = Inside {
            definition,
            graph,
            around: self.scope,
            made: RefCell::default(),
        };
        let named = graph.outputs.iter().find(|(name, _)| name == output);
        let Some((_, source)) = named.or(graph.outputs.first()) else {
            return Ok(None);
        };
        Ok(match source {
            Source::Value(value) => Some(value.clone()),
            Source::Node(node, output) => self.walk.made_inside(&inside, *node, output.as_deref()),
            Source::Input(name) => self.walk.input(self.scope, definition, name),
        })
    }

    fn instead(&mut self, output: &str) -> Option<Value> {
        let output = self.definition?.output(Some(output))?;
        match &output.instead {
            Instead::Input(name) => self.value(name),
            Instead::Value(value) => Some(value.clone()),
            Instead::Nothing => None,
        }
    }

    /// What goes into the node, or what its definition has for it.
    pub fn value(&mut self, name: &str) -> Option<Value> {
        let definition = self.definition?;
        self.walk.input(self.scope, definition, name)
    }

    /// The same, for what can only be numbers.
    pub fn numbers(&mut self, name: &str) -> Numbers {
        match self.value(name) {
            Some(Value::Numbers(numbers)) => numbers,
            _ => {
                let kind = self
                    .definition
                    .and_then(|definition| definition.input(name));
                let count = kind.and_then(|input| input.kind.count()).unwrap_or(1);
                Numbers::new(&[0.0; 4][..count])
            }
        }
    }

    pub fn text(&mut self, name: &str) -> Arc<str> {
        match self.value(name) {
            Some(Value::Text(text)) => text,
            _ => "".into(),
        }
    }

    /// What somebody says goes into the node.
    pub fn given(&mut self, name: &str, kind: Kind) -> Option<Value> {
        self.walk.given(self.scope, name, kind)
    }

    pub fn is_given(&self, name: &str) -> bool {
        self.walk.is_given(self.scope, name)
    }

    /// Numbers that go into a node of USD, which has no definition here.
    pub fn numbers_or(&mut self, name: &str, kind: Kind, otherwise: Numbers) -> Numbers {
        match self.given(name, kind) {
            Some(Value::Numbers(numbers)) => numbers,
            _ => otherwise,
        }
    }

    pub fn text_or(&mut self, name: &str, otherwise: &str) -> Arc<str> {
        match self.given(name, Kind::Text) {
            Some(Value::Text(text)) => text,
            _ => otherwise.into(),
        }
    }

    pub fn wiring(&mut self) -> &mut Wiring {
        &mut self.walk.wiring
    }
}
