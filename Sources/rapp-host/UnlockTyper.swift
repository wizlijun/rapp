import CoreGraphics
import Foundation
import RappCore

/// Types a password into macOS's lock screen, as RustDesk does: a click on the display's
/// centre wakes the password field, then the text goes as unicode key events and Return.
/// The password is never logged or kept.
enum UnlockTyper {
    /// Blocking (about 1.2 s): call it off the session queue.
    ///
    /// Types nothing while another account has the screen (multi-account §5): the lock screen there is not
    /// this session's, and the keys would land with whoever is on it. Still the HID tap: the lock screen is
    /// known to take keys from it.
    static func type(_ password: String, display: CGRect) {
        guard Console.here() else { return }
        func post(_ event: CGEvent) {
            guard Console.here() else { return }
            event.post(tap: .cghidEventTap)
        }
        let source = CGEventSource(stateID: .combinedSessionState)
        let centre = CGPoint(x: display.midX, y: display.midY)
        func mouse(_ type: CGEventType) {
            guard let event = CGEvent(mouseEventSource: source, mouseType: type, mouseCursorPosition: centre,
                                      mouseButton: .left) else { return }
            event.flags = []
            post(event)
        }
        typeUnlockPassword(password,
            isLocked: { screenLocked(CGSessionCopyCurrentDictionary() as? [String: Any]) },
            wake: {
                mouse(.mouseMoved)
                mouse(.leftMouseDown)
                mouse(.leftMouseUp)
            },
            wait: { usleep($0) },
            typeChunk: { chunk in
                for down in [true, false] {
                    guard let event = CGEvent(keyboardEventSource: source, virtualKey: 0, keyDown: down) else { continue }
                    event.flags = []
                    chunk.withUnsafeBufferPointer {
                        event.keyboardSetUnicodeString(stringLength: $0.count, unicodeString: $0.baseAddress)
                    }
                    post(event)
                }
            },
            pressReturn: {
                for down in [true, false] {
                    guard let event = CGEvent(keyboardEventSource: source, virtualKey: 36, keyDown: down) else { continue }
                    event.flags = []
                    post(event)
                }
            })
    }
}
