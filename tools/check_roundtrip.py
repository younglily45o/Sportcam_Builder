#!/usr/bin/env python3
"""Verify a native multi-file project and an optional 2.00.6 Export All baseline."""
import argparse
import ast
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tempfile


def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            h.update(block)
    return h.hexdigest()


def tree(root):
    return {p.relative_to(root): digest(p) for p in root.rglob("*") if p.is_file()}


def count_widgets(widgets):
    return sum(1 + count_widgets(w.get("children", [])) for w in widgets)


def require_equal(a, b, label):
    if a != b:
        if isinstance(a, dict):
            bad = [str(k) for k in a.keys() | b.keys() if a.get(k) != b.get(k)]
        elif isinstance(a, set):
            bad = sorted(map(str, a ^ b))
        else:
            bad = [f"expected {a}, observed {b}"]
        raise ValueError(f"{label}: {len(bad)} differences, first entries {bad[:10]}")


def api(root, name):
    headers = root / name
    entry = (headers / (name + ".h")).read_text(encoding="utf-8-sig")
    pages = "\n".join(p.read_text(encoding="utf-8-sig") for p in headers.glob("*/*.h"))
    return {
        "screen_handles": set(re.findall(r"extern lv_obj_t\s*\*\s*(\w+)\s*;", entry)),
        "widget_handles": set(re.findall(r"extern lv_obj_t\s*\*\s*(\w+)\s*;", pages)),
        "screen_factories": set(re.findall(r"\b(\w+_create)\(void\)", pages)),
        "event_handlers": set(re.findall(r"void (\w+)\(lv_obj_t\s*\*", entry + pages)),
        "IDs": set(re.findall(r"#define\s+(LV_PLUGIN_(?:IMG|STRING|LANGUAGE)_ID_\w*)\s+(\d+)", entry)),
        "image_symbols": set(re.findall(r"LV_IMG_DECLARE\((\w+)\)", entry)),
    }


def language_tables(root, rows):
    """Compare the C string's text up to NUL and the firmware's independent byte count."""
    pattern = re.compile(r'^\s*\{\s*(NULL|"(?:[^"\\]|\\.)*")\s*,\s*(\d+)\s*\}\s*,', re.M)
    tables = {}
    for path in (root / "Resource/Languages").glob("Language_*.c"):
        records = []
        for literal, count in pattern.findall(path.read_text(encoding="utf-8-sig")):
            value = None if literal == "NULL" else ast.literal_eval(literal.replace(r"\?", "?")).split("\0", 1)[0]
            records.append((value, int(count)))
        require_equal(rows + 1, len(records), path.name + " including the null entry")
        tables[path.name] = records
    return tables


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("project", type=Path, help="Manifest in a dedicated project directory")
    parser.add_argument("--builder", type=Path, required=True, help="Built Rust executable")
    parser.add_argument("--ref-export", type=Path, help="Original editor's Export All output")
    opts = parser.parse_args()
    path = opts.project.resolve()
    exe = str(opts.builder.resolve())
    doc = json.loads(path.read_bytes())
    observed = json.loads(subprocess.check_output([exe, "inspect", str(path)]))
    pages = [json.loads((path.parent / f.replace('\\', '/')).read_bytes()) for f in doc["screens"]]
    require_equal(len(pages), observed["screens"], "screen references")
    require_equal(sum(count_widgets(s["widgets"]) for s in pages), observed["widgets"], "widget tree")
    before = tree(path.parent)
    with tempfile.TemporaryDirectory(prefix="sportcam-roundtrip-") as tmp:
        folder = Path(tmp)
        copy = folder / "copy" / path.name
        subprocess.run([exe, "copy", str(path), str(copy)], check=True)
        require_equal(before, tree(copy.parent), "project copy")
        require_equal(before, tree(path.parent), "original project after copy")
        print(f"Matched {len(before)} files, {len(pages)} screens, {observed['widgets']} widgets.")
        if doc.get("language table"):
            lang = copy.parent / doc["language table"].replace("\\", "/")
            original = json.loads(lang.read_bytes())
            csv = folder / "strings.csv"
            subprocess.run([exe, "language-export", str(copy), str(csv)], check=True)
            subprocess.run([exe, "language-import", str(copy), str(csv)], check=True)
            require_equal(original, json.loads(lang.read_bytes()), "CSV round trip")
            print("CSV round trip preserved the full language document.")
        if opts.ref_export:
            out = folder / "C"
            # The reference API and language byte counts are for the Novatek 7 ABI.
            if doc["project"].get("lvgl version") is None:
                pinned = json.loads(copy.read_bytes())
                pinned["project"]["lvgl version"] = "7"
                copy.write_text(json.dumps(pinned, ensure_ascii=False), encoding="utf-8")
            subprocess.run([exe, "export", str(copy), str(out)], check=True)
            name = doc["project"]["name"]
            ref = api(opts.ref_export, name)
            new = api(out / "LVGL_SPORTCAM", "UIFlowLVGL")
            for k in ref:
                require_equal(ref[k], new[k], k)
            print("Matched firmware API:", {k: len(v) for k, v in ref.items()})
            generated = out / "LVGL_SPORTCAM"
            if doc.get("language table"):
                expected = language_tables(opts.ref_export, observed["string_ids"])
                actual = language_tables(generated, observed["string_ids"])
                require_equal(expected, actual, "exported language text and byte counts")
                require_equal(observed["languages"], len(actual), "language table count")
                print(f"Matched {len(actual) * observed['string_ids']} firmware translations and byte counts.")
            plugin = generated / "Resource/Plugin"
            if plugin.is_dir():
                require_equal(tree(opts.ref_export / "Resource/Plugin"), tree(plugin), "plugin runtime")
                print(f"Matched all {len(tree(plugin))} firmware plugin files.")


if __name__ == "__main__":
    main()
