//! 规则：状态、错误次数与等待、改密码、关锁。所有改文件的操作串行。

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::pin::{check_rules, hash, matches};
use crate::record::{load, save, Load, Owner, Params, Record};

/// 同一进程内所有读-改-写串行（连按回车、两个线程同时验证）。
static GUARD: Mutex<()> = Mutex::new(());

/// 本进程见过的等待各自的单调截止时间：(锁目录, 记录里的 wait_until, 单调时钟到哪一秒结束)。
/// 进程还在时，把系统时钟往前拨不会提前结束等待；新进程从系统时钟算起。
static MONO: Mutex<Vec<(PathBuf, u64, u64)>> = Mutex::new(Vec::new());

const FREE_TRIES: u32 = 5;
const WAIT_FIRST: u64 = 30;
const WAIT_MAX: u64 = 300;
const LOCK_AFTER_MINE: u64 = 300;
const LOCK_AFTER_PUBLIC: u64 = 60;
/// No input reaching the open app this long locks it too (spec §5 没操作): 10 minutes mine, 3 public.
const IDLE_AFTER_MINE: u64 = 600;
const IDLE_AFTER_PUBLIC: u64 = 180;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// 没设过
    None,
    Skipped,
    Locked,
    Waiting,
    Broken,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    pub state: State,
    pub owner: Option<Owner>,
    pub fails: u32,
    pub wait_secs: u64,
    /// 离开多久锁；没有锁时为 0。
    pub lock_after_secs: u64,
    /// 开着却没人操作多久锁；没有锁时为 0。
    pub idle_after_secs: u64,
    pub quick: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Checked {
    Open,
    Wrong {
        left_before_wait: u32,
    },
    Waiting {
        secs: u64,
    },
    /// 公共电脑第 5 次
    Wipe,
    Broken,
    /// 面容指纹在这里不能用（公共电脑，或没开）；不计错误次数。
    NotAllowed,
}

pub struct Lock {
    local: PathBuf,
    device_id: String,
    now: fn() -> u64,
    /// 单调时钟（秒）：见 [`MONO`]。
    mono: fn() -> u64,
    params: Params,
}

/// 本进程起算的单调秒数。
fn mono_now() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_secs()
}

fn system_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 连错 fails 次（fails ≥ 5）后这一档要等多久：30、60、120、240、300、300…
fn tier(fails: u32) -> u64 {
    if fails < FREE_TRIES {
        return 0;
    }
    let shift = (fails - FREE_TRIES).min(10);
    (WAIT_FIRST << shift).min(WAIT_MAX)
}

/// A password that is not 4 to 20 characters.
const PIN_LENGTH: &str = "密码要 4 到 20 个字符";
/// Code of [`PIN_LENGTH`].
pub const PIN_LENGTH_CODE: &str = "lock_pin_length";
/// Setting up a lock (not skipping it) without a password.
const NEEDS_PIN: &str = "需要密码";
/// Code of [`NEEDS_PIN`].
pub const NEEDS_PIN_CODE: &str = "lock_needs_pin";

fn rule_error() -> anyhow::Error {
    crate::Said::new(PIN_LENGTH_CODE, PIN_LENGTH).into()
}

fn lock_after(owner: Owner) -> u64 {
    match owner {
        Owner::Mine => LOCK_AFTER_MINE,
        Owner::Public => LOCK_AFTER_PUBLIC,
        Owner::Skipped => 0,
    }
}

fn idle_after(owner: Owner) -> u64 {
    match owner {
        Owner::Mine => IDLE_AFTER_MINE,
        Owner::Public => IDLE_AFTER_PUBLIC,
        Owner::Skipped => 0,
    }
}

impl Lock {
    pub fn new(local: &Path, device_id: &str) -> Lock {
        Lock {
            local: local.to_path_buf(),
            device_id: device_id.to_string(),
            now: system_now,
            mono: mono_now,
            params: Params::default(),
        }
    }

