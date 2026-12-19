//! Cetak hasil satu permintaan katalog, untuk memeriksa pengurai saat YouTube Music berubah:
//!
//! cargo run -p nada-ytmusic --example katalog -- '{"op":"search","query":"hindia"}'

use nada_ytmusic::{Client, Locale, Op};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::default();
    for text in std::env::args().skip(1) {
        let op: Op = serde_json::from_str(&text)?;
        println!("{}", client.json(&op, &Locale::default()).await?);
    }
    Ok(())
}
