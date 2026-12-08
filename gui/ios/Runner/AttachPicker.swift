import AVFoundation
import ImageIO
import PhotosUI
import UIKit
import UniformTypeIdentifiers

/// Attachments for a text terminal (session-resources spec §15): photos, the camera, files and the clipboard. What they
/// give is copied to `tmp/picked/<uuid>/<name>`; Dart deletes each copy once it was added.
final class AttachPicker: NSObject {
  enum Failure: String, Error { case busy, failed, noCamera = "no_camera" }

  /// The copies, and how many more there is no copy of.
  struct Picked: Equatable {
    var paths = [String]()
    var failed = 0
    var tooBig = 0
  }

  enum One: Equatable { case file(URL), failed, tooBig }

  typealias Done = (Result<Picked, Failure>) -> Void

  /// The most one attachment may be (`maxAttach` in attach_store.dart).
  static var limit = 256 * 1024 * 1024
  private static let quality: CGFloat = 0.9
  private static let picked = FileManager.default.temporaryDirectory.appendingPathComponent("picked")
  private static let work = DispatchQueue(label: "rapp.attach", qos: .userInitiated)

  /// Called when a picker is gone with something picked, which is then copied.
  var coming: () -> Void = {}

  /// The pick under way. `working`: its picker is not up yet, or no longer.
  private var done: Done?
  private var up: UIViewController?
  private var working = false

  /// Deletes the copies that an earlier run left.
  static func sweep() {
    let before = Date()
    work.async {
      let all = try? FileManager.default.contentsOfDirectory(at: picked, includingPropertiesForKeys: [.creationDateKey])
      for dir in all ?? [] {
        guard let made = try? dir.resourceValues(forKeys: [.creationDateKey]).creationDate, made < before else { continue }
        try? FileManager.default.removeItem(at: dir)
      }
    }
  }

  // MARK: - The pickers

  /// Whether `c` is one of the pickers shown here: a hardware key pressed while it is up is its own.
  static func isPicker(_ c: UIViewController) -> Bool {
    c is PHPickerViewController || c is UIDocumentPickerViewController || c is UIImagePickerController
  }

  /// Shows the picker for `kind` (an AttachKind's name) over `top`. Cancelled: no paths. One at a time.
  func pick(_ kind: String, over top: UIViewController, done: @escaping Done) {
    if self.done != nil {
      if working || up?.presentingViewController != nil { return done(.failure(.busy)) }
      finish(.success(Picked()))  // it went without a word
    }
    self.done = done
    switch kind {
    case "photos":
      var wanted = PHPickerConfiguration()  // without a photo library: needs no permission
      wanted.filter = .any(of: [.images, .videos])
      wanted.selectionLimit = 0
      wanted.selection = .ordered
      wanted.preferredAssetRepresentationMode = .compatible
      let picker = PHPickerViewController(configuration: wanted)
      picker.delegate = self
      show(picker, over: top)
    case "files":
      let picker = UIDocumentPickerViewController(forOpeningContentTypes: [.item], asCopy: true)
      picker.allowsMultipleSelection = true
      picker.delegate = self
      show(picker, over: top)
    case "camera" where UIImagePickerController.isSourceTypeAvailable(.camera):
      // Asked first: refused, the camera's own screen is only black.
      working = true
      AVCaptureDevice.requestAccess(for: .video) { ok in
        DispatchQueue.main.async {
          self.working = false
          guard ok else { return self.finish(.failure(.noCamera)) }
          let picker = UIImagePickerController()
          picker.sourceType = .camera
          picker.delegate = self
          self.show(picker, over: top)
        }
      }
    default:
      finish(.failure(.failed))
    }
  }

  /// Never .fullScreen, nor a sheet that becomes one: see FilePreview.
  private func show(_ picker: UIViewController, over top: UIViewController) {
    if picker is UIImagePickerController {
      picker.modalPresentationStyle = .overFullScreen
    } else {
      picker.modalPresentationStyle = .pageSheet
      picker.sheetPresentationController?.prefersEdgeAttachedInCompactHeight = true
      picker.presentationController?.delegate = self
    }
    var over = top
    while let next = over.presentedViewController, !next.isBeingDismissed { over = next }
    up = picker
    over.present(picker, animated: true)
    // UIKit may first wait for another one to go; one it does not show at all must not keep the writing panel waiting.
    DispatchQueue.main.asyncAfter(deadline: .now() + 2) {
      if picker === self.up, !self.working, picker.presentingViewController == nil { self.finish(.failure(.failed)) }
    }
  }

