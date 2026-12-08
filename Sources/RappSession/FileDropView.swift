#if canImport(AppKit)
import AppKit

/// Takes the files dragged over a window; who built it knows what is under them. Only file URLs: a promise of a file
/// (Photos, Mail) is no file yet. Places are from the view's top left.
public final class FileDropView: NSView {
    private let drag: (NSPoint, @escaping (Bool) -> Void) -> Void
    private let ended: () -> Void
    private let dropped: (NSPoint, [String]) -> Void

    /// Whether the files are taken where they were last. The answer comes after AppKit wants one: it is yes until then, so
    /// that files let go at once are dropped (and looked at again there). AppKit asks again all the while they are held.
    private var takes = true
    /// They went out, maybe only into a view that passes them on to this one.
    private var left = false
    /// Counts the visits to the window: an answer about an earlier one is late.
    private var visit = 0

    /// `drag`: they are held there; its answer says whether they would be taken. `ended`: no longer, also before `dropped`.
    public init(drag: @escaping (NSPoint, @escaping (Bool) -> Void) -> Void, ended: @escaping () -> Void,
                dropped: @escaping (NSPoint, [String]) -> Void) {
        self.drag = drag
        self.ended = ended
        self.dropped = dropped
        super.init(frame: .zero)
        registerForDraggedTypes([.fileURL])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("not from a nib") }

    override public var isFlipped: Bool { true }

    /// Never the mouse's. AppKit does not ask this for a drag.
    override public func hitTest(_ point: NSPoint) -> NSView? { nil }

    private func place(_ sender: NSDraggingInfo) -> NSPoint { convert(sender.draggingLocation, from: nil) }

    override public func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation { draggingUpdated(sender) }

    override public func draggingUpdated(_ sender: NSDraggingInfo) -> NSDragOperation {
        left = false
        drag(place(sender)) { [weak self, visit] yes in
            guard let self, self.visit == visit else { return }
            self.takes = yes
        }
        return takes ? .copy : []
    }

    override public func draggingExited(_ sender: NSDraggingInfo?) {
        left = true
        // Into the other view they go at once: that is no end.
        DispatchQueue.main.async { [weak self] in
            guard let self, self.left else { return }
            self.end()
        }
    }

    private func end() {
        left = false
        takes = true
        visit += 1
        ended()
    }

    override public func prepareForDragOperation(_ sender: NSDraggingInfo) -> Bool { true }

    override public func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        let paths = LocalPasteboard(board: sender.draggingPasteboard).fileURLs().map(\.path)
        end()
        guard !paths.isEmpty else { return false }
        dropped(place(sender), paths)
        return true
    }
}
#endif
