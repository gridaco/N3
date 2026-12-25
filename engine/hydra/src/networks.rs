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
                let (given, what) = given(input, &names);
                if let Some(what) = what {
                    let node = &node.identifier;
                    missing.push(format!("In its node `{node}`, `{name}` {what}"));
                }
                Some((name, given?))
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

/// What an input says, if that can be read. The second part tells what is wrong with it, and
/// completes a sentence that begins with its name.
fn given(input: bridge::Input, names: &HashMap<String, usize>) -> (Option<Given>, Option<String>) {
    if !input.node.is_empty() {
        let link = link(&input, names).map(Given::Link);
        let what = if link.is_none() {
            let node = input.node;
            Some(format!("is connected to `{node}`, which is not there."))
        } else if input.others > 0 {
            let count = input.others + 1;
            Some(format!(
                "is connected to {count} nodes. Only the first one counts."
            ))
        } else {
            None
        };
        return (link, what);
    }
    if !input.unknown.is_empty() {
        let kind = input.unknown;
        let what = format!("is of the type `{kind}`, which has no meaning there.");
        return (None, Some(what));
    }
    if !input.file.is_empty() {
        let file = File {
            path: input.file.into(),
            is_found: input.is_found,
            color_space: input.color_space.into(),
        };
        return (Some(Given::File(file)), None);
    }
    if input.numbers.is_empty() {
        return (Some(Given::Text(input.word.into())), None);
    }
    let mut numbers = input.numbers;
    let mut what = None;
    if let (3 | 4, space) = (numbers.len(), &input.color_space)
        && color::make_linear(&mut numbers[..3], space).is_err()
    {
        what = Some(format!(
            "is in the unknown color space `{space}`. It is used as linear Rec. 709."
        ));
    }
    (Some(Given::Numbers(numbers)), what)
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

    fn one_node(input: bridge::Input) -> (Vec<(String, Given)>, Vec<String>) {
        let input = bridge::Input {
            name: "color".into(),
            ..input
        };
        let node = bridge::Node {
            name: "A".into(),
            identifier: "Paint".into(),
            inputs: vec![input],
        };
        let network = bridge::Network {
            nodes: vec![node],
            ..Default::default()
        };
        let (network, missing) = read(network);
        (network.nodes[0].inputs.clone(), missing)
    }

    /// The same as with the colors of shapes and lamps.
    #[test]
    fn colors_in_an_unknown_space_are_used_as_they_are() {
        let red = |space: &str| bridge::Input {
            numbers: vec![0.8, 0.2, 0.1],
            color_space: space.into(),
            ..Default::default()
        };
        let color = |numbers: &[f32]| vec![("color".to_owned(), Given::Numbers(numbers.into()))];
        let as_it_is = color(&[0.8, 0.2, 0.1]);
        assert_eq!(one_node(red("")), (as_it_is.clone(), vec![]));
        let what = "In its node `Paint`, `color` is in the unknown color space `crayons`. It is \
                    used as linear Rec. 709.";
        assert_eq!(one_node(red("crayons")), (as_it_is, vec![what.into()]));
    }

    /// What says how solid a color is, is no color itself.
    #[test]
    fn colors_become_linear_without_their_alpha() {
        let (given, missing) = one_node(bridge::Input {
            numbers: vec![0.5, 0.25, 1.0, 0.25],
            color_space: "srgb_texture".into(),
            ..Default::default()
        });
        let [(_, Given::Numbers(found))] = &given[..] else {
            panic!("{given:?}");
        };
        let expected = [0.214041, 0.050876, 1.0, 0.25];
        let is_close = |(a, b): (&f32, &f32)| (a - b).abs() < 1e-5;
        assert!(found.iter().zip(&expected).all(is_close), "{found:?}");
        assert_eq!((found.len(), missing), (4, vec![]));
    }

    #[test]
    fn what_cannot_be_read_is_left_out() {
        let lost = bridge::Input {
            node: "B".into(),
            ..Default::default()
        };
        let what = "In its node `Paint`, `color` is connected to `B`, which is not there.";
        assert_eq!(one_node(lost), (vec![], vec![what.into()]));
        let twice = bridge::Input {
            node: "A".into(),
            others: 1,
            ..Default::default()
        };
        let what = "In its node `Paint`, `color` is connected to 2 nodes. Only the first one \
                    counts.";
        let first = Given::Link(Link {
            node: 0,
            output: "".into(),
        });
        let first = vec![("color".to_owned(), first)];
        assert_eq!(one_node(twice), (first, vec![what.into()]));
        let strange = bridge::Input {
            unknown: "GfQuatf".into(),
            ..Default::default()
        };
        let what = "In its node `Paint`, `color` is of the type `GfQuatf`, which has no meaning \
                    there.";
        assert_eq!(one_node(strange), (vec![], vec![what.into()]));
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
