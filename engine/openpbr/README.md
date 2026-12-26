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

Panes without an inside (`geometry_thin_walled`) mirror and let through what the document asks for:
the sum over all ways back and forth between their two sides, with what they absorb on the way.
Their color is what gets through straight on. At an angle, the way is longer and less gets through.
Adobe leaves the last part out, so that black glass mirrors twice too much. Rough panes keep all
light, because both sides give back what gets lost between their bumps, as in Cycles. Adobe's lose
up to half of it, and at flat angles have more than there is, from a part that is meant for solid
glass. And what is seen through a rough pane is less blurred than what is seen in it, by another
formula of Kulla and Conty.

Glass may take on its color within less than a millimeter, like ink or a dark film. Adobe's code
takes every way that is shorter than 0.001 for one of 0.001, to never divide by zero. It does not
say in which unit, and here that is a millimeter. So it is a millionth of a millimeter now.

`make.py` has all of these changes.

## What it cannot do

- A thin film does not color panes without an inside.
- Where only a part of the light meets rough matte bumps (`base_diffuse_roughness`), some of it gets
  lost between them: up to 12% on white leaves, where the other half goes through.
- Light has only three wavelengths: 620, 540 and 450 nanometers for red, green and blue. A
  prism splits it into these three and not into a whole rainbow, and a film of more than about a
  micrometer has stronger colors than a real one.
- White plastic under a thin film loses up to 4% of the light at a flat angle, and wax and leaves
  under one up to 3%.
- Long highlights, as on brushed metal, make light out of nothing: at a
  `specular_roughness_anisotropy` of 0.9, white glass gives back up to 7% too much, and panes and
  metal up to 3%. The light that a rough surface gives back again only depends on how rough it is on
  average.
- All other white materials keep it within about 2.5%.

## Licenses

Adobe's code has the Apache License, Version 2.0. Its text is in
`render/src/openpbr/LICENSE`, next to the translated code. The table for fuzz goes back to
[ltc-sheen](https://github.com/tizian/ltc-sheen) by Tizian Zeltner, Brent Burley and Matt
Jen-Yuan Chiang, which has the same license. `truth.cpp` also uses
[GLM](https://github.com/g-truc/glm) (MIT License); nothing of it is in this repository.