    /// 换时钟（测试用）。单调时钟也跟着它走，要分开拨用 [`Lock::with_mono`]。
    pub fn with_clock(mut self, now: fn() -> u64) -> Lock {
        self.now = now;
        self.mono = now;
        self
    }

    /// 换单调时钟（测试用）。
    #[doc(hidden)]
    pub fn with_mono(mut self, mono: fn() -> u64) -> Lock {
        self.mono = mono;
        self
    }

    fn monos(&self) -> std::sync::MutexGuard<'static, Vec<(PathBuf, u64, u64)>> {
        MONO.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 还要等多少秒：系统时钟算的和本进程单调时钟算的取大的，都不超过当前这一档的时长（时钟往回拨时也是）。
    /// 本进程第一次见到这次等待，就按系统时钟记下它的单调截止时间。
    fn remaining(&self, r: &Record) -> u64 {
        let Some(until) = r.wait_until else {
            return 0;
        };
        let cap = tier(r.fails);
        let wall = until.saturating_sub((self.now)()).min(cap);
        let mono = (self.mono)();
        let mut list = self.monos();
        if let Some(&(_, _, end)) = list
            .iter()
            .find(|(dir, u, _)| *dir == self.local && *u == until)
        {
            return wall.max(end.saturating_sub(mono)).min(cap);
        }
        list.retain(|(dir, _, _)| *dir != self.local);
        if wall > 0 {
            list.push((self.local.clone(), until, mono + wall));
        }
        wall
    }

    /// 开始一次等待：记下它在本进程的单调截止时间。
    fn start_wait(&self, until: u64, secs: u64) {
        let mono = (self.mono)();
        let mut list = self.monos();
        list.retain(|(dir, _, _)| *dir != self.local);
        list.push((self.local.clone(), until, mono + secs));
    }

    /// 没有等待了（输对清零）。
    fn end_wait(&self) {
        self.monos().retain(|(dir, _, _)| *dir != self.local);
    }

    /// 换 Argon2 参数（测试用小参数；正式用默认值）。
    #[doc(hidden)]
    pub fn with_params(mut self, params: Params) -> Lock {
        self.params = params;
        self
    }

    fn guard(&self) -> std::sync::MutexGuard<'static, ()> {
        GUARD.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn status(&self) -> Status {
        let mut s = Status {
            state: State::None,
            owner: None,
            fails: 0,
            wait_secs: 0,
            lock_after_secs: 0,
            idle_after_secs: 0,
            quick: false,
        };
        match load(&self.local) {
            Load::Missing => s,
            Load::Broken => {
                s.state = State::Broken;
                s
            }
            Load::Ok(r) => {
                s.owner = Some(r.owner);
                s.fails = r.fails;
                s.quick = r.quick;
                s.lock_after_secs = lock_after(r.owner);
                s.idle_after_secs = idle_after(r.owner);
                if r.owner == Owner::Skipped {
                    s.state = State::Skipped;
                } else {
                    s.wait_secs = self.remaining(&r);
                    s.state = if s.wait_secs > 0 {
                        State::Waiting
                    } else {
                        State::Locked
                    };
                }
                s
            }
        }
    }

    /// 首次设置或重新设置。Skipped 时 pin 为 None。
    pub fn setup(&self, owner: Owner, pin: Option<&str>) -> anyhow::Result<()> {
        let _g = self.guard();
        let rec = match (owner, pin) {
            (Owner::Skipped, _) => Record {
                owner,
                salt: None,
                hash: None,
                params: self.params,
                fails: 0,
                wait_until: None,
                quick: false,
                device_id: None,
            },
            (_, Some(pin)) => {
                check_rules(pin).map_err(|_| rule_error())?;
                self.new_record(owner, pin, false)
            }
            (_, None) => return Err(crate::Said::new(NEEDS_PIN_CODE, NEEDS_PIN).into()),
        };
        save(&self.local, &rec)
    }

