import Foundation
import RappCore

/// What taking a history entry "into the composer" hands over once its content is on B.
public enum InsertPayload { case text(String), bytes([UInt8]), files([URL]) }

/// A copy of a clip, held on B.
public enum ClipCopy {
    case text(String), image([UInt8]), data(uti: String, [UInt8]), files([URL])
}

/// A's clipboard history (spec §4.4, §4.5): the last `limit` clips, newest first.
/// One per session. The menu that shows it lives in the client.
public final class ClipHistory {
    public let limit: Int

    /// A clip arrived (the 复制 button waits for it).
    public var onClip: (() -> Void)?

    private let pasteboard: LocalPasteboard
    private let log: (String) -> Void
    /// Newest first.
    public private(set) var entries: [(id: UInt32, info: ClipInfo)] = []

    public init(pasteboard: LocalPasteboard, limit: Int = 20, log: @escaping (String) -> Void) {
        self.pasteboard = pasteboard
        self.limit = limit
        self.log = log
    }

    /// Never writes B's clipboard: what a copy on A does here is `ClipSync`'s business (SF-261212-04).
    public func add(id: UInt32, _ info: ClipInfo) {
        // 0: something was copied on A whose content is not sent (a password, an image too big): nothing to keep,
        // but it was a copy, so the 复制 feedback still follows.
        // The host re-sends its newest clip when the same text is copied again: no new entry either.
        if id != 0, entries.first?.id != id {
            entries.insert((id, info), at: 0)
            if entries.count > limit { entries.removeLast(entries.count - limit) }
        }
        onClip?()
    }

    public func info(_ id: UInt32) -> ClipInfo? {
        entries.first { $0.id == id }?.info
    }

    /// Insert false: the entry's content goes onto B's clipboard. Insert true: it is handed to `onInsert`
    /// instead, once it is on B.
    public func pick(_ id: UInt32, insert: Bool, transfers: TransferQueue, pasteboard: LocalPasteboard,
                     onInsert: @escaping (ClipInfo, InsertPayload) -> Void) {
        guard let info = info(id) else { return }
        pick(id, info: info, insert: insert, transfers: transfers, pasteboard: pasteboard, onInsert: onInsert)
    }

    /// Same, for an `info` the caller already read: never touches `entries`, so it may run on another queue.
    public func pick(_ id: UInt32, info: ClipInfo, insert: Bool, transfers: TransferQueue, pasteboard: LocalPasteboard,
                     onInsert: @escaping (ClipInfo, InsertPayload) -> Void) {
        switch info {
        case let .text(text, _):
            if insert { onInsert(info, .text(text)) } else { pasteboard.write(text: text) }
        case let .image(_, _, bytes):
            fetchBytes(id, name: Self.transferName(info), total: bytes, transfers: transfers) { result in
                guard case let .success(data) = result else { return }
                if insert { onInsert(info, .bytes(data)) } else { pasteboard.write(png: data) }
            }
        case let .data(uti, bytes):
            fetchBytes(id, name: Self.transferName(info), total: bytes, transfers: transfers) { result in
                guard case let .success(data) = result else { return }
                if insert { onInsert(info, .bytes(data)) } else { pasteboard.write(uti: uti, data: data) }
            }
        case let .files(files):
            fetchFiles(id, files, transfers: transfers) { result in
                guard case let .success(urls) = result else { return }
                if insert { onInsert(info, .files(urls)) } else { pasteboard.write(files: urls) }
            }
        case .unsupported:
            break
        }
    }

    /// Takes a copy of the clip onto B (memory, or disk for files) without touching the clipboard.
    /// Text is immediate; `done` runs on the main queue for fetched content.
    public func fetch(_ id: UInt32, info: ClipInfo, transfers: TransferQueue,
                      done: @escaping (Result<ClipCopy, TransferFailure>) -> Void) {
        switch info {
        case let .text(text, _):
            done(.success(.text(text)))
        case let .image(_, _, bytes):
            fetchBytes(id, name: Self.transferName(info), total: bytes, transfers: transfers) { done($0.map { .image($0) }) }
        case let .data(uti, bytes):
            fetchBytes(id, name: Self.transferName(info), total: bytes, transfers: transfers) { done($0.map { .data(uti: uti, $0) }) }
        case let .files(files):
            fetchFiles(id, files, transfers: transfers) { done($0.map { .files($0) }) }
        case .unsupported:
            done(.failure(TransferFailure(reason: L10n.clipUnsupported)))
        }
    }

    /// The name a clip download shows in the strip and the 进行中 list: never a UTI or an English word.
    static func transferName(_ info: ClipInfo) -> String {
        switch info {
        case .image: return L10n.transferImage
        case let .files(files): return files.first.map { $0.name.isEmpty ? L10n.transferFile : $0.name } ?? L10n.transferFile
        default: return L10n.transferData
        }
    }

    private func fetchBytes(_ id: UInt32, name: String, total: UInt64, transfers: TransferQueue,
                            then use: @escaping (Result<[UInt8], TransferFailure>) -> Void) {
        transfers.download(clip: id, file: 0, name: name, total: total, toDisk: false) { [log] result in
            switch result {
            case let .success(.bytes(data)): use(.success(data))
            case .success: use(.failure(TransferFailure(reason: "unexpected result")))
            case let .failure(failure):
                log("clip \(id) download failed: \(failure.reason)")
                use(.failure(failure))
            }
        }
    }

    /// Downloads the files to disk one after another, then calls `use` with the URLs in the clip's order.
    /// A failure ends the chain: the remaining files are not fetched.
    private func fetchFiles(_ id: UInt32, _ files: [ClipFile], transfers: TransferQueue,
                            then use: @escaping (Result<[URL], TransferFailure>) -> Void) {
        var urls: [URL] = []
        func next() {
            guard urls.count < files.count else { return use(.success(urls)) }
            let index = urls.count
            transfers.download(clip: id, file: UInt16(index), name: files[index].name, total: files[index].bytes,
                               toDisk: true) { [log] result in
                switch result {
                case let .success(.file(url)):
                    urls.append(url)
                    next()
                case .success:
                    use(.failure(TransferFailure(reason: "unexpected result")))
                case let .failure(failure):
                    log("clip \(id) download failed: \(failure.reason)")
                    use(.failure(failure))
                }
            }
        }
        next()
    }
}
