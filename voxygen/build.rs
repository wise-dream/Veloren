/// The player-facing version of a release build from VELOREN_GIT_VERSION
/// ("wd-v0.1.1-rc.1/<hash>/<time>", as the release scripts set it):
/// ("0.1.1-rc.1", [0, 1, 1]). None for a build without a release tag.
#[cfg_attr(not(windows), allow(dead_code))]
fn release_version() -> Option<(String, [u16; 3])> {
    let git = std::env::var("VELOREN_GIT_VERSION").ok()?;
    let version = git.split('/').next()?.strip_prefix("wd-v")?.to_owned();
    let mut numbers = version
        .split('-')
        .next()?
        .split('.')
        .map(|n| n.parse::<u16>().ok());
    let core = [numbers.next()??, numbers.next()??, numbers.next()??];
    Some((version, core))
}

#[cfg(windows)]
fn main() {
    println!("cargo:rerun-if-env-changed=VELOREN_GIT_VERSION");
    //Set executable logo with winres here:
    let mut res = winres::WindowsResource::new();
    res.set_icon("../assets/voxygen/logo.ico");
    // What Windows shows for the program (Task Manager, file properties): the
    // project's name, as in voxygen/src/menu/main/project.rs (NAME), and its own
    // version, not the version of the Veloren crates
    res.set("ProductName", "Veldria");
    res.set("FileDescription", "Veldria");
    let (text, [major, minor, patch]) =
        release_version().unwrap_or_else(|| ("dev".to_owned(), [0, 0, 0]));
    let number = (u64::from(major) << 48) | (u64::from(minor) << 32) | (u64::from(patch) << 16);
    res.set("ProductVersion", &text);
    res.set("FileVersion", &text);
    res.set_version_info(winres::VersionInfo::PRODUCTVERSION, number);
    res.set_version_info(winres::VersionInfo::FILEVERSION, number);
    res.compile().expect("failed to build executable logo.");
}

#[cfg(not(windows))]
fn main() {
    // Checked here too, so that a Linux build catches a mistake in the shared code
    let _ = release_version;
}
