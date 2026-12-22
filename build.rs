use flate2::read::ZlibDecoder;
use std::env;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

// Qt resource payloads in the v2.00.6 Windows release. These are the five
// firmware templates copied verbatim by the original editor's Export All.
// The build never loads or executes the Windows program.
struct Template {
    name: &'static str,
    offset: u64,
    stored: u64,
    size: usize,
    crc: u32,
}

fn unpack(exe: &Path, out: &Path) -> io::Result<()> {
    let resources = [
        Template {
            name: "lv_plugin_common.c",
            offset: 37679179,
            stored: 4857,
            size: 24609,
            crc: 0x6801ceb4,
        },
        Template {
            name: "lv_plugin_common.h",
            offset: 37684044,
            stored: 2889,
            size: 18393,
            crc: 0xf33bb045,
        },
        Template {
            name: "lv_plugin_menu.c",
            offset: 37670456,
            stored: 6290,
            size: 40734,
            crc: 0x4d9e68ee,
        },
        Template {
            name: "lv_plugin_menu.h",
            offset: 37676754,
            stored: 2164,
            size: 9635,
            crc: 0x0e315b36,
        },
        Template {
            name: "lvgl_plugin.h",
            offset: 37678922,
            stored: 249,
            size: 249,
            crc: 0xb682505a,
        },
    ];
    let mut file = File::open(exe)?;
    for resource in resources {
        file.seek(SeekFrom::Start(resource.offset))?;
        let mut source = (&mut file).take(resource.stored);
        let mut data = Vec::with_capacity(resource.size);
        if resource.stored == resource.size as u64 {
            source.read_to_end(&mut data)?;
        } else {
            ZlibDecoder::new(source)
                .take(resource.size as u64 + 1)
                .read_to_end(&mut data)?;
        }
        if data.len() != resource.size || crc32fast::hash(&data) != resource.crc {
            return Err(io::Error::new(io::ErrorKind::InvalidData, resource.name));
        }
        fs::write(out.join(resource.name), data)?;
    }
    Ok(())
}

fn main() {
    #[cfg(feature = "desktop")]
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo::rerun-if-changed=assets/sportcam-builder.rc");
        println!("cargo::rerun-if-changed=assets/sportcam-builder.ico");
        embed_resource::compile_for(
            "assets/sportcam-builder.rc",
            &["sportcam-builder", "sportcam-editor"],
            embed_resource::ParamsIncludeDirs(["assets"]),
        )
        .manifest_required()
        .expect("Could not embed the Sportcam Builder application icon");
    }
    println!("cargo::rustc-check-cfg=cfg(v2_plugin_templates)");
    println!("cargo::rerun-if-env-changed=LVGLBUILDER_V2_EXE");
    let explicit = env::var_os("LVGLBUILDER_V2_EXE").map(PathBuf::from);
    let exe = explicit
        .as_deref()
        .unwrap_or(Path::new("../LVGLBuilder.exe"));
    println!("cargo::rerun-if-changed={}", exe.display());
    if exe.is_file() || explicit.is_some() {
        let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
        match unpack(exe, &out) {
            Ok(()) => println!("cargo::rustc-cfg=v2_plugin_templates"),
            Err(e) if explicit.is_some() => {
                panic!("Cannot read v2.00.6 templates from {}: {e}", exe.display())
            }
            Err(e) => println!(
                "cargo::warning=Could not identify v2.00.6 templates in {} ({e}). The firmware adapter will use the SDK plugin.",
                exe.display()
            ),
        }
    }
}
