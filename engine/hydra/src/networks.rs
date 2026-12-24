//! Materials as Hydra has them, in the words of [`crate::material`].

use std::collections::HashMap;

use crate::material::{File, Given, Link, Network, Node};
use crate::{bridge, color};

/// Those that renderers like this one understand. The most telling one comes first: the one
/// for renderers that know MaterialX, and then the one for everyone. Without any, this names
/// the renderers that the material is made for.
pub fn choose(networks: Vec<bridge::Network>) -> Result<Vec<bridge::Network>, Vec<String>> {
    let (mut ours, others): (Vec<_>, Vec<_>) = networks
        .into_iter()
        .partition(|network| matches!(network.renderers.as_str(), "mtlx" | ""));
    if ours.is_empty() && !others.is_empty() {
        let mut names: Vec<_> = others.into_iter().map(|other| other.renderers).collect();
        names.sort();
        return Err(names);
    }
    ours.sort_by_key(|network| network.renderers.is_empty());
    Ok(ours)
}

/// Lists in plain sentences what cannot be read.
pub fn read(network: bridge::Network) -> (Network, Vec<String>) {
    let mut missing = Vec::new();
    let names = network.nodes.iter().enumerate();
    let names: HashMap<_, _> = names
        .map(|(place, node)| (node.name.clone(), place))
        .collect();
    let result = |name: &str| {
        let result = network.results.iter().find(|result| result.name == name)?;
        link(result, &names)
    };
    let mut read = Network {
        surface: result("surface"),
        displacement: result("displacement"),
        volume: result("volume"),
        nodes: Vec::new(),
    };
    read.nodes = network
        .nodes
        .into_iter()
        .map(|node| {
            let inputs = node.inputs.into_iter().filter_map(|input| {
                let name = input.name.clone();
                match given(input, &names) {
                    Ok(given) => Some((name, given)),
                    Err(what) => {
                        let node = &node.identifier;
                        missing.push(format!("In its node `{node}`, `{name}` {what}"));
                        None
                    }
                }
            });
            Node {
                inputs: inputs.collect(),
                identifier: node.identifier.clone(),
            }
        })
        .collect();
    // The nodes come in no particular order.
    missing.sort();
    missing.dedup();
    (read, missing)
}

fn link(input: &bridge::Input, names: &HashMap<String, usize>) -> Option<Link> {
    Some(Link {
        node: *names.get(&input.node)?,
        output: input.result.clone(),
    })
}

/// The error completes a sentence that begins with the name of the input.
fn given(input: bridge::Input, names: &HashMap<String, usize>) -> Result<Given, String> {
    if !input.node.is_empty() {
        let link = link(&input, names);
        return link
            .map(Given::Link)
            .ok_or_else(|| format!("is connected to `{}`, which is not there.", input.node));
    }
    if !input.unknown.is_empty() {
        return Err(format!(
            "is of the type `{}`, which has no meaning there.",
            input.unknown
        ));
    }
    if !input.file.is_empty() {
        return Ok(Given::File(File {
            path: input.file.into(),
            is_found: input.is_found,
            color_space: input.color_space.into(),
        }));
    }
    if input.numbers.is_empty() {
        return Ok(Given::Text(input.word.into()));
    }
    let mut numbers = input.numbers;
    if let (3 | 4, false) = (numbers.len(), input.color_space.is_empty()) {
        color::make_linear(&mut numbers[..3], &input.color_space)
            .map_err(|_| format!("is in the unknown color space `{}`.", input.color_space))?;
    }
    Ok(Given::Numbers(numbers))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made_for(renderers: &[&str]) -> Vec<bridge::Network> {
        let network = |renderers: &&str| bridge::Network {
            renderers: renderers.to_string(),
            ..Default::default()
        };
        renderers.iter().map(network).collect()
    }

    #[test]
    fn the_most_telling_network_comes_first() {
        let chosen = |renderers: &[&str]| {
            let chosen = choose(made_for(renderers));
            let names = |all: Vec<bridge::Network>| all.into_iter().map(|one| one.renderers);
            chosen.map(|all| names(all).collect::<Vec<_>>())
        };
        for all in [["", "ri", "mtlx"], ["mtlx", "", "ri"]] {
            assert_eq!(chosen(&all).unwrap(), ["mtlx", ""]);
        }
        assert_eq!(chosen(&["", "arnold"]).unwrap(), [""]);
        assert_eq!(chosen(&["ri", "arnold"]).unwrap_err(), ["arnold", "ri"]);
        assert_eq!(chosen(&[]).unwrap(), [""; 0]);
    }
}
