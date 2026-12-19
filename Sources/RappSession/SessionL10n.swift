import Foundation
import RappCore

// RappSession's words for the person at this device, in the app's language (`L10n.language`, set by the runner).
// The texts the remote computer sends (paste errors it words itself, `clip` texts) come through as they are.

extension L10n {
    // 远程剪贴板 (`ClipSync`): why a copy did not go across.

    static var pasteSecret: String {
        pick("You copied a password here, so it wasn't pasted on the remote computer", "本机复制的是密码，没有粘到远程",
             "このデバイスでコピーしたのはパスワードなので、接続先には貼り付けていません")
    }

    static var pasteTooLong: String {
        pick("The text you copied here is over 1 MB, so it wasn't pasted on the remote computer",
             "本机复制的文字超过 1 MB，没有粘到远程",
             "このデバイスでコピーしたテキストが 1 MB を超えているため、接続先には貼り付けていません")
    }

    static var pasteNotText: String {
        pick("What you copied here isn't text. For now only text can be pasted on the remote computer",
             "本机复制的不是文字，现在只能把文字粘到远程",
             "このデバイスでコピーしたものはテキストではありません。今のところ接続先に貼り付けられるのはテキストだけです")
    }

    static var copyTooLong: String {
        pick("The text copied on the remote computer is over 1 MB, so it wasn't brought here",
             "远程复制的文字超过 1 MB，没有拿到本机",
             "接続先でコピーしたテキストが 1 MB を超えているため、このデバイスには持ってきていません")
    }

    // Pasting and taking clips (`EmbeddedSession`).

    static func pasteFailed(_ why: String) -> String {
        pick("Paste didn't work: \(why)", "粘贴没成功：\(why)", "貼り付けできませんでした：\(why)")
    }

    static var pasteNoAnswer: String {
        pick("The remote computer didn't answer", "远程没有回应", "接続先から応答がありません")
    }

    static var pasteLinkLost: String {
        pick("Disconnected from the remote computer", "远程已断开", "接続先との接続が切れました")
    }

    /// The upload a long paste goes as, in the transfer strip.
    static var pasteUpload: String { pick("Paste", "粘贴", "貼り付け") }

    static var clipTooOld: String {
        pick("Couldn't take it: it's too old, and the remote computer no longer keeps it", "取用没成功：太旧了，远端已不保留",
             "取り出せませんでした：古すぎて、接続先にはもう残っていません")
    }

    static var remoteDisconnected: String {
        pick("The remote computer is disconnected", "远端已断开", "接続先との接続が切れています")
    }

    static var clipUnsupported: String { pick("Not supported", "不支持", "対応していません") }

    /// A clip download's name in the transfer strip: never a UTI or a code.
    static var transferImage: String { pick("Image", "图片", "画像") }
    static var transferFile: String { pick("File", "文件", "ファイル") }
    static var transferData: String { pick("Data", "数据", "データ") }

    // Transfers.

    static var transferCantRead: String { pick("Couldn't read the file", "无法读取文件", "ファイルを読み込めません") }
    static var transferCancelled: String { pick("Cancelled", "已取消", "キャンセルしました") }
    static var transferLinkLost: String { pick("Connection lost", "连接断开", "接続が切れました") }

    static func transferCantWrite(_ path: String) -> String {
        pick("Couldn't write to \(path)", "无法写入 \(path)", "\(path) に書き込めません")
    }

    static func downloading(_ label: String) -> String {
        pick("Downloading \(label)", "下载 \(label)", "ダウンロード \(label)")
    }

    static func uploading(_ label: String) -> String {
        pick("Uploading \(label)", "上传 \(label)", "アップロード \(label)")
    }

    static func transferFailed(_ what: String, _ why: String) -> String {
        pick("\(what) failed: \(why)", "\(what) 失败：\(why)", "\(what) 失敗：\(why)")
    }

    // The writing panel's 「附件」 and blocks.

    static func folderRefused(_ name: String) -> String {
        pick("Folders can't be attached: \(name)", "不支持文件夹：\(name)", "フォルダーは添付できません：\(name)")
    }

    static var attachTooBig: String {
        pick("Too big. The remote computer takes up to 256 MB", "太大了，远端最多收 256 MB",
             "大きすぎます。接続先が受け取れるのは 256 MB までです")
    }

    static var blockMissing: String {
        pick("Couldn't find what this block holds", "找不到这一块的内容", "このブロックの中身が見つかりません")
    }
}
