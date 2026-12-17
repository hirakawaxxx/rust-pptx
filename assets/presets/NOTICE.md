# DrawingML preset geometry data

`presetShapeDefinitions.xml` holds the 187 DrawingML preset shapes (`a:ST_ShapeType`) with
their adjust values, guide formulas and paths. `rust-pptx` evaluates it to validate
`data-pptx-preset` shapes and to draw their SVG preview paths; the PPTX itself only carries
`<a:prstGeom prst="...">`.

## Apache POI notice

Apache POI

Copyright 2003-2025 The Apache Software Foundation

This product includes software developed at
The Apache Software Foundation (<https://www.apache.org/>).

## Provenance

The file is vendored from Apache POI 5.4.1, as redistributed by ppt-master
(`skills/ppt-master/scripts/pptx_shapes/data/`, commit d82568f):

- Release tag: `REL_5_4_1`
- Source path: `poi/src/main/resources/org/apache/poi/sl/draw/geom/presetShapeDefinitions.xml`
- Modification: line endings normalized to LF; XML content otherwise unchanged.
- SHA-256: `4a762444d8d85876881c02a5b1dedf6f73006fcd8acb7b4e393435615b37c780`
- License: Apache License 2.0; see `LICENSE-APACHE-2.0.txt`.
