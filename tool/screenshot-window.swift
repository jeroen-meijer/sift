import CoreGraphics
import Foundation

guard CommandLine.arguments.count == 2,
      let pid = Int(CommandLine.arguments[1]),
      let windows = CGWindowListCopyWindowInfo(
        [.optionOnScreenOnly, .excludeDesktopElements],
        kCGNullWindowID
      ) as? [[String: Any]],
      let window = windows.first(where: {
        $0[kCGWindowOwnerPID as String] as? Int == pid
            && $0[kCGWindowLayer as String] as? Int == 0
      }),
      let id = window[kCGWindowNumber as String] as? Int else {
    FileHandle.standardError.write(Data("Could not find the Sift preview window. Run on a logged-in macOS desktop.\n".utf8))
    exit(1)
}

print(id)
