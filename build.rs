fn main() {
    println!("cargo:rerun-if-changed=assets/mictool.ico");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("assets/mictool.ico").set("ProductName", "MicTool").set("FileDescription", "MicTool");
    if let Err(e) = r.compile() {
        println!("cargo:warning=Symbol konnte nicht eingebettet werden: {e}");
    }
}