  private func finish(_ result: Result<Picked, Failure>) {
    let done = self.done
    self.done = nil
    up = nil
    working = false
    done?(result)
  }

  /// Off the main thread: `make`, whose answer ends the pick.
  private func take(_ make: @escaping () -> [One]) {
    working = true
    coming()
    Self.work.async {
      let all = Self.sum(make())
      DispatchQueue.main.async { self.finish(.success(all)) }
    }
  }

  // MARK: - The copies

  /// Copies what `providers` have, in their order; one that fails does not keep the others. `done` comes on the main thread.
  static func load(_ providers: [NSItemProvider], done: @escaping (Picked) -> Void) {
    var got = [One](repeating: .failed, count: providers.count)  // touched on `work` only
    let group = DispatchGroup()
    for (i, provider) in providers.enumerated() {
      guard let id = representation(provider.registeredTypeIdentifiers) else { continue }
      let name = name(provider.suggestedName, UTType(id))
      group.enter()
      provider.loadFileRepresentation(forTypeIdentifier: id) { file, _ in
        // The file is there only until this returns.
        let one = file.map { copy($0, named: name) } ?? .failed
        work.async {
          got[i] = one
          group.leave()
        }
      }
    }
    group.notify(queue: work) {
      // One after the other: a photo takes much memory while it is converted.
      let all = sum(got.map(converted))
      DispatchQueue.main.async { done(all) }
    }
  }

  private static func sum(_ all: [One]) -> Picked {
    all.reduce(into: Picked()) {
      switch $1 {
      case .file(let file): $0.paths.append(file.path)
      case .failed: $0.failed += 1
      case .tooBig: $0.tooBig += 1
      }
    }
  }

  /// `file` alone in a new directory, as `name`. `move`: it is a copy already, and goes also when it is refused.
  static func copy(_ file: URL, named name: String, move: Bool = false) -> One {
    defer { if move { try? FileManager.default.removeItem(at: file) } }
    if let size = try? file.resourceValues(forKeys: [.fileSizeKey]).fileSize, size > limit { return .tooBig }
    let dir = picked.appendingPathComponent(UUID().uuidString)
    do {
      try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
      let to = dir.appendingPathComponent(name)
      try move ? FileManager.default.moveItem(at: file, to: to) : FileManager.default.copyItem(at: file, to: to)
      return .file(to)
    } catch {
      try? FileManager.default.removeItem(at: dir)
      return .failed
    }
  }

  /// `one`, as a JPEG when it is a HEIC.
  private static func converted(_ one: One) -> One {
    guard case .file(let file) = one, let source = CGImageSourceCreateWithURL(file as CFURL, nil),
      let type = CGImageSourceGetType(source), let type = UTType(type as String), isHEIC(type)
    else { return one }
    if let made = autoreleasepool(invoking: { jpeg(from: file) }) { return .file(made) }
    try? FileManager.default.removeItem(at: file.deletingLastPathComponent())
    return .failed
  }

  // MARK: - Types and names

  private static func isHEIC(_ type: UTType) -> Bool { type.conforms(to: .heic) || type.conforms(to: .heif) }

  /// Which of the types `ids` that an item offers is copied: a file's own; else an image, better not a HEIC; else a video
  /// (a Live Photo has both); else any data.
  static func representation(_ ids: [String]) -> String? {
    func first(_ fits: (UTType) -> Bool) -> String? {
      ids.first { $0 != UTType.fileURL.identifier && UTType($0).map(fits) == true }
    }
    if ids.contains(UTType.fileURL.identifier) { return first { $0.conforms(to: .data) && !$0.conforms(to: .url) } }
    return first { $0.conforms(to: .image) && !isHEIC($0) } ?? first { $0.conforms(to: .image) }
      ?? first { $0.conforms(to: .movie) } ?? first { $0.conforms(to: .data) && !$0.conforms(to: .url) }
  }

