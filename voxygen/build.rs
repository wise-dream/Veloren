#[cfg(windows)]
fn main() {
    //Set executable logo with winres here:
    let mut res = winres::WindowsResource::new();
    res.set_icon("../assets/voxygen/logo.ico");
    // What Windows shows for the program (Task Manager, file properties): the
    // project's name, as in voxygen/src/menu/main/project.rs (NAME)
    res.set("ProductName", "Veldria");
    res.set("FileDescription", "Veldria");
    res.compile().expect("failed to build executable logo.");
}

#[cfg(not(windows))]
fn main() {}
