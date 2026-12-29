// Draws the pictures of the Windows installer from the app icon: swift windows/make_images.swift (in desktop/)
import AppKit

let icon = NSImage(contentsOfFile: "src-tauri/icons/icon.png")!
let blue = NSColor(srgbRed: 0.04, green: 0.31, blue: 0.78, alpha: 1)

// The installer reads only plain 24-bit bitmaps
func bitmap(_ name: String, _ width: Int, _ height: Int, _ draw: (NSRect) -> Void) throws {
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: width, pixelsHigh: height, bitsPerSample: 8,
                               samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
                               bytesPerRow: width * 4, bitsPerPixel: 32)!
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    NSGraphicsContext.current!.imageInterpolation = .high
    let area = NSRect(x: 0, y: 0, width: width, height: height)
    NSColor.white.setFill()
    area.fill()
    draw(area)
    NSGraphicsContext.current!.flushGraphics()

    let row = (width * 3 + 3) / 4 * 4
    var data = Data("BM".utf8)
    func put(_ value: Int, _ bytes: Int) { for i in 0..<bytes { data.append(UInt8((value >> (8 * i)) & 255)) } }
    put(54 + row * height, 4); put(0, 4); put(54, 4)
    put(40, 4); put(width, 4); put(height, 4); put(1, 2); put(24, 2); put(0, 4)
    put(row * height, 4); put(2835, 4); put(2835, 4); put(0, 4); put(0, 4)
    let pixels = rep.bitmapData!
    for y in (0..<height).reversed() {
        for x in 0..<width {
            let p = pixels + y * width * 4 + x * 4
            data.append(contentsOf: [p[2], p[1], p[0]])
        }
        data.append(contentsOf: [UInt8](repeating: 0, count: row - width * 3))
    }
    try data.write(to: URL(fileURLWithPath: "windows/\(name)"))
}

func text(_ string: String, size: CGFloat, weight: NSFont.Weight, color: NSColor, centerX: CGFloat, y: CGFloat) {
    let line = NSAttributedString(string: string, attributes: [.font: NSFont.systemFont(ofSize: size, weight: weight), .foregroundColor: color])
    line.draw(at: NSPoint(x: centerX - line.size().width / 2, y: y))
}

try bitmap("sidebar.bmp", 164, 314) { area in
    NSGradient(starting: NSColor(srgbRed: 0.93, green: 0.96, blue: 1, alpha: 1), ending: .white)!.draw(in: area, angle: 90)
    icon.draw(in: NSRect(x: 42, y: 165, width: 80, height: 80))
    text("LikarDesk", size: 20, weight: .bold, color: blue, centerX: 82, y: 128)
}
try bitmap("header.bmp", 150, 57) { _ in
    icon.draw(in: NSRect(x: 102, y: 9, width: 39, height: 39))
}
