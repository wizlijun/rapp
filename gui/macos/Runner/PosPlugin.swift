#if os(macOS)
import AppKit
import FlutterMacOS
#else
import Flutter
import UIKit
#endif
import CoreLocation

/// The `rapp/pos` channel (gui/lib/pos/pos_channel.dart; pos report spec §7.2): `fetch` takes one fix, while the app is
/// in use, and looks up its place name; `openSettings` opens where the person gives rApp the location. One file for the
/// iOS and macOS runners, as UnlockPlugin.
///
/// `fetch` answers `{ok: true, lat, lon, acc, place?: {country, province, city, poi}}` or
/// `{ok: false, code: denied|off|timeout|error, detail?}`. Neither the place nor the coordinates are ever logged.
final class PosPlugin: NSObject, FlutterPlugin, CLLocationManagerDelegate {
  /// A fix not had in this long is a timeout; the place name, not had in its own time, is left out.
  static let fixSeconds: TimeInterval = 15
  static let placeSeconds: TimeInterval = 10
  /// How long the system's permission prompt may stand unanswered before this fetch gives up (Dart gave up already).
  static let askSeconds: TimeInterval = 60

  /// The fetch on its way, answered once. A second one meanwhile is turned down (`busy`).
  var pending: FlutterResult?
  private var manager: CLLocationManager?
  private let geocoder = CLGeocoder()
  /// Whether this fetch waits for the person to answer the permission prompt.
  private var asking = false
  /// Bumped per fetch and per step, so a late timer or callback of an earlier one does nothing.
  private var turn = 0

  static func register(with registrar: FlutterPluginRegistrar) {
    #if os(macOS)
    let messenger = registrar.messenger
    #else
    let messenger = registrar.messenger()
    #endif
    let channel = FlutterMethodChannel(name: "rapp/pos", binaryMessenger: messenger)
    registrar.addMethodCallDelegate(PosPlugin(), channel: channel)
  }

  func handle(_ call: FlutterMethodCall, result: @escaping FlutterResult) {
    switch call.method {
    case "fetch":
      guard pending == nil else {
        result(Self.fail("busy"))
        return
      }
      pending = result
      start()
    case "openSettings":
      openSettings()
      result(nil)
    default:
      result(FlutterMethodNotImplemented)
    }
  }

  // MARK: - What Dart is answered (pure, tested in RunnerTests)

  enum Gate: Equatable { case off, denied, ask, fix }

  /// What to do with location services on or off and rApp's permission as it stands.
  static func gate(services: Bool, status: CLAuthorizationStatus) -> Gate {
    guard services else { return .off }
    switch status {
    case .notDetermined: return .ask
    case .denied, .restricted: return .denied
    default: return .fix
    }
  }

  /// The fixed code for what CoreLocation failed with: refused, or no fix to be had (a timeout to the person), or else.
  static func code(for error: Error) -> String {
    let e = error as NSError
    guard e.domain == kCLErrorDomain else { return "error" }
    switch e.code {
    case CLError.Code.denied.rawValue: return "denied"
    case CLError.Code.locationUnknown.rawValue: return "timeout"
    default: return "error"
    }
  }

  /// A placemark's four parts as pos-log takes them (POI: the area of interest, else the name); nil when all are empty.
  static func place(country: String?, province: String?, city: String?, areas: [String]?, name: String?) -> [String: String]? {
    let poi = areas?.first(where: { !$0.isEmpty }) ?? name ?? ""
    let parts = ["country": country ?? "", "province": province ?? "", "city": city ?? "", "poi": poi]
    return parts.values.allSatisfy(\.isEmpty) ? nil : parts
  }

  static func fix(lat: Double, lon: Double, acc: Double, place: [String: String]?) -> [String: Any] {
    var out: [String: Any] = ["ok": true, "lat": lat, "lon": lon, "acc": acc > 0 ? Int(acc.rounded()) : 0]
    if let place { out["place"] = place }
    return out
  }

  static func fail(code: String, detail: String? = nil) -> [String: Any] {
    var out: [String: Any] = ["ok": false, "code": code]
    if let detail { out["detail"] = detail }
    return out
  }

