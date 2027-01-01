// Вспомогательный инструмент UI-тестов: доступность и AXPress без координат.
// Использование:
//   ax.swift dump <pid>
//   ax.swift press <pid> <role> <title|description|value>   (первое совпадение по title/desc/value)
import AppKit
import ApplicationServices

func attr(_ el: AXUIElement, _ name: String) -> AnyObject? {
    var v: AnyObject?
    let err = AXUIElementCopyAttributeValue(el, name as CFString, &v)
    return err == .success ? v : nil
}
func text(_ el: AXUIElement, _ name: String) -> String {
    if let s = attr(el, name) as? String { return s }
    return ""
}
func kids(_ el: AXUIElement) -> [AXUIElement] {
    return (attr(el, kAXChildrenAttribute as String) as? [AXUIElement]) ?? []
}
func pos(_ el: AXUIElement) -> String {
    guard let v = attr(el, kAXPositionAttribute as String) else { return "" }
    var p = CGPoint.zero
    AXValueGetValue(v as! AXValue, .cgPoint, &p)
    return "\(Int(p.x)),\(Int(p.y))"
}
func size(_ el: AXUIElement) -> String {
    guard let v = attr(el, kAXSizeAttribute as String) else { return "" }
    var s = CGSize.zero
    AXValueGetValue(v as! AXValue, .cgSize, &s)
    return "\(Int(s.width))x\(Int(s.height))"
}
func dump(_ el: AXUIElement, _ depth: Int, _ maxDepth: Int) {
    if depth > maxDepth { return }
    let role = text(el, kAXRoleAttribute as String)
    let title = text(el, kAXTitleAttribute as String)
    let desc = text(el, kAXDescriptionAttribute as String)
    let value = text(el, kAXValueAttribute as String)
    let pad = String(repeating: "  ", count: depth)
    print("\(pad)\(role) | t=\(title) | d=\(desc) | v=\(value) | \(pos(el)) | \(size(el))")
    for k in kids(el) { dump(k, depth + 1, maxDepth) }
}
func find(_ el: AXUIElement, _ role: String, _ needle: String, _ depth: Int) -> AXUIElement? {
    if depth > 12 { return nil }
    let r = text(el, kAXRoleAttribute as String)
    let t = text(el, kAXTitleAttribute as String)
    let d = text(el, kAXDescriptionAttribute as String)
    let v = text(el, kAXValueAttribute as String)
    if (role.isEmpty || r == role) && (needle.isEmpty || t == needle || d == needle || v == needle) {
        return el
    }
    for k in kids(el) { if let hit = find(k, role, needle, depth + 1) { return hit } }
    return nil
}

let args = CommandLine.arguments
guard args.count >= 3, let pid = Int32(args[2]), let app = NSRunningApplication(processIdentifier: pid) else {
    print("usage: ax.swift dump|press|activate <pid> [role] [title]")
    exit(2)
}
let axApp = AXUIElementCreateApplication(pid)
if args[1] == "activate" {
    _ = app.activate(options: [.activateAllWindows])
    usleep(250000)
    print("active=\(app.isActive)")
    exit(0)
}
func allWindows() -> [AXUIElement] {
    return (attr(axApp, kAXWindowsAttribute as String) as? [AXUIElement]) ?? []
}
if args[1] == "dump" || args[1] == "all" {
    let maxDepth = args.count > 3 ? (Int(args[3]) ?? 8) : 8
    if args[1] == "all" {
        for (i, w) in allWindows().enumerated() {
            print("--- window \(i) ---")
            dump(w, 0, maxDepth)
        }
    } else if let win = attr(axApp, kAXMainWindowAttribute as String) {
        dump(win as! AXUIElement, 0, maxDepth)
    } else {
        print("no main window")
    }
    exit(0)
}
if args[1] == "set" {
    let role = args.count > 3 ? args[3] : "AXTextField"
    let value = args.count > 4 ? args[4] : ""
    for w in allWindows() {
        if let hit = find(w, role, "", 0) {
            let err = AXUIElementSetAttributeValue(hit, kAXValueAttribute as CFString, value as CFString)
            print("set err=\(err.rawValue)")
            exit(err == .success ? 0 : 1)
        }
    }
    print("not found")
    exit(1)
}
if args[1] == "press" {
    let role = args.count > 3 ? args[3] : ""
    let needle = args.count > 4 ? args[4] : ""
    for w in allWindows() {
        if let hit = find(w, role, needle, 0) {
            let err = AXUIElementPerformAction(hit, kAXPressAction as CFString)
            print("press err=\(err.rawValue)")
            exit(err == .success ? 0 : 1)
        }
    }
    print("not found")
    exit(1)
}
print("unknown command")
