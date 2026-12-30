#!/usr/bin/env python3
"""Build a temporary host executable from a project and its Novatek LVGL 7 SDK."""
import argparse
import concurrent.futures
import json
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import zlib


def component_path(sdk):
    candidates = (sdk / "code/lib/source/lvgl", sdk, sdk.parent)
    for component in candidates:
        header = component / "lvgl/lvgl.h"
        if header.is_file() and (component / "lv_conf.h").is_file():
            if not re.search(r"^#define\s+LVGL_VERSION_MAJOR\s+7\b",
                             header.read_text(errors="replace"), re.MULTILINE):
                raise ValueError("This runner requires a Novatek LVGL 7 source tree")
            return component.resolve()
    raise ValueError("Cannot find lv_conf.h and lvgl/lvgl.h under --sdk")


def host_config(component, work, width, height, depth, palette=None):
    if depth == 8 and palette:
        values = [(0, 0, 0, 0)] * 256
        for item in palette:
            index = item["index"]
            channels = tuple(item["color"][s] for s in ("red","green","blue","alpha"))
            if type(index) is not int or not 0 <= index < 256 or not all(type(v) is int and 0 <= v < 256 for v in channels):
                raise ValueError("invalid palette index or channel")
            values[index] = channels
        rows = ["{" + ",".join(map(str, c)) + "}" for c in values]
        (work / "preview_palette.h").write_text("static const unsigned char preview_palette[256][4] = {\n" + ",\n".join(rows) + "\n};\n")

    text = (component / "lv_conf.h").read_text(encoding="utf-8", errors="surrogateescape")
    settings = {"LV_HOR_RES_MAX": width, "LV_VER_RES_MAX": height, "LV_COLOR_DEPTH": depth,
                "LV_COLOR_16_SWAP": 0, "LV_USE_GPU": 0, "LV_USE_GPU_NVT_DMA2D": 0,
                "LV_USE_GPU_STM32_DMA2D": 0, "LV_USE_GPU_NXP_PXP": 0, "LV_USE_GPU_NXP_VG_LITE": 0,
                "LV_TICK_CUSTOM": 0}
    for macro, value in settings.items():
        pattern = r"(?m)^([ \t]*#[ \t]*define[ \t]+" + macro + r"[ \t]+).*"
        text, count = re.subn(pattern, lambda m: m.group(1) + str(value), text)
        if not count and macro in ("LV_HOR_RES_MAX", "LV_VER_RES_MAX", "LV_COLOR_DEPTH"):
            raise ValueError("SDK configuration is missing " + macro)
    (work / "preview_conf.h").write_text(text, encoding="utf-8", errors="surrogateescape")


def builder_command(requested):
    if requested:
        found = shutil.which(requested)
        binary = Path(found or requested).resolve()
        if not binary.is_file():
            raise ValueError("Cannot find --builder executable: " + str(binary))
        return [str(binary)]
    rust = Path(__file__).resolve().parent.parent
    binary = "sportcam-builder.exe" if os.name == "nt" else "sportcam-builder"
    for profile in ("release", "debug"):
        local = rust / "target" / profile / binary
        if local.is_file():
            return [str(local)]
    return ["cargo", "run", "--quiet", "--no-default-features", "--manifest-path",
            str(rust / "Cargo.toml"), "--"]


def compile_units(units, flags, work, prefix, jobs):
    def compile_unit(pair):
        index, source = pair
        obj = work / ("{}_{:03d}.o".format(prefix, index))
        subprocess.run([*flags, "-c", str(source), "-o", str(obj)], check=True)
        return str(obj)

    with concurrent.futures.ThreadPoolExecutor(jobs) as pool:
        return list(pool.map(compile_unit, enumerate(units)))


