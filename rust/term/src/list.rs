//! The session table row: one per terminal session, for the list and the watch stream.

use serde::Serialize;

/// One session as the list shows it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct TermRow {
    pub id: String,
    pub host: Option<String>,
    pub name: String,
    pub command: String,
    pub panes: usize,
    pub attached: u32,
    pub activity: u64,
    pub dead: bool,
    pub unread: bool,
    /// What the program says about itself (OSC 7501); none when it says nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ps: Option<crate::pty::ps::Ps>,
    /// The title the program set (OSC 0/1/2); none when it set none or the session was named by hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The foreground program's name; none when unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fg: Option<String>,
    /// Whether the foreground program is the shell the holder started; none when unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shell: Option<bool>,
    /// Whether the session takes a reply with no view open; false for a run that predates it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reply: bool,
    /// The terminal that opened it with a command; none when a person did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<crate::by::By>,
    /// The state the `rapp term` commands see; none when neither the program nor the shell says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub st: Option<crate::pty::st::St>,
    /// Whether the terminal can be taken up again with a command a program reported; the command is never listed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub resume: bool,
    /// Whether it is the Host Agent terminal: the one this machine's Host component looks after (`mark_host`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub host_agent: bool,
    /// Whether it was opened to stay (`rapp term open --keep`): not counted among the terminals of the one that opened it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep: bool,
    /// Whether it is handed to this device's Host (adopt-term spec §2.1): its card goes under the Host's, and the Host is woken
    /// when it is done. Who opened it (`by`) stays as it was.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub adopted: bool,
    /// Whether it is marked 外部风险 (external-risk card spec §3): what is run in it may do next to nothing, and the apps show a
    /// warning on its card.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub risk: bool,
    /// Whether it is in an external round (§6): it works on words from a terminal marked 外部风险, and nothing it does is let
    /// through by `trust.json` until it rests again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub external_round: bool,
    /// The AI CLI in front and the model and effort it runs on, as far as known (model-tier spec §4); none for any other program.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai: Option<crate::pty::ai::Ai>,
    /// Why its shell waits for the person, in words for them (model tier spec §3: an AI CLI not started); none when it does not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub need: Option<String>,
    /// A card of rapp waits on it: what it shows beside the question in `ps` (exec-permission spec §4.7).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<crate::serve::gate::CardView>,
    /// Its question may be let through beyond once (approve-tier spec §3.9): for the rest of the session, and (where it says
    /// one) in its project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<crate::serve::approve::Tier>,
    /// What terminals said of its question (`--note`, §4.8).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<crate::serve::gate::Note>,
    /// What it is for, masked once more for leaving the device ([`outward`](crate::pty::mask::outward)); none while not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first: Option<String>,
    /// The Unix second it was opened; 0 when not known.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub started: u64,
    /// The projects whose context repo on this device (`rapp ctx here`, `local/ctx.json`) is the directory its program
    /// works in or holds it: those of the closest such directory only, several when they share it; none when none does
    /// (SF-261217-04). Ids only: the directory never leaves the device.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub projects: Vec<String>,
    /// The Unix second this kept terminal was opened again by serve after it was taken away (kept-restart spec §7); 0 when it
    /// was not, or was opened by a person since.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub restarted: u64,
    /// What came of what it ran, once opened again (adopt-term spec §2.4), while `restarted` is there: `convo` it runs again,
    /// `shell` only its shell (not known for sure what), `waiting` on a card for a person, `host` waiting for the Host to be
    /// at work (a terminal handed to the Host).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restart_ran: Option<String>,
    /// When anything was last typed into it (Unix seconds, a program's `reply`/`say` counted too); 0 when nothing was.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub input: u64,
    /// When a person last typed into it (the window's keyboard or a viewer, not a program's `reply`/`say`), 0 for never;
    /// none from an old holder, which does not tell them apart (the maze reads `input` then).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub typed: Option<u64>,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}
