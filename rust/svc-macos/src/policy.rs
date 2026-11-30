//! Pure prelogin policy: what the daemon wants given who holds the console.

/// Who is on the console right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Console {
    LoginWindow,
    Owner,
    Other,
}

/// What the daemon should run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Want {
    Off,
    Prelogin { occupied: bool },
}

/// Prelogin runs only while the owner has no session and the owner data root is readable.
pub fn want(owner_session: bool, console: Console, data_readable: bool) -> Want {
    if owner_session || !data_readable {
        return Want::Off;
    }
    match console {
        Console::LoginWindow => Want::Prelogin { occupied: false },
        Console::Other => Want::Prelogin { occupied: true },
        Console::Owner => Want::Off,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn want_table() {
        use Console::*;
        assert_eq!(
            want(false, LoginWindow, true),
            Want::Prelogin { occupied: false }
        );
        assert_eq!(want(false, Other, true), Want::Prelogin { occupied: true });
        assert_eq!(want(true, Owner, true), Want::Off);
        assert_eq!(want(true, LoginWindow, true), Want::Off);
        assert_eq!(want(true, Other, true), Want::Off);
        assert_eq!(want(false, LoginWindow, false), Want::Off);
    }
}
