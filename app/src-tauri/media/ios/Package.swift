// swift-tools-version:5.5
import PackageDescription

let package = Package(
  name: "tauri-plugin-nada-media",
  platforms: [.iOS(.v15)],
  products: [
    .library(name: "tauri-plugin-nada-media", type: .static, targets: ["tauri-plugin-nada-media"])
  ],
  dependencies: [
    .package(name: "Tauri", path: "../.tauri/tauri-api")
  ],
  targets: [
    .target(name: "tauri-plugin-nada-media", dependencies: [.byName(name: "Tauri")], path: "Sources")
  ]
)