    fn new_record(&self, owner: Owner, pin: &str, quick: bool) -> Record {
        let salt: [u8; 32] = rand::random();
        Record {
            owner,
            salt: Some(salt),
            hash: Some(hash(pin, &salt, &self.device_id, &self.params)),
            params: self.params,
            fails: 0,
            wait_until: None,
            quick: quick && owner == Owner::Mine,
            device_id: Some(self.device_id.clone()),
        }
    }

    pub fn check(&self, pin: &str) -> Checked {
        let _g = self.guard();
        let mut r = match load(&self.local) {
            Load::Broken => return Checked::Broken,
            Load::Missing => return Checked::Open,
            Load::Ok(r) => r,
        };
        if r.owner == Owner::Skipped {
            return Checked::Open;
        }
        let now = (self.now)();
        let left = self.remaining(&r);
        if left > 0 {
            return Checked::Waiting { secs: left };
        }
        if matches(pin, &r, &self.device_id) {
            r.fails = 0;
            r.wait_until = None;
            self.end_wait();
            return match save(&self.local, &r) {
                Ok(()) => Checked::Open,
                // 记不下来就不放行：否则错误次数清不掉也记不住。
                Err(_) => Checked::Broken,
            };
        }
        self.wrong(r, now)
    }

    /// 记一次输错：第 5 次起等待（每次翻倍，最长 5 分钟），公共电脑第 5 次是 Wipe。
    fn wrong(&self, mut r: Record, now: u64) -> Checked {
        r.fails = r.fails.saturating_add(1);
        if r.fails >= FREE_TRIES && r.owner == Owner::Public {
            // 存不下次数也照样返回 Wipe：调用方马上就清除，次数记不记都不影响结果，
            // 不能因为写盘失败反而放过第 5 次。
            if let Err(_e) = save(&self.local, &r) {
                // 故意忽略，见上。
            }
            return Checked::Wipe;
        }
        let out = if r.fails >= FREE_TRIES {
            let secs = tier(r.fails);
            r.wait_until = Some(now + secs);
            self.start_wait(now + secs, secs);
            Checked::Waiting { secs }
        } else {
            Checked::Wrong {
                left_before_wait: FREE_TRIES - r.fails,
            }
        };
        if save(&self.local, &r).is_err() {
            return Checked::Broken;
        }
        out
    }

    /// 改设置前核对密码。对了给出记录（错误次数清零，由调用方存）；不对就像 [`Lock::check`] 一样记一次错，
    /// 返回它会给的结果（Wrong、Waiting，公共电脑第 5 次 Wipe：调用方要清除）。等待中（Waiting）、损坏（Broken）、
    /// 没设锁（NotAllowed）不放行，也不记次数。
    fn verified(&self, pin: &str) -> Result<Record, Checked> {
        let mut r = match load(&self.local) {
            Load::Broken => return Err(Checked::Broken),
            Load::Missing => return Err(Checked::NotAllowed),
            Load::Ok(r) => r,
        };
        if r.owner == Owner::Skipped {
            return Err(Checked::NotAllowed);
        }
        let now = (self.now)();
        let left = self.remaining(&r);
        if left > 0 {
            return Err(Checked::Waiting { secs: left });
        }
        if !matches(pin, &r, &self.device_id) {
            return Err(self.wrong(r, now));
        }
        r.fails = 0;
        r.wait_until = None;
        self.end_wait();
        Ok(r)
    }

    // 下面几个改设置的：`Ok(Checked::Open)` 是改好了；别的 `Ok` 是没改，原因同 [`Lock::check`]（输错已记一次）。

    pub fn change(&self, old: &str, new: &str) -> anyhow::Result<Checked> {
        let _g = self.guard();
        check_rules(new).map_err(|_| rule_error())?;
        let r = match self.verified(old) {
            Ok(r) => r,
            Err(c) => return Ok(c),
        };
        save(&self.local, &self.new_record(r.owner, new, r.quick))?;
        Ok(Checked::Open)
    }

