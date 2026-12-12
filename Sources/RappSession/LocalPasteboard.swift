import RappCore

/// This device's clipboard as a paste in a remote window sees it: `text` (nil without plain text), `other` (an
/// image, files or other content that is not text) and `concealed` (a password manager's copy).
public struct LocalClip: Equatable {
    public var text: String?
    public var other: Bool
    public var concealed: Bool
    public init(text: String?, other: Bool, concealed: Bool) {
        self.text = text
        self.other = other
        self.concealed = concealed
    }
}

private let imageTypes: Set<String> = [typePNG, typeTIFF, "public.jpeg", "public.heic", "public.gif", "public.image"]

/// Sorts a board by its types; `text` is read only when it counts. A password is never read. Files and images win
/// over the text that comes with them (a copied file's name, an image's address): that text is not what was copied.
/// Rich text has its plain text, which goes.
func localClip(types: [String], text: () -> String?) -> LocalClip {
    if isPasswordClip(types: types) { return LocalClip(text: nil, other: false, concealed: true) }
    if types.contains(typeFileURL) || types.contains(where: imageTypes.contains) {
        return LocalClip(text: nil, other: true, concealed: false)
    }
    let t = text()
    let hasText = t.map { !$0.isEmpty } ?? false
    return LocalClip(text: hasText ? t : nil, other: !hasText && !types.isEmpty, concealed: false)
}

#if canImport(AppKit)
import AppKit

/// B's own clipboard. NSPasteboard is not thread-safe, and every session runs on its own queue:
/// two sessions taking a clip at once crashed inside AppKit (2026-11-18). So every touch of the
/// board runs on the main thread. Nothing on main ever waits for a session queue, so `sync` is safe.
public final class LocalPasteboard {
    private let board: NSPasteboard

    /// The general board's change count after rapp's last write to it (main thread): a copy that came from A, or a
    /// history pick, is not what a dictation left there (DictationClip).
    public private(set) static var lastOwnChange = -1

    public init(board: NSPasteboard = .general) { self.board = board }

    private func wrote() {
        if board.name == .general { Self.lastOwnChange = board.changeCount }
    }

    private func onMain<T>(_ body: () -> T) -> T {
        Thread.isMainThread ? body() : DispatchQueue.main.sync(execute: body)
    }

    /// Returns the board's stamp right after the write, taken in the same step on main.
    @discardableResult
    public func write(text: String) -> Int {
        onMain {
            board.clearContents()
            board.setString(text, forType: .string)
            wrote()
            return board.changeCount
        }
    }

    /// The board's change count: it moves whenever anyone writes the board (`ClipSync`'s stamp). Reads no content.
    public var stamp: Int { onMain { board.changeCount } }

    /// How many times `pasteContent` read the board (tests: nothing reads it but a paste that needs it).
    public private(set) var contentReads = 0

    /// What a paste in a remote window can take from this board, read in one step on main (`ClipSync.withLocal`).
    public func pasteContent() -> LocalClip {
        onMain {
            contentReads += 1
            let types = board.types?.map(\.rawValue) ?? []
            return localClip(types: types) { board.string(forType: .string) }
        }
    }

    public func write(png: [UInt8]) { write(uti: typePNG, data: png) }

    public func write(uti: String, data: [UInt8]) {
        onMain {
            board.clearContents()
            board.setData(Data(data), forType: NSPasteboard.PasteboardType(uti))
            wrote()
        }
    }

    public func write(files: [URL]) {
        onMain {
            board.clearContents()
            board.writeObjects(files as [NSURL])
            wrote()
        }
    }

    public var types: [String] { onMain { board.types?.map(\.rawValue) ?? [] } }

    public var string: String? { onMain { board.string(forType: .string) } }

    public func fileURLs() -> [URL] {
        onMain { board.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL] ?? [] }
    }

    /// The image as PNG with its pixel size, from PNG data or by converting TIFF.
    public func imagePNG() -> (png: [UInt8], width: Int, height: Int)? {
        let (png0, tiff) = onMain { () -> (Data?, Data?) in
            let png = board.data(forType: NSPasteboard.PasteboardType(typePNG))
            return (png, png == nil ? board.data(forType: NSPasteboard.PasteboardType(typeTIFF)) : nil)
        }
        var png = png0
        if png == nil, let tiff {
            png = NSBitmapImageRep(data: tiff)?.representation(using: .png, properties: [:])
        }
        guard let png, let rep = NSBitmapImageRep(data: png) else { return nil }
        return ([UInt8](png), rep.pixelsWide, rep.pixelsHigh)
    }

    public func data(uti: String) -> [UInt8]? {
        onMain { board.data(forType: NSPasteboard.PasteboardType(uti)).map { [UInt8]($0) } }
    }
}
#else
import UIKit

/// B's own clipboard (iOS). Reading it from code shows the system's paste prompt (spec 2026-11-17 §8.6).
public final class LocalPasteboard {
    private let board: UIPasteboard

    public init(board: UIPasteboard = .general) { self.board = board }

    /// Returns the board's stamp right after the write.
    @discardableResult
    public func write(text: String) -> Int {
        board.string = text
        return board.changeCount
    }

    /// The board's change count (`ClipSync`'s stamp). Reading it shows no paste prompt; reading content does.
    public var stamp: Int { board.changeCount }

    /// How many times `pasteContent` read the board (tests: nothing reads it but a paste that needs it).
    public private(set) var contentReads = 0

    /// What a paste in a remote window can take from this board (`ClipSync.withLocal`). Reads content, so iOS may
    /// show its paste prompt: called only when a paste needs it (`PastePlan.read`).
    public func pasteContent() -> LocalClip {
        contentReads += 1
        var types = board.types
        if board.hasImages && !types.contains(typePNG) { types.append(typePNG) }
        return localClip(types: types) { board.string }
    }

    public func write(png: [UInt8]) { write(uti: typePNG, data: png) }

    public func write(uti: String, data: [UInt8]) { board.setData(Data(data), forPasteboardType: uti) }

    public func write(files: [URL]) { board.urls = files }

    public var types: [String] { board.types }

    public var string: String? { board.string }

    public func fileURLs() -> [URL] { (board.urls ?? []).filter(\.isFileURL) }

    /// The image as PNG with its pixel size.
    public func imagePNG() -> (png: [UInt8], width: Int, height: Int)? {
        guard let image = board.image, let png = image.pngData(), let cg = image.cgImage else { return nil }
        return ([UInt8](png), cg.width, cg.height)
    }

    public func data(uti: String) -> [UInt8]? { board.data(forPasteboardType: uti).map { [UInt8]($0) } }
}
#endif
