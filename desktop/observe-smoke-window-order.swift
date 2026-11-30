import AppKit
import CoreGraphics

// Run a single isolated native smoke executable and compare its windows with
// another app's already-active window. No desktop input or pixels are read.
guard CommandLine.arguments.count == 3,
    let expectedWindows = Int(CommandLine.arguments[2]),
    expectedWindows > 0,
    let referenceApp = NSWorkspace.shared.frontmostApplication
else {
    fputs("Window-order evidence needs a graphical macOS session and another active app.\n", stderr)
    exit(2)
}

struct Window {
    let number: Int
    let pid: pid_t
    let layer: Int
    let bounds: CGRect

    init?(_ info: [String: Any]) {
        guard let number = info[kCGWindowNumber as String] as? Int,
            let pid = info[kCGWindowOwnerPID as String] as? pid_t,
            let layer = info[kCGWindowLayer as String] as? Int,
            let raw = info[kCGWindowBounds as String] as? [String: Any],
            let bounds = CGRect(dictionaryRepresentation: raw as CFDictionary)
        else { return nil }
        self.number = number
        self.pid = pid
        self.layer = layer
        self.bounds = bounds
    }
}

func onscreenWindows() -> [Window]? {
    (CGWindowListCopyWindowInfo(.optionOnScreenOnly, kCGNullWindowID) as? [[String: Any]])?
        .compactMap(Window.init)
}

let reference = referenceApp.processIdentifier
guard let windows = onscreenWindows(),
    let referenceWindow = windows.first(where: { $0.pid == reference && $0.layer == 0 && !$0.bounds.isEmpty })
else {
    fputs("Window-order evidence needs a visible window in the active app.\n", stderr)
    exit(2)
}

let child = Process()
child.executableURL = URL(fileURLWithPath: CommandLine.arguments[1])
child.environment = ProcessInfo.processInfo.environment
child.standardOutput = FileHandle.standardOutput
child.standardError = FileHandle.standardError
var activated = Set<pid_t>()
let center = NSWorkspace.shared.notificationCenter
let subscription = center.addObserver(
    forName: NSWorkspace.didActivateApplicationNotification, object: nil, queue: .main
) { event in
    if let app = event.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication {
        activated.insert(app.processIdentifier)
    }
}

do {
    try child.run()
} catch {
    fputs("Could not start the native smoke executable: \(error)\n", stderr)
    exit(2)
}

let pid = child.processIdentifier
var seen = Set<Int>()
var behind = Set<Int>()
var fullyCovered = Set<Int>()
var raised = Set<Int>()
var changedActiveApp = false
var missingWindowList = false
let deadline = Date().addingTimeInterval(17)
while child.isRunning && Date() < deadline {
    if let active = NSWorkspace.shared.frontmostApplication?.processIdentifier {
        if active != reference && active != pid { changedActiveApp = true }
        if active == pid { activated.insert(pid) }
    }
    if let windows = onscreenWindows() {
        if let referenceIndex = windows.firstIndex(where: { $0.number == referenceWindow.number }) {
            let bounds = windows[referenceIndex].bounds
            for (index, window) in windows.enumerated()
            where window.pid == pid && !window.bounds.isEmpty {
                let overlaps = bounds.intersects(window.bounds)
                if overlaps && index < referenceIndex { raised.insert(window.number) }
                if window.layer == 0 && window.bounds.width >= 400 && window.bounds.height >= 300 {
                    seen.insert(window.number)
                    if overlaps && referenceIndex < index {
                        behind.insert(window.number)
                        if bounds.contains(window.bounds) { fullyCovered.insert(window.number) }
                    }
                }
            }
        }
    } else {
        missingWindowList = true
    }
    RunLoop.current.run(until: Date().addingTimeInterval(0.05))
}
RunLoop.current.run(until: Date().addingTimeInterval(0.1))
center.removeObserver(subscription)

if child.isRunning {
    kill(pid, SIGKILL)
    child.waitUntilExit()
    fputs("Observed native smoke exceeded the time limit.\n", stderr)
    exit(1)
}
if activated.contains(pid) || !raised.isEmpty {
    fputs("Atlas interrupted the desktop. Activated: \(activated.contains(pid)), raised windows: \(raised.sorted()).\n", stderr)
    exit(1)
}
if child.terminationStatus != 0 {
    exit(child.terminationStatus)
}
guard !missingWindowList, !changedActiveApp, seen.count == expectedWindows, seen == behind else {
    fputs("Window order unverified. Expected \(expectedWindows) Atlas windows, observed \(seen.count), \(behind.count) overlapping in back.\n", stderr)
    exit(2)
}
print("Atlas background window order verified for \(behind.count) overlapping native window(s), \(fullyCovered.count) fully covered.")
