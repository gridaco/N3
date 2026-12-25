// How much of a pixel one thing covers, for smooth masks. Matches `Share` in `picture/sorted.rs`.

struct Share {
    // The second part of its name, which nothing else has. Zero: that is where nothing is, only
    // the sky.
    serial: u32,
    // How many samples have seen it first. Zero: the place is empty.
    samples: u32,
}

// So many things each pixel remembers.
const SHARES = 4u;
