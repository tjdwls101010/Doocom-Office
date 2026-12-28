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
        // 새 판을 확인하고 바꾸는 틀. 미리 만들어진 것을 받고, 해시가 다르면 빌드가 멈춘다. 새 판이 나와도 저절로 올라가지 않는다.
        .binaryTarget(name: "Sparkle", url: "https://github.com/sparkle-project/Sparkle/releases/download/2.11.1/Sparkle-for-Swift-Package-Manager.zip", checksum: "a2117a9371eae8058cee212525e16c0613b553ab068e66e70642e3b0a3ef9628"),
        .target(name: "DoocomApp", dependencies: ["DoocomKit", "DesignSystem", "Sparkle"]),
        // 훑어보기 확장은 SwiftPM이 만들지 못해 `cargo xtask bundle`이 swiftc로 만든다. 여기서는 시험만 한다.
        .target(name: "QuickLookPages", dependencies: ["DoocomKit"], path: "QuickLook", exclude: ["Preview/Info.plist", "Thumbnail/Info.plist", "Extension.entitlements"]),
        // 앱 묶음에서는 Contents/Frameworks에 있는 것을 쓴다. `cargo xtask bundle`이 옮긴다.
        .executableTarget(name: "Doocom", dependencies: ["DoocomApp"], linkerSettings: [.unsafeFlags(["-Xlinker", "-rpath", "-Xlinker", "@executable_path/../Frameworks"])]),
        .testTarget(name: "DoocomAppTests", dependencies: ["DoocomApp", "QuickLookPages"]),
    ]
)
