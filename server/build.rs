fn main() {
    // A new migration file alone must also rebuild the server.
    println!("cargo:rerun-if-changed=migrations");
}
