//! Which `rapp-host` routes privileged work through `secure-helper` (spec §7.6). Portable.

/// Resident supervisor mode discovered by querying `\\.\pipe\rapp-svc` (cached for worker's life).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resident {
    System,
    User,
    None,
}

/// True when this `rapp-host` should capture, type and unlock through `secure-helper`.
///
/// Under the system service every `rapp-host` does, whoever it runs as: the owner's (as the
/// owner) and the prelogin one (as SYSTEM). The lock screen and the login screen live on the
/// secure `Winlogon` desktop, which a process on `winsta0\default` can neither see nor type
/// into, and only the helper follows the input desktop. Being SYSTEM does not change that.
/// Without the system service there is nobody to start a helper.
pub fn wants_helper(resident: Resident, is_system: bool) -> bool {
    match (resident, is_system) {
        (Resident::System, false) => true,
        (Resident::System, true) => true,
        (Resident::User | Resident::None, _) => false,
    }
}