  private static func imageType(_ ids: [String]) -> String? {
    ids.contains(UTType.png.identifier)
      ? UTType.png.identifier : representation(ids).flatMap { UTType($0)?.conforms(to: .image) == true ? $0 : nil }
  }

  /// The `suggested` name with the extension of `type`; without one, the time.
  static func name(_ suggested: String?, _ type: UTType?) -> String {
    let base = (suggested ?? "").replacingOccurrences(of: "/", with: "_").trimmingCharacters(in: .whitespacesAndNewlines)
    let name = base.isEmpty || base.hasPrefix(".") ? "photo-" + stamp() : base
    guard let type, let ext = type == .jpeg ? "jpg" : type.preferredFilenameExtension else { return name }
    let had = UTType(filenameExtension: (name as NSString).pathExtension)
    if had == type { return name }
    let image = had?.conforms(to: .image) == true && type.conforms(to: .image)
    return (image ? (name as NSString).deletingPathExtension : name) + "." + ext
  }

  private static func stamp() -> String {
    let format = DateFormatter()
    format.locale = Locale(identifier: "en_US_POSIX")
    format.dateFormat = "yyyyMMdd-HHmmss"
    return format.string(from: Date())
  }

  // MARK: - Images

  /// The image `file` as an upright JPEG beside it, named .jpg; `file` goes. Nil when it cannot be read.
  static func jpeg(from file: URL) -> URL? {
    guard let source = CGImageSourceCreateWithURL(file as CFURL, nil), let data = encoded(source, as: .jpeg) else { return nil }
    let to = file.deletingPathExtension().appendingPathExtension("jpg")
    do {
      try data.write(to: to)
      if to != file { try FileManager.default.removeItem(at: file) }
      return to
    } catch {
      return nil
    }
  }

  /// A photo just taken, upright: not every program reads the orientation.
  static func jpeg(from image: UIImage) -> Data {
    let format = UIGraphicsImageRendererFormat()
    format.scale = image.scale
    format.opaque = true
    format.preferredRange = .standard
    return UIGraphicsImageRenderer(size: image.size, format: format).jpegData(withCompressionQuality: quality) { _ in
      image.draw(at: .zero)
    }
  }

