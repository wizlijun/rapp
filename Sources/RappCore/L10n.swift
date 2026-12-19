import Foundation

/// The words RappCore and RappSession make for the person at this device (i18n spec §2.2): the app's language,
/// English being the main version and 中文 / 日本語 its translations. The macOS and iOS runners set [language] at
/// launch (the system's) and whenever the app's 设置 › 语言 changes (`rapp/language` `setLanguage`).
///
/// Until something sets it (the command-line tools, the tests) the words are Chinese, as they always were, the same
/// fallback as the Flutter side without a delegate.
///
/// Not here, on purpose (spec §1.3, §2.4, §2.5): what the remote computer makes and sends over the link (its desktop
/// and screen names, `clip` texts, paste errors it words itself; host-core makes the same ones), `rapp-host app`'s
/// answers (the command line, read by the Host), the menu names matched on the remote side (`MenuPaste`), file and
/// folder names on disk (`Documents/传输`), logs.
public enum L10n {
    public enum Language: String, CaseIterable, Sendable {
        case en, zh, ja
    }

    private final class Box: @unchecked Sendable {
        let lock = NSLock()
        var language: Language = .zh
    }

    private static let box = Box()

    /// The language words come out in.
    public static var language: Language {
        get { box.lock.lock(); defer { box.lock.unlock() }; return box.language }
        set { box.lock.lock(); box.language = newValue; box.lock.unlock() }
    }

    /// The app's rule for a system's preferred languages: the first decides; zh… is Chinese (zh-Hant too), ja…
    /// Japanese, anything else, or none, English. The same as Dart's `languageOfSystem`.
    public static func language(ofSystem preferred: [String]) -> Language {
        guard let first = preferred.first?.lowercased() else { return .en }
        if first.hasPrefix("zh") { return .zh }
        if first.hasPrefix("ja") { return .ja }
        return .en
    }

    /// A saved or sent language code ("en", "zh", "ja"); nil for anything else.
    public static func language(code: String?) -> Language? { code.flatMap(Language.init(rawValue:)) }

    /// The one of the three in [language].
    public static func pick(_ en: @autoclosure () -> String, _ zh: @autoclosure () -> String,
                            _ ja: @autoclosure () -> String) -> String {
        switch language {
        case .en: return en()
        case .zh: return zh()
        case .ja: return ja()
        }
    }
}

// MARK: - RappCore's words

extension L10n {
    // The remote computer's `pasted` errors (`pasteErrorMessage`): the codes are the remote side's, never shown.

    static var pasteTargetNotFrontmost: String {
        pick("The window on the remote computer isn't in front", "远端的目标窗口不在最前",
             "接続先の対象ウィンドウが最前面にありません")
    }

    static var pasteScreenLocked: String {
        pick("The remote computer is locked. Unlock it there first", "远端已锁屏，需要在远端解锁",
             "接続先の画面がロックされています。接続先でロックを解除してください")
    }

    static var pasteNotUploaded: String {
        pick("The remote computer hasn't received all of this yet", "A 还没收齐这一项",
             "接続先がまだこの項目を受け取りきっていません")
    }

    static var pasteNotSupported: String {
        pick("The remote computer can't paste this", "A 不支持粘贴", "接続先はこの貼り付けに対応していません")
    }

    // 远程剪贴板's rows (`historyTitle`).

    static func clipRowText(_ start: String) -> String {
        pick("Text · \(start)", "文字 · \(start)", "テキスト · \(start)")
    }

    static func clipRowImage(width: Int, height: Int, size: String) -> String {
        pick("Image \(width)×\(height) · \(size)", "图片 \(width)×\(height) · \(size)",
             "画像 \(width)×\(height) · \(size)")
    }

    static func clipRowFile(_ name: String, size: String) -> String {
        pick("File \(name) · \(size)", "文件 \(name) · \(size)", "ファイル \(name) · \(size)")
    }

    static func clipRowFiles(_ count: Int, size: String) -> String {
        pick("\(count) \(count == 1 ? "file" : "files") · \(size)", "\(count) 个文件 · \(size)",
             "ファイル \(count) 個 · \(size)")
    }

    static func clipRowData(_ uti: String, size: String) -> String {
        pick("Data \(uti) · \(size)", "数据 \(uti) · \(size)", "データ \(uti) · \(size)")
    }

    // The writing panel's blocks (`chipLabel`).

    static func chipText(_ n: Int, lines: Int) -> String {
        pick("[Pasted text #\(n) +\(lines) \(lines == 1 ? "line" : "lines")]", "[贴入文字 #\(n) +\(lines) 行]",
             "[貼り付けたテキスト #\(n) +\(lines) 行]")
    }

    static func chipImage(_ n: Int, width: Int, height: Int) -> String {
        pick("[Image #\(n) \(width)×\(height)]", "[图片 #\(n) \(width)×\(height)]", "[画像 #\(n) \(width)×\(height)]")
    }

    static func chipData(_ n: Int, uti: String, size: String) -> String {
        pick("[Data #\(n) \(uti) \(size)]", "[数据 #\(n) \(uti) \(size)]", "[データ #\(n) \(uti) \(size)]")
    }

    static func chipFile(_ name: String, size: String) -> String {
        pick("[File \(name) \(size)]", "[文件 \(name) \(size)]", "[ファイル \(name) \(size)]")
    }
}
