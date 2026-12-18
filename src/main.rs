#![cfg_attr(
    all(windows, feature = "desktop", not(test)),
    windows_subsystem = "windows"
)]

use anyhow::{Context, Result, bail, ensure};
use serde_json::json;
use sportcam_builder::{editing, export, language, palette, project::Project};
use std::{
    env,
    ffi::OsString,
    fs::{self, File},
    path::Path,
};

#[cfg(feature = "desktop")]
mod desktop;

const HELP: &str = "sportcam-builder [PROJECT.lvglp]
sportcam-builder inspect PROJECT.lvglp
sportcam-builder copy PROJECT.lvglp NEW_DIR/PROJECT.lvglp
sportcam-builder new NEW_DIR/PROJECT.lvglp NAME WIDTH HEIGHT
sportcam-builder export PROJECT.lvglp NEW_OUTPUT_DIR [all|screens|images|fonts|palette|languages]
sportcam-builder font-bins PROJECT.lvglp NEW_OUTPUT_DIR
sportcam-builder language-export PROJECT.lvglp OUTPUT.csv
sportcam-builder language-import PROJECT.lvglp INPUT.csv
sportcam-builder palette-import PROJECT.lvglp INPUT.xmc";

fn run(args: Vec<OsString>) -> Result<()> {
    let text = args.first().and_then(|s| s.to_str()).unwrap_or_default();
    if matches!(text, "--help" | "-h" | "help") {
        println!("{HELP}");
        return Ok(());
    }
    if args.is_empty()
        || args.len() == 1
            && Path::new(&args[0])
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("lvglp"))
    {
        #[cfg(feature = "desktop")]
        return desktop::run(args.first().map(std::path::PathBuf::from));
        #[cfg(not(feature = "desktop"))]
        bail!("Desktop support is disabled.\n{HELP}");
    }
    let count = match text {
        "inspect" => 2,
        "copy" | "export" | "font-bins" | "language-export" | "language-import"
        | "palette-import" => 3,
        "new" => 5,
        _ => bail!("Unknown command.\n{HELP}"),
    };
    ensure!(
        args.len() == count || (text == "export" && args.len() == 4),
        "Wrong number of arguments.\n{HELP}"
    );
    let path = Path::new(&args[1]);
    if text == "new" {
        let name = args[2].to_str().context("Expected UTF-8 project name")?;
        let w = args[3].to_str().context("Invalid width")?.parse()?;
        let h = args[4].to_str().context("Invalid height")?.parse()?;
        Project::create(path, name, w, h)?;
        return Ok(());
    }
    let mut project = Project::open(path)?;
    match text {
        "inspect" => {
            let mut widgets = 0;
            for s in &project.screens {
                if let Some(a) = s.data["widgets"].as_array() {
                    editing::walk(a, &mut |_| widgets += 1);
                }
            }
            let lang = project.language.as_ref();
            let output = json!({"project":project.manifest["project"],"display":project.manifest["display"],
              "screens":project.screens.len(),"widgets":widgets,"images":project.manifest["images"].as_array().map(Vec::len),
              "fonts":project.manifest["fonts"].as_array().map(Vec::len),"languages":lang.and_then(|l|l["languages"].as_array()).map(Vec::len),
              "string_ids":lang.and_then(|l|l["string id"].as_array()).map(Vec::len)});
            println!("{}", serde_json::to_string_pretty(&output)?);
        }
        "copy" => project.save_as(Path::new(&args[2]))?,
        "font-bins" => println!(
            "{}",
            sportcam_builder::fontbin::export(&project, Path::new(&args[2]))?
        ),
        "export" => {
            let scope = match args.get(3).and_then(|s| s.to_str()).unwrap_or("all") {
                "all" => export::Scope::All,
                "screens" => export::Scope::Screens,
                "images" => export::Scope::Images,
                "fonts" => export::Scope::Fonts,
                "palette" => export::Scope::Palette,
                "languages" => export::Scope::Languages,
                _ => bail!("Unknown export selection.\n{HELP}"),
            };
            println!(
                "{}",
                export::export_scope(&project, Path::new(&args[2]), scope)?
            );
        }
        "language-export" => {
            let p = Path::new(&args[2]);
            let table = project
                .language
                .as_ref()
                .context("No language file in this project")?;
            let mut out = tempfile::NamedTempFile::new_in(
                p.parent()
                    .filter(|s| !s.as_os_str().is_empty())
                    .unwrap_or(Path::new(".")),
            )?;
            language::write_csv(table, out.as_file_mut())?;
            out.persist_noclobber(p)
                .context("Choose an unused CSV filename")?;
        }
        "language-import" => {
            let table = project
                .language
                .as_ref()
                .context("No language file in this project")?;
            project.language = Some(language::import(table, File::open(&args[2])?)?);
            project.save()?;
        }
        "palette-import" => {
            project.manifest["display"]["palette table"] =
                palette::parse_palette(&fs::read_to_string(&args[2])?)?;
            project.save()?;
        }
        _ => unreachable!(),
    }
    Ok(())
}

fn main() {
    #[cfg(all(windows, feature = "desktop", not(test)))]
    {
        #[link(name = "kernel32.dll", kind = "raw-dylib")]
        unsafe extern "system" {
            fn AttachConsole(process_id: u32) -> i32;
        }
        const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
        // Keep CLI output visible when launched from an existing Windows console.
        // Explorer has no console to attach to.
        unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
    if let Err(e) = run(env::args_os().skip(1).collect()) {
        eprintln!("{e:#}");
        std::process::exit(1);
    }
}
