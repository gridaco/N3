//! Matrices, which networks need to know beforehand. Only their rows may change from place
//! to place.

use glam::{Mat4, Vec4};

use crate::material::value::{Matrix, Value};
use crate::material::walk::Call;
use crate::material::wiring::{Numbers, Wiring};

/// Nodes that make a matrix.
pub fn result(call: &mut Call) -> Option<Value> {
    Some(Value::Matrix(match call.node() {
        "constant" => matrix(call, "value")?,
        "dot" => matrix(call, "in")?,
        "creatematrix" => create(call),
        "add" => rows(call, |w, a, b| w.add(a, b))?,
        "subtract" => rows(call, |w, a, b| w.subtract(a, b))?,
        "multiply" => {
            let (a, b) = (matrix(call, "in1")?, matrix(call, "in2")?);
            Matrix(a.0.map(|row| after(call.wiring(), row, &b)))
        }
        "divide" => {
            let (a, b) = (matrix(call, "in1")?, matrix(call, "in2")?);
            let back = glam(&b)?.inverse();
            let back = Matrix::known(back.to_cols_array_2d().map(Vec4::from));
            Matrix(a.0.map(|row| after(call.wiring(), row, &back)))
        }
        "transpose" => {
            let turned = glam(&matrix(call, "in")?)?.transpose();
            Matrix::known(turned.to_cols_array_2d().map(Vec4::from))
        }
        "invertmatrix" => {
            let back = glam(&matrix(call, "in")?)?.inverse();
            Matrix::known(back.to_cols_array_2d().map(Vec4::from))
        }
        "ifgreater" | "ifgreatereq" | "ifequal" => {
            let values = ["value1", "value2"].map(|name| call.numbers(name).as_number());
            let [Some(this), Some(that)] = values else {
                return None;
            };
            let holds = match call.node() {
                "ifgreater" => this > that,
                "ifgreatereq" => this >= that,
                _ => this == that,
            };
            matrix(call, if holds { "in1" } else { "in2" })?
        }
        _ => return None,
    }))
}

/// Nodes that make numbers out of a matrix.
pub fn numbers(call: &mut Call, count: usize) -> Result<Numbers, String> {
    let changes = |call: &Call| call.complaint("needs a matrix that is the same everywhere.");
    match call.node() {
        "determinant" => {
            let known = matrix(call, "in").and_then(|matrix| glam(&matrix));
            let known = known.ok_or_else(|| changes(call))?;
            return Ok(Numbers::one(known.determinant()));
        }
        // One of its rows.
        "extract" => {
            let index = call.numbers("index").as_number();
            let row = index.and_then(|index| Some(*matrix(call, "in")?.0.get(index as usize)?));
            let row = row.ok_or_else(|| changes(call))?;
            return Ok(first(call.wiring(), row, count));
        }
        _ => {}
    }
    let a = call.numbers("in");
    let Some(matrix) = matrix(call, "mat") else {
        return Err(call.complaint("has no matrix."));
    };
    let w = call.wiring();
    let place = match a.count() {
        // Two numbers go with three rows, and the last one is where the origin goes.
        2 => w.append(a, Numbers::new(&[1.0, 0.0])),
        3 => {
            if let Some(known) = glam(&matrix) {
                let rows = known.transpose();
                return Ok(w.transform(a, [rows.x_axis, rows.y_axis, rows.z_axis]));
            }
            w.append(a, Numbers::one(1.0))
        }
        _ => a,
    };
    let moved = after(w, place, &matrix);
    Ok(first(w, moved, count))
}

fn first(w: &mut Wiring, a: Numbers, count: usize) -> Numbers {
    let places: Vec<usize> = (0..count).collect();
    w.pick(a, &places)
}

fn matrix(call: &mut Call, name: &str) -> Option<Matrix> {
    match call.value(name)? {
        Value::Matrix(matrix) => Some(matrix),
        _ => None,
    }
}

/// From three or four rows. Rows of three numbers are followed by a zero, and the last one
/// is where the origin goes.
fn create(call: &mut Call) -> Matrix {
    let mut rows = [Vec4::X, Vec4::Y, Vec4::Z, Vec4::W].map(|row| Numbers::new(&row.to_array()));
    for (row, name) in rows.iter_mut().zip(["in1", "in2", "in3", "in4"]) {
        let is_known = |call: &Call| call.definition.is_some_and(|d| d.input(name).is_some());
        if !is_known(call) {
            continue;
        }
        let given = call.numbers(name);
        *row = if given.count() == 3 {
            let end = if name == "in4" { 1.0 } else { 0.0 };
            call.wiring().append(given, Numbers::one(end))
        } else {
            given
        };
    }
    Matrix(rows)
}

fn rows(
    call: &mut Call,
    result: impl Fn(&mut Wiring, Numbers, Numbers) -> Numbers,
) -> Option<Matrix> {
    let (a, b) = (matrix(call, "in1")?, matrix(call, "in2")?);
    let mut rows = a.0;
    for (row, b) in rows.iter_mut().zip(b.0) {
        *row = result(call.wiring(), *row, b);
    }
    Some(Matrix(rows))
}

/// Four numbers after a matrix: the sum of its rows, each multiplied with one of them.
fn after(w: &mut Wiring, a: Numbers, matrix: &Matrix) -> Numbers {
    let mut sum = Numbers::new(&[0.0; 4]);
    for (i, row) in matrix.0.iter().enumerate() {
        let share = w.pick(a, &[i]);
        let part = w.multiply(*row, share);
        sum = w.add(sum, part);
    }
    sum
}

/// With the rows as columns, which is how glam has the same transform.
fn glam(matrix: &Matrix) -> Option<Mat4> {
    let rows = matrix.as_known()?;
    Some(Mat4::from_cols(rows[0], rows[1], rows[2], rows[3]))
}