def compile_runner(component, generated, work, args):
    sdk_sources = sorted(f for f in (component / "lvgl/src").rglob("*.c")
                         if "lv_gpu" not in f.parts and re.fullmatch(r"[a-zA-Z_0-9]+", f.stem))
    sdk_sources.append(Path(__file__).with_name("preview_host.c").resolve())
    include = generated / "LVGL_SPORTCAM"
    header = (include / "UIFlowLVGL/UIFlowLVGL.h").read_text()
    pages = re.findall(r"^extern lv_obj_t \*(\w+);$", header, re.M)
    lines = ['#include "UIFlowLVGL/UIFlowLVGL.h"', '#include <string.h>', '#include <strings.h>',
             'lv_obj_t *preview_screen(const char *name, const char *language) {',
             '    UIFlowLVGL();', '    lv_obj_t *page = NULL;']
    for symbol in pages:
        lines.append(f'    if (!strcmp(name, "{symbol}")) page = {symbol};')
        if re.fullmatch(r'uiflow_page_(?:[a-f0-9]{2})+', symbol):
            escaped = ''.join(f'\\{b:03o}' for b in bytes.fromhex(symbol[12:]))
            lines.append(f'    if (!strcmp(name, "{escaped}")) page = {symbol};')
    lines.append('    if (!page || lv_plugin_scr_open(page, NULL) != LV_PLUG_SUCCESS) return NULL;')
    for lang in re.findall(r"^#define LV_PLUGIN_LANGUAGE_ID_(\w*) ", header, re.M):
        lines.append(f'    if (language && !strcasecmp(language,"{lang}")) lv_plugin_set_active_language(LV_PLUGIN_LANGUAGE_ID_{lang});')
    lines.extend(['    return page;', '}'])
    bridge = work / 'preview_screen.c'
    bridge.write_text('\n'.join(lines))
    sources = sorted(include.rglob("*.c"))
    if getattr(args, "match_montserrat16", False):
        # Substitute imported faces in the temporary preview's page and resource references.
        symbols = re.findall(r"^#define (\w+) (builder_font_\d+)$", header, re.M)
        for path in (include / "UIFlowLVGL").rglob("*.c"):
            text = path.read_text()
            for alias, symbol in symbols:
                text = re.sub(r"\b(?:" + alias + "|" + symbol + r")\b", "lv_font_montserrat_16", text)
            path.write_text(text)
    units = sdk_sources + [bridge] + sources
    common = [args.cc, "-DBUILDER_DEFAULT_CALLBACKS=1", "-D_POSIX_C_SOURCE=200809L", "-std=c99", "-O1", "-DLV_CONF_PATH=preview_conf.h",
              "-I" + str(work), "-I" + str(component), "-I" + str(include)]
    if (work / "preview_palette.h").is_file():
        common.append("-DPREVIEW_INDEX_PALETTE=1")
    if args.interactive:
        common.append("-DPREVIEW_X11=1")
    print("Building {} native C units".format(len(units)), file=sys.stderr, flush=True)
    objects = compile_units(units, common, work, "unit", args.jobs)
    exe = work / ("preview.exe" if os.name == "nt" else "preview")
    command = [args.cc, *objects, "-lm"]
    if args.interactive:
        command.append("-lX11")
    subprocess.run([*command, "-o", str(exe)], check=True)
    return exe, objects[:len(sdk_sources)], common


def export_project(project, generated, work, builder):
    cmd = builder_command(builder)
    env = os.environ.copy()
    if cmd[0] == "cargo":
        env["CARGO_TARGET_DIR"] = str(work / "cargo-target")
        env.setdefault("CARGO_BUILD_JOBS", "1")
    info = json.loads(subprocess.check_output([*cmd, "inspect", str(project)], cwd=work, env=env))
    if info["lvgl_version"] != "7":
        raise ValueError("This preview runner requires an LVGL 7 project")
    subprocess.run([*cmd, "export", str(project), str(generated)], cwd=work, env=env, check=True)
    for line in (generated / "LVGL_SPORTCAM" / "EXPORT.txt").read_text(encoding="utf-8").splitlines():
        if line.startswith("- "):
            print(line, file=sys.stderr)


def png_chunk(tag, data):
    return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data))


