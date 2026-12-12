/// 往进程投事件会把系统空闲时间清零。记下自己投过的这一批，算「人闲了多久」时扣掉。
/// 时间都是开机以来的秒。
public struct PostRecord: Codable, Equatable {
    public var firstAt, lastAt, idleBefore: Double
    public init(firstAt: Double, lastAt: Double, idleBefore: Double) {
        self.firstAt = firstAt
        self.lastAt = lastAt
        self.idleBefore = idleBefore
    }
}

/// 上次投完以后没有人动过；重启过的记录不算。
private func untouched(since record: PostRecord, systemIdle: Double, now: Double) -> Bool {
    now >= record.lastAt && systemIdle >= (now - record.lastAt) - 0.5
}

public func humanIdle(systemIdle: Double, record: PostRecord?, now: Double) -> Double {
    guard let record, untouched(since: record, systemIdle: systemIdle, now: now) else { return systemIdle }
    return record.idleBefore + (now - record.firstAt)
}

/// 一批投键的记录。投一批要好几秒，别的进程这中间也在问「人闲了多久」，所以边投边落盘：
/// 第一下就写（在第一个事件之前），之后隔 0.25 秒写一次，投完再写一次。
public final class PostBatch {
    public private(set) var record: PostRecord?
    private var savedAt: Double?
    private let systemIdle: () -> Double
    private let now: () -> Double
    private let save: (PostRecord) -> Void

    public init(record: PostRecord?, systemIdle: @escaping () -> Double, now: @escaping () -> Double,
                save: @escaping (PostRecord) -> Void) {
        self.record = record
        self.systemIdle = systemIdle
        self.now = now
        self.save = save
    }

    /// 每个事件前后各调一次。
    public func mark() {
        let next = posting(record, systemIdle: systemIdle(), now: now())
        record = next
        if let savedAt, next.lastAt - savedAt < 0.25 { return }
        write(next)
    }

    public func finish() {
        if savedAt != nil, let record { write(record) }
    }

    private func write(_ record: PostRecord) {
        savedAt = record.lastAt
        save(record)
    }
}

/// 每次投事件前后各调一次。两次相隔要在半秒以内，否则自己投的会被当成人动的。
public func posting(_ record: PostRecord?, systemIdle: Double, now: Double) -> PostRecord {
    guard var record, untouched(since: record, systemIdle: systemIdle, now: now) else {
        return PostRecord(firstAt: now, lastAt: now, idleBefore: systemIdle)
    }
    record.lastAt = now
    return record
}
