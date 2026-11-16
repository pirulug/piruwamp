use std::path::Path;

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        let icon_candidates = [
            "assets/icon.ico",
            "icon.ico",
        ];
        for candidate in icon_candidates {
            if Path::new(candidate).exists() {
                res.set_icon(candidate);
                break;
            }
        }
        if std::env::var("PROFILE").as_deref() == Ok("release") {
            let manifest_path = "app.manifest";
            if Path::new(manifest_path).exists() {
                res.set_manifest_file(manifest_path);
            }
        }
        let _ = res.compile();
    }
}