def write_image(target, width, height, rgba):
    if len(rgba) != width * height * 4:
        raise ValueError("Native framebuffer size differs from the project resolution")
    if target.suffix.lower() == ".png":
        rows = b"".join(b"\x00" + rgba[i:i + width * 4] for i in range(0, len(rgba), width * 4))
        header = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
        data = b"\x89PNG\r\n\x1a\n" + png_chunk(b"IHDR", header) + png_chunk(b"IDAT", zlib.compress(rows)) + png_chunk(b"IEND", b"")
    else:
        # PPM has no alpha. Composite the RGBA framebuffer over black.
        rgb = bytearray(width * height * 3)
        for i in range(width * height):
            a = rgba[4*i+3]
            rgb[3*i:3*i+3] = bytes((n*a+127)//255 for n in rgba[4*i:4*i+3])
        data = ("P6\n{} {}\n255\n".format(width, height)).encode("ascii") + rgb
    with tempfile.TemporaryDirectory(prefix=".lvgl-preview-", dir=str(target.parent)) as temp:
        staged = Path(temp) / "image"
        staged.write_bytes(data)
        os.link(str(staged), str(target))  # Publish a complete file without overwriting another run.


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("project", type=Path)
    parser.add_argument("--sdk", required=True, type=Path, help="SDK root or its code/lib/source/lvgl directory")
    parser.add_argument("--screen", required=True, help="screen name inside the project")
    parser.add_argument("--language", default="", help="language table code, e.g. EN or CHS")
    parser.add_argument("--output", type=Path, help="new .png (RGBA) or .ppm (RGB) image")
    parser.add_argument("--interactive", action="store_true", help="open an X11 pointer-input window; Esc closes it")
    parser.add_argument("--time-ms", type=int, default=0, help="advance LVGL animations by this duration before capture")
    parser.add_argument("--tap", nargs=2, type=int, metavar=("X", "Y"), action="append", default=[], help="apply a native LVGL pointer tap before capture")
    parser.add_argument("--builder", help="Rust sportcam-builder executable")
    parser.add_argument("--cc", default=os.environ.get("CC", "cc"), help="host C compiler executable")
    parser.add_argument("--jobs", type=int, default=1)
    args = parser.parse_args()
    if not args.output and not args.interactive:
        parser.error("supply --output or --interactive")
    if args.output:
        args.output = args.output.absolute()
        if args.output.suffix.lower() not in (".png", ".ppm") or not args.output.parent.is_dir():
            parser.error("--output must be a .png or .ppm in an existing directory")
        if os.path.lexists(str(args.output)):
            parser.error("--output already exists")
    if args.jobs < 1 or not 0 <= args.time_ms <= 0xffffffff:
        parser.error("--jobs must be positive and --time-ms must fit a 32-bit LVGL tick")
    component = component_path(args.sdk)
    project = args.project.resolve()
    if project.suffix.lower() == ".sqlite":
        info = subprocess.check_output([*builder_command(args.builder), "inspect", str(project)])
        spec = json.loads(info)["display"]
    else:
        spec = json.loads(project.read_text(encoding="utf-8-sig"))["display"]
    width, height = spec["resolution"]["width"], spec["resolution"]["height"]
    depth = spec["color depth"]
    if not all(type(v) is int and v > 0 for v in (width, height)) or depth not in (8, 16, 24, 32):
        parser.error("unsupported project dimensions or color depth")
    if width * height > 2**28 or max(width, height) > 32767:
        parser.error("dimensions exceed the host framebuffer limit")
    if any(not (0 <= x < width and 0 <= y < height) for x, y in args.tap):
        parser.error("tap is outside the project display")
    with tempfile.TemporaryDirectory(prefix="sportcam-lvgl-") as temp:
        work = Path(temp).resolve()
        generated = work / "generated"
        export_project(project, generated, work, args.builder)
        host_config(component, work, width, height, depth, spec.get("palette table"))
        exe, _, _ = compile_runner(component, generated, work, args)
        raw = work / "frame.rgba"
        taps = [str(v) for tap in args.tap for v in tap]
        subprocess.run([str(exe), args.screen, args.language, str(raw), str(args.time_ms), *taps], cwd=work, check=True)
        if args.output:
            write_image(args.output, width, height, raw.read_bytes())
            print("{} × {} preview saved to {}".format(width, height, args.output))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as err:
        sys.exit("preview_lvgl: {}".format(err))
