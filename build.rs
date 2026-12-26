fn main() {
    #[cfg(feature = "desktop")]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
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
}
