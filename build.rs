fn main() {
    println!("cargo:rerun-if-changed=frontend/aegis.rc");
    println!("cargo:rerun-if-changed=frontend/aegis.ico");
    embed_resource::compile_for("frontend/aegis.rc", ["aegis"], embed_resource::NONE)
        .manifest_required()
        .expect("embed the Aegis Windows icon");
}
