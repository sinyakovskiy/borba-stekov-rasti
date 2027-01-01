// Вспомогательный инструмент UI-тестов: нажатия клавиш через CGEvent.
import CoreGraphics
import Foundation
let args = CommandLine.arguments
guard args.count >= 2, let code = UInt16(args[1]) else { exit(2) }
let times = args.count > 2 ? (Int(args[2]) ?? 1) : 1
let src = CGEventSource(stateID: .hidSystemState)
for _ in 0..<max(1, times) {
    CGEvent(keyboardEventSource: src, virtualKey: CGKeyCode(code), keyDown: true)?.post(tap: .cghidEventTap)
    usleep(40000)
    CGEvent(keyboardEventSource: src, virtualKey: CGKeyCode(code), keyDown: false)?.post(tap: .cghidEventTap)
    usleep(120000)
}
print("key \(code) x\(times)")
