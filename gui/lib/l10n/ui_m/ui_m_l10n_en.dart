// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'ui_m_l10n.dart';

// ignore_for_file: type=lint

/// The translations for English (`en`).
class UiML10nEn extends UiML10n {
  UiML10nEn([String locale = 'en']) : super(locale);

  @override
  String msKeptStop(String name, String device, int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count times in 10 minutes',
      one: 'once in 10 minutes',
    );
    return '\"$name\" @ $device: dropped $_temp0, so it won\'t reopen by itself for now. Find out why, then tap Restore.';
  }

  @override
  String msModelTier(String title, String mark, String tier, String project, String least) {
    return '\"$title\" uses $mark ($tier tier); project \"$project\" needs at least $least';
  }

  @override
  String msHostCronPending(String name, String when) {
    return 'Host added a scheduled command \"$name\" ($when). Look it over, then approve it.';
  }

  @override
  String msPairedNew(String name, String when) {
    return '\"$name\" signed in to this computer with its device password ($when). If you didn\'t add it, change the password.';
  }

  @override
  String get msComponentsUnreadable => 'Couldn\'t read the component settings, so the defaults are in use';

  @override
  String get msEnded => 'Ended';

  @override
  String get msDeviceOffline => 'Device offline';

  @override
  String get msReconnect => 'Reconnect';

  @override
  String get msNoTermPort => 'This device can\'t show terminal sessions yet';

  @override
  String msCovered(String name) {
    return 'A popup from \"$name\" on A is blocking clicks';
  }

  @override
  String msCoveredDesktop(String name) {
    return 'A popup from \"$name\" on A is blocking clicks. Open the desktop session to deal with it.';
  }

  @override
  String msOpenedOnA(String name) {
    return '\"$name\" opened on A';
  }

  @override
  String get msDesktopLock => 'The remote computer is locked. Enter its system password to unlock it.';

  @override
  String get msChildLock => 'The remote computer is locked. Enter its system password in the main window to unlock it.';

  @override
  String get msUserModeLock => 'This computer has no system service, so it has to be unlocked in person';

  @override
  String get msPreloginCard => 'Not logged in. Only the desktop can open.';

  @override
  String get msElevatedBlocked => 'This window runs as administrator and this computer has no system service, so it can\'t be controlled remotely';

  @override
  String get msSasBlocked => 'This computer can\'t receive Ctrl+Alt+Del right now';

  @override
  String get msOtherUserViewOnly => 'Someone else is using this computer\'s screen. You can only watch for now.';

  @override
  String get msOtherUserCard => 'Someone else is on the screen, view only';

  @override
  String get msScreenAdded => 'A has a new screen. Switch to it from the screen menu in the top bar.';

  @override
  String msQuickNotSaved(String why) {
    return 'Quick bar settings weren\'t saved: $why';
  }

  @override
  String msOpenedWith(String device, String app) {
    return 'Opened with $app on $device';
  }

  @override
  String msAppSays(String app, String what) {
    return '$app: $what';
  }

  @override
  String msAtSays(String title, String device, String what) {
    return '$title @ $device: $what';
  }

  @override
  String msAtSaysGuessed(String title, String device, String what) {
    return '$title @ $device: $what (guessed)';
  }

  @override
  String get msTidiedSent => 'Tidied up by AI and sent';

  @override
  String get msTidiedKept => 'AI tidied it up. It\'s in the writing panel.';

  @override
  String msSaidKept(String app) {
    return 'What you just said is in $app\'s input box';
  }

  @override
  String get msSaidKeptEnded => 'The session has ended. What you just said will be in the input box next time you open it.';

  @override
  String get msHintSep => '. ';

  @override
  String get msCenterUnreachable => 'Can\'t reach the center service. Using this device\'s copy for now.';

  @override
  String msCenterBig(String size) {
    return 'The center service holds $size of data, which is a lot. You can clean it up in Sync.';
  }

  @override
  String msStateGap(String name) {
    return 'Some of $name\'s status didn\'t arrive';
  }

  @override
  String get msDisconnected => 'Disconnected';

  @override
  String get msHostNoTerm => 'The component is on, but no terminal came up';

  @override
  String msHostNotUp(String name, String why) {
    return '$name didn\'t start: $why';
  }

  @override
  String get msCantReachDevice => 'Can\'t reach this device';

  @override
  String get msComponentChanged => 'The component was just changed. Try again.';

  @override
  String msHostStarting(String name) {
    return '$name is starting';
  }

  @override
  String msHostRestarting(String name) {
    return '$name is restarting';
  }

  @override
  String get msNoAnswerLong => 'No answer after a long wait';

  @override
  String get msThisDevice => 'This device';

  @override
  String msIgnoreNotSaved(String why) {
    return 'Ignored reminders weren\'t saved: $why';
  }

  @override
  String msTermHistoryNotChanged(String why) {
    return 'Couldn\'t change \"Keep terminal history\": $why';
  }

  @override
  String get msTermSettingsDiskFull => 'Couldn\'t write the settings file. Check whether the disk is full.';

  @override
  String get msTermSettingsBroken => 'The terminal settings file term.json is broken. Fix it and try again.';

  @override
  String get msCronNoApproval => 'This task doesn\'t need approval';

  @override
  String msCronApproveFailed(String error) {
    return 'Couldn\'t approve: $error';
  }

  @override
  String get msCronNotConnected => 'Not connected. Approve once it connects.';

  @override
  String get msUnknownError => 'unknown error';

  @override
  String msCronStopFailed(String error) {
    return 'Couldn\'t stop it: $error';
  }

  @override
  String msHostSuggest(String device, int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count terminals are',
      one: '1 terminal is',
    );
    return '$_temp0 working on $device · Let Host keep an eye on them?';
  }

  @override
  String get msFolded => 'Folded in the overview, so not connected';

  @override
  String msDetachFailed(String error) {
    return 'Couldn\'t detach: $error';
  }

  @override
  String get msHubUnavailable => 'rapp-hub isn\'t available';

  @override
  String get msHubExited => 'rapp-hub has quit. Restart rApp to get it back.';

  @override
  String get msHubRestarting => 'rapp-hub has quit. Starting it again…';

  @override
  String get msAnotherDevice => 'another device';

  @override
  String msNeedRappRun(String by, String title, String what) {
    return '$by wants to run $what in $title · needs your OK';
  }

  @override
  String msNeedSessionDropped(String app, String device, String why) {
    return '$app @ $device disconnected: $why';
  }

  @override
  String msNeedDevicePassword(String device) {
    return '$device needs its password';
  }

  @override
  String msNeedDeviceOffline(String device) {
    return '$device is offline';
  }

  @override
  String get msOnline => 'Online';

  @override
  String get msOffline => 'Offline';

  @override
  String get msHubNotRunning => 'rapp-hub isn\'t running';

  @override
  String msInUseOn(String device) {
    return 'In use on $device';
  }

  @override
  String msOpenOn(String devices) {
    return 'Open on $devices';
  }

  @override
  String get msListSep => ', ';

  @override
  String msClearedEnded(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Cleared $count ended terminals',
      one: 'Cleared 1 ended terminal',
    );
    return '$_temp0';
  }

  @override
  String get msNewingTerm => 'Opening a new terminal…';

  @override
  String get msReopeningTerm => 'Reopening the terminal…';

  @override
  String get msNoDirHome => 'The old folder wasn\'t saved, so it opened in your home folder';

  @override
  String get msSendLinkLost => 'Disconnected. Nothing was sent.';

  @override
  String get msNoticeCloseIt => 'Close it';

  @override
  String get msNoticeInDesktop => 'Handle it in the desktop session';

  @override
  String get msOpen => 'Open';

  @override
  String get msNoticeDismiss => 'Dismiss';

  @override
  String get msDesktop => 'Desktop';

  @override
  String msUnlockFailed(String why) {
    return 'Couldn\'t unlock: $why';
  }

  @override
  String msSessionDropped(String app, String why) {
    return '$app disconnected: $why';
  }

  @override
  String msEndedApp(String app) {
    return 'Ended $app';
  }

  @override
  String msEndingApp(String app) {
    return 'Ending $app';
  }

  @override
  String get msHubNoPort => 'rapp-hub gave no port to show it on';

  @override
  String msOpenedAppOn(String app, String device) {
    return 'Opened $app @ $device';
  }

  @override
  String msPrefsNotSaved(String why) {
    return 'Preferences weren\'t saved: $why';
  }

  @override
  String get msNew => 'New';

  @override
  String get msRestore => 'Restore';

  @override
  String get msNoTermWindow => 'No terminal window is available on this device';

  @override
  String get msRestoringTerm => 'Restoring terminals…';

  @override
  String msRestored(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Restored $count terminals',
      one: 'Restored 1 terminal',
    );
    return '$_temp0';
  }

  @override
  String get msLatestWhy => 'It picked up the latest conversation in this folder, which may not be the one you had.';

  @override
  String msSomeLatestWhy(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count of them',
      one: 'One of them',
    );
    return '$_temp0 picked up the latest conversation in its folder, which may not be the one you had.';
  }

  @override
  String get msTooOldPark => 'rApp on this device is too old to hide terminals';

  @override
  String msParked(String name) {
    return 'Hid $name';
  }

  @override
  String get msResumingTerm => 'Bringing the terminal back…';

  @override
  String msResumed(String name) {
    return 'Brought back $name';
  }

  @override
  String get msTermStillOpen => 'This terminal is still open';

  @override
  String get msTooOldResume => 'rApp on this device is too old to bring terminals back';

  @override
  String get msNoTermWindowInstall => 'No terminal window is available on this device. Install a terminal app and log in to its desktop, then try again.';

  @override
  String get msNewingTermWait => 'Opening a new terminal. One moment.';

  @override
  String get msTerminalApp => 'Terminal';

  @override
  String msDialogNamed(String text) {
    return 'a system dialog \"$text\"';
  }

  @override
  String get msDialogAccessibility => 'an Accessibility permission prompt';

  @override
  String get msDialogOpenCheck => 'a security check before opening';

  @override
  String get msDialogPassword => 'a password prompt';

  @override
  String get msDialogSystem => 'a system dialog';

  @override
  String get msRetry => 'Retry';

  @override
  String get msTryOtherTermApp => 'Try another terminal app';

  @override
  String get msSeeDiag => 'See diagnosis';

  @override
  String msSwitchedTermApp(String app) {
    return 'Trying again in $app';
  }

  @override
  String get msOtherScreenTip => 'If it isn\'t on this screen, try another one.';

  @override
  String get msSwitchedDesktopTip => 'Switched to its desktop. If it isn\'t on this screen, try another one.';

  @override
  String get msSwitchedDesktop => 'Switched to its desktop.';

  @override
  String msInsteadLocal(String app) {
    return 'rApp can\'t control $app, so this one opened in Terminal. To use $app, turn on $app under rApp in System Settings › Privacy & Security › Automation.';
  }

  @override
  String msInsteadRemote(String app) {
    return 'rApp can\'t control $app, so this one opened in Terminal. To use $app, turn on $app under rApp in System Settings › Privacy & Security › Automation on that Mac.';
  }

  @override
  String msWaitedSecs(int secs) {
    return ' (waited $secs s)';
  }

  @override
  String get msNewTermStuck => 'The new terminal hasn\'t opened yet, and it\'s not clear where it\'s stuck';

  @override
  String msNewTermStuckSecs(int secs) {
    return 'The new terminal still hasn\'t opened after $secs s, and it\'s not clear where it\'s stuck';
  }

  @override
  String get msThisMac => 'this Mac';

  @override
  String get msThatMac => 'that Mac';

  @override
  String msAutomationIn(String mac) {
    return 'in System Settings › Privacy & Security › Automation on $mac';
  }

  @override
  String msDialogLocalAllow(String what) {
    return 'The new terminal is blocked by $what on the screen. Click Allow, then try again.';
  }

  @override
  String msDialogLocalHandle(String what) {
    return 'The new terminal is blocked by $what on the screen. Deal with it, then try again.';
  }

  @override
  String msDialogRemoteAllow(String what) {
    return 'The new terminal is blocked by $what on the remote Mac. Click Allow on that Mac\'s desktop, then open a new one.';
  }

  @override
  String msDialogRemoteHandle(String what) {
    return 'The new terminal is blocked by $what on the remote Mac. Deal with it on that Mac\'s desktop, then open a new one.';
  }

  @override
  String get msOffScreenLocal => 'Another account is on this Mac\'s screen, so the system can\'t show its permission prompt. Log in to this account first, then open a new one.';

  @override
  String get msOffScreenRemote => 'Another account is on the remote Mac\'s screen, so the system can\'t show its permission prompt. Log in to this account on that Mac first, then open a new one.';

  @override
  String msConsentRemote(String app, String two) {
    return 'The remote Mac is asking whether \"rApp\" may control \"$app\". Click Allow on that Mac$two, then open a new one.';
  }

  @override
  String get msTwoPrompts => ' (there may be two in a row)';

  @override
  String msNotAsked(String app, String mac, String settings) {
    return 'rApp can\'t control $app yet, and no prompt came up on $mac. Turn on $app under rApp $settings.';
  }

  @override
  String msSlowApp(String app, String waited, String mac) {
    return '$app didn\'t answer in time and no window opened$waited. Try again in a moment; $mac is busy.';
  }

  @override
  String msNoAnswerPerm(String app, String waited, String mac, String settings, String also) {
    return '$app didn\'t answer and no window opened$waited. rApp still needs permission to control it on $mac. Turn on $app$also under rApp $settings.';
  }

  @override
  String get msAlsoSystemEvents => ' and System Events';

  @override
  String msMayNotControl(String mac, String app, String settings) {
    return 'rApp isn\'t allowed to control $app on $mac. Turn on $app under rApp $settings.';
  }

  @override
  String get msTermNoStart => 'The terminal app got the request, but the new terminal didn\'t start within 10 s';

  @override
  String get msLauncherNoAnswer => 'The program that opens terminals didn\'t answer within 5 s, so no window opened';

  @override
  String get msTermNoWindow => 'The terminal app didn\'t open a window';

  @override
  String get msNoDesktopLocal => 'No one is logged in to the desktop on this device, so no terminal window can open. Log in first, then open a new one.';

  @override
  String get msNoDesktopRemote => 'No one is logged in to the desktop on that device, so no terminal window can open. Log in first, then open a new one.';

  @override
  String get msTermBusy => 'A terminal on this device isn\'t answering. Try again in a moment.';

  @override
  String get msClearPartly => 'That didn\'t work, and only some may have been cleared. Try again.';

  @override
  String msServiceUnreachableLocal(String waited) {
    return 'Couldn\'t reach the rApp service on this Mac$waited, so no terminal opened';
  }

  @override
  String msDeviceUnreachable(String waited) {
    return 'Couldn\'t reach that device$waited, so no terminal opened';
  }

  @override
  String msConsentLocal(String app, String two) {
    return 'macOS is asking whether \"rApp\" may control \"$app\". Click Allow$two, then try again.';
  }

  @override
  String msConsentLocalEither(String two) {
    return 'macOS is asking whether \"rApp\" may control \"Terminal\" or \"Ghostty\". Click Allow$two, then try again.';
  }

  @override
  String get msTermWindowNotFound => 'Couldn\'t find this terminal\'s window';

  @override
  String get msNoTermControl => 'rApp isn\'t allowed to control the terminal app. Turn on Terminal or Ghostty under rApp in System Settings › Privacy & Security › Automation.';

  @override
  String msBeside(String name) {
    return 'Next to \"$name\"';
  }

  @override
  String get msTooOldEnd => 'rApp on this device is too old to end terminals';

  @override
  String msQuitRunning(String name, String doing) {
    return '$name is still running ($doing). Quitting stops it.';
  }

  @override
  String msDoingSaid(String doing, String msg) {
    return '$doing: $msg';
  }

  @override
  String msQuitStream(String device, String name) {
    return 'Quitting only stops the stream here and closes this card. $name on $device keeps running, and anything unsaved stays there.';
  }

  @override
  String msQuitDone(String name) {
    return 'Quit $name';
  }

  @override
  String get msLocalServiceDown => 'The local service isn\'t running';

  @override
  String msQuitFailed(String why) {
    return 'Couldn\'t quit: $why';
  }

  @override
  String get msNotConnectedRetry => 'Not connected to the device. Try again once it connects.';

  @override
  String get msRiskOn => 'Marked as external risk';

  @override
  String get msRiskOff => 'External risk mark removed';

  @override
  String get msRiskTooOld => 'rApp on this device is too old for external risk. Update it first.';

  @override
  String msRiskOnFailed(String why) {
    return 'Couldn\'t mark as external risk: $why';
  }

  @override
  String msRiskOffFailed(String why) {
    return 'Couldn\'t remove the external risk mark: $why';
  }

  @override
  String get msAdoptClose => 'Closing the window brings it right back. To end it, use Quit.';

  @override
  String msCellRemoved(String n) {
    return 'Removed cell $n';
  }

  @override
  String msHandedTo(String name) {
    return 'Handed to $name';
  }

  @override
  String get msTakenBack => 'Taken back from Host';

  @override
  String get msAdoptTooOld => 'Update this device first';

  @override
  String get msAdoptNoHost => 'This device\'s Host isn\'t on duty';

  @override
  String get msAdoptFull => 'That device runs an older rApp: its Host looks after 8 handed-over terminals at most. Update that device, or take one back.';

  @override
  String get msAdoptCrew => 'Host runs this terminal, so it can\'t be taken back from inside itself';

  @override
  String get msAdoptGone => 'This terminal is gone';

  @override
  String msAdoptFailed(String why) {
    return 'Couldn\'t hand it to Host: $why';
  }

  @override
  String msTakeBackFailed(String why) {
    return 'Couldn\'t take it back: $why';
  }

  @override
  String get msBadTermName => 'The name can\'t be empty or have control characters, and can be at most 64 characters';

  @override
  String msSwitchedTo(String app) {
    return 'Switched to $app';
  }

  @override
  String msMarkInputTap(String app) {
    return 'Click the input box in $app\'s main window (click outside the picture to cancel)';
  }

  @override
  String get msInputMarked => 'Input area marked. rApp clicks it before sending.';

  @override
  String get msInputMarkCleared => 'Input area mark cleared';

  @override
  String get msUnhideWindows => 'Windows like this won\'t be hidden anymore';

  @override
  String msSavedDefaultFor(String app) {
    return 'Saved as the default for $app';
  }

  @override
  String msSecretUnreadable(String store) {
    return 'Couldn\'t read $store. Enter the system password by hand.';
  }

  @override
  String get msOpenAppFirst => 'Open an app or the desktop on this computer first';

  @override
  String get msNotLocked => 'A isn\'t locked, so the password wasn\'t entered';

  @override
  String get msCheckingLock => 'Checking whether the remote computer is locked';

  @override
  String get msPasswordTooLong => 'Password too long (at most 1024 bytes)';

  @override
  String msPasswordSentNotSaved(String store) {
    return 'Password sent, but it couldn\'t be saved to $store';
  }

  @override
  String msPasswordSentNotRemoved(String store) {
    return 'Password sent, but the old one couldn\'t be removed from $store';
  }

  @override
  String get msUnlockUnconfirmed => 'Unlock not confirmed yet. Check the remote lock screen or the system password.';

  @override
  String msDesktopScreens(int count) {
    return 'Desktop ($count screens)';
  }

  @override
  String msDesktopScreenN(int n) {
    return 'Desktop · Screen $n';
  }

  @override
  String get msEnterSystemPassword => 'Enter system password';

  @override
  String get msDeviceOwner => 'device owner';

  @override
  String get msSeeScreen => 'See the screen';

  @override
  String msSeeDesktopOf(String owner) {
    return 'See $owner\'s desktop';
  }

  @override
  String msScreenNeedsComponent(String label) {
    return 'The screen shows $label. Install the system component to see it.';
  }

  @override
  String msScreenIs(String label) {
    return 'Screen: $label';
  }

  @override
  String get msNeedScreenInstall => 'Install the system component first: sudo rapp screen install';

  @override
  String msLoginWindowFailed(String why) {
    return 'Couldn\'t open the login window: $why';
  }

  @override
  String msNoPicture(String owner) {
    return 'Didn\'t get the picture on the screen. $owner is still running.';
  }

  @override
  String get msLoginWindowNoRecord => 'The login window hasn\'t let rApp record the screen yet';

  @override
  String msAccountNoRecord(String account) {
    return '$account hasn\'t let rApp record the screen yet. Allow it once in that account.';
  }

  @override
  String get msAnotherAccount => 'Another account';

  @override
  String msReconnecting(String name) {
    return 'Reconnecting $name…';
  }

  @override
  String msReconnectFailed(String name, String why) {
    return 'Couldn\'t connect to $name: $why';
  }

  @override
  String msReconnected(String name) {
    return 'Reconnected $name';
  }

  @override
  String msReconnectedVia(String name, String path) {
    return 'Reconnected $name · $path';
  }

  @override
  String get msOpenAtHome => 'Opens in this computer\'s home folder';

  @override
  String get msOpenTermHere => 'Open a terminal on this computer';

  @override
  String get msDoubaoPasteDenied => 'Doubao\'s words weren\'t sent. Allow rApp in Settings: Privacy & Security → Paste from Other Apps.';

  @override
  String get msPasteAskTip => 'Tired of being asked every time? Allow rApp in Settings: Privacy & Security → Paste from Other Apps.';

  @override
  String msLlmNotSaved(String why) {
    return 'The LLM endpoint wasn\'t saved: $why';
  }

  @override
  String get msOpening => 'Opening…';

  @override
  String msLayoutCopy(String name) {
    return '$name copy';
  }

  @override
  String get msFreeZone => 'Free zone';

  @override
  String get msAll => 'All';

  @override
  String get msNotOpenedOffline => 'Not open, device offline';

  @override
  String msNotOpenedHere(String why) {
    return 'Not open on this device, $why';
  }

  @override
  String msDisconnectedWhy(String why) {
    return 'Disconnected: $why';
  }

  @override
  String msWorkspaceNotSaved(String why) {
    return 'Projects and favorites weren\'t saved: $why';
  }

  @override
  String get msUnsupported => 'Not supported';

  @override
  String get msRemoteGoneNoCopy => 'Remote disconnected, can\'t copy';

  @override
  String get msBeforeReconnectNoCopy => 'From before reconnecting, can\'t copy';

  @override
  String get msLocalCopyGone => 'The copy on this device is gone';

  @override
  String get msClipTooOld => 'Too old. The remote no longer keeps it.';

  @override
  String msPinFailed(String why) {
    return 'Couldn\'t pin: $why';
  }

  @override
  String msFileGone(String name) {
    return 'File is gone: $name';
  }

  @override
  String get msNoAppToOpen => 'No app can open it';

  @override
  String get msNotOpened => 'Didn\'t open';

  @override
  String get msRemoteInUse => 'Another device is controlling the remote computer';

  @override
  String msRemoteInUseBy(String by) {
    return '$by is controlling the remote computer';
  }

  @override
  String msEndedRemoteQuit(String app) {
    return '$app ended: the remote computer closed the app';
  }

  @override
  String msEndedLinkLost(String app) {
    return '$app ended unexpectedly: the connection dropped';
  }

  @override
  String msEndedNoGui(String app) {
    return '$app ended unexpectedly: this device didn\'t join the session';
  }

  @override
  String msEndedWhy(String app, String why) {
    return '$app ended unexpectedly: $why';
  }

  @override
  String get msTermResetDone => 'Window reset';

  @override
  String get msParkNoAnswer => 'The terminal isn\'t answering. Try again later.';

  @override
  String get wsLoadProblem => 'Couldn\'t read your projects and favorites, so they start empty';

  @override
  String get wsLoadOldProblem => 'Couldn\'t read your projects and favorites, so the ones saved before the update are in use for now';

  @override
  String get sidePanelTabSessions => 'Sessions';

  @override
  String get sidePanelTabDevices => 'Devices';

  @override
  String get sidePanelTabProjects => 'Projects';

  @override
  String get sidePanelTabResources => 'Resources';

  @override
  String get sidePanelClosePanel => 'Hide panel';

  @override
  String get sidePanelDevicesFirst => 'Devices first';

  @override
  String get sidePanelProjectsFirst => 'Projects first';

  @override
  String get sidePanelStartFullscreen => 'Start in full screen';

  @override
  String get sidePanelAutoSaveTraffic => 'Use less data on a poor network';

  @override
  String get sidePanelInputHistory => 'Keep what I send from the writing panel';

  @override
  String get sidePanelInputHistoryNote => 'Saved in inputs/ in the data folder and synced to all your devices';

  @override
  String get sidePanelNeedsLog => 'Keep a log of alerts and what I did';

  @override
  String get sidePanelNeedsLogNote => 'What showed up in “Needs you” and how you handled it. Saved in needs-log/ in the data folder, on this device only';

  @override
  String get sidePanelTermHistory => 'Keep terminal history';

  @override
  String get sidePanelTermHistoryNote => 'Terminals on this computer: what you said, and the screen each time a program stopped. Kept on this computer only';

  @override
  String get sidePanelImeIntent => 'Switch to Chinese input when the writing panel opens, and back to English on the screen';

  @override
  String get sidePanelRime => 'Use the built-in input method with a physical keyboard';

  @override
  String get sidePanelRimeNote => 'Rime Ice pinyin; suggestions show on the line under the text';

  @override
  String get sidePanelPhrases => 'Phrases';

  @override
  String sidePanelPhraseCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count phrases',
      one: '1 phrase',
    );
    return '$_temp0';
  }

  @override
  String get sidePanelOff => 'Off';

  @override
  String get sidePanelCommands => 'Commands';

  @override
  String sidePanelCmdCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count commands',
      one: '1 command',
    );
    return '$_temp0';
  }

  @override
  String get sidePanelKeyboardLayout => 'Keyboard layout';

  @override
  String get sidePanelComponents => 'Components';

  @override
  String get sidePanelDictationDirect => 'Send Doubao dictation straight to the remote computer';

  @override
  String get sidePanelDictationDirectNote => 'Talk with the Doubao keyboard while you watch the remote screen, and the text goes straight over. Return works as “Return and hide”';

  @override
  String get sidePanelBuiltinVoice => 'Built-in voice input';

  @override
  String get sidePanelBuiltinVoiceNoteIme => 'This computer has a voice input method, so this is off at first. Turn it on for “Hold to talk” and the voice shortcut';

  @override
  String get sidePanelBuiltinVoiceNote => '“Hold to talk” and the voice shortcut';

  @override
  String get sidePanelVoiceAiTidy => 'Let AI tidy long dictation first';

  @override
  String get sidePanelVoiceAiTidyNote => 'Over 10 characters, it goes through your LLM endpoint before it’s sent';

  @override
  String get sidePanelVoiceTidyModeNote => 'Messages to chat apps are tidied “For people” (your tone kept, no bullet points); everything else “As a prompt”. Tap the purpose on the tidy bubble to change it';

  @override
  String get sidePanelResetDefault => 'Restore default';

  @override
  String get sidePanelVoiceAiThink => 'Let AI think before it tidies';

  @override
  String get sidePanelVoiceAiThinkNote => 'Better with new terms; text shows up 1–2 s later';

  @override
  String get sidePanelTrust => 'Auto-approve';

  @override
  String get sidePanelLicenses => 'Open source licenses';

  @override
  String get sidePanelVoiceHotkey => 'Voice shortcut';

  @override
  String get sidePanelPressHotkey => 'Press the shortcut… (Esc to cancel)';

  @override
  String get sidePanelChange => 'Change';

  @override
  String get sidePanelTurnOff => 'Turn off';

  @override
  String get sidePanelLinuxVoiceNote => 'Recognized on this device · about a 142 MB model downloads the first time';

  @override
  String get sidePanelKeyNotAllowed => 'That key can’t be used';

  @override
  String get sidePanelSameAsVoiceHotkey => 'The voice shortcut already uses it';

  @override
  String get sidePanelComposerHotkey => 'Writing panel shortcut';

  @override
  String get sidePanelComposerHotkeyNote => 'Opens the writing panel, and moves the cursor between the panel and the screen';

  @override
  String get voiceLearnedTitle => 'Words learned from your voice';

  @override
  String get voiceLearnedNone => 'None yet';

  @override
  String get voiceEngineXasr => 'X-ASR offline';

  @override
  String get voiceEngineWx => 'WeChat offline';

  @override
  String get voiceEngineSystem => 'System';

  @override
  String get voiceEngineWhisper => 'Whisper on device';

  @override
  String get voiceEngineUnavailable => 'Not available';

  @override
  String get voiceEngineModelWhisper => 'Whisper model';

  @override
  String get voiceEngineModelXasr => 'X-ASR model';

  @override
  String get voiceEngineModelWx => 'WeChat model';

  @override
  String voiceEngineSize(String mb) {
    return ' (about $mb MB)';
  }

  @override
  String voiceEngineReady(String model) {
    return '$model is ready';
  }

  @override
  String voiceEngineXasrMissing(String size) {
    return 'You can download the X-ASR offline model$size. Speech is recognized on this device, and recordings aren’t uploaded';
  }

  @override
  String voiceEngineWhisperMissing(String model, String size) {
    return '$model isn’t downloaded$size. It also downloads the first time you hold to talk';
  }

  @override
  String voiceEngineWxMissing(String model, String size) {
    return '$model isn’t downloaded$size. Once it is, rApp switches to WeChat offline recognition';
  }

  @override
  String voiceEngineProgressOf(String received, String total) {
    return ' ($received / $total MB)';
  }

  @override
  String voiceEngineDownloading(String model, int pct, String of) {
    return 'Downloading $model $pct%$of';
  }

  @override
  String voiceEngineUnpacking(String model) {
    return '$model downloaded, unpacking';
  }

  @override
  String voiceEngineLoading(String model) {
    return 'Loading $model';
  }

  @override
  String voiceEngineUnsupported(String model) {
    return 'This device can’t run $model';
  }

  @override
  String voiceEngineDiskShortSize(String model, String mb) {
    return 'Not enough space. $model needs about $mb MB';
  }

  @override
  String voiceEngineDiskShort(String model) {
    return 'Not enough space to download $model';
  }

  @override
  String voiceEngineFailedLoad(String model) {
    return '$model didn’t load. Tap Retry to download it again';
  }

  @override
  String voiceEngineFailedWifi(String model) {
    return '$model downloads only on Wi-Fi. Connect to Wi-Fi, then tap Retry';
  }

  @override
  String voiceEngineFailedNetwork(String model) {
    return '$model didn’t download: no network';
  }

  @override
  String voiceEngineFailedStopped(String model) {
    return '$model didn’t finish downloading. Tap Retry to go on';
  }

  @override
  String voiceEngineFailedCheck(String model) {
    return '$model didn’t download: the file is incomplete';
  }

  @override
  String voiceEngineFailedUnpack(String model) {
    return '$model didn’t download: it couldn’t be unpacked';
  }

  @override
  String voiceEngineFailedDisk(String model) {
    return '$model didn’t download: not enough space to save it';
  }

  @override
  String voiceEngineFailed(String model) {
    return '$model didn’t download';
  }

  @override
  String get voiceEngineIsolationOn => '“Voice Isolation” is on. It turns down the voices around you';

  @override
  String get voiceEngineIsolationHint => 'People talking nearby? Pick “Voice Isolation” in Mic Mode';

  @override
  String get voiceEngineDownloadTitle => 'Download the offline speech model?';

  @override
  String voiceEngineDownloadBody(String mb) {
    return 'The X-ASR speech model for Chinese and English, about $mb MB. Once downloaded, speech is recognized on this device, and recordings aren’t uploaded.\n\nThe model is made by the X-ASR project and converted by the sherpa-onnx project, used under the Apache-2.0 license. It isn’t part of the rApp installer.\n\nrapphub.com sends you to GitHub or ModelScope depending on your region, and checks afterwards that the file is the original.';
  }

  @override
  String get voiceEngineDownloadIos => 'You can lock the screen or switch to another app, and the download keeps going. Come back to rApp to unpack it.';

  @override
  String get voiceEngineDownload => 'Download';

  @override
  String get voiceEngineRetry => 'Retry';

  @override
  String get voiceEngineDelete => 'Delete';

  @override
  String get voiceEngineDeleteTitle => 'Delete the offline speech model?';

  @override
  String get voiceEngineDeleteBody => 'System recognition is used after that. To use the model again, you’ll download it again.';

  @override
  String get voiceEngineMicMode => 'Mic Mode';

  @override
  String get voiceEngineTitle => 'Speech recognition';

  @override
  String get voiceEngineNone => 'This device has no Chinese speech recognition';

  @override
  String get noLockLabel => 'Don’t lock';

  @override
  String get noLockOffHint => 'When no one is connected, the screen turns off and locks as System Settings say';

  @override
  String get noLockHeld => 'Stays awake and won’t lock on its own';

  @override
  String get noLockLid => 'Closing the laptop lid still puts it to sleep';

  @override
  String get noLockRetrying => 'Couldn’t keep it awake. Trying again';

  @override
  String get noLockNotSupported => 'This device’s setting can’t be changed';

  @override
  String get serviceBarRetry => 'Retry';

  @override
  String serviceBarMarkTip(String service) {
    return 'Can’t reach $service. Tap to see more';
  }

  @override
  String serviceBarTrayLine(String services) {
    return '⚠ Can’t reach $services';
  }

  @override
  String get serviceBarListSeparator => ', ';

  @override
  String get serviceFeedRelayOutEffect => 'Port forwarding and reading other devices’ ports don’t work for now. Remote desktop and terminals work as usual';

  @override
  String get netMarkerStrong => 'Strong';

  @override
  String get netMarkerOk => 'Fair';

  @override
  String get netMarkerWeak => 'Weak';

  @override
  String get netMarkerDown => 'Disconnected';

  @override
  String get netMarkerThisNetwork => 'This device’s network';

  @override
  String netMarkerRelay(int ms) {
    return 'Relay ${ms}ms';
  }

  @override
  String netMarkerLoss(int percent) {
    return 'Packet loss $percent%';
  }

  @override
  String netMarkerNotRelayed(String route) {
    return 'This session goes over $route, not through the relay';
  }

  @override
  String get offlineBarStop => 'Stop';

  @override
  String get offlineBarReconnect => 'Reconnect';

  @override
  String get topBarPanel => 'Panel';

  @override
  String get topBarBack => 'Back';

  @override
  String get topBarForward => 'Forward';

  @override
  String get topBarPhoneLayout => 'Phone layout';

  @override
  String get topBarExitFullscreen => 'Exit full screen';

  @override
  String get topBarEnterFullscreen => 'Full screen';

  @override
  String get topBarDetachInLayout => 'Can’t detach while it’s in a layout';

  @override
  String get topBarNoSession => 'No session selected';

  @override
  String get topBarOverview => 'Overview';

  @override
  String topBarSessionLabel(String title, String status, String sub) {
    return '$title, $status, $sub';
  }

  @override
  String get unlockTitle => 'Enter system password';

  @override
  String unlockPrompt(String name) {
    return 'Enter the system password of the remote computer $name';
  }

  @override
  String get unlockPasswordOrPin => 'Password or PIN';

  @override
  String get unlockSystemPassword => 'System password';

  @override
  String get unlockRememberThisRun => 'Remember password until rApp quits';

  @override
  String get unlockRemember => 'Remember password';

  @override
  String get unlockAutoEnter => 'Enter it automatically when connected';

  @override
  String get unlockForget => 'Forget password';

  @override
  String unlockReadFailed(String store) {
    return 'Couldn’t read $store. You can type the password';
  }

  @override
  String unlockForgetFailed(String store) {
    return 'Couldn’t delete the password from $store. Try again';
  }

  @override
  String get unlockTooLong => 'Password is too long (1024 bytes at most)';

  @override
  String passwordTitle(String device) {
    return 'Enter the password for $device';
  }

  @override
  String get passwordLabel => 'Password';

  @override
  String get passwordOk => 'OK';

  @override
  String get stateServiceLabel => 'Center service';

  @override
  String get stateServiceThisDevice => 'this device';

  @override
  String get stateServiceSecondTitle => 'There’s already a center service';

  @override
  String stateServiceSecondBody(String where) {
    return 'A center service is already on at $where. With a second one, devices may connect to different ones, and settings and sync won’t match.\n\nOne is usually enough.';
  }

  @override
  String get stateServiceTurnOnAnyway => 'Turn on anyway';

  @override
  String stateServiceOnFailed(String error) {
    return 'Couldn’t turn it on: $error';
  }

  @override
  String stateServiceOffFailed(String error) {
    return 'Couldn’t turn it off: $error';
  }

  @override
  String stateServiceRunning(String port) {
    return 'Running on port $port';
  }

  @override
  String get stateServiceStarting => 'Starting';

  @override
  String stateServiceElsewhere(String where) {
    return 'One is already on at $where';
  }

  @override
  String get qrScanHint => 'Point at the QR code in rApp on your computer';

  @override
  String get qrScanCameraDenied => 'rApp can’t use the camera. Turn it on in Settings. Or paste a connect string, or type the ID and password';

  @override
  String get qrScanNoCamera => 'The camera won’t open. Paste a connect string, or type the ID and password';

  @override
  String otherFoldCount(int count) {
    return 'Others $count';
  }

  @override
  String waitCardSeconds(int seconds) {
    String _temp0 = intl.Intl.pluralLogic(
      seconds,
      locale: localeName,
      other: '$seconds seconds',
      one: '1 second',
    );
    return '$_temp0';
  }

  @override
  String get waitCardUnderMinute => 'Under a minute';

  @override
  String waitCardMinutes(int minutes) {
    String _temp0 = intl.Intl.pluralLogic(
      minutes,
      locale: localeName,
      other: '$minutes minutes',
      one: '1 minute',
    );
    return '$_temp0';
  }

  @override
  String waitCardCancelCount(int count) {
    return 'Cancel all $count';
  }

  @override
  String get waitsCancelled => 'Cancelled';

  @override
  String waitsQueued(int count) {
    return '$count more in line';
  }

  @override
  String waitsOthers(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count other things waiting',
      one: '1 other thing waiting',
    );
    return '$_temp0';
  }

  @override
  String cardFolder(String path) {
    return 'Folder: $path';
  }

  @override
  String cardAlwaysAsk(String rule) {
    return 'Always ask: $rule';
  }

  @override
  String cardKinds(String kinds) {
    return 'Kind: $kinds';
  }

  @override
  String get cardKindSeparator => ', ';

  @override
  String get cardUnknownCommand => 'unrecognized command';

  @override
  String cardSays(String who, String note) {
    return '$who says: $note';
  }

  @override
  String cardSaysQuoted(String who, String note) {
    return '$who says: “$note”';
  }

  @override
  String cardNoReason(String who) {
    return '$who didn’t say why';
  }

  @override
  String cardOpinion(String who, String text) {
    return '$who’s view: $text';
  }

  @override
  String cardRappAsks(String question) {
    return 'rapp asks: $question';
  }

  @override
  String get riskWord => 'External risk';

  @override
  String get riskRoundWord => 'Handling outside messages';

  @override
  String get riskCardLine => 'Programs here can only message the Host. Other rapp commands are blocked.';

  @override
  String get riskRoundLine => 'This round, opening a terminal or sending to one needs your OK';

  @override
  String riskBarLabel(String mark, String line) {
    return '$mark, $line';
  }

  @override
  String get riskOffQuestion => 'Remove external risk?\nPrograms in this terminal will be able to use rapp commands again.';

  @override
  String get riskOff => 'Remove external risk';

  @override
  String get riskOn => 'Mark as external risk';

  @override
  String get riskKeep => 'Keep';

  @override
  String get ruleSnackUndo => 'Undo';

  @override
  String get starRemove => 'Remove star';

  @override
  String get starAdd => 'Star';

  @override
  String tabChipClose(String label) {
    return 'Close $label';
  }

  @override
  String get modelMarkPricey => '\$';

  @override
  String get stageCopyCommand => 'Copy command';

  @override
  String get stageHandleOnDesktop => 'Handle it in the desktop session';

  @override
  String get stageDismissIt => 'Close it';

  @override
  String get stageOpen => 'Open';

  @override
  String get stageCloseNotice => 'Close notice';

  @override
  String get needsYouCountNone => 'Needs you: nothing';

  @override
  String needsYouCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count items',
      one: '1 item',
    );
    return 'Needs you: $_temp0';
  }

  @override
  String needsYouIgnoredCount(int count) {
    return 'Ignored $count';
  }

  @override
  String get needsYouNothing => 'Nothing needs you right now';

  @override
  String get needsYouShowDevice => 'Show this device';

  @override
  String get needsYouOpenComponents => 'Open this device’s components';

  @override
  String get needsYouSeeOverview => 'See it on Overview';

  @override
  String get needsYouOpenHostSettings => 'Open Host settings';

  @override
  String get needsYouChangePassword => 'Change password';

  @override
  String get needsYouGoToSession => 'Go to this session';

  @override
  String needsYouRowLabel(String text, String where) {
    return '$text, $where';
  }

  @override
  String get needsYouShowOriginal => 'Show original';

  @override
  String get needsYouNoThanks => 'No thanks';

  @override
  String get needsYouReject => 'Decline';

  @override
  String get needsYouTakeLook => 'Take a look';

  @override
  String get needsYouOpen => 'Open';

  @override
  String get needsYouLook => 'Look';

  @override
  String get needsYouReopen => 'Reopen';

  @override
  String get needsYouView => 'View';

  @override
  String get needsYouFindCause => 'Find the cause';

  @override
  String get needsYouAllowed => 'Allowed';

  @override
  String get needsYouAllow => 'Allow';

  @override
  String get needsYouDenied => 'Denied';

  @override
  String get needsYouIgnore => 'Ignore';

  @override
  String get needsYouMuted => 'This kind is muted';

  @override
  String get needsYouMute => 'Don’t remind me of this kind';

  @override
  String get needsYouRestore => 'Restore';

  @override
  String needsYouRiskLine(String word, String why) {
    return '$word: $why';
  }

  @override
  String get ovModelFilterWaiting => 'waiting or disconnected';

  @override
  String get ovModelFilterBusy => 'busy';

  @override
  String get ovModelFilterStreaming => 'streaming';

  @override
  String get ovModelRelayCut => 'Can’t reach the relay';

  @override
  String get ovModelRevoked => 'Revoked';

  @override
  String get ovModelFolded => 'Not connected';

  @override
  String get ovModelThisDevice => 'This device';

  @override
  String get ovModelOnline => 'Online';

  @override
  String get ovModelThisDeviceOnline => 'This device · Online';

  @override
  String get ovModelConnecting => 'Connecting';

  @override
  String get ovModelOffline => 'Offline';

  @override
  String ovModelWindows(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count windows',
      one: '1 window',
    );
    return '$_temp0';
  }

  @override
  String get overviewFreeZone => 'Free zone';

  @override
  String overviewOtherProjects(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count other projects',
      one: '1 other project',
    );
    return '$_temp0';
  }

  @override
  String get overviewCanvas => 'Canvas';

  @override
  String overviewSessions(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count sessions',
      one: '1 session',
    );
    return '$_temp0';
  }

  @override
  String get overviewWaiting => 'Waiting on you';

  @override
  String overviewDisconnected(int count) {
    return '$count disconnected';
  }

  @override
  String get overviewBusyIdle => 'Busy/Idle';

  @override
  String overviewConnecting(int count) {
    return '$count connecting';
  }

  @override
  String get overviewDevicesBusyOnline => 'Devices busy/online';

  @override
  String overviewDeviceTotal(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count devices',
      one: '1 device',
    );
    return '$_temp0 in all';
  }

  @override
  String overviewHeadroom(String headroom) {
    return 'Headroom $headroom';
  }

  @override
  String get overviewAlertSeparator => '; ';

  @override
  String get overviewComputeToday => 'AI work today';

  @override
  String get overviewTraffic => 'Traffic';

  @override
  String overviewFilterLine(String filter, int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count sessions',
      one: '1 session',
    );
    return 'Only $filter · $_temp0';
  }

  @override
  String overviewFilterEmpty(String filter) {
    return 'No $filter sessions right now';
  }

  @override
  String get overviewClearFilter => '✕ Clear';

  @override
  String overviewMoreCount(int count) {
    return '$count more';
  }

  @override
  String get overviewThisDeviceBadge => 'Here';

  @override
  String overviewExpandLabel(String name, String state) {
    return 'Open $name, $state';
  }

  @override
  String overviewFoldName(String name) {
    return 'Collapse $name';
  }

  @override
  String get overviewNoApps => 'No apps open';

  @override
  String get overviewReconnect => 'Reconnect';

  @override
  String get overviewRename => 'Rename…';

  @override
  String get overviewComponents => 'Components…';

  @override
  String get overviewTermApps => 'Terminal apps…';

  @override
  String get overviewFold => 'Collapse';

  @override
  String get overviewExpand => 'Expand';

  @override
  String overviewWakeHost(String name) {
    return 'Wake $name';
  }

  @override
  String overviewHostStarting(String name) {
    return '$name is starting · Start work now';
  }

  @override
  String overviewHostFailed(String name) {
    return '$name didn’t start · Open settings';
  }

  @override
  String overviewColumnMenu(String name) {
    return '$name menu';
  }

  @override
  String overviewOpenAppsLabel(String name) {
    return 'Open app, $name';
  }

  @override
  String get overviewOpenApps => 'Open app';

  @override
  String get whoTitle => 'Directory';

  @override
  String whoRunsInTerm(String name) {
    return 'terminal “$name”';
  }

  @override
  String whoRunsInApp(String name) {
    return 'app “$name”';
  }

  @override
  String get whoCenterTooOld => 'The center service is too old to have a directory. Update the computer that runs it first.';

  @override
  String get whoNoCenter => 'Not using a center service';

  @override
  String get whoCenterUnreachable => 'Can’t reach the center service';

  @override
  String get whoLoading => 'Reading the directory…';

  @override
  String whoAsOf(String time) {
    return 'Directory as of $time';
  }

  @override
  String get whoEmpty => 'The directory is empty. No Host has written to it yet.';

  @override
  String whoDeviceTitle(String device) {
    return 'Device $device';
  }

  @override
  String get whoNoHost => 'No Host on this device';

  @override
  String whoScope(String scope) {
    return 'Scope: $scope';
  }

  @override
  String whoNote(String note) {
    return 'Note: $note';
  }

  @override
  String get whoDutiesNone => 'Duties: none yet';

  @override
  String get whoDuties => 'Duties:';

  @override
  String get whoServicesNone => 'Services: none yet';

  @override
  String get whoServices => 'Services:';

  @override
  String get whoUp => 'running';

  @override
  String get whoDown => 'stopped';

  @override
  String get whoNeverChecked => 'never checked';

  @override
  String whoUncheckedHours(String state, int hours) {
    String _temp0 = intl.Intl.pluralLogic(
      hours,
      locale: localeName,
      other: '$hours hours',
      one: '1 hour',
    );
    return '$state · not checked for $_temp0';
  }

  @override
  String whoUncheckedDays(String state, int days) {
    String _temp0 = intl.Intl.pluralLogic(
      days,
      locale: localeName,
      other: '$days days',
      one: '1 day',
    );
    return '$state · not checked for $_temp0';
  }

  @override
  String whoCheckedAt(String state, String time) {
    return '$state · checked $time';
  }

  @override
  String whoDoes(String text) {
    return 'What it does: $text';
  }

  @override
  String whoInput(String text) {
    return 'Give it: $text';
  }

  @override
  String whoOutput(String text) {
    return 'Gives back: $text';
  }

  @override
  String get whoAsksOwner => 'Asks you first every time';

  @override
  String projectsNoMembers(String name) {
    return '$name: no members';
  }

  @override
  String projectsOpening(int count) {
    return 'opening $count';
  }

  @override
  String projectsSkippedOffline(String device, int count) {
    return '$device is offline, skipped $count';
  }

  @override
  String projectsSkippedFolded(String device, int count) {
    return '$device is folded, skipped $count';
  }

  @override
  String get projectsAllOpen => 'all open already';

  @override
  String projectsHint(String name, String parts) {
    return '$name: $parts';
  }

  @override
  String get projectsHintSep => '; ';

  @override
  String projectsEndNone(String name) {
    return '$name: no sessions to end';
  }

  @override
  String projectsEnding(String name, int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count sessions',
      one: '1 session',
    );
    return '$name: ending $_temp0';
  }

  @override
  String projectsEndingShared(String name, int count, int shared) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count sessions',
      one: '1 session',
    );
    return '$name: ending $_temp0, $shared of them also in another project';
  }

  @override
  String projectsAndOthers(String name) {
    return '$name and more';
  }

  @override
  String projectsLeftMinutes(int minutes) {
    String _temp0 = intl.Intl.pluralLogic(
      minutes,
      locale: localeName,
      other: '$minutes minutes',
      one: '1 minute',
    );
    return 'Left $_temp0 ago';
  }

  @override
  String projectsLeftHours(int hours) {
    String _temp0 = intl.Intl.pluralLogic(
      hours,
      locale: localeName,
      other: '$hours hours',
      one: '1 hour',
    );
    return 'Left $_temp0 ago';
  }

  @override
  String projectsLeftDays(int days) {
    String _temp0 = intl.Intl.pluralLogic(
      days,
      locale: localeName,
      other: '$days days',
      one: '1 day',
    );
    return 'Left $_temp0 ago';
  }

  @override
  String projectsCueNeeds(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count need you',
      one: '1 needs you',
    );
    return '$_temp0';
  }

  @override
  String projectsCueDisconnected(int count) {
    return '$count disconnected';
  }

  @override
  String projectsCueSince(String time, String changes) {
    return '$time · since then: $changes';
  }

  @override
  String get projectsListSep => ', ';

  @override
  String projectsTabDeleted(String name) {
    return 'Deleted “$name”';
  }

  @override
  String get projectsTabUndo => 'Undo';

  @override
  String get projectsTabSaveAsProject => 'Save as project';

  @override
  String get projectsTabNewProject => 'New project';

  @override
  String get projectsTabMinTierTitle => 'Minimum model tier';

  @override
  String get projectsTabAnyTier => 'Any';

  @override
  String projectsTabTier(String tier) {
    return '$tier tier';
  }

  @override
  String projectsTabNameLabel(String name) {
    return 'Project name $name';
  }

  @override
  String get projectsTabSwitch => 'Switch to';

  @override
  String projectsTabSwitchTo(String name) {
    return 'Switch to $name';
  }

  @override
  String get projectsTabPin => 'Pin';

  @override
  String get projectsTabUnpin => 'Unpin';

  @override
  String projectsTabPinName(String name) {
    return 'Pin $name';
  }

  @override
  String projectsTabUnpinName(String name) {
    return 'Unpin $name';
  }

  @override
  String get projectsTabOpenAll => 'Open all';

  @override
  String get projectsTabEndAll => 'End all';

  @override
  String projectsTabMinTierIs(String tier) {
    return 'At least $tier tier…';
  }

  @override
  String get projectsTabMinTierPick => 'Minimum tier…';

  @override
  String get projectsTabDeleteProject => 'Delete project';

  @override
  String get projectsTabAddApp => 'Add app';

  @override
  String get projectsTabNote => 'Note';

  @override
  String projectsTabNoteFor(String name) {
    return 'Note for $name';
  }

  @override
  String get projectsTabRemove => 'Remove';

  @override
  String projectsTabRemoveName(String name) {
    return 'Remove $name';
  }

  @override
  String projectsTabMemberLabel(String title, String status) {
    return '$title, $status';
  }

  @override
  String get projectsTabNothingToAdd => 'No apps to add. Connect a device in “Devices” first, or set a favorite.';

  @override
  String get projectPmNone => 'No project manager yet';

  @override
  String get projectPmNoCenter => 'no center service';

  @override
  String get projectPmUnreachable => 'can’t reach the center service';

  @override
  String projectPmLine(String who) {
    return 'Project manager: $who';
  }

  @override
  String projectPmNameHere(String name) {
    return '$name (this device)';
  }

  @override
  String get projectPmNoHost => 'no Host on duty';

  @override
  String get projectPmOnline => 'online';

  @override
  String get projectPmOffline => 'offline';

  @override
  String get projectPmSep => ', ';

  @override
  String get projectPmSet => 'Set project manager';

  @override
  String get projectPmTitle => 'Project manager';

  @override
  String projectPmDialogTitle(String project) {
    return 'Project manager for $project';
  }

  @override
  String get projectPmPickHint => 'Pick a device. Its Host runs this project.';

  @override
  String get projectPmNoDevices => 'No other devices use this key yet.';

  @override
  String get projectPmRemove => 'Remove';

  @override
  String get gardenerTitle => 'Gardener';

  @override
  String get gardenerSet => 'Set gardener';

  @override
  String get gardenerDialogTitle => 'Gardener for the free zone';

  @override
  String get gardenerPickHint => 'Pick a device. Its Host looks after the free zone. There is only one at a time.';

  @override
  String gardenerLine(String who) {
    return 'Gardener: $who';
  }

  @override
  String get gardenerNone => 'No gardener yet';

  @override
  String gardenerSwitchConfirm(String next, String now) {
    return 'Make $next the gardener? $now will stop being it.';
  }

  @override
  String projectTagsMovedOut(String name, String where) {
    return '$name moved out of $where';
  }

  @override
  String get projectTagsAll => 'All projects';

  @override
  String get projectTagsNone => 'No project';

  @override
  String projectTagsCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count projects',
      one: '1 project',
    );
    return '$_temp0';
  }

  @override
  String get projectTagsNewName => 'New project name';

  @override
  String get projectTagsCreate => 'Create';

  @override
  String get projectTagsShowInMore => 'Show in ▸';

  @override
  String get projectTagsShowIn => 'Show in';

  @override
  String get projectTagsChosen => 'Chosen projects';

  @override
  String get projectTagsNew => 'New project…';

  @override
  String get projectTagsUndo => 'Undo';

  @override
  String projectEndedCount(int count) {
    return '$count ended';
  }

  @override
  String projectEndedTitle(String scope, String device) {
    return 'Restore terminals · $scope · $device';
  }

  @override
  String get projectEndedClearAll => 'Clear all';

  @override
  String get projectEndedClear => 'Clear';

  @override
  String get projectEndedResume => 'Bring back';

  @override
  String projectMenuTip(String scope) {
    return 'Overview: $scope';
  }

  @override
  String projectMenuTipOutside(String scope) {
    return 'Overview: $scope, something elsewhere needs you';
  }

  @override
  String get projectMenuSwitch => 'Switch project';

  @override
  String get pinFilesHint => 'Pinned items sync to all your devices. Unpin one and it’s removed from all of them.';

  @override
  String get pinFilesRestored => 'Pinned before';

  @override
  String get sharesBadPort => 'Port must be a number from 1 to 65535';

  @override
  String get sharesTitle => 'Ports';

  @override
  String get sharesRefresh => 'Refresh';

  @override
  String get sharesLoading => 'Loading…';

  @override
  String get sharesNone => 'No shared ports';

  @override
  String get sharesPortHint => 'Port';

  @override
  String get sharesNoteHint => 'Note (optional)';

  @override
  String get sharesShare => 'Share';

  @override
  String sharesHereIs(String local, String wanted) {
    return 'Here it’s $local ($wanted is taken)';
  }

  @override
  String sharesTakenHere(String local, String port) {
    return 'Another program is using $local here. Use localhost:$port on this device.';
  }

  @override
  String get sharesProtocol => 'Protocol';

  @override
  String get sharesAllDevices => 'All devices';

  @override
  String sharesOnly(String names) {
    return 'Only $names';
  }

  @override
  String sharesOnlyNotHere(String names) {
    return 'Only $names (not this device)';
  }

  @override
  String get sharesNamesSep => ', ';

  @override
  String get sharesNoFreeNumber => 'No free number';

  @override
  String get sharesNoLocalPort => 'No local port available';

  @override
  String get sharesTemp => 'Temporary';

  @override
  String get sharesNote => 'Note';

  @override
  String get sharesAuto => 'Auto';

  @override
  String get sharesOpen => 'Open';

  @override
  String get sharesUnshare => 'Stop sharing';

  @override
  String sharesRenumbered(String from, String clash, String to) {
    return '$from clashed with $clash, moved to $to';
  }

  @override
  String get sharesGotIt => 'Got it';

  @override
  String projectsTabNoteIs(String note) {
    return 'Note: $note';
  }

  @override
  String get termStatusExited => 'Exited';

  @override
  String get termStatusUnread => 'Unread';

  @override
  String get termStatusJustNow => 'Output just now';

  @override
  String get termStatusQuietUnderMinute => 'Quiet for under a minute';

  @override
  String termStatusQuietMinutes(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Quiet for $count minutes',
      one: 'Quiet for 1 minute',
    );
    return '$_temp0';
  }

  @override
  String termStatusQuietHours(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Quiet for $count hours',
      one: 'Quiet for 1 hour',
    );
    return '$_temp0';
  }

  @override
  String get termStatusWorking => 'Working';

  @override
  String termStatusWorkingProgress(int progress) {
    return 'Working · $progress%';
  }

  @override
  String get termStatusError => 'Error';

  @override
  String termStatusErrorMsg(String message) {
    return 'Error · $message';
  }

  @override
  String get termStatusDone => 'Done';

  @override
  String termStatusDoneMsg(String message) {
    return 'Done · $message';
  }

  @override
  String get termStatusIdle => 'Idle';

  @override
  String get termStatusAskPermission => 'Needs approval';

  @override
  String get termStatusAskQuestion => 'Asking a question';

  @override
  String get termStatusAskAuth => 'Needs sign-in';

  @override
  String get termStatusAskWaiting => 'Waiting for you';

  @override
  String get sessionModelLan => 'LAN';

  @override
  String get sessionModelDirect => 'Direct';

  @override
  String get sessionModelRelay => 'Relay';

  @override
  String get sessionModelRelayForced => 'Relay (forced)';

  @override
  String get sessionModelTakeBack => 'Take back';

  @override
  String get sessionModelOpen => 'Open';

  @override
  String get sessionModelReconnect => 'Reconnect';

  @override
  String get sessionModelSwitchTo => 'Switch to';

  @override
  String get sessionModelNoSessions => 'No sessions open. Open an app from Devices.';

  @override
  String get sessionModelByDevice => 'By device';

  @override
  String get sessionModelByApp => 'By app';

  @override
  String get sessionModelByProject => 'By project';

  @override
  String get sessionModelNoProject => 'Not in a project';

  @override
  String stepSliderCustom(String word) {
    return '$word (custom)';
  }

  @override
  String get stepSliderUnset => 'Not set';

  @override
  String get termsEntryName => 'Terminal';

  @override
  String termTreeWhoOnDevice(String device, String name) {
    return '$name on $device';
  }

  @override
  String termTreeOpenedBy(String who) {
    return 'Opened by $who';
  }

  @override
  String termTreeOpenedByGone(String who) {
    return 'Opened by $who (no longer running)';
  }

  @override
  String get termRestoreJustNow => 'Just now';

  @override
  String termRestoreMinutesAgo(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count minutes ago',
      one: '1 minute ago',
    );
    return '$_temp0';
  }

  @override
  String termRestoreHoursAgo(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count hours ago',
      one: '1 hour ago',
    );
    return '$_temp0';
  }

  @override
  String termRestoreDaysAgo(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count days ago',
      one: '1 day ago',
    );
    return '$_temp0';
  }

  @override
  String termRestoreTitle(String device) {
    return 'Restore last terminals · $device';
  }

  @override
  String get termRestoreForgetAll => 'Clear all';

  @override
  String get termRestoreNew => 'New';

  @override
  String get termRestorePicked => 'Restore selected';

  @override
  String get termRecordLive => 'Still open';

  @override
  String get termRecordTitle => 'Record';

  @override
  String get termRecordMore => 'Show more';

  @override
  String get tokensLoading => 'Loading';

  @override
  String get sessionBlockEditLabel => 'Edit title and note';

  @override
  String get sessionBlockTitle => 'Title';

  @override
  String get sessionBlockNote => 'Note';

  @override
  String sessionBlockDefaultHint(String title) {
    return 'Leave empty to use the default: $title';
  }

  @override
  String get sessionBlockSave => 'Save';

  @override
  String get sessionBlockStopped => 'Stopped';

  @override
  String get sessionBlockNotOpen => 'Not open';

  @override
  String get sessionBlockNotOpenHere => 'Not open on this device';

  @override
  String get sessionBlockDisconnected => 'Disconnected';

  @override
  String sessionBlockDisconnectedWhy(String reason) {
    return 'Disconnected: $reason';
  }

  @override
  String get sessionBlockInferred => 'Guessed';

  @override
  String get sessionBlockProgramTitle => 'Program title';

  @override
  String get sessionBlockWindowTitle => 'Window title';

  @override
  String get sessionBlockName => 'Name';

  @override
  String get sessionBlockDevice => 'Device';

  @override
  String get sessionBlockModel => 'Model';

  @override
  String get sessionBlockSpeed => 'Speed';

  @override
  String get sessionBlockStart => 'Start';

  @override
  String sessionBlockTapTo(String verb) {
    return 'Tap to $verb';
  }

  @override
  String get sessionBlockCantOpenNow => 'Can\'t open right now';

  @override
  String get sessionBlockFavorite => 'Favorite';

  @override
  String get sessionBlockListSep => ', ';

  @override
  String get sessionsTabInventory => 'Inventory';

  @override
  String get sessionsTabElsewhere => 'Open elsewhere';

  @override
  String get sessionsTabTermFavorites => 'Terminal · Favorites';

  @override
  String get sessionsTabDeskFavorites => 'Desktop · Favorites';

  @override
  String get sessionSwitcherRecent => 'Recent';

  @override
  String get resourcesNotFinished => 'Didn\'t finish';

  @override
  String get resourcesKindText => 'Text';

  @override
  String get resourcesKindImage => 'Image';

  @override
  String get resourcesKindFiles => 'Files';

  @override
  String get resourcesKindData => 'Data';

  @override
  String get resourcesKindOther => 'Other';

  @override
  String get resourcesTabClipboard => 'Clipboard';

  @override
  String get resourcesTabNoClips => 'No clipboard items yet';

  @override
  String get resourcesTabFiles => 'Files';

  @override
  String get resourcesTabRunning => 'In progress';

  @override
  String get resourcesTabNoRunning => 'No transfers in progress';

  @override
  String get resourcesTabEnded => 'Transferred';

  @override
  String get resourcesTabNoEnded => 'No files transferred since the app started';

  @override
  String get resourcesTabInputHistory => 'Input history';

  @override
  String get resourcesTabUnpin => 'Unpin';

  @override
  String get resourcesTabPin => 'Pin';

  @override
  String get resourcesTabCopyHere => 'Copy to this device';

  @override
  String get resourcesTabFromRemote => '↓ From remote';

  @override
  String get resourcesTabToRemote => '↑ To remote';

  @override
  String get resourcesTabCancelled => 'Cancelled';

  @override
  String get resourcesTabShare => 'Share';

  @override
  String get resourcesTabShareFile => 'Share file';

  @override
  String get resourcesTabShowLocation => 'Show in folder';

  @override
  String termAppsNeedsVersion(String version) {
    return 'Needs $version or later';
  }

  @override
  String termAppsOrderFailed(String error) {
    return 'Couldn\'t change it: $error';
  }

  @override
  String get termAppsTitle => 'Terminal apps';

  @override
  String get termAppsDragHint => 'Drag to reorder. New terminals use the top one.';

  @override
  String get termAppsMore => 'You can also install';

  @override
  String termAppsMoreOn(String device) {
    return 'You can also install (on “$device”)';
  }

  @override
  String get termAppsUsedForNew => 'Used for new';

  @override
  String get termAppsWebsite => 'Website ↗';

  @override
  String termAppsInstallFrom(String name) {
    return 'Install $name from its website';
  }

  @override
  String get termAppsShowsUp => 'Once installed, it shows up at the end of the list in about 30 seconds. Drag it to the top to use it.';

  @override
  String get termAppsLocalTitle => 'Terminal apps on this device';

  @override
  String get termAppsNoneHere => 'No text terminal is available on this device right now';

  @override
  String get openAppsLoading => 'Loading…';

  @override
  String get openAppsNoScreens => 'This device has text terminals and port sharing. App screens aren\'t available yet.';

  @override
  String get openAppsNoWindows => 'No windows to share on that device';

  @override
  String openAppsTermError(String error) {
    return 'Terminal: $error';
  }

  @override
  String get openAppsNoMatch => 'No matching apps';

  @override
  String get openAppsEnterPassword => 'Enter password';

  @override
  String get openAppsFilterHint => 'Type to filter…';

  @override
  String get openAppsDeviceDetails => 'Device details ›';

  @override
  String get openAppsConnecting => 'Connecting';

  @override
  String get openAppsAlreadyOpen => 'Already open';

  @override
  String get openAppsUnfavorite => 'Remove from favorites';

  @override
  String get openAppsFavorite => 'Add to favorites';

  @override
  String get openAppsNotOpen => 'Not open';

  @override
  String windowMenuHiddenCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count hidden',
      one: '1 hidden',
    );
    return '$_temp0';
  }

  @override
  String windowMenuTip(String label, int windows) {
    String _temp0 = intl.Intl.pluralLogic(
      windows,
      locale: localeName,
      other: '$windows windows',
      one: '1 window',
    );
    return '$label ($_temp0)';
  }

  @override
  String windowMenuTipHidden(String label, int windows, int hidden) {
    String _temp0 = intl.Intl.pluralLogic(
      windows,
      locale: localeName,
      other: '$windows windows',
      one: '1 window',
    );
    return '$label ($_temp0, $hidden hidden)';
  }

  @override
  String windowMenuClose(String title) {
    return 'Close $title';
  }

  @override
  String get windowMenuShowOnce => 'Show this time';

  @override
  String get windowMenuUnhide => 'Stop hiding';

  @override
  String get windowMenuDesktop => 'Desktop';

  @override
  String get windowMenuDesktopShort => 'Desk';

  @override
  String get windowMenuScreen => 'Screen';

  @override
  String windowMenuScreenN(int n) {
    return 'Screen $n';
  }

  @override
  String windowMenuScreenMain(int n) {
    return 'Screen $n (main)';
  }

  @override
  String windowMenuScreensTip(String label, int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count screens',
      one: '1 screen',
    );
    return '$label ($_temp0)';
  }

  @override
  String get windowMenuSendCad => 'Send Ctrl+Alt+Del';

  @override
  String get windowMenuHideLike => 'Hide windows like this';

  @override
  String get windowMenuNoComposer => 'No input area for this window';

  @override
  String get windowMenuHiddenSnack => 'Hidden. You can change this in the app\'s config.';

  @override
  String get windowMenuNoComposerSnack => 'Input area turned off for this window. You can change this in the app\'s config.';

  @override
  String get mainWindowCantOpenFolder => 'Couldn\'t open this folder';

  @override
  String get overviewDocuments => 'Documents';

  @override
  String docsSettingsTitle(String device) {
    return 'Live documents on $device';
  }

  @override
  String get docsSettingsWrite => 'Allow editing from my devices';

  @override
  String get docsSettingsWriteNote => 'Notes and edits are written into the files on this computer. The old version is always kept first.';

  @override
  String get cleanButton => 'Clean up';

  @override
  String get cleanMenu => 'Clean up empty terminals';

  @override
  String get cleanNone => 'No empty terminals';

  @override
  String cleanAsk(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: 'Close $n empty terminals?',
      one: 'Close 1 empty terminal?',
    );
    return '$_temp0';
  }

  @override
  String get cleanOk => 'Close';

  @override
  String cleanDone(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: 'Closed $n empty terminals',
      one: 'Closed 1 empty terminal',
    );
    return '$_temp0';
  }

  @override
  String cleanSkipped(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n became busy and were left open',
      one: '1 became busy and was left open',
    );
    return '$_temp0';
  }

  @override
  String get cleanUndo => 'Undo';

  @override
  String cleanUndone(int n) {
    return 'Brought back $n';
  }

  @override
  String get cleanWhyIdle => 'Only a shell, nothing ever ran';

  @override
  String get cleanWhyDone => 'The program has exited; only the shell is left';

  @override
  String get cleanWhySaved => 'Disconnected, waiting in the restore list';

  @override
  String get cleanOld => 'This device\'s rApp is too old to clean up';
}
