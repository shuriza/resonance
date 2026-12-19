fn main() {
    // Tanpa perintah untuk WebView: plugin ini hanya dipanggil dari Rust.
    tauri_plugin::Builder::new(&[]).android_path("android").ios_path("ios").build();
}
