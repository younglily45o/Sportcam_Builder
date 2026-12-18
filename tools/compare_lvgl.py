#!/usr/bin/env python3
"""Compare Rust and original Builder exports on one native Novatek LVGL framebuffer driver."""
import argparse
from array import array
import csv
import io
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
from preview_lvgl import component_path, host_config, export_project, compile_runner, compile_units


def identifier(name):
    if not isinstance(name, str) or not re.fullmatch(r"[A-Za-z_][A-Za-z_0-9]*", name):
        raise ValueError("reference C symbol is not an identifier: " + repr(name))
    return name


def screen_data(project, manifest):
    root = project.parent.resolve()
    result = []
    for name in manifest["screens"]:
        path = (root / name.replace("\\", "/")).resolve()
        if root not in path.parents:
            raise ValueError("screen outside project: " + name)
        result.append(json.loads(path.read_text(encoding="utf-8-sig")))
    return result


def callback_names(node):
    name = node.get("event callback")
    if name:
        yield identifier(name)
    for child in node.get("children", []):
        yield from callback_names(child)


def reference_runner(args, project_name, screens, work, common, shared):
    reference = args.reference.resolve()
    project_name = identifier(project_name)
    names = [identifier(screen["name"]) for screen in screens]
    callbacks = set()
    for screen in screens:
        callbacks.update(callback_names(screen))
        for widget in screen.get("widgets", []):
            callbacks.update(callback_names(widget))
    # The reference adapter opens its public project/screen API; application callbacks
    # are deliberately empty in both runs so firmware side effects do not affect the comparison.
    lines = ['#include "builder_ui.h"', '#include <string.h>',
             '#include "{0}/{0}.h"'.format(project_name)]
    for n in sorted(callbacks):
        lines.append("void " + n + "(lv_obj_t *o, lv_event_t e) { (void)o; (void)e; }")
    lines += ["lv_obj_t *builder_screen_create(const char *name, const char *language, const builder_hooks_t *hooks){",
              "(void)hooks;", project_name + "();", "lv_obj_t *screen = NULL;"]
    for n in names:
        lines.append('if(strcmp(name, "{0}") == 0) screen = {0};'.format(n))
    lines.append("if(!screen || lv_plugin_scr_open(screen,NULL) != LV_PLUG_SUCCESS) return NULL;")
    for lang in args.language:
        identifier(lang)
        lines.append('if(language && strcmp(language,"{0}")==0 && lv_plugin_set_active_language(LV_PLUGIN_LANGUAGE_ID_{1})!=LV_PLUG_SUCCESS) return NULL;'.format(lang,lang.upper()))
    lines += ["return screen;", "}"]
    bridge = work / "reference_bridge.c"
    bridge.write_text("\n".join(lines), encoding="utf-8")
    prj = reference / project_name
    sources = [bridge, prj / (project_name + ".c")]
    sources.extend(prj / n / (n + ".c") for n in names)
    sources.extend(sorted((reference / "Resource").rglob("*.c")))
    objects = compile_units(sources, [*common, "-D_POSIX_C_SOURCE=200809L", "-I" + str(reference)], work, "ref", args.jobs)
    runner = work / ("reference.exe" if os.name=="nt" else "reference")
    subprocess.run([args.cc, *shared, *objects, "-lm", "-o", str(runner)], check=True)
    return runner


def difference(a, b, area):
    if len(a) != len(b) or len(a) != area * 4:
        raise ValueError("native runners returned different framebuffer sizes")
    aw, bw = array("I"), array("I")
    if aw.itemsize != 4:
        raise ValueError("host unsigned int must be 32 bits")
    aw.frombytes(a)
    bw.frombytes(b)
    alpha = int.from_bytes(b"\0\0\0\xff", sys.byteorder)
    visible, different, visible_different = 0, 0, 0
    for left,right in zip(aw,bw):
        vis = bool((left|right) & alpha)
        delta = left != right
        visible += vis
        different += delta
        visible_different += vis and delta
    return area, different, visible, visible_different


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("project",type=Path)
    p.add_argument("--sdk",required=True,type=Path)
    p.add_argument("--reference",required=True,type=Path,help="directory of C files freshly exported by the original Builder")
    p.add_argument("--language",action="append",help="repeat for additional language codes; default EN")
    p.add_argument("--screen",action="append",help="restrict to these screens; default all project screens")
    p.add_argument("--output",required=True,type=Path,help="new UTF-8 CSV report")
    p.add_argument("--time-ms",type=int,default=0)
    p.add_argument("--match-montserrat16",action="store_true",help="diagnostic: override non-Montserrat named fonts in Rust with the SDK Montserrat 16")
    p.add_argument("--builder")
    p.add_argument("--cc",default=os.environ.get("CC","cc"))
    p.add_argument("--jobs",type=int,default=min(6,os.cpu_count() or 1))
    args=p.parse_args()
    args.interactive=False
    args.language=list(dict.fromkeys(args.language or ["EN"]))
    args.output=args.output.absolute()
    if os.path.lexists(str(args.output)) or not args.output.parent.is_dir():
        p.error("--output must be a new file in an existing directory")
    if args.jobs<1 or not 0<=args.time_ms<=0xffffffff:
        p.error("invalid jobs or time")
    project=args.project.resolve()
    manifest=json.loads(project.read_text(encoding="utf-8-sig"))
    spec=manifest["display"]
    w,h=spec["resolution"]["width"],spec["resolution"]["height"]
    if not all(type(v) is int and 0<v<=32767 for v in (w,h)) or w*h>2**28:
        raise ValueError("unsupported dimensions for host framebuffer")
    screens=screen_data(project,manifest)
    names=[s["name"] for s in screens]
    if args.screen and any(s not in names for s in args.screen):
        p.error("unknown --screen")
    component=component_path(args.sdk)
    csvfile=io.StringIO(newline="")
    writer=csv.writer(csvfile)
    writer.writerow(("language","screen","pixels","different_rgba","visible_union","different_visible","rust_font_policy"))
    with tempfile.TemporaryDirectory(prefix="lvgl-compare-") as temp:
        work=Path(temp).resolve()
        generated=work/"generated"
        export_project(project,generated,work,args.builder)
        host_config(component,work,w,h,spec["color depth"],spec.get("palette table"))
        new,shared,flags=compile_runner(component,generated,work,args)
        original=reference_runner(args,manifest["project"]["name"],screens,work,flags,shared)
        for lang in args.language:
            for name in (args.screen or names):
                frames=[]
                for binary in [original,new]:
                    raw=work/"frame.rgba"
                    subprocess.run([str(binary),name,lang,str(raw),str(args.time_ms)],cwd=work,check=True,stdout=subprocess.DEVNULL)
                    frames.append(raw.read_bytes())
                stats=difference(*frames,w*h)
                writer.writerow((lang,name,*stats,"fallback_montserrat16" if args.match_montserrat16 else "project"))
                print("{}/{}: {} differing RGBA pixels, {} visible".format(lang,name,stats[1],stats[3]),flush=True)
    with tempfile.TemporaryDirectory(prefix=".lvgl-compare-",dir=str(args.output.parent)) as staging:
        staged=Path(staging)/"report"
        staged.write_bytes(csvfile.getvalue().encode("utf-8"))
        os.link(str(staged),str(args.output))
    print("Report written to",args.output)


if __name__=="__main__":
    try:
        main()
    except (OSError,ValueError,KeyError,subprocess.CalledProcessError) as error:
        sys.exit("compare_lvgl: {}".format(error))