    /// 关锁，变回 Skipped。
    pub fn off(&self, pin: &str) -> anyhow::Result<Checked> {
        let _g = self.guard();
        if let Err(c) = self.verified(pin) {
            return Ok(c);
        }
        let rec = Record {
            owner: Owner::Skipped,
            salt: None,
            hash: None,
            params: self.params,
            fails: 0,
            wait_until: None,
            quick: false,
            device_id: None,
        };
        save(&self.local, &rec)?;
        Ok(Checked::Open)
    }

    pub fn set_owner(&self, owner: Owner, pin: &str) -> anyhow::Result<Checked> {
        let _g = self.guard();
        if owner == Owner::Skipped {
            anyhow::bail!("关锁请用 off");
        }
        let mut r = match self.verified(pin) {
            Ok(r) => r,
            Err(c) => return Ok(c),
        };
        r.owner = owner;
        if owner == Owner::Public {
            r.quick = false;
        }
        save(&self.local, &r)?;
        Ok(Checked::Open)
    }

    /// 公共电脑上开不了面容指纹：密码对也返回 NotAllowed，什么都不改。
    pub fn set_quick(&self, on: bool, pin: &str) -> anyhow::Result<Checked> {
        let _g = self.guard();
        let mut r = match self.verified(pin) {
            Ok(r) => r,
            Err(c) => return Ok(c),
        };
        if on && r.owner == Owner::Public {
            // The password was right: its fails go back to 0 all the same.
            save(&self.local, &r)?;
            return Ok(Checked::NotAllowed);
        }
        r.quick = on;
        save(&self.local, &r)?;
        Ok(Checked::Open)
    }