  /// `image` from the clipboard, upright: a JPEG or a HEIC as a JPEG, any other as a PNG.
  static func pasted(_ image: Data) -> (Data, UTType)? {
    guard let source = CGImageSourceCreateWithData(image as CFData, nil) else { return nil }
    let type = CGImageSourceGetType(source).flatMap { UTType($0 as String) }
    if type == .png { return (image, .png) }
    guard let type, type == .jpeg || isHEIC(type) else { return encoded(source, as: .png).map { ($0, .png) } }
    let of = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any]
    if type == .jpeg, of?[kCGImagePropertyOrientation] as? Int ?? 1 == 1 { return (image, .jpeg) }
    return encoded(source, as: .jpeg).map { ($0, .jpeg) }
  }

  private static func encoded(_ source: CGImageSource, as type: UTType) -> Data? {
    let i = CGImageSourceGetPrimaryImageIndex(source), out = NSMutableData()
    guard let of = CGImageSourceCopyPropertiesAtIndex(source, i, nil) as? [CFString: Any],
      let w = of[kCGImagePropertyPixelWidth] as? Int, let h = of[kCGImagePropertyPixelHeight] as? Int,
      // A "thumbnail" of the full size: what ImageIO turns upright.
      let image = CGImageSourceCreateThumbnailAtIndex(source, i, [
        kCGImageSourceCreateThumbnailFromImageAlways: true,
        kCGImageSourceCreateThumbnailWithTransform: true,
        kCGImageSourceThumbnailMaxPixelSize: max(w, h),
      ] as CFDictionary),
      let to = CGImageDestinationCreateWithData(out, type.identifier as CFString, 1, nil)
    else { return nil }
    CGImageDestinationAddImage(to, image, [kCGImageDestinationLossyCompressionQuality: quality] as CFDictionary)
    return CGImageDestinationFinalize(to) ? out as Data : nil
  }

  // MARK: - The clipboard

  enum Held { case files, image, text, nothing }

  enum Clip { case files(Picked), image((Data, UTType)?, text: String?), text(String), nothing }

  /// What is taken of a clipboard whose items offer the types `items`, and `text` or not: files, one image (Dart decides
  /// between it and the text beside it), text, then any other data as files.
  static func held(_ items: [[String]], text: Bool) -> Held {
    let files = items.filter { representation($0) != nil }
    if files.contains(where: { $0.contains(UTType.fileURL.identifier) }) { return .files }
    switch files.filter({ imageType($0) != nil }).count {
    case 0: return text ? .text : files.isEmpty ? .nothing : .files
    case 1: return .image
    default: return .files
    }
  }

  /// Reads `board`; the system may ask the user first. `coming`: it holds files, which are being copied. `done` comes on the
  /// main thread.
  static func clipboard(_ board: UIPasteboard, coming: () -> Void, done: @escaping (Clip) -> Void) {
    clip(
      board.itemProviders, hasText: board.hasStrings || board.hasURLs,
      text: { board.hasStrings ? board.string : board.url?.absoluteString }, coming: coming, done: done)
  }

  /// `clipboard` of one with these items; `text` is read only when it is needed.
  static func clip(
    _ providers: [NSItemProvider], hasText: Bool, text: () -> String?, coming: () -> Void, done: @escaping (Clip) -> Void
  ) {
    switch held(providers.map(\.registeredTypeIdentifiers), text: hasText) {
    case .files:
      coming()
      load(providers.filter { representation($0.registeredTypeIdentifiers) != nil }) { done(.files($0)) }
    case .image:
      let beside = hasText ? text() : nil
      for provider in providers {
        guard let id = imageType(provider.registeredTypeIdentifiers) else { continue }
        provider.loadDataRepresentation(forTypeIdentifier: id) { data, _ in
          let image = data.flatMap(pasted)
          DispatchQueue.main.async { done(.image(image, text: beside)) }
        }
        return
      }
      done(.nothing)
    case .text:
      done(text().map(Clip.text) ?? .nothing)
    case .nothing:
      done(.nothing)
    }
  }
}

extension AttachPicker: PHPickerViewControllerDelegate, UIDocumentPickerDelegate, UIImagePickerControllerDelegate,
  UINavigationControllerDelegate, UIAdaptivePresentationControllerDelegate
{
  func picker(_ picker: PHPickerViewController, didFinishPicking results: [PHPickerResult]) {
    picker.dismiss(animated: true)
    guard picker === up, !working else { return }
    working = true
    if !results.isEmpty { coming() }
    Self.load(results.map(\.itemProvider)) { self.finish(.success($0)) }
  }

  func documentPicker(_ picker: UIDocumentPickerViewController, didPickDocumentsAt files: [URL]) {
    // They are copies already (asCopy).
    guard picker === up, !working else { return files.forEach { try? FileManager.default.removeItem(at: $0) } }
    take { files.map { Self.copy($0, named: $0.lastPathComponent, move: true) } }
  }

  func documentPickerWasCancelled(_ picker: UIDocumentPickerViewController) { closed(picker) }

  func imagePickerController(
    _ picker: UIImagePickerController, didFinishPickingMediaWithInfo info: [UIImagePickerController.InfoKey: Any]
  ) {
    picker.dismiss(animated: true)
    guard picker === up, !working else { return }
    let image = info[.originalImage] as? UIImage
    take { [image.map(Self.photo) ?? .failed] }
  }

  func imagePickerControllerDidCancel(_ picker: UIImagePickerController) {
    picker.dismiss(animated: true)
    closed(picker)
  }

  /// A sheet pulled down.
  func presentationControllerDidDismiss(_ presentation: UIPresentationController) {
    closed(presentation.presentedViewController)
  }

  /// `picker` went with nothing picked.
  private func closed(_ picker: UIViewController) {
    if picker === up, !working { finish(.success(Picked())) }
  }

  private static func photo(_ image: UIImage) -> One {
    let made = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    defer { try? FileManager.default.removeItem(at: made) }
    guard (try? jpeg(from: image).write(to: made)) != nil else { return .failed }
    return copy(made, named: "photo-\(stamp()).jpg", move: true)
  }
}
