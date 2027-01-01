import AppKit
import Foundation
let args = CommandLine.arguments
guard args.count >= 2, let pid = Int32(args[1]) else { exit(2) }
if let app = NSRunningApplication(processIdentifier: pid) {
    print("bundle:", app.bundleIdentifier ?? "nil", "activeBefore:", app.isActive)
    let ok = app.activate(options: [.activateAllWindows])
    usleep(350000)
    print("activate:", ok, "activeAfter:", app.isActive, "hidden:", app.isHidden)
} else {
    print("no running app for pid \(pid)")
}
