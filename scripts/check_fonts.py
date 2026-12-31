#!/usr/bin/env python3
"""Audit the embedded faces. Optional upstream check needs Pillow and fontTools."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import re
import struct
import subprocess

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "ui/assets"
# Noto CJK Sans/OTC at 523d033d6cb47f4a80c58a35753646f5c3608a78.
SOURCES = {
    "Regular": "b76b0433203017ca80401b2ee0dd69350349871c4b19d504c34dbdd80541690a",
    "Medium": "197d5e1e019faca33a4d55931c7d68b8056f3b97cb862049f5cb8de9efdfb8ce",
}


def check_sources(directory):
    for weight, expected in SOURCES.items():
        path = directory / f"NotoSansCJK-{weight}.ttc"
        if sha256(path.read_bytes()).hexdigest() != expected:
            raise ValueError(f"Review the source of {path.name} before updating bundled glyphs")


def masks(name):
    data = (ASSETS / name).read_bytes()
    count = int.from_bytes(data[:4], "little")
    offset = 4 + count * 10
    for char, x, y, w, h, advance in struct.iter_unpack("<IbbBBh", data[4:offset]):
        end = offset + w * h
        yield chr(char), (x, y, w, h, advance, data[offset:end])
        offset = end
    assert offset == len(data)


def interface_text(locale):
    for line in locale.read_text().splitlines():
        key, value = line.split("\t")
        # The deployment script is rendered by the server's terminal.
        if not key.startswith("service."):
            yield value.replace("\\n", "")


def reading_gaps():
    """Only the UI characters absent at 22 px, including the language menu."""
    chars = set()
    for path in sorted((ROOT / "locales").glob("*.tsv")):
        for value in interface_text(path):
            chars.update(value)
    names = (ROOT / "ui/i18n.slint").read_text().split("names: [")[1].split("]")[0]
    chars.update("".join(re.findall('"([^"]+)"', names)))
    chars.difference_update(c for c, _ in masks("reading.a8"))
    return chars


def coverage():
    from fontTools.ttLib import TTFont

    faces = [set(map(chr, TTFont(ASSETS / name).getBestCmap()))
             for name in ("ui.ttf", "medium.ttf", "captions.ttf")]
    for name in ("reading.a8", "notes.a8"):
        faces.append({c for c, record in masks(name) if c.isspace() or any(record[-1])})
    font_code = (ROOT / "src/renderer/notes_font.rs").read_text()
    symbols = set(re.search(r'c.is_ascii\(\) \|\| "([^"]+)"\.contains\(c\)', font_code)[1])
    symbols.update(map(chr, range(32, 127)))
    assert symbols <= faces[0] and symbols <= faces[1]
    assert symbols - {' '} <= set((ROOT / "ui/app.slint").read_text().split('runtime-glyphs:', 1)[1].split('"\n', 1)[0])
    supplemental = {c for c, record in masks("credits.a8") if any(record[-1])}
    assert not supplemental & faces[-1]
    dense = {c for c, record in masks("reading-extra.a8") if any(record[-1])}
    assert dense == reading_gaps(), "Refresh the 22px interface subset after reviewing catalog changes"
    assert dense <= faces[4] and dense.isdisjoint(faces[3])
    reading = faces[3] | dense
    notes = faces[4] | supplemental
    existing = set.union(*faces)

    def missing(run):
        chars = set(run) - set("\r\n\t")
        if chars <= symbols:
            return chars - faces[0]
        selected = reading if chars <= reading else notes
        return chars - selected

    print("locale\tunique\tUI\tMedium\tCaptions\tReading\tNotes\tmissing\tadded\tincomplete runs\t22px gaps\tUI runs at 13px before/after\tliteral chars\tformatted runs incomplete")
    for locale in sorted((ROOT / "locales").glob("*.tsv")):
        runs = [line.split("\t")[1].replace("\\n", "") for line in locale.read_text().splitlines()]
        chars = set("".join(runs))
        missed = chars - existing
        incomplete = sum(1 for run in runs if missing(run))
        screen = [set(run) for run in interface_text(locale)]
        before = sum(not (s <= symbols or s <= faces[3]) for s in screen)
        after = sum(not (s <= symbols or s <= reading) for s in screen)
        # Report the translation alphabet independently of placeholder names.
        # Exercise the actual run selection after substituting numbers, mixed
        # script user data and characters outside the denser Reading strike.
        literals = set(re.sub(r"\{\w+\}", "", "".join(runs)))
        dynamic = [run for run in interface_text(locale) if "{" in run]
        formatted = sum(bool(missing(re.sub(r"\{\w+\}", sample, run)))
                        for sample in ("128.7 GiB", "한국어 · 日本語", "漢字 · 韓文")
                        for run in dynamic)
        print(locale.stem, len(chars), *(len(chars & f) for f in faces),
              len(missed - supplemental), len(missed & supplemental), incomplete,
              len(set.union(*screen) & dense), f"{before}/{after}", len(literals), formatted, sep="\t")
        assert not (missed - supplemental) and not incomplete, locale.stem
        assert after == 0 and formatted == 0, locale.stem
    print("22px additions", len(dense), "existing characters, no new alphabet")
    for path in ("LICENSE", "THIRD_PARTY_NOTICES.md", "ui/assets/OFL.txt", "LICENSES/third-party.txt"):
        text = (ROOT / path).read_text()
        absent = missing(text)
        print(path, "additional masks", len(set(text) & supplemental), "missing", len(absent))
        assert not absent, (path, sorted(map(ord, absent)))


def cantarell_path():
    packages = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--format-version=1", "--locked", "--offline"], cwd=ROOT))["packages"]
    source, = [Path(p["manifest_path"]).parent for p in packages if p["name"] == "sctk-adwaita"]
    cantarell = source / "src/title/Cantarell-Regular.ttf"
    assert sha256(cantarell.read_bytes()).hexdigest() == "d15f25bcdaba2e25f54c32d4e29e68fedeb1b7a1d8fbc83f7c4475916e93b55f"
    return cantarell


def rasterize(face, index, size, codepoints):
    from PIL import ImageFont

    rasterizer = ImageFont.truetype(str(face), size, index=index,
                                    layout_engine=ImageFont.Layout.BASIC)
    header = bytearray(struct.pack("<I", len(codepoints)))
    pixels = bytearray()
    for char in codepoints:
        mask, (x, y) = rasterizer.getmask2(char, mode="L", anchor="ls")
        w, h = mask.size
        advance = round(rasterizer.getlength(char) * 64)
        header.extend(struct.pack("<IbbBBh", ord(char), x, -y - h, w, h, advance))
        pixels.extend(bytes(mask))
    return bytes(header + pixels)


def rebuild_credits():
    from fontTools.ttLib import TTFont

    face = cantarell_path()
    required = set((ROOT / "LICENSES/third-party.txt").read_text())
    required.difference_update(c for c, _ in masks("notes.a8"))
    required.difference_update("\r\t\n")
    assert required == set("ąĉł"), "Review new glyphs and their source before regenerating"
    assert set(map(ord, required)) <= set(TTFont(face).getBestCmap())
    (ASSETS / "credits.a8").write_bytes(rasterize(face, 0, 13, sorted(required)))


def rebuild_reading(upstream):
    from fontTools.ttLib import TTFont

    face = upstream / "NotoSansCJK-Regular.ttc"
    regular = TTFont(face, fontNumber=2)
    assert regular["name"].getDebugName(5).startswith("Version 2.004;")
    assert regular["name"].getDebugName(6) == "NotoSansCJKsc-Regular"
    required = reading_gaps()
    assert set(map(ord, required)) <= set(regular.getBestCmap())
    assert required <= {c for c, _ in masks("notes.a8")}
    (ASSETS / "reading-extra.a8").write_bytes(rasterize(face, 2, 22, sorted(required)))


def verify(upstream):
    from fontTools.pens.cu2quPen import Cu2QuPen
    from fontTools.pens.ttGlyphPen import TTGlyphPen
    from fontTools.ttLib import TTFont

    regular = upstream / "NotoSansCJK-Regular.ttc"
    cantarell = cantarell_path()
    for name, size, face, index in [("notes.a8", 13, regular, 2), ("reading.a8", 22, regular, 2),
                                    ("reading-extra.a8", 22, regular, 2),
                                    ("credits.a8", 13, cantarell, 0)]:
        chars = [c for c, _ in masks(name)]
        assert rasterize(face, index, size, chars) == (ASSETS / name).read_bytes(), name
        print(name, len(chars), "matching metrics and masks")
    for name, weight in [("ui", "Regular"), ("medium", "Medium"), ("captions", "Regular")]:
        source = TTFont(upstream / f"NotoSansCJK-{weight}.ttc", fontNumber=2)
        assert source["name"].getDebugName(5).startswith("Version 2.004;")
        assert source["name"].getDebugName(6) == "NotoSansCJKsc-" + weight
        subset = TTFont(ASSETS / (name + ".ttf"))
        assert subset["name"].getDebugName(0) == source["name"].getDebugName(0)
        outlines = source.getGlyphSet()
        cmap = source.getBestCmap()
        for code, glyph in subset.getBestCmap().items():
            actual = subset["glyf"][glyph]
            # Captions combines two passes with different conversion tolerances.
            for tolerance in ([1.0, 0.5] if name == "captions" else [1.0]):
                pen = TTGlyphPen(None)
                outlines[cmap[code]].draw(Cu2QuPen(pen, tolerance, reverse_direction=True))
                expected = pen.glyph()
                if actual.numberOfContours == expected.numberOfContours and (
                    not actual.numberOfContours or
                    (actual.coordinates == expected.coordinates and actual.flags == expected.flags
                     and actual.endPtsOfContours == expected.endPtsOfContours)
                ):
                    break
            else:
                raise ValueError(f"{name} outline mismatch at U+{code:04X}")
        print(name, len(subset.getBestCmap()), "matching outlines")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--upstream", type=Path, help="directory containing the v2.004 TTC files")
    parser.add_argument("--build-credits", action="store_true", help="regenerate the reviewed OFL supplement")
    parser.add_argument("--build-reading", action="store_true", help="fill missing UI glyphs at 22px using --upstream")
    args = parser.parse_args()
    if args.upstream:
        check_sources(args.upstream)
    if args.build_credits:
        rebuild_credits()
    if args.build_reading:
        if not args.upstream:
            parser.error("--build-reading requires --upstream")
        rebuild_reading(args.upstream)
    coverage()
    if args.upstream:
        verify(args.upstream)
