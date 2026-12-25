# Adobe's OpenPBR code for the graphics card

[OpenPBR](https://academysoftwarefoundation.github.io/OpenPBR/) says what the settings of
a material mean: how metal, plastic, coats, fuzz and glass reflect light. Adobe published
[code that does it](https://github.com/adobe/openpbr-bsdf), written for C++, GLSL and
others, but not for WGSL, the language that `wgpu` takes. This folder translates it.

```sh
just engine openpbr          # writes the files in render/src/openpbr/
just engine openpbr --check  # only says whether they are what it would write
```

Nobody needs this to build the renderer, because the result is in the repository. Run it
again after a change here, or for a newer version of Adobe's code.

- `surface.glsl` picks the functions the renderer uses, and says where the lookup tables
  are bound. Every part of the code has a switch, so that a program can leave out what
  its materials do not need. With everything on, it is up to twenty times as slow.
- `truth.cpp` runs the same code on the processor. It writes the lookup tables and a few
  hundred cases with their results. A test in `render/src/openpbr/mod.rs` checks that the
  graphics card finds the same.
- `make.py` fetches Adobe's code at a fixed commit, checks it, and does the rest.

## What is different from Adobe's code

Light meets the bumps of rough metal several times before it leaves, and takes on its color
each time. Adobe counts two bounces, whatever happens after that, which makes dark metal up to a
quarter too bright. Here all bounces count, with the formula by Kulla and Conty that Cycles uses as
well ("Revisiting Physically Based Shading at Imageworks", 2017). A test compares it with light that
was followed between the bumps: a few percent are missing, and at most 15 at full roughness.

Light that fuzz reflects is called diffuse, not glossy. That changes nothing about the light itself.
But the renderer wants to know whether it left something matte or a mirror, because some objects are
only seen in mirrors, and fuzz is as matte as felt.

The colors of a film on metal depend on the refractive index of the metal, and that is worked out
from two colors: what the metal reflects straight on, and what it reflects near the edge, at 82
degrees. For the second one, Adobe takes the tint of the edge, which only says how much that differs
from a usual metal. So white edges turned steel into something else. Here it is what the metal
reflects at that angle, as in Cycles. A test compares films on iron with exact ones: they are the
same within 2%, where they were off by up to 72%.

`make.py` has all of these changes.

## What it cannot do

- Panes without an inside (`geometry_thin_walled`) lose light when they are rough, up to
  half of it, and give too much at a flat angle.
- Light has only three wavelengths: 620, 540 and 450 nanometers for red, green and blue. A
  prism splits it into these three and not into a whole rainbow, and a film of more than about a
  micrometer has stronger colors than a real one.
- White plastic under a thin film loses up to 4% of the light at a flat angle. All other
  white materials keep it within about 2%.

## Licenses

Adobe's code has the Apache License, Version 2.0. Its text is in
`render/src/openpbr/LICENSE`, next to the translated code. The table for fuzz goes back to
[ltc-sheen](https://github.com/tizian/ltc-sheen) by Tizian Zeltner, Brent Burley and Matt
Jen-Yuan Chiang, which has the same license. `truth.cpp` also uses
[GLM](https://github.com/g-truc/glm) (MIT License); nothing of it is in this repository.
