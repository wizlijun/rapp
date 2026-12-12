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

/// 每次投事件前后各调一次。两次相隔要在半秒以内，否则自己投的会被当成人动的。
public func posting(_ record: PostRecord?, systemIdle: Double, now: Double) -> PostRecord {
    guard var record, untouched(since: record, systemIdle: systemIdle, now: now) else {
        return PostRecord(firstAt: now, lastAt: now, idleBefore: systemIdle)
    }
    record.lastAt = now
    return record
}
