// swift-tools-version: 6.0
import PackageDescription

// 엔진은 `cargo xtask bundle`(또는 `cargo build -p doocom-ffi`)이 만든 정적 라이브러리를 잇는다. 어느 것을 쓸지는 DOOCOM_LIB가 정한다.
let library = Context.environment["DOOCOM_LIB"] ?? "\(Context.packageDirectory)/../target/release/libdoocom_ffi.a"

let package = Package(
    name: "Doocom",
    platforms: [.macOS(.v14)],
    targets: [
        .target(name: "CDoocom", linkerSettings: [.unsafeFlags([library]), .linkedFramework("CoreText"), .linkedFramework("CoreGraphics")]),
        .target(name: "DoocomKit", dependencies: ["CDoocom"]),
        .target(name: "DesignSystem"),
        .target(name: "DoocomApp", dependencies: ["DoocomKit", "DesignSystem"]),
        // 훑어보기 확장은 SwiftPM이 만들지 못해 `cargo xtask bundle`이 swiftc로 만든다. 여기서는 시험만 한다.
        .target(name: "QuickLookPages", dependencies: ["DoocomKit"], path: "QuickLook", exclude: ["Preview/Info.plist", "Thumbnail/Info.plist", "Extension.entitlements"]),
        .executableTarget(name: "Doocom", dependencies: ["DoocomApp"]),
        .testTarget(name: "DoocomAppTests", dependencies: ["DoocomApp", "QuickLookPages"]),
    ]
)
