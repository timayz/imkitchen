import CoreText
import Foundation

/// The fonts of the design, which come with the app once (the `.ttf` a
/// build of the bundles puts next to them) instead of inside every bundle.
///
/// A stylesheet names a font by the name of its file
/// (`font-family: 'Inter-Regular'`, the `--font-*` of the tokens), which is
/// the PostScript name the file carries, and declares none: registered
/// here before a page is opened, Lynx finds each by that name and the text
/// is in it from the first frame.
enum HostFonts {
    static func register() {
        // Xcode lays the resources of the app flat; a folder kept as one
        // would be `fonts`, as in the build.
        let found = [nil, "fonts", "Assets/fonts"].flatMap { directory in
            ["ttf", "otf"].flatMap { kind in
                Bundle.main.urls(forResourcesWithExtension: kind, subdirectory: directory) ?? []
            }
        }
        for url in found {
            var error: Unmanaged<CFError>?
            if !CTFontManagerRegisterFontsForURL(url as CFURL, .process, &error) {
                let reason = error?.takeRetainedValue().localizedDescription ?? "unknown"
                NSLog("HostFonts: %@ not registered: %@", url.lastPathComponent, reason)
            }
        }
        if found.isEmpty {
            NSLog("HostFonts: the app came with no font")
        }
    }
}
