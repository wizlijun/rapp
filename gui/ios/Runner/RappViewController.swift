import Flutter
import UIKit
import rapp_rime

/// The root view controller (the storyboard's initial one). While a session window is on screen it takes the
/// screen-edge gestures and the home indicator away from the system, and it is where hardware-keyboard presses arrive.
/// In rapp's fullscreen it hides the status bar and lets the home indicator fade (iOS never removes it for good).
final class RappViewController: FlutterViewController {
  /// The wanted state lives in statics so a call that arrives before any controller is reachable (no key window yet,
  /// boot time) still takes effect as soon as one exists.
  static var wantsSessionActive = false {
    didSet { if wantsSessionActive != oldValue { current?.refreshSessionState() } }
  }

  static var wantsFullscreen = false {
    didSet { if wantsFullscreen != oldValue { current?.refreshFullscreenState() } }
  }

  private(set) static weak var current: RappViewController?

  var sessionActive: Bool {
    get { Self.wantsSessionActive }
    set { Self.wantsSessionActive = newValue }
  }

  var fullscreen: Bool {
    get { Self.wantsFullscreen }
    set { Self.wantsFullscreen = newValue }
  }

  override func viewDidLoad() {
    super.viewDidLoad()
    Self.current = self
    refreshSessionState()
    refreshFullscreenState()
  }

  override func viewWillAppear(_ animated: Bool) {
    super.viewWillAppear(animated)
    Self.current = self
    refreshSessionState()
    refreshFullscreenState()
  }

  private func refreshSessionState() {
    setNeedsUpdateOfScreenEdgesDeferringSystemGestures()
    setNeedsUpdateOfHomeIndicatorAutoHidden()
  }

  private func refreshFullscreenState() {
    setNeedsStatusBarAppearanceUpdate()
    setNeedsUpdateOfHomeIndicatorAutoHidden()
  }

  /// Where hardware-keyboard presses go first (`SessionPlugin.handlePresses`, then the built-in Rime input method
  /// for what stays local): true when the press was taken, false or nil to let Flutter have it. Called one press
  /// at a time, so a set is never half taken.
  var pressHandler: ((Set<UIPress>, Bool) -> Bool)? = { presses, began in
    if SessionPlugin.shared?.handlePresses(presses, began: began) == true { return true }
    guard let press = presses.first else { return false }
    return RappRimePlugin.shared?.handlePress(press, began: began) ?? false
  }

  override var preferredScreenEdgesDeferringSystemGestures: UIRectEdge {
    sessionActive ? .all : []
  }

  override var prefersHomeIndicatorAutoHidden: Bool { sessionActive || fullscreen }

  override var prefersStatusBarHidden: Bool { fullscreen }

  /// A file preview or a picker of attachments is over this view, or over a sheet that is. (The pages of the built-in browser
  /// are Flutter's, which keeps their keys: `KeepKeys`.)
  private var keysCovered: Bool {
    var over = presentedViewController
    while let c = over {
      if c is FilePreview || AttachPicker.isPicker(c) { return true }
      over = c.presentedViewController
    }
    return false
  }

  /// The presses that began under one of those: they are its own, and nobody here hears of their end either. One that
  /// began before it still ends here, or the key would stay down on the remote side.
  private var coveredPresses = Set<UIPress>()

  override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
    if keysCovered { return coveredPresses.formUnion(presses) }
    for press in presses where pressHandler?([press], true) != true { super.pressesBegan([press], with: event) }
  }

  override func pressesEnded(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
    for press in presses where coveredPresses.remove(press) == nil && pressHandler?([press], false) != true {
      super.pressesEnded([press], with: event)
    }
  }

  override func pressesCancelled(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
    for press in presses where coveredPresses.remove(press) == nil && pressHandler?([press], false) != true {
      super.pressesCancelled([press], with: event)
    }
  }
}
