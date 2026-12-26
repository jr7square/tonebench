//! Build script for embedding Windows application resources.

fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=../../packaging/tonebench.ico");
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../packaging/tonebench.ico");
        if let Err(err) = res.compile() {
            panic!("failed to embed Windows icon resource: {err}");
        }
    }
}
