//! Nodes that read pictures.

#[cfg(test)]
mod tests;

use glam::{UVec2, Vec4, Vec4Swizzles, vec4};
use n3_render::{Beyond, Unary};

use crate::material::pictures::{Colors, Picture};
use crate::material::steps::Act;
use crate::material::value::{File, Kind, Value};
use crate::material::walk::Call;
use crate::material::wiring::{Numbers, Wiring};

pub fn result(
    call: &mut Call,
    node: &str,
    count: usize,
    output: &str,
) -> Option<Result<Numbers, String>> {
    Some(Ok(match node {
        "image" => {
            let place = call.numbers("texcoord");
            image(call, place, count)
        }
        "hextiledimage" => {
            call.walk.misses(
                call.complaint("lays its picture out in rows here, without turning any of it."),
            );
            let [place, tiling] = ["texcoord", "tiling"].map(|name| call.numbers(name));
            let place = call.wiring().multiply(place, tiling);
            image(call, place, count)
        }
        "UsdUVTexture" => uv_texture(call, output),
        _ => return None,
    }))
}

/// How MaterialX reads a picture.
fn image(call: &mut Call, place: Numbers, count: usize) -> Numbers {
    let otherwise = call.numbers("default");
    let Some(Value::File(file)) = call.value("file") else {
        return otherwise;
    };
    if file.path.is_empty() {
        return otherwise;
    }
    // Only colors have a color space. Everything else is numbers, whatever the file says.
    let is_color = matches!(call.kind(), Some(Kind::Color3 | Kind::Color4));
    let colors = if is_color {
        Colors::named(&file.color_space)
    } else {
        Colors::Plain
    };
    let beyond = ["uaddressmode", "vaddressmode"].map(|name| match &*call.text(name) {
        "constant" => Beyond::Nothing,
        "clamp" => Beyond::Clamp,
        "mirror" => Beyond::Mirror,
        _ => Beyond::Repeat,
    });
    for (name, what) in [
        (
            "layer",
            "wants one layer of its picture. It gets the first.",
        ),
        (
            "framerange",
            "wants a picture for each frame. It gets the same one all the time.",
        ),
    ] {
        if !call.text(name).is_empty() {
            call.walk.misses(call.complaint(what));
        }
    }
    let is_blended = &*call.text("filtertype") != "closest";
    let known = otherwise.as_known();
    let outside = known.unwrap_or(Vec4::ZERO);
    // A gray picture has no room for a color beyond its edges.
    let is_gray = (1..count.min(3)).all(|number| outside[number] == outside.x);
    let room = if is_gray { 1 } else { count.min(3) };
    let Some(picture) = find(call, &file, colors, room) else {
        return otherwise;
    };
    if known.is_none() && beyond.contains(&Beyond::Nothing) {
        call.walk.misses(call.complaint(
            "has something beyond the edges of its picture that changes from place to place. It is black there.",
        ));
    }
    if count == 2 && picture.channels == 2 {
        // Not gray and alpha, but two numbers.
        let whole = read(call, picture, place, beyond, outside.xxxy(), is_blended);
        return call.wiring().pick(whole, &[0, 3]);
    }
    let whole = read(call, picture, place, beyond, outside, is_blended);
    let first: Vec<usize> = (0..count).collect();
    call.wiring().pick(whole, &first)
}

