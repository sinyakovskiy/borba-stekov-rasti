import AppKit
import Foundation

let outDir = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "assets/AppIcon.iconset"
try? FileManager.default.createDirectory(atPath: outDir, withIntermediateDirectories: true)

func render(_ size: Int) -> Data {
    let s = CGFloat(size)
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: size, pixelsHigh: size, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    rep.size = NSSize(width: s, height: s)
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    let inset = s * 0.055
    let rect = NSRect(x: inset, y: inset, width: s - 2 * inset, height: s - 2 * inset)
    let tile = NSBezierPath(roundedRect: rect, xRadius: s * 0.225, yRadius: s * 0.225)
    let top = NSColor(srgbRed: 0.42, green: 0.61, blue: 1.0, alpha: 1)
    let bottom = NSColor(srgbRed: 0.16, green: 0.33, blue: 0.92, alpha: 1)
    NSGradient(starting: top, ending: bottom)!.draw(in: tile, angle: -52)
    // мягкий блик сверху
    let shine = NSBezierPath(ovalIn: NSRect(x: s * 0.10, y: s * 0.60, width: s * 0.80, height: s * 0.52))
    NSColor(white: 1.0, alpha: 0.10).setFill()
    shine.fill()
    // белая галочка
    let check = NSBezierPath()
    check.lineWidth = s * 0.086
    check.lineCapStyle = .round
    check.lineJoinStyle = .round
    check.move(to: NSPoint(x: s * 0.285, y: s * 0.505))
    check.line(to: NSPoint(x: s * 0.445, y: s * 0.345))
    check.line(to: NSPoint(x: s * 0.725, y: s * 0.665))
    NSColor.white.setStroke()
    check.stroke()
    // маленькая точка-акцент
    NSColor(white: 1.0, alpha: 0.85).setFill()
    NSBezierPath(ovalIn: NSRect(x: s * 0.665, y: s * 0.225, width: s * 0.085, height: s * 0.085)).fill()
    NSGraphicsContext.restoreGraphicsState()
    return rep.representation(using: .png, properties: [:])!
}

let specs: [(String, Int)] = [
    ("icon_16x16.png", 16), ("icon_16x16@2x.png", 32),
    ("icon_32x32.png", 32), ("icon_32x32@2x.png", 64),
    ("icon_128x128.png", 128), ("icon_128x128@2x.png", 256),
    ("icon_256x256.png", 256), ("icon_256x256@2x.png", 512),
    ("icon_512x512.png", 512), ("icon_512x512@2x.png", 1024),
]
for (name, px) in specs {
    try! render(px).write(to: URL(fileURLWithPath: outDir + "/" + name))
}
print("icons written to \(outDir)")
