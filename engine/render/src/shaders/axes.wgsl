// Which way a surface lies, for Adobe's code. Without a tangent, any direction is as good as another.
fn axes_around(normal: vec3f, tangent: vec3f) -> OpenPBR_Basis {
    let across = cross(normal, tangent);
    if dot(across, across) < 1e-12 {
        let basis = basis_around(normal);
        return OpenPBR_Basis(basis[0], basis[1], normal);
    }
    let b = normalize(across);
    return OpenPBR_Basis(cross(b, normal), b, normal);
}