/// How USD reads a picture.
fn uv_texture(call: &mut Call, output: &str) -> Numbers {
    // MaterialX has a node of the same name, with other words and defaults.
    let is_usd = call.definition.is_none();
    let four = |call: &mut Call, name, otherwise: Vec4| {
        let otherwise = Numbers::new(&otherwise.to_array());
        call.numbers_or(name, Kind::Vector4, otherwise)
    };
    let fallback = four(call, "fallback", Vec4::W);
    let (scale, bias) = (
        four(call, "scale", Vec4::ONE),
        four(call, "bias", Vec4::ZERO),
    );
    let place = if is_usd {
        call.numbers_or("st", Kind::Vector2, Numbers::new(&[0.0, 0.0]))
    } else {
        call.numbers("st")
    };
    let otherwise = if is_usd { "useMetadata" } else { "periodic" };
    let beyond = ["wrapS", "wrapT"].map(|name| match &*call.text_or(name, otherwise) {
        "clamp" => Beyond::Clamp,
        "repeat" | "periodic" => Beyond::Repeat,
        "mirror" => Beyond::Mirror,
        // Also where the file should know, because hardly any does.
        _ => Beyond::Nothing,
    });
    let places: &[usize] = match output {
        "r" => &[0],
        "g" => &[1],
        "b" => &[2],
        "a" => &[3],
        "rgba" => &[0, 1, 2, 3],
        _ => &[0, 1, 2],
    };
    let file = match call.given("file", Kind::File) {
        Some(Value::File(file)) if !file.path.is_empty() => Some(file),
        _ => None,
    };
    let colors = file.as_ref().map(|file| {
        // Next to the file, or the way MaterialX writes it. When nobody says anything, USD looks
        // into the file, and MaterialX takes the numbers as they are.
        let space = call.text_or("sourceColorSpace", &file.color_space);
        if is_usd && space.is_empty() {
            Colors::Auto
        } else {
            Colors::named(&space)
        }
    });
    let picture = file
        .zip(colors)
        .and_then(|(file, colors)| find(call, &file, colors, 1));
    let Some(picture) = picture else {
        // As it is, without scale and bias.
        return call.wiring().pick(fallback, places);
    };
    let whole = read(call, picture, place, beyond, Vec4::ZERO, true);
    let w = call.wiring();
    let is_solid = matches!(picture.channels, 1 | 3) && !beyond.contains(&Beyond::Nothing);
    let value = if places == [3] && is_solid {
        Numbers::one(1.0)
    } else {
        w.pick(whole, places)
    };
    let (scale, bias) = (w.pick(scale, places), w.pick(bias, places));
    if let (Some(scale), Some(bias)) = (scale.as_known(), bias.as_known()) {
        return w.scale(value, scale, bias);
    }
    let scaled = w.multiply(value, scale);
    w.add(scaled, bias)
}

/// Lists why when there is no such picture.
fn find(call: &mut Call, file: &File, colors: Colors, room: usize) -> Option<Picture> {
    let found = call.walk.pictures.find(file, colors, room);
    found.map_err(|what| call.walk.misses(what)).ok()
}

/// The color and alpha of a picture at a place.
fn read(
    call: &mut Call,
    picture: Picture,
    mut place: Numbers,
    mut beyond: [Beyond; 2],
    outside: Vec4,
    is_blended: bool,
) -> Numbers {
    let w = call.wiring();
    if let Some(tiles) = picture.tiles {
        let share = tiles.count.as_vec2().recip();
        let first = -tiles.first.as_vec2() * share;
        place = w.scale(
            place,
            vec4(share.x, share.y, 1.0, 1.0),
            vec4(first.x, first.y, 0.0, 0.0),
        );
        beyond = [Beyond::Nothing; 2];
    }
    if !is_blended {
        place = middle_of_pixel(w, place, picture.size);
    }
    // Pixels with one or two numbers have them in the first places.
    let (outside, places) = match picture.channels {
        1 => (outside, [0, 0, 0, 3]),
        2 => (vec4(outside.x, outside.w, 0.0, 0.0), [0, 0, 0, 1]),
        _ => (outside, [0, 1, 2, 3]),
    };
    let act = Act::Picture {
        picture: picture.number,
        beyond,
        otherwise: outside,
    };
    let pixel = w.read(act, &[place], 4);
    w.pick(pixel, &places)
}

/// Where only one pixel counts and nothing is blended.
fn middle_of_pixel(w: &mut Wiring, place: Numbers, size: UVec2) -> Numbers {
    let size = size.as_vec2();
    let pixels = w.scale(place, vec4(size.x, size.y, 1.0, 1.0), Vec4::ZERO);
    let whole = w.unary(Unary::Floor, pixels);
    let one = size.recip();
    w.scale(
        whole,
        vec4(one.x, one.y, 1.0, 1.0),
        vec4(0.5 * one.x, 0.5 * one.y, 0.0, 0.0),
    )
}
