//! 应用锁：锁记录和密码。纯同步代码，无网络、无界面。

pub mod hublock;
pub mod pin;
pub mod record;
pub mod rules;
pub mod said;
pub mod wipe;

pub use pin::{check_rules, hash, matches, PinError};
pub use record::{load, path, save, Load, Owner, Params, Record};
pub use rules::{Checked, Lock, State, Status};
pub use said::Said;
