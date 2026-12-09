// Usage: render-app-icon APP OUTPUT.png SIZE
// Draws the icon macOS shows for APP at SIZE pixels.
import AppKit

let arguments = CommandLine.arguments
guard arguments.count == 4, let size = Int(arguments[3]) else {
    FileHandle.standardError.write("usage: render-app-icon APP OUTPUT.png SIZE\n".data(using: .utf8)!)
    exit(1)
}
let icon = NSWorkspace.shared.icon(forFile: arguments[1])
let bitmap = NSBitmapImageRep(
    bitmapDataPlanes: nil, pixelsWide: size, pixelsHigh: size, bitsPerSample: 8,
    samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
    bytesPerRow: 0, bitsPerPixel: 0)!
NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: bitmap)
icon.draw(in: NSRect(x: 0, y: 0, width: size, height: size))
NSGraphicsContext.restoreGraphicsState()
try bitmap.representation(using: .png, properties: [:])!
    .write(to: URL(fileURLWithPath: arguments[2]))
