#!/usr/bin/env python3
"""Create synthetic Bambu preview test data for N20050 (not a slicer export).

Usage: python3 scripts/make_dense_paint_3mf.py /tmp/dense-paint.3mf --self-check
Uses only the standard library. The output must be outside this checkout.
"""

import argparse
import colorsys
import json
from pathlib import Path
import xml.etree.ElementTree as ET
import zipfile

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "crates/katalog-core/tests/fixtures/synthetic-bambu-project.3mf"
NS = "http://schemas.microsoft.com/3dmanufacturing/core/2015/02"
MODEL = "3D/3dmodel.model"
SETTINGS = "Metadata/project_settings.config"
FILAMENTS = 40


def tag(name):
    return f"{{{NS}}}{name}"


def paint_code(index):
    # Bambu's reversed hex stream: each F extends the filament state by 15.
    if index < 3:
        return f"{index * 4:X}"
    quotient, remainder = divmod(index - 3, 15)
    return f"{remainder:X}" + "F" * quotient + "C"


def generate(output):
    with zipfile.ZipFile(FIXTURE) as source:
        entries = {name: source.read(name) for name in source.namelist()}
    ET.register_namespace("", NS)
    model = ET.fromstring(entries[MODEL])
    model.set("xmlns:BambuStudio", "http://schemas.bambulab.com/package/2021")
    mesh = model.find(f".//{tag('mesh')}")
    vertices = mesh.find(tag("vertices"))
    triangles = mesh.find(tag("triangles"))
    points = [tuple(float(v.attrib[a]) for a in ("x", "y", "z")) for v in vertices]
    faces = [tuple(int(t.attrib[a]) for a in ("v1", "v2", "v3")) for t in triangles]
    # Shared edge midpoints preserve a closed cube instead of overlapping copies.
    for _ in range(5):
        midpoints = {}

        def midpoint(a, b):
            edge = tuple(sorted((a, b)))
            if edge not in midpoints:
                midpoints[edge] = len(points)
                points.append(tuple((x + y) / 2 for x, y in zip(points[a], points[b])))
            return midpoints[edge]

        divided = []
        for a, b, c in faces:
            ab, bc, ca = midpoint(a, b), midpoint(b, c), midpoint(c, a)
            divided.extend(((a, ab, ca), (ab, b, bc), (ca, bc, c), (ab, bc, ca)))
        faces = divided
    vertices.clear()
    triangles.clear()
    for point in points:
        ET.SubElement(vertices, tag("vertex"), dict(zip(("x", "y", "z"), map(str, point))))
    # A balanced four-way paint tree, read right-to-left, with three colors.
    dense = "480C4" + "3"
    for _ in range(6):
        dense = dense * 4 + "3"
    for i, face in enumerate(faces):
        attrs = dict(zip(("v1", "v2", "v3"), map(str, face)))
        attrs["paint_color"] = dense if i == 0 else paint_code(i % FILAMENTS + 1)
        ET.SubElement(triangles, tag("triangle"), attrs)
    entries[MODEL] = ET.tostring(model, encoding="utf-8", xml_declaration=True)
    settings = json.loads(entries[SETTINGS])
    settings["filament_colour"] = [
        "#" + "".join(f"{round(c * 255):02X}" for c in colorsys.hsv_to_rgb(i / FILAMENTS, 0.85, 0.95))
        for i in range(FILAMENTS)
    ]
    settings["filament_type"] = ["PLA"] * FILAMENTS
    entries[SETTINGS] = json.dumps(settings, indent=2).encode()
    config = ET.fromstring(entries["Metadata/model_settings.config"])
    ET.SubElement(config.find("object"), "metadata", key="extruder", value=str(FILAMENTS))
    entries["Metadata/model_settings.config"] = ET.tostring(config, encoding="utf-8", xml_declaration=True)
    # Exclusive creation protects existing files, including the source fixture.
    with zipfile.ZipFile(output, "x", compression=zipfile.ZIP_DEFLATED) as target:
        for name, data in entries.items():
            target.writestr(name, data)


def self_check(output):
    with zipfile.ZipFile(output) as archive:
        assert archive.testzip() is None, "ZIP checksum failed"
        settings = json.loads(archive.read(SETTINGS))
        model = ET.fromstring(archive.read(MODEL))
        config = ET.fromstring(archive.read("Metadata/model_settings.config"))
    colors = settings["filament_colour"]
    codes = [t.attrib["paint_color"] for t in model.iter(tag("triangle"))]
    assert len(colors) == len(set(colors)) == FILAMENTS
    assert len(settings["filament_type"]) == FILAMENTS
    assert config.find("object/metadata[@key='extruder']").attrib["value"] == "40"
    assert len(codes) == 12 * 4**5
    assert set(codes[1:]) == {paint_code(i) for i in range(1, FILAMENTS + 1)}
    assert paint_code(33) == "0FFC" and paint_code(40) == "7FFC"
    assert len(codes[0]) > 20000
    print(f"Self-check OK: {len(colors)} filaments (1–40), {len(codes)} paint_color triangles, "
          f"longest paint string: {max(map(len, codes))} digits")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="New .3mf file outside this checkout")
    parser.add_argument("--self-check", action="store_true", help="Reopen and verify the generated archive")
    args = parser.parse_args()
    output = args.output.resolve()
    if output.is_relative_to(ROOT):
        parser.error("output must be outside this checkout")
    if output.suffix.lower() != ".3mf":
        parser.error("output must have the .3mf extension")
    generate(output)
    print(f"Created {output}")
    if args.self_check:
        self_check(output)


if __name__ == "__main__":
    main()
