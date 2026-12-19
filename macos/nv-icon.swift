// Draws the nv app icon: the Neovim mark on a rose-pine moon squircle, at every macOS icon size.
// Usage: swift nv-icon.swift <output.iconset>
// The mark's shapes and gradients are copied from neovim-mark.svg (neovim.io, CC BY 3.0, Jason Long).
import AppKit

let canvasSize: CGFloat = 1024
let squircleInset: CGFloat = 100      // macOS icon grid: 824pt body inside a 1024pt canvas
let markHeight: CGFloat = 520

struct GradientStop { let hex: UInt32; let alpha: CGFloat }

func color(_ stop: GradientStop) -> CGColor {
    CGColor(srgbRed: CGFloat((stop.hex >> 16) & 0xff) / 255,
            green: CGFloat((stop.hex >> 8) & 0xff) / 255,
            blue: CGFloat(stop.hex & 0xff) / 255,
            alpha: stop.alpha)
}

func polygon(_ points: [CGPoint]) -> CGPath {
    let path = CGMutablePath()
    path.addLines(between: points)
    path.closeSubpath()
    return path
}

// Superellipse, the continuous-corner shape macOS uses for app icons.
func squircle(in rect: CGRect) -> CGPath {
    let path = CGMutablePath()
    let exponent: CGFloat = 5
    let halfWidth = rect.width / 2, halfHeight = rect.height / 2
    for step in 0...720 {
        let angle = CGFloat(step) / 720 * 2 * .pi
        let cosine = cos(angle), sine = sin(angle)
        let x = rect.midX + halfWidth * copysign(pow(abs(cosine), 2 / exponent), cosine)
        let y = rect.midY + halfHeight * copysign(pow(abs(sine), 2 / exponent), sine)
        step == 0 ? path.move(to: CGPoint(x: x, y: y)) : path.addLine(to: CGPoint(x: x, y: y))
    }
    path.closeSubpath()
    return path
}

// Fills a path with a top-to-bottom gradient across its own bounding box, like SVG objectBoundingBox.
func fill(_ context: CGContext, _ path: CGPath, top: GradientStop, bottom: GradientStop) {
    let box = path.boundingBoxOfPath
    let gradient = CGGradient(colorsSpace: CGColorSpace(name: CGColorSpace.sRGB),
                              colors: [color(top), color(bottom)] as CFArray, locations: [0, 1])!
    context.saveGState()
    context.addPath(path)
    context.clip()
    context.drawLinearGradient(gradient, start: CGPoint(x: box.midX, y: box.minY),
                               end: CGPoint(x: box.midX, y: box.maxY), options: [])
    context.restoreGState()
}

func drawIcon(pixels: Int) -> Data {
    let context = CGContext(data: nil, width: pixels, height: pixels, bitsPerComponent: 8, bytesPerRow: 0,
                            space: CGColorSpace(name: CGColorSpace.sRGB)!,
                            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    let scale = CGFloat(pixels) / canvasSize
    // Work in SVG-style coordinates: 1024 units, y pointing down.
    context.translateBy(x: 0, y: CGFloat(pixels))
    context.scaleBy(x: scale, y: -scale)

    let body = squircle(in: CGRect(x: squircleInset, y: squircleInset,
                                   width: canvasSize - 2 * squircleInset, height: canvasSize - 2 * squircleInset))
    context.saveGState()
    context.setShadow(offset: CGSize(width: 0, height: -10), blur: 20,
                      color: CGColor(srgbRed: 0, green: 0, blue: 0, alpha: 0.3))
    context.addPath(body)
    context.setFillColor(color(GradientStop(hex: 0x232136, alpha: 1)))
    context.fillPath()
    context.restoreGState()
    fill(context, body, top: GradientStop(hex: 0x2a273f, alpha: 1), bottom: GradientStop(hex: 0x1d1b2c, alpha: 1))

    // The mark is 602 x 734 in its SVG; its shapes sit at translate(2, 3).
    let markScale = markHeight / 734
    context.translateBy(x: (canvasSize - 602 * markScale) / 2, y: (canvasSize - markHeight) / 2)
    context.scaleBy(x: markScale, y: markScale)
    context.translateBy(x: 2, y: 3)

    let left = polygon([CGPoint(x: 0, y: 155.5704), CGPoint(x: 155, y: -1), CGPoint(x: 154.999997, y: 727),
                        CGPoint(x: 0, y: 572.237919)])
    // The right bar is mirrored around x = 521 in the SVG.
    let right = polygon([CGPoint(x: 443.060403, y: 156.982405), CGPoint(x: 600, y: -1),
                         CGPoint(x: 596.818792, y: 727), CGPoint(x: 442, y: 572.219941)]
                        .map { CGPoint(x: 1042 - $0.x, y: $0.y) })
    let cross = polygon([CGPoint(x: 154.986294, y: 0), CGPoint(x: 558, y: 615.189696),
                         CGPoint(x: 445.224605, y: 728), CGPoint(x: 42, y: 114.172017)])
    let shadow = polygon([CGPoint(x: 155, y: 283.83232), CGPoint(x: 154.786754, y: 308),
                          CGPoint(x: 31, y: 124.710606), CGPoint(x: 42.4619486, y: 113)])

    fill(context, left, top: GradientStop(hex: 0x16B0ED, alpha: 0.8), bottom: GradientStop(hex: 0x0F59B2, alpha: 0.837))
    fill(context, right, top: GradientStop(hex: 0x7DB643, alpha: 1), bottom: GradientStop(hex: 0x367533, alpha: 1))
    fill(context, cross, top: GradientStop(hex: 0x88C649, alpha: 0.8), bottom: GradientStop(hex: 0x439240, alpha: 0.84))
    context.addPath(shadow)
    context.setFillColor(CGColor(srgbRed: 0, green: 0, blue: 0, alpha: 0.13))
    context.fillPath()

    let bitmap = NSBitmapImageRep(cgImage: context.makeImage()!)
    return bitmap.representation(using: .png, properties: [:])!
}

let iconsetPath = CommandLine.arguments[1]
try FileManager.default.createDirectory(atPath: iconsetPath, withIntermediateDirectories: true)
for points in [16, 32, 128, 256, 512] {
    for density in [1, 2] {
        let name = density == 1 ? "icon_\(points)x\(points).png" : "icon_\(points)x\(points)@2x.png"
        try drawIcon(pixels: points * density).write(to: URL(fileURLWithPath: "\(iconsetPath)/\(name)"))
    }
}
