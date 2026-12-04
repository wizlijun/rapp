import Foundation
import IOKit.pwr_mgt
import RappCore

/// While a session is open, A must not idle into display sleep, the screen saver or the lock
/// screen: once locked, the login window covers the app and B's input can't reach it.
/// The machine stays awake for the whole session. On the screen the display assertion stops
/// display sleep, and declaring user activity every 30 s resets the idle timer that starts the
/// screen saver (and with it the lock). In the background neither is held: power management is
/// the whole Mac's, and whoever is on the screen must still idle into the lock (multi-account
/// phase 2). The screen is looked at every 5 s.
enum PowerHold {
    static func stayAwake(reason text: String = "rapp: a remote session is open",
                          log: @escaping (String) -> Void) -> StayAwake {
        let reason = text as CFString
        let queue = DispatchQueue(label: "rapp.power")
        var timer: DispatchSourceTimer?
        var display: IOPMAssertionID = 0
        var activity: IOPMAssertionID = 0
        var lastActivity: TimeInterval?
        /// On `queue`: the display hold and the activity follow the screen.
        func follow() {
            let want = awakeParts(onConsole: Console.here())
            if want.display, display == 0 {
                var id: IOPMAssertionID = 0
                if IOPMAssertionCreateWithName(kIOPMAssertionTypePreventUserIdleDisplaySleep as CFString,
                                               IOPMAssertionLevel(kIOPMAssertionLevelOn), reason, &id) == kIOReturnSuccess {
                    display = id
                }
            } else if !want.display, display != 0 {
                IOPMAssertionRelease(display)
                display = 0
            }
            let now = ProcessInfo.processInfo.systemUptime
            if want.userActivity {
                if lastActivity.map({ now - $0 >= 30 }) ?? true {
                    _ = IOPMAssertionDeclareUserActivity(reason, kIOPMUserActiveLocal, &activity)
                    lastActivity = now
                }
            } else {
                if activity != 0 { IOPMAssertionRelease(activity) }
                activity = 0
                lastActivity = nil
            }
        }
        return StayAwake(hold: {
            var id: IOPMAssertionID = 0
            let result = IOPMAssertionCreateWithName(
                kIOPMAssertionTypePreventUserIdleSystemSleep as CFString,
                IOPMAssertionLevel(kIOPMAssertionLevelOn), reason, &id)
            guard result == kIOReturnSuccess else {
                log("could not keep A awake (IOKit \(result))")
                return nil
            }
            queue.sync {
                let tick = DispatchSource.makeTimerSource(queue: queue)
                tick.schedule(deadline: .now(), repeating: 5)
                tick.setEventHandler { follow() }
                tick.resume()
                timer = tick
            }
            log("keeping A awake while the session is open")
            return id
        }, release: { id in
            queue.sync {
                timer?.cancel()
                timer = nil
                if display != 0 { IOPMAssertionRelease(display) }
                if activity != 0 { IOPMAssertionRelease(activity) }
                display = 0
                activity = 0
                lastActivity = nil
            }
            IOPMAssertionRelease(id)
            log("A may idle again")
        })
    }
}