    /// 面容指纹通过。等待中不放行；公共电脑或没开面容指纹也不放行（NotAllowed，不计次数）。
    pub fn quick_passed(&self) -> Checked {
        let _g = self.guard();
        match load(&self.local) {
            Load::Broken => Checked::Broken,
            Load::Missing => Checked::Open,
            Load::Ok(r) => {
                if r.owner == Owner::Skipped {
                    return Checked::Open;
                }
                let left = self.remaining(&r);
                if left > 0 {
                    Checked::Waiting { secs: left }
                } else if r.owner == Owner::Public || !r.quick {
                    Checked::NotAllowed
                } else {
                    Checked::Open
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::path;
    use std::cell::Cell;

    thread_local! { static NOW: Cell<u64> = const { Cell::new(1_800_000_000) }; }
    fn now() -> u64 {
        NOW.with(|n| n.get())
    }
    fn set(t: u64) {
        NOW.with(|n| n.set(t));
    }
    const FAST: Params = Params {
        m_kib: 64,
        t: 1,
        p: 1,
    };

    fn lock(dir: &Path) -> Lock {
        set(1_800_000_000);
        Lock::new(dir, "dev1").with_clock(now).with_params(FAST)
    }

    fn mine(dir: &Path) -> Lock {
        let l = lock(dir);
        l.setup(Owner::Mine, Some("secret1")).unwrap();
        l
    }

    #[test]
    fn setup_states() {
        let t = tempfile::tempdir().unwrap();
        let l = lock(t.path());
        assert_eq!(l.status().state, State::None);
        assert_eq!(l.status().idle_after_secs, 0);
        l.setup(Owner::Skipped, None).unwrap();
        let s = l.status();
        assert_eq!(
            (s.state, s.lock_after_secs, s.idle_after_secs),
            (State::Skipped, 0, 0)
        );
        l.setup(Owner::Mine, Some("1234")).unwrap();
        let s = l.status();
        assert_eq!(
            (s.state, s.lock_after_secs, s.idle_after_secs, s.owner),
            (State::Locked, 300, 600, Some(Owner::Mine))
        );
        l.setup(Owner::Public, Some("1234")).unwrap();
        let s = l.status();
        assert_eq!((s.lock_after_secs, s.idle_after_secs), (60, 180));
        assert!(l.setup(Owner::Mine, Some("12")).is_err());
        assert!(l.setup(Owner::Mine, None).is_err());
    }

    #[test]
    fn setup_stores_device_id() {
        let t = tempfile::tempdir().unwrap();
        mine(t.path());
        let Load::Ok(r) = load(t.path()) else {
            panic!()
        };
        assert_eq!(r.device_id.as_deref(), Some("dev1"));
        // 设备 ID 变了仍能开
        let l2 = Lock::new(t.path(), "other")
            .with_clock(now)
            .with_params(FAST);
        assert_eq!(l2.check("secret1"), Checked::Open);
    }

    #[test]
    fn mine_backoff() {
        let t = tempfile::tempdir().unwrap();
        let l = mine(t.path());
        for i in 1..=4u32 {
            assert_eq!(
                l.check("bad"),
                Checked::Wrong {
                    left_before_wait: 5 - i
                }
            );
        }
        assert_eq!(l.check("bad"), Checked::Waiting { secs: 30 });
        let s = l.status();
        assert_eq!((s.state, s.wait_secs, s.fails), (State::Waiting, 30, 5));
        // 等待期间输对也不放行，也不加次数
        set(now() + 10);
        assert_eq!(l.check("secret1"), Checked::Waiting { secs: 20 });
        assert_eq!(l.status().fails, 5);
        for want in [60, 120, 240, 300, 300] {
            set(now() + 1000);
            assert_eq!(l.check("bad"), Checked::Waiting { secs: want });
        }
        set(now() + 1000);
        assert_eq!(l.check("secret1"), Checked::Open);
        let s = l.status();
        assert_eq!((s.state, s.fails), (State::Locked, 0));
    }

    #[test]
    fn clock_back_keeps_the_wait_at_its_tier() {
        let t = tempfile::tempdir().unwrap();
        let l = mine(t.path());
        for _ in 0..5 {
            l.check("bad");
        }
        set(now() - 3600);
        let s = l.status();
        assert_eq!(s.state, State::Waiting);
        assert_eq!(s.wait_secs, 30);
        assert_eq!(l.check("secret1"), Checked::Waiting { secs: 30 });
        set(now() + 3600 + 31);
        assert_eq!(l.check("secret1"), Checked::Open);
    }

    thread_local! { static MONO_T: Cell<u64> = const { Cell::new(500) }; }
    fn mono() -> u64 {
        MONO_T.with(|n| n.get())
    }
    fn tick(secs: u64) {
        MONO_T.with(|n| n.set(n.get() + secs));
    }

    /// 一个新进程：本进程记下的等待都不算了。
    fn new_process(dir: &Path) {
        MONO.lock().unwrap().retain(|(d, _, _)| d != dir);
    }

    #[test]
    fn a_forward_jump_within_the_same_process_does_not_end_the_wait() {
        let t = tempfile::tempdir().unwrap();
        let l = mine(t.path()).with_mono(mono);
        for _ in 0..5 {
            l.check("bad");
        }
        // 系统时钟往前拨一小时，真正只过了 10 秒。
        set(now() + 3600);
        tick(10);
        assert_eq!(l.status().state, State::Waiting);
        assert_eq!(l.status().wait_secs, 20);
        assert_eq!(l.check("secret1"), Checked::Waiting { secs: 20 });
        assert_eq!(l.off("secret1").unwrap(), Checked::Waiting { secs: 20 });
        assert_eq!(l.quick_passed(), Checked::Waiting { secs: 20 });
        // 同一目录的另一个 Lock（hub 每次命令新建一个）也一样。
        let other = Lock::new(t.path(), "dev1")
            .with_clock(now)
            .with_mono(mono)
            .with_params(FAST);
        assert_eq!(other.check("secret1"), Checked::Waiting { secs: 20 });
        tick(21);
        assert_eq!(l.check("secret1"), Checked::Open);
        assert_eq!(l.status().fails, 0);
    }

    #[test]
    fn a_new_process_goes_by_the_wall_clock() {
        let t = tempfile::tempdir().unwrap();
        let l = mine(t.path()).with_mono(mono);
        for _ in 0..5 {
            l.check("bad");
        }
        set(now() + 3600);
        new_process(t.path());
        assert_eq!(l.status().state, State::Locked);
        assert_eq!(l.check("secret1"), Checked::Open);

        // 新进程第一次看到一个还没完的等待：按系统时钟记下，之后再往前拨也不结束。
        for _ in 0..5 {
            l.check("bad");
        }
        new_process(t.path());
        set(now() + 10);
        assert_eq!(l.status().wait_secs, 20);
        set(now() + 3600);
        assert_eq!(l.check("secret1"), Checked::Waiting { secs: 20 });
    }

    #[test]
    fn public_wipes_on_fifth() {
        let t = tempfile::tempdir().unwrap();
        let l = lock(t.path());
        l.setup(Owner::Public, Some("secret1")).unwrap();
        for _ in 0..4 {
            assert!(matches!(l.check("bad"), Checked::Wrong { .. }));
        }
        assert_eq!(l.check("bad"), Checked::Wipe);
    }

    #[test]
    fn a_wrong_pin_in_settings_changes_nothing_and_counts_like_check() {
        let t = tempfile::tempdir().unwrap();
        let l = mine(t.path());
        assert_eq!(
            l.off("nope!!").unwrap(),
            Checked::Wrong {
                left_before_wait: 4
            }
        );
        assert_eq!(
            l.set_owner(Owner::Public, "nope!!").unwrap(),
            Checked::Wrong {
                left_before_wait: 3
            }
        );
        assert_eq!(
            l.change("nope!!", "newpin1").unwrap(),
            Checked::Wrong {
                left_before_wait: 2
            }
        );
        assert_eq!(
            l.set_quick(true, "nope!!").unwrap(),
            Checked::Wrong {
                left_before_wait: 1
            }
        );
        let s = l.status();
        assert_eq!(
            (s.state, s.owner, s.quick, s.fails),
            (State::Locked, Some(Owner::Mine), false, 4)
        );
        // 第 5 次起等，和锁屏一样；等待中输对也不放行、不加次数。
        assert_eq!(l.off("nope!!").unwrap(), Checked::Waiting { secs: 30 });
        assert_eq!(l.off("secret1").unwrap(), Checked::Waiting { secs: 30 });
        assert_eq!(l.status().fails, 5);
        set(now() + 31);
        // 输对清零。
        assert_eq!(l.set_quick(true, "secret1").unwrap(), Checked::Open);
        assert_eq!(l.status().fails, 0);
        // 新密码不合规：先拦下，不算输错。
        assert!(l.change("nope!!", "ab").is_err());
        assert_eq!(l.status().fails, 0);
    }

    #[test]
    fn a_public_computer_wipes_on_the_fifth_wrong_pin_in_settings_too() {
        let t = tempfile::tempdir().unwrap();
        let l = lock(t.path());
        l.setup(Owner::Public, Some("secret1")).unwrap();
        for _ in 0..2 {
            assert!(matches!(l.check("bad"), Checked::Wrong { .. }));
        }
        assert!(matches!(l.off("bad").unwrap(), Checked::Wrong { .. }));
        assert!(matches!(
            l.change("bad", "newpin1").unwrap(),
            Checked::Wrong { .. }
        ));
        assert_eq!(l.set_owner(Owner::Mine, "bad").unwrap(), Checked::Wipe);
    }

    #[test]
    fn quick_on_a_public_device_is_refused_but_a_right_pin_still_clears_the_fails() {
        let t = tempfile::tempdir().unwrap();
        let l = lock(t.path());
        l.setup(Owner::Public, Some("secret1")).unwrap();
        l.check("bad");
        l.check("bad");
        assert_eq!(l.status().fails, 2);
        assert_eq!(l.set_quick(true, "secret1").unwrap(), Checked::NotAllowed);
        let s = l.status();
        assert_eq!((s.fails, s.quick), (0, false));
    }

    #[test]
    fn settings_without_a_lock_are_not_allowed_and_not_counted() {
        let t = tempfile::tempdir().unwrap();
        let l = lock(t.path());
        assert_eq!(l.off("x").unwrap(), Checked::NotAllowed);
        l.setup(Owner::Skipped, None).unwrap();
        assert_eq!(
            l.set_owner(Owner::Public, "x").unwrap(),
            Checked::NotAllowed
        );
        std::fs::write(path(t.path()), "{nope").unwrap();
        assert_eq!(l.change("x", "newpin1").unwrap(), Checked::Broken);
    }

    #[test]
    fn right_pin_changes() {
        let t = tempfile::tempdir().unwrap();
        let l = mine(t.path());
        assert_eq!(l.change("secret1", "newpin1").unwrap(), Checked::Open);
        assert_eq!(
            l.check("secret1"),
            Checked::Wrong {
                left_before_wait: 4
            }
        );
        assert_eq!(l.check("newpin1"), Checked::Open);
        assert_eq!(l.set_quick(true, "newpin1").unwrap(), Checked::Open);
        assert!(l.status().quick);
        assert_eq!(l.change("newpin1", "newpin2").unwrap(), Checked::Open);
        assert!(l.status().quick, "改密码不丢面容指纹设置");
        assert_eq!(
            l.set_owner(Owner::Public, "newpin2").unwrap(),
            Checked::Open
        );
        let s = l.status();
        assert_eq!(
            (s.owner, s.quick, s.lock_after_secs),
            (Some(Owner::Public), false, 60)
        );
        assert_eq!(l.set_quick(true, "newpin2").unwrap(), Checked::NotAllowed);
        assert!(!l.status().quick);
        assert_eq!(l.off("newpin2").unwrap(), Checked::Open);
        assert_eq!(l.status().state, State::Skipped);
    }

    #[test]
    fn quick_passed_rules() {
        let t = tempfile::tempdir().unwrap();
        let l = mine(t.path());
        assert_eq!(l.quick_passed(), Checked::NotAllowed);
        assert_eq!(l.set_quick(true, "secret1").unwrap(), Checked::Open);
        assert_eq!(l.quick_passed(), Checked::Open);
        for _ in 0..5 {
            l.check("bad");
        }
        assert_eq!(l.quick_passed(), Checked::Waiting { secs: 30 });
    }

    #[test]
    fn broken_is_always_broken() {
        let t = tempfile::tempdir().unwrap();
        let l = lock(t.path());
        std::fs::write(path(t.path()), "{nope").unwrap();
        assert_eq!(l.status().state, State::Broken);
        assert_eq!(l.check("secret1"), Checked::Broken);
        assert_eq!(l.quick_passed(), Checked::Broken);
        assert_eq!(l.off("secret1").unwrap(), Checked::Broken);
    }

    #[test]
    fn concurrent_checks_both_count() {
        use std::sync::{Arc, Barrier};
        // 慢一点的参数，让两个线程的验证真正重叠。
        let slow = Params {
            m_kib: 8192,
            t: 2,
            p: 1,
        };
        let t = tempfile::tempdir().unwrap();
        let l = lock(t.path()).with_params(slow);
        l.setup(Owner::Mine, Some("secret1")).unwrap();
        let dir = t.path().to_path_buf();
        for _ in 0..5 {
            let bar = Arc::new(Barrier::new(2));
            let hs: Vec<_> = (0..2)
                .map(|_| {
                    let (d, b) = (dir.clone(), bar.clone());
                    std::thread::spawn(move || {
                        let l = Lock::new(&d, "dev1");
                        b.wait();
                        l.check("bad");
                    })
                })
                .collect();
            for h in hs {
                h.join().unwrap();
            }
            assert_eq!(l.status().fails, 2);
            assert_eq!(l.check("secret1"), Checked::Open); // 清零，下一轮重来
        }
    }
}