  /// Any other failure: `error`, with a word on it for the app's log.
  static func fail(_ detail: String) -> [String: Any] { fail(code: "error", detail: detail) }

  // MARK: - One fetch

  private func answer(_ value: [String: Any]) {
    turn += 1
    asking = false
    manager?.stopUpdatingLocation()
    let result = pending
    pending = nil
    result?(value)
  }

  /// After [seconds], unless the fetch has moved on: [then].
  private func after(_ seconds: TimeInterval, _ then: @escaping () -> Void) {
    let at = turn
    DispatchQueue.main.asyncAfter(deadline: .now() + seconds) { [weak self] in
      guard let self, self.pending != nil, self.turn == at else { return }
      then()
    }
  }

  private func start() {
    turn += 1
    let at = turn
    // The system's switch is asked off the main thread: asked there, it can hold up the app.
    DispatchQueue.global(qos: .userInitiated).async {
      let on = CLLocationManager.locationServicesEnabled()
      DispatchQueue.main.async { [weak self] in
        guard let self, self.pending != nil, self.turn == at else { return }
        self.decide(services: on)
      }
    }
  }

  private func decide(services: Bool) {
    let m = manager ?? {
      let m = CLLocationManager()
      m.delegate = self
      m.desiredAccuracy = kCLLocationAccuracyHundredMeters
      manager = m
      return m
    }()
    switch Self.gate(services: services, status: m.authorizationStatus) {
    case .off: answer(Self.fail(code: "off"))
    case .denied: answer(Self.fail(code: "denied"))
    case .ask:
      asking = true
      turn += 1
      after(Self.askSeconds) { [weak self] in self?.answer(Self.fail(code: "timeout", detail: "no answer to the prompt")) }
      m.requestWhenInUseAuthorization()
    case .fix: locate(m)
    }
  }

  private func locate(_ m: CLLocationManager) {
    asking = false
    turn += 1
    after(Self.fixSeconds) { [weak self] in self?.answer(Self.fail(code: "timeout")) }
    m.requestLocation()
  }

  func locationManagerDidChangeAuthorization(_ m: CLLocationManager) {
    // Also called when the manager is made: only an answer to this fetch's prompt counts.
    guard pending != nil, asking, m.authorizationStatus != .notDetermined else { return }
    switch Self.gate(services: true, status: m.authorizationStatus) {
    case .fix: locate(m)
    default: answer(Self.fail(code: "denied"))
    }
  }

  func locationManager(_ m: CLLocationManager, didUpdateLocations locations: [CLLocation]) {
    guard pending != nil, !asking, let at = locations.last else { return }
    m.stopUpdatingLocation()
    turn += 1
    name(at)
  }

  func locationManager(_ m: CLLocationManager, didFailWithError error: Error) {
    guard pending != nil, !asking else { return }
    let e = error as NSError
    answer(Self.fail(code: Self.code(for: error), detail: "\(e.domain) \(e.code)"))
  }

  /// The place name of [location]: without it, after its time or on any failure, the fix goes alone.
  private func name(_ location: CLLocation) {
    let at = turn
    let plain = Self.fix(
      lat: location.coordinate.latitude, lon: location.coordinate.longitude, acc: location.horizontalAccuracy, place: nil)
    after(Self.placeSeconds) { [weak self] in
      self?.geocoder.cancelGeocode()
      self?.answer(plain)
    }
    geocoder.reverseGeocodeLocation(location) { [weak self] marks, _ in
      DispatchQueue.main.async {
        guard let self, self.pending != nil, self.turn == at else { return }
        guard let p = marks?.first else { return self.answer(plain) }
        let place = Self.place(
          country: p.country, province: p.administrativeArea, city: p.locality, areas: p.areasOfInterest, name: p.name)
        var out = plain
        if let place { out["place"] = place }
        self.answer(out)
      }
    }
  }

  // MARK: - Settings

  private func openSettings() {
    #if os(macOS)
    if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_LocationServices") {
      NSWorkspace.shared.open(url)
    }
    #else
    if let url = URL(string: UIApplication.openSettingsURLString) {
      UIApplication.shared.open(url)
    }
    #endif
  }
}
