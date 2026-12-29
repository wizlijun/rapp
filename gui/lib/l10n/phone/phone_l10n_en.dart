// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'phone_l10n.dart';

// ignore_for_file: type=lint

/// The translations for English (`en`).
class PhoneL10nEn extends PhoneL10n {
  PhoneL10nEn([String locale = 'en']) : super(locale);

  @override
  String get canvasLookLight => 'Light';

  @override
  String get canvasLookDark => 'Dark';

  @override
  String get canvasLookTitle => 'Look';

  @override
  String canvasEmptyTitle(String name) {
    return '$name has no canvas yet';
  }

  @override
  String get canvasEmptyAbout => 'A canvas lays out what Host and you have done as a timeline and a board. Tap a card to see its report.';

  @override
  String canvasEmptyOnPhone(String name) {
    return 'You can\'t make one on a phone. On a computer with the $name repo, go into the repo and run:';
  }

  @override
  String canvasEmptyOnComputer(String name) {
    return 'Open a terminal in the $name repo and run:';
  }

  @override
  String get canvasEmptyAfter => 'Once it\'s made, it shows up here.';

  @override
  String canvasNoRepoTitle(String name) {
    return 'Can\'t find the $name repo';
  }

  @override
  String get canvasNoRepoRun => 'On a computer that has this repo, go into the repo and run:';

  @override
  String get canvasNoRepoAfter => 'Once you run it, it shows up here.';

  @override
  String get canvasOfflineBody => 'The canvas files are on it. Once it\'s online, they show up here.';

  @override
  String get canvasExamplesLead => 'Try an example first:';

  @override
  String get canvasExampleDelete => 'Delete';

  @override
  String get canvasExampleMark => 'Example';

  @override
  String get canvasExampleBoardName => 'Project board';

  @override
  String get canvasExampleBoardAbout => 'To do, doing and done in three columns. Each card is one thing.';

  @override
  String get canvasExampleDevicesName => 'Devices and terminals';

  @override
  String get canvasExampleDevicesAbout => 'Which devices and terminals this project uses, and how they connect';

  @override
  String get canvasExampleWeekName => 'This week\'s plan';

  @override
  String get canvasExampleWeekAbout => 'This week\'s work on a timeline, with a few notes beside it';

  @override
  String get canvasExampleNote => '**This is an example**\nIt\'s not your project\'s data, and only this device can see it. Don\'t want it? Go back to the list and tap Delete.';

  @override
  String get canvasLaneTodo => 'To do';

  @override
  String get canvasLaneDoing => 'Doing';

  @override
  String get canvasLaneDone => 'Done';

  @override
  String get canvasExampleYou => 'You';

  @override
  String get canvasExampleCardGuide => 'Write the canvas how-to';

  @override
  String get canvasExampleCardPhone => 'Try it on a phone';

  @override
  String get canvasExampleCardEntry => 'Add a way into the canvas from the project';

  @override
  String get canvasExampleCardLogin => 'Fix the login timeout';

  @override
  String get canvasExampleCardGoals => 'Set this week\'s goals';

  @override
  String get canvasExampleCardTests => 'Run the full test suite';

  @override
  String get canvasExampleCardMerge => 'Merge into main';

  @override
  String get canvasExampleThisProject => 'this project';

  @override
  String canvasExampleThisComputer(String name) {
    return '**This computer**\nThe repo of $name is here';
  }

  @override
  String get canvasExampleTermCode => '**Terminal · Claude Code**\nWrites code';

  @override
  String get canvasExampleTermTest => '**Terminal · Tests**\nTests and checks';

  @override
  String get canvasExampleCenter => '**Center service**\nTakes in the records Host sends';

  @override
  String get canvasExamplePhone => '**Phone**\nSee the canvas, tap a card to go into its terminal';

  @override
  String get canvasExampleOtherComputer => '**Another computer**\nRuns the checks for another system';

  @override
  String get canvasExampleEdgeOpens => 'opens';

  @override
  String get canvasExampleEdgeSends => 'sends records';

  @override
  String get canvasExampleEdgeGets => 'gets records';

  @override
  String get canvasExampleEdgeEnters => 'tap into the terminal';

  @override
  String get canvasExampleEdgeSameRepo => 'same repo';

  @override
  String get canvasExampleWeekEntry => 'Canvas entry done';

  @override
  String get canvasExampleWeekDevices => 'Check on real devices';

  @override
  String get canvasExampleWeekRelease => 'Release';

  @override
  String get canvasExampleWeekReview => 'Week review';

  @override
  String get canvasExampleNoteRemember => '**Don\'t forget**\nRun the full tests before Thursday\'s release';

  @override
  String get canvasExampleNoteAsk => '**To ask**\nShould there be more example canvases?';

  @override
  String get canvasExampleNoteNext => '**Next week**\nSee canvases on Windows too';

  @override
  String canvasExampleTitle(String name) {
    return '$name (example)';
  }

  @override
  String canvasExampleStrip(String project) {
    return 'Example: not $project\'s data, only on this device';
  }

  @override
  String get canvasBackToExamples => 'Back to examples';

  @override
  String canvasFrames(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n diagrams',
      one: '1 diagram',
    );
    return '$_temp0';
  }

  @override
  String canvasReadyLatest(String frames, String time) {
    return '$frames · latest $time';
  }

  @override
  String get canvasInOwnWindow => 'In its own window';

  @override
  String get canvasWord => 'Canvas';

  @override
  String get canvasNoneYet => 'None yet';

  @override
  String get canvasNoneHint => 'Tap to see how to make one';

  @override
  String get canvasNoRepoShort => 'Can\'t find the repo';

  @override
  String get canvasRepoDeviceOffline => 'The device with the repo is offline';

  @override
  String canvasDeviceOffline(String name) {
    return '$name is offline';
  }

  @override
  String canvasStaleSince(String away, String time) {
    return '$away. This is how it looked at $time';
  }

  @override
  String canvasFromDevice(String project, String device) {
    return '$project\'s canvas · from $device';
  }

  @override
  String get canvasCenterOld => 'Update the center service to see cards on the canvas';

  @override
  String get canvasPlaceNoRepo => 'Couldn\'t move it: can\'t find this project\'s repo';

  @override
  String canvasPlaceFailed(String why) {
    return 'Couldn\'t move it: $why';
  }

  @override
  String canvasPlaceOldApp(String device) {
    return 'Couldn\'t move it: the rApp on $device is too old';
  }

  @override
  String get canvasPlaceNotWritten => 'Couldn\'t move it: the canvas file wasn\'t changed';

  @override
  String get canvasFileTooBig => 'This canvas file is too big to open';

  @override
  String get canvasCantConnect => 'Can\'t connect right now';

  @override
  String get canvasSyncData => 'Canvas data';

  @override
  String get canvasRuntimeAgain => 'Once it\'s installed, close the canvas and open it again.';

  @override
  String get canvasNoWebView2 => 'This computer doesn\'t have WebView2';

  @override
  String get canvasWebView2About => 'The canvas needs Microsoft\'s WebView2 to show. Windows 11 has it built in. Some Windows 10 PCs don\'t.';

  @override
  String get canvasWebView2Get => 'Download from Microsoft ›';

  @override
  String get viewNeedsWebView2 => 'Diagrams, math and code colors need Microsoft\'s WebView2. This is the plain view for now. Windows 11 has it built in. Some Windows 10 PCs don\'t.';

  @override
  String get canvasNoWebKitGtk => 'This computer doesn\'t have WebKitGTK';

  @override
  String get canvasWebKitGtkAbout => 'The canvas needs WebKitGTK to show. Run this in a terminal:';

  @override
  String get canvasKindDelivery => 'Delivery';

  @override
  String get canvasKindMilestone => 'Milestone';

  @override
  String get canvasKindItem => 'Work item';

  @override
  String get canvasKindGate => 'Sign-off';

  @override
  String get canvasKindDefect => 'Defect';

  @override
  String get canvasKindTestrun => 'Test';

  @override
  String get canvasKindAlert => 'Alert';

  @override
  String get canvasKindDeploy => 'Deploy';

  @override
  String get canvasKindAction => 'Response';

  @override
  String get canvasKindMessage => 'Message';

  @override
  String get canvasKindRecovery => 'Recovery';

  @override
  String get canvasKindRisk => 'Risk';

  @override
  String get canvasKindMetric => 'Metric';

  @override
  String get canvasStateDone => 'Done';

  @override
  String get canvasStateBlocked => 'Blocked';

  @override
  String get canvasStatePlanned => 'Planned';

  @override
  String get canvasStateHit => 'Met';

  @override
  String get canvasStateMissed => 'Missed';

  @override
  String get canvasStateTodo => 'To do';

  @override
  String get canvasStateDoing => 'In progress';

  @override
  String get canvasStateReview => 'In review';

  @override
  String get canvasStatePassed => 'Passed';

  @override
  String get canvasStateFailed => 'Failed';

  @override
  String get canvasStateWaived => 'Waived';

  @override
  String get canvasStateOpen => 'Open';

  @override
  String get canvasStateFixed => 'Fixed';

  @override
  String get canvasStateClosed => 'Closed';

  @override
  String get canvasStateMitigating => 'Mitigating';

  @override
  String get canvasStateOk => 'OK';

  @override
  String get canvasStateWarn => 'Needs a look';

  @override
  String get canvasStateBreach => 'Over the limit';

  @override
  String canvasFetchOffline(String away) {
    return '$away. Can\'t get this file';
  }

  @override
  String get canvasFetchNotFound => 'This file isn\'t in the repo';

  @override
  String get canvasFetchOutside => 'This file is outside the project, so it can\'t be fetched';

  @override
  String get canvasFetchTooBig => 'The file is too big (over 768 KB)';

  @override
  String canvasFetchOldApp(String device) {
    return 'The rApp on $device is too old to get files';
  }

  @override
  String get canvasFetchOldAppRepo => 'The rApp on the device with the repo is too old to get files';

  @override
  String get canvasFetchFailed => 'Couldn\'t get this file';

  @override
  String get canvasReportClosed => 'The report closed, so the file didn\'t open';

  @override
  String canvasTimeRange(String from, String to) {
    return '$from to $to';
  }

  @override
  String get canvasReportTime => 'Time';

  @override
  String get canvasReportBy => 'Done by';

  @override
  String get canvasReportBySomeone => 'Someone';

  @override
  String get canvasReportByProgram => 'A program';

  @override
  String get canvasSessionDeviceOffline => 'Device offline';

  @override
  String get canvasSessionOpen => 'Still open';

  @override
  String get canvasSessionEnded => 'Ended';

  @override
  String get canvasReportSession => 'Session';

  @override
  String get canvasReportCommit => 'Commit';

  @override
  String get canvasReportPersonal => 'Personal';

  @override
  String get canvasReportTitle => 'Report on this';

  @override
  String get canvasLinkFile => 'File';

  @override
  String get canvasLinkUrl => 'Link';

  @override
  String get canvasOpenHere => 'Open ›';

  @override
  String get canvasOpenInReader => 'Open in reader ›';

  @override
  String get canvasOpenInBrowser => 'Open in browser ›';

  @override
  String get canvasSwitch => 'Switch canvas';

  @override
  String get canvasBackToOverview => 'Back to Overview';

  @override
  String get canvasMore => 'More';

  @override
  String get canvasAttach => 'Put back in main window';

  @override
  String get canvasDetach => 'Open in its own window';

  @override
  String get canvasPageError => 'The canvas page hit an error. Close it and open it again.';

  @override
  String get canvasAwayInWindow => 'The canvas is in its own window';

  @override
  String get canvasRaise => 'Go to window';

  @override
  String get viewDocBack => 'Back';

  @override
  String get viewDocOutline => 'Outline';

  @override
  String get viewDocCard => 'Card';

  @override
  String get viewDocAskCard => 'Make a card';

  @override
  String get viewDocOriginal => 'Original';

  @override
  String get viewDocShare => 'Share';

  @override
  String get viewDocForward => 'Forward';

  @override
  String get viewDocBrowser => 'Open in browser';

  @override
  String get viewDocOutside => 'Open with another app';

  @override
  String get viewDocFit => 'Fit to window';

  @override
  String get viewDocLook => 'Appearance';

  @override
  String get viewDocDone => 'Done';

  @override
  String get viewDocRefresh => 'Refresh';

  @override
  String viewLiveUpdated(String time, String device) {
    return 'Updated $time · on $device';
  }

  @override
  String viewLiveNoNet(String time) {
    return 'This phone is offline. Showing the $time version.';
  }

  @override
  String viewLiveOffline(String device, String time) {
    return '$device is offline. Showing the $time version.';
  }

  @override
  String get viewLiveCatching => 'Updating…';

  @override
  String get viewLiveLate => 'Still updating';

  @override
  String get viewLiveOff => 'Automatic updates are off';

  @override
  String get viewLiveGone => 'The file is gone. This is the last version.';

  @override
  String get viewLiveEnded => 'That terminal has ended, so updates have stopped';

  @override
  String get viewLiveTooBig => 'The file is now too big to update here';

  @override
  String viewLiveLogin(String device) {
    return 'Log in to $device to get automatic updates';
  }

  @override
  String get viewLiveGit => 'This file has Git conflicts. Fix them on the computer.';

  @override
  String get viewLiveBelowOne => '1 change below';

  @override
  String viewLiveBelowMany(String n) {
    return '$n changes below';
  }

  @override
  String get viewLiveAboveOne => '1 change above';

  @override
  String viewLiveAboveMany(String n) {
    return '$n changes above';
  }

  @override
  String get viewBesideOffline => 'Can\'t reach the other device';

  @override
  String get viewSessionEnded => 'That session has ended';

  @override
  String get viewBesideNoAiTool => 'That session has no AI tool that can write a card';

  @override
  String get viewBesideAnswerFirst => 'It\'s waiting for your answer. Answer it first.';

  @override
  String get viewBesideBadName => 'This file name can\'t go into a command';

  @override
  String viewBesideUpgrade(String version) {
    return 'The other device needs rApp $version or later to write cards';
  }

  @override
  String get viewBesideBusy => 'That session is busy. Try again in a moment.';

  @override
  String get viewBesideTyped => 'Someone typed in that session. Ask there.';

  @override
  String get viewBesideFailed => 'That didn\'t work. Check the session.';

  @override
  String get viewCardAsked => 'Asked for a card. It shows up here when it\'s ready.';

  @override
  String get viewCardNotYet => 'The card isn\'t ready yet. You can check the session.';

  @override
  String get viewNotOpened => 'Couldn\'t open it';

  @override
  String get viewNotShared => 'Couldn\'t share it';

  @override
  String get viewLinkLeadsOut => 'This link can\'t open here';

  @override
  String get viewLinkNotFetched => 'This file wasn\'t fetched';

  @override
  String get viewLinkCannot => 'Share links can\'t be made for this kind of file yet';

  @override
  String get viewLinkFailed => 'Couldn\'t make a share link';

  @override
  String get viewLinkTooBig => 'This file is too big. Web pages can be up to 25 MB, pictures and videos up to 50 MB.';

  @override
  String viewLinkTooBigNamed(String name) {
    return '$name is too big. Web pages can be up to 25 MB, pictures and videos up to 50 MB.';
  }

  @override
  String get viewLinkOldPeer => 'The other device needs a newer rApp to make share links';

  @override
  String get viewLinkOldService => 'This device\'s rApp service is too old. Restart rApp and try again.';

  @override
  String get viewLinkBadKey => 'The share link key is wrong. Change it in the center service settings.';

  @override
  String get viewLinkNotWorker => 'The share link service address is wrong. Change it in the center service settings.';

  @override
  String get viewLinkNoWorker => 'Can\'t reach the share link service';

  @override
  String get viewLinkWorkerFailed => 'The share link service had an error. Try again later.';

  @override
  String get viewLinkBadSettings => 'The share link settings are wrong. Change them in the center service settings.';

  @override
  String get viewLinkNotListed => 'This file is no longer in the list. Wait a moment and tap again.';

  @override
  String get viewLinkCopied => 'Link copied';

  @override
  String viewLinkCopiedExpires(int days) {
    String _temp0 = intl.Intl.pluralLogic(
      days,
      locale: localeName,
      other: '$days days',
      one: '1 day',
    );
    return 'Link copied. It stops working in $_temp0.';
  }

  @override
  String get viewLinkMaking => 'Making a share link…';

  @override
  String get viewShareFile => 'Share file';

  @override
  String get viewShareLink => 'Share link';

  @override
  String viewLeasing(String port) {
    return 'Borrowing port $port…';
  }

  @override
  String viewLoopbackOn(String device) {
    return 'This address is on $device. It can\'t open here.';
  }

  @override
  String get viewLoopback => 'This address is on that device. It can\'t open here.';

  @override
  String viewGotSent(String month, String day, String time) {
    return 'This copy was sent here on $month/$day at $time';
  }

  @override
  String viewGotFetched(String month, String day, String time) {
    return 'This copy was fetched on $month/$day at $time';
  }

  @override
  String get viewRunnable => 'This file can run, so it wasn\'t opened';

  @override
  String get viewRevealed => 'This format can\'t be opened. It\'s shown in its folder, so you can save it elsewhere.';

  @override
  String get viewNoApp => 'No app can open it';

  @override
  String get viewVideoPreview => 'Video preview';

  @override
  String viewVideoSizeOrig(String size, String orig) {
    return '$size (original $orig)';
  }

  @override
  String get viewNoPlayer => 'No app can play it';

  @override
  String get viewVideoGot => 'Got the original video';

  @override
  String get viewVideoPlay => 'Play';

  @override
  String get viewVideoOriginal => 'Original video';

  @override
  String get viewOpenThere => 'Open on that device';

  @override
  String viewOriginalSize(String name, String size) {
    return '$name is $size';
  }

  @override
  String get viewDownloadAnyway => 'Download anyway';

  @override
  String get viewGone => 'The file is gone';

  @override
  String get viewPreviewPicture => 'Picture preview';

  @override
  String viewPreviewPictureOrig(String size) {
    return 'Picture preview · original $size';
  }

  @override
  String get viewOpening => 'Opening…';

  @override
  String get viewCantOpenFormat => 'This format can\'t be opened';

  @override
  String get viewSaveHint => 'Save it as a file, then open it in another app.';

  @override
  String get viewSaveAs => 'Save as file';

  @override
  String get viewBadPicture => 'This picture can\'t be opened';

  @override
  String get viewDocChanged => 'The document changed after this was written';

  @override
  String get viewWebDataAsk => 'Clear web data?';

  @override
  String get viewWebDataLogout => 'You\'ll be signed out of web pages';

  @override
  String get viewWebDataClear => 'Clear';

  @override
  String get viewWebDataCleared => 'Web data cleared';

  @override
  String get viewWebDataNotCleared => 'Couldn\'t clear it';

  @override
  String get viewWebDataRow => 'Clear web data';

  @override
  String get viewWebDataNoKeep => 'Web pages on this device don\'t keep sign-ins. They\'re cleared when you close the browser.';

  @override
  String get viewChecked => 'Checked';

  @override
  String get viewUnchecked => 'Not checked';

  @override
  String viewNoPicture(String name) {
    return 'Missing picture: $name';
  }

  @override
  String get replyGone => 'It\'s no longer waiting on this question';

  @override
  String get replyGoLook => 'Didn\'t work. Go in and look';

  @override
  String get replyOldRun => 'This session started before the update. Go in and look';

  @override
  String get replyNoLink => 'Can\'t reach A. Not sent';

  @override
  String get replyCardFirst => 'Use the buttons on the card above first';

  @override
  String get replySent => 'Sent';

  @override
  String get replySourceAgent => 'Points it wrote itself · Tap the text above to read it all';

  @override
  String get replySourceRule => 'Taken from the plan · Tap the text above to read it all';

  @override
  String get replyDenied => 'Denied';

  @override
  String get replyAllowed => 'Allowed';

  @override
  String get replyGoIn => 'Go in';

  @override
  String get replyAllow => 'Allow';

  @override
  String replyAnswered(String n) {
    return 'Answered $n';
  }

  @override
  String get replyRevise => 'Ask for changes';

  @override
  String get replyApprove => 'Approve';

  @override
  String get replyApproved => 'Approved';

  @override
  String get replySay => 'Say something';

  @override
  String get replyGotIt => 'Got it';

  @override
  String get replyDenyHint => 'Say why, if you like';

  @override
  String get replyBarVoice => 'Hold to talk and reply';

  @override
  String get replyBarPicture => 'Hold to talk';

  @override
  String get replyAttach => 'Add attachment';

  @override
  String get replyAlwaysAsk => 'Always asks';

  @override
  String get replyMaybeCut => 'The command may not show in full. Go in and look before you answer';

  @override
  String get replyEditGoIn => 'Changes to files are answered in the session, after you look';

  @override
  String get replyTrustFolder => 'Trust this folder? Then Claude Code can read, change and run the files here';

  @override
  String get replyTrustDenyNote => 'If you deny, Claude Code quits';

  @override
  String get replyDenyAllNote => 'Denying also denies the other requests waiting in this session';

  @override
  String get replyCutNote => 'The command doesn\'t fit here. To allow it, go in and read it all first.';

  @override
  String get replyScopeNote => 'The command, or what won\'t be asked again, doesn\'t fit here. To always allow, go in and read it all first.';

  @override
  String get replyEditNote => 'It may change several files at once, and only one shows here. To allow it, go in and read it all first.';

  @override
  String get replyCheckingScope => 'Checking what it covers';

  @override
  String get replyAllowOnce => 'Allow once';

  @override
  String replyPressed(String label) {
    return 'Pressed $label';
  }

  @override
  String get replyBack => 'Back';

  @override
  String get replyWentBack => 'Went back';

  @override
  String get replyConfirmAlways => 'Yes, always allow';

  @override
  String get replyNeverAskInProject => 'Won\'t ask again in this project:';

  @override
  String replyRunsNow(String command) {
    return 'Once you confirm, this runs right away: $command';
  }

  @override
  String get replyCantUndo => 'Can\'t undo';

  @override
  String get replyPlainTest => 'Wants to run tests';

  @override
  String get replyPlainBuild => 'Wants to build';

  @override
  String get replyPlainCommit => 'Wants to commit changes';

  @override
  String get replyPlainPush => 'Wants to push changes to the remote';

  @override
  String get replyPlainDelete => 'Wants to delete files';

  @override
  String get replyPlainInstall => 'Wants to install dependencies';

  @override
  String get replyPlainEdit => 'Wants to change files';

  @override
  String get replyPlainRead => 'Wants to read files';

  @override
  String get replyRiskDeleted => 'Deleted files can\'t be brought back';

  @override
  String get replyRiskPushed => 'Once pushed, it can\'t be taken back';

  @override
  String get replyRiskPublished => 'Once published, it can\'t be taken back';

  @override
  String get replyRiskMerged => 'Undoing a merge takes another step';

  @override
  String get replyRiskReleased => 'Others can see a release right away';

  @override
  String get replyRiskRequest => 'Once the request is sent, it can\'t be taken back';

  @override
  String get replyRiskData => 'Deleted data can\'t be brought back';

  @override
  String get replyDone => 'Done';

  @override
  String get homePlanWaiting => 'Made a plan. Waiting for your OK.';

  @override
  String get homeGoLook => 'It didn\'t say what it needs. Tap the words above to look.';

  @override
  String get homeWhatPermission => 'Waiting for your OK';

  @override
  String get homeWhatQuestion => 'Asking you';

  @override
  String get homeWhatAuth => 'Needs sign-in';

  @override
  String get homeWhatWaiting => 'Waiting for you';

  @override
  String get homeWhatDisconnected => 'Disconnected';

  @override
  String get homeWhatPassword => 'Needs password';

  @override
  String get homeWhatOffline => 'Offline';

  @override
  String get homeWhatResource => 'Resources';

  @override
  String get homeWhatAiQuota => 'AI quota';

  @override
  String get homeWhatModel => 'Model';

  @override
  String get homeWhatPickModel => 'Pick a model';

  @override
  String get homeWhatNotReopened => 'Didn\'t reopen on its own';

  @override
  String get homeWhatError => 'Error';

  @override
  String get homeWhatDone => 'Done';

  @override
  String get homeWhatMessage => 'Message';

  @override
  String get homeErrorLine => 'Something went wrong.';

  @override
  String get homeDoneLine => 'Done.';

  @override
  String get homeHoldAssistant => 'Hold to talk to the assistant';

  @override
  String get homeHoldRevise => 'Hold to talk to change this plan';

  @override
  String get homeHoldSay => 'Hold to talk to reply';

  @override
  String get homeAssistantShort => 'Assistant';

  @override
  String homeBusy(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n working',
    );
    return '$_temp0';
  }

  @override
  String homeDoneCount(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n done',
    );
    return '$_temp0';
  }

  @override
  String get homeNothingWaiting => 'Nothing is waiting for you.';

  @override
  String homeWaitingCount(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n waiting for you',
    );
    return '$_temp0';
  }

  @override
  String homeCameFrom(String name) {
    return 'You were just in: $name';
  }

  @override
  String homeMoreItems(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n more',
    );
    return '$_temp0';
  }

  @override
  String get homeMyDevices => 'My devices';

  @override
  String get homeCronReject => 'Decline';

  @override
  String get homeCronLook => 'Take a look';

  @override
  String homeWorkedFor(String time) {
    return 'Working for $time';
  }

  @override
  String get homeWorkingHeading => 'Working';

  @override
  String homeRestWorking(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n more',
    );
    return '$_temp0';
  }

  @override
  String get homeCanvases => 'Canvases';

  @override
  String homeMoreCanvases(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n more',
    );
    return '$_temp0';
  }

  @override
  String get homeDoneUnseenHeading => 'Done, not seen yet';

  @override
  String get homeUnderAMinute => 'under a minute';

  @override
  String homeMinutes(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n minutes',
      one: '1 minute',
    );
    return '$_temp0';
  }

  @override
  String homeHours(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n hours',
      one: '1 hour',
    );
    return '$_temp0';
  }

  @override
  String get layoutAreaPresetOne => 'One cell';

  @override
  String get layoutAreaPresetLeftRight => 'Left and right';

  @override
  String get layoutAreaPresetTopBottom => 'Top and bottom';

  @override
  String get layoutAreaPresetQuad => 'Four cells';

  @override
  String get layoutAreaPresetLeftOneRightTwo => 'One left, two right';

  @override
  String get layoutAreaNoLayout => 'No layout';

  @override
  String get layoutAreaNewMenu => 'New layout ▾';

  @override
  String get layoutAreaNew => 'New layout';

  @override
  String get layoutAreaTitle => 'Layouts';

  @override
  String get layoutCellMenuSwap => 'Swap…';

  @override
  String get layoutCellMenuSplitRow => 'Split left and right';

  @override
  String get layoutCellMenuSplitColumn => 'Split top and bottom';

  @override
  String get layoutCellMenuMerge => 'Merge with the next cell';

  @override
  String get layoutCellMenuRemove => 'Remove this cell';

  @override
  String get layoutCellMenuClear => 'Clear this cell';

  @override
  String get layoutCellBodyEmpty => 'Open the left panel and pick a session, or open an app on a device.';

  @override
  String get layoutCellBodyOpenPanel => 'Open panel';

  @override
  String get layoutCellBodyConnecting => 'Connecting';

  @override
  String layoutCellBodyOwnWindow(String app, String device) {
    return '$app is in its own window · $device';
  }

  @override
  String get layoutCellBodyFocusWindow => 'Go to window';

  @override
  String get layoutCellBodyAttach => 'Back to main window';

  @override
  String get layoutCellBodyEndSession => 'End session';

  @override
  String get layoutCellBodyEndTerminal => 'End terminal';

  @override
  String layoutCardCells(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n cells',
      one: '1 cell',
    );
    return '$_temp0';
  }

  @override
  String get layoutCardNameSeparator => ', ';

  @override
  String get layoutCardDuplicate => 'Duplicate';

  @override
  String get layoutCardDelete => 'Delete…';

  @override
  String layoutCardDeleteFailed(String error) {
    return 'Couldn\'t delete: $error';
  }

  @override
  String layoutCardSpoken(String title, String second) {
    return 'Layout $title, $second';
  }

  @override
  String layoutCardDeleteTitle(String name) {
    return 'Delete layout “$name”?';
  }

  @override
  String get layoutCardDeleteBody => 'Its sessions stay open.';

  @override
  String get layoutCardDeleteOk => 'Delete';

  @override
  String get layoutStageBackToLayout => 'Back to layout';

  @override
  String layoutStageOffline(String device) {
    return 'Offline · $device';
  }

  @override
  String layoutStageCellMenu(String n) {
    return 'Cell $n menu';
  }

  @override
  String get layoutStagePlace => 'Add a session';

  @override
  String get layoutStageEnded => 'Ended · ';

  @override
  String get layoutStageReopen => 'Reopen';

  @override
  String get layoutStageSmall => 'Shown smaller · tap to zoom';

  @override
  String get sessionPickerNone => 'No open sessions yet';

  @override
  String sessionPickerInto(String n) {
    return 'Put in cell $n';
  }

  @override
  String layoutPeekInto(String n, String title) {
    return 'Put in cell $n · $title';
  }

  @override
  String get layoutPeekEmpty => 'empty';

  @override
  String layoutModelAutoTerminals(String dir, int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n terminals',
      one: '1 terminal',
    );
    return '$dir · $_temp0';
  }

  @override
  String layoutModelAutoSessions(String dir, int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n sessions',
      one: '1 session',
    );
    return '$dir · $_temp0';
  }

  @override
  String layoutModelAutoNumbered(String n) {
    return 'Layout $n';
  }

  @override
  String get widgetsOffline => 'Can\'t connect. It comes back on its own once the network is back.';

  @override
  String get homeNoNetwork => 'No network. It comes back on its own once connected. If Wi‑Fi or cellular data is on, check in Settings that rApp may use the network.';

  @override
  String get homeAfterConnect => 'Shows once connected.';

  @override
  String get homeEarlier => 'There are older messages from while you were away. Too many to catch up here.';

  @override
  String get widgetsBack => 'Back';

  @override
  String widgetsYesterday(String time) {
    return 'Yesterday $time';
  }

  @override
  String widgetsDate(String month, String day, String time) {
    return '$month/$day $time';
  }

  @override
  String widgetsDateYear(String year, String month, String day, String time) {
    return '$year/$month/$day $time';
  }

  @override
  String get widgetsSpokenSeparator => ', ';

  @override
  String widgetsSpokenOn(String what, String device) {
    return '$what on $device';
  }

  @override
  String get widgetsGoLook => 'Take a look';

  @override
  String get widgetsReconnect => 'Reconnect';

  @override
  String get widgetsGotIt => 'Got it';

  @override
  String get widgetsEnterPassword => 'Enter password';

  @override
  String get widgetsShowRaw => 'Show original';

  @override
  String widgetsFiles(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: 'This session handed over $n files',
      one: 'This session handed over 1 file',
    );
    return '$_temp0';
  }

  @override
  String get sessionViewReading => 'Reading view';

  @override
  String get sessionViewRaw => 'Raw view';

  @override
  String get sessionViewMore => 'More';

  @override
  String get sessionViewWritingPanel => 'Writing panel';

  @override
  String get sessionViewHideKeyboard => 'Hide keyboard';

  @override
  String get sessionViewType => 'Type';

  @override
  String get sessionViewZoomReset => 'Reset';

  @override
  String get sessionViewOpenTextBox => 'Open text box';

  @override
  String get devicesFirstTerminal => 'Open your first terminal';

  @override
  String get devicesFavorite => 'Favorite';

  @override
  String get devicesAdd => 'Add device';

  @override
  String get devicesTitle => 'Devices';

  @override
  String get settingsComponents => 'Components';

  @override
  String get pmTitle => 'Project manager';

  @override
  String get settingsLicenses => 'Open source licenses';

  @override
  String get settingsThemeNote => 'The phone and the unfolded Pad view use the same theme.';

  @override
  String get sheetAssistant => 'Assistant';

  @override
  String get sheetFiles => 'Files';

  @override
  String get assistantNotYet => 'The assistant can\'t answer yet. It keeps your notes for now.';

  @override
  String get assistantDelete => 'Delete';

  @override
  String get assistantHint => 'Write a note';

  @override
  String get assistantSave => 'Save';

  @override
  String get formPad => 'Tablet';

  @override
  String get cardKitSent => 'Sent';

  @override
  String get filesSheetFolder => 'Folder';

  @override
  String get filesSheetLoadFailed => 'Couldn\'t get the list';

  @override
  String get filesSheetRetry => 'Try again';

  @override
  String get filesSheetEmpty => 'No files left in the list';

  @override
  String get pmIntro => 'Each project is looked after by the Host on one device. The gardener looks after the free zone. Tap a row to pick another device, or to remove it.';

  @override
  String get pmEmpty => 'No projects yet.';

  @override
  String get holdConfirm => 'Tap again to confirm';

  @override
  String get viewDocNotes => 'Notes';

  @override
  String get viewDocMore => 'More';

  @override
  String get docVersions => 'Versions';

  @override
  String get docNote => 'Note';

  @override
  String get docHighlight => 'Highlight';

  @override
  String get docEditPara => 'Edit paragraph';

  @override
  String docSavedHere(int n) {
    return 'Saved on this phone. $n not sent yet.';
  }

  @override
  String docSavedTo(String device) {
    return 'Saved to $device';
  }

  @override
  String docEditOff(String device) {
    return 'Editing is off on $device. Your changes stay here.';
  }

  @override
  String docStuck(int n) {
    return '$n could not be sent';
  }

  @override
  String get docConflictOne => '1 paragraph was changed on both sides. Tap to choose.';

  @override
  String docConflictMany(int n) {
    return '$n paragraphs were changed on both sides. Tap to choose.';
  }

  @override
  String get docCovered => 'Your edit was overwritten. Restore it?';

  @override
  String get docSource => 'This file is source material and is read-only';

  @override
  String get docNotHere => 'This file can\'t be edited from here';

  @override
  String get docReadOnly => 'This file is set to read-only';

  @override
  String get docDangling => 'The text has changed';

  @override
  String get docWaiting => 'Will be written once the file is quiet';

  @override
  String get docHand => 'Hand to agent';

  @override
  String get docFull => 'Too many unsent changes. Connect first.';

  @override
  String get docTakeMine => 'Use mine';

  @override
  String get docTakeNow => 'Keep the current one';

  @override
  String get docTakeBoth => 'Keep both';

  @override
  String get docTakeFile => 'Save mine as a file';

  @override
  String get docNoPlace => 'This text can\'t have a note. Pick a sentence next to it.';

  @override
  String get docTooLong => 'Select 1,000 characters or fewer';

  @override
  String get docNoHighlight => 'This text can\'t be highlighted. Add a note instead.';

  @override
  String get docParaTooLong => 'This paragraph is too long to edit here';

  @override
  String get docEditTooLong => 'Too long to save. Make it shorter.';

  @override
  String get docNotSaved => 'Not saved. Try again.';

  @override
  String get docSave => 'Save';

  @override
  String get docNoteHint => 'Write a note';

  @override
  String get docJustNote => 'Just a note';

  @override
  String get docAskAgent => 'Ask the agent';

  @override
  String get docNotesEmpty => 'No notes yet. Select some text to add one.';

  @override
  String get docNotesNone => 'No notes';

  @override
  String get docGroupOpen => 'Open';

  @override
  String get docGroupDone => 'Done';

  @override
  String get docWaitsAnswer => 'Waiting for an answer';

  @override
  String get docAnswered => 'Answered';

  @override
  String docAnsweredBy(String who) {
    return 'Answered by $who';
  }

  @override
  String get docClosed => 'Closed';

  @override
  String get docDone => 'Done';

  @override
  String get docAskMore => 'Ask again';

  @override
  String get docChange => 'Edit';

  @override
  String get docClose => 'Close';

  @override
  String get docReopen => 'Reopen';

  @override
  String get docRepick => 'Choose the text again';

  @override
  String get docHangHint => 'Select the sentence this note is about';

  @override
  String get docHangHere => 'Attach the note here';

  @override
  String get docNotFound => 'That text isn\'t on this page';

  @override
  String docNotLoaded(String device) {
    return 'Couldn\'t get this from $device';
  }

  @override
  String get docYou => 'You';

  @override
  String get docOnComputer => 'Changed on the computer';

  @override
  String docWentBack(String who) {
    return '$who · went back to an older version';
  }

  @override
  String get docNow => 'Current version';

  @override
  String get docRestoreThis => 'Go back to this version';

  @override
  String get docCompare => 'Show what changed since';

  @override
  String get docVersionsNone => 'No earlier versions';

  @override
  String get docAsksTitle => 'Choose what to keep';

  @override
  String get docMine => 'Yours';

  @override
  String get docCurrent => 'Current';

  @override
  String get docGonePara => 'This paragraph is gone';

  @override
  String get docCoveredTitle => 'Your edit was overwritten';

  @override
  String get docRestoreEdit => 'Restore';

  @override
  String get docLeaveIt => 'No, leave it';

  @override
  String get docNothingLeft => 'All settled';

  @override
  String get docOutTitle => 'Not sent yet';

  @override
  String get docCopy => 'Copy';

  @override
  String get docCopied => 'Copied';

  @override
  String get docDrop => 'Discard';

  @override
  String docOld(String device) {
    return '$device needs a newer rApp';
  }

  @override
  String get docNotesGit => 'The notes file has Git conflicts. Fix them on the computer.';

  @override
  String get docNoAgent => 'That session has no AI tool';

  @override
  String get docCopySentence => 'Copy this sentence';

  @override
  String get docHanded => 'The agent has been told';

  @override
  String get docListTitle => 'Documents';

  @override
  String docListEmpty(String device) {
    return 'No open documents on $device';
  }

  @override
  String docLogin(String device) {
    return 'Log in to $device first';
  }

  @override
  String docKeptFull(String device) {
    return 'Old versions on $device are full. New edits wait.';
  }

  @override
  String get docDraft => 'You were writing something. Tap to go on.';

  @override
  String get docDropAsk => 'Discard what you wrote?';

  @override
  String get docDropKeep => 'Keep writing';

  @override
  String get docDropOk => 'Discard';

  @override
  String get docOverlap => 'This sentence already has a note';

  @override
  String get docNoNote => 'That note is gone';

  @override
  String get docNoVersion => 'That version is gone';

  @override
  String get docGone => 'The file is gone';

  @override
  String get docEnded => 'That terminal has ended, so this can\'t be changed';

  @override
  String get docNoEditHere => 'This text can\'t be changed from here. Pick a paragraph next to it.';

  @override
  String get docVersionGit => 'That version has Git conflict marks, so it can\'t come back';

  @override
  String docUnsent(int n) {
    return '$n not sent yet';
  }

  @override
  String get docNotesFence => 'A code block in the notes file has no end. Fix it on the computer.';

  @override
  String docNotTaken(String device) {
    return '$device did not take this change';
  }

  @override
  String get docLeaveGone => 'Leave it out';

  @override
  String docSince(String time) {
    return 'Changes since $time';
  }

  @override
  String docRestoreAt(String time) {
    return 'Go back to the $time version';
  }

  @override
  String get docEditSection => 'Edit section';

  @override
  String get docEditWhole => 'Edit whole document';

  @override
  String get docWholeTooLong => 'Too long to edit as a whole. Edit a section instead.';

  @override
  String get docNoSection => 'This document has no headings, so it can\'t be edited by section';

  @override
  String docHeld(String device, String section) {
    return '$device is editing \"$section\"';
  }

  @override
  String docHeldWhole(String device) {
    return '$device is editing the whole document';
  }

  @override
  String docSavedMerged(String device) {
    return 'Saved to $device, together with the other changes';
  }

  @override
  String get docPutBack => 'Your edit was overwritten. It has been put back.';

  @override
  String get docUndoPutBack => 'Undo';

  @override
  String get docKeepPutBack => 'Keep it';

  @override
  String get docCompareNow => 'Compare with now';

  @override
  String get docCompareThis => 'Compare with this one';

  @override
  String docUnchanged(String n) {
    return '$n paragraphs unchanged';
  }

  @override
  String docVersionOf(int n, String who) {
    return 'Version $n · $who';
  }

  @override
  String docVersionLine(String who, String section, int n) {
    return '$who changed \"$section\" and $n more';
  }

  @override
  String docVersionLineOne(String who, String section) {
    return '$who changed \"$section\"';
  }

  @override
  String docVersionOnComputer(String section, int n) {
    return 'Changed \"$section\" and $n more on the computer';
  }

  @override
  String docVersionOnComputerOne(String section) {
    return 'Changed \"$section\" on the computer';
  }

  @override
  String docVersionPutBack(String section) {
    return 'Put back by rApp: \"$section\"';
  }

  @override
  String get docByRApp => 'Put back by rApp';

  @override
  String docByTool(String tool, String where) {
    return '$tool ($where)';
  }

  @override
  String get docTopPart => 'the beginning';

  @override
  String docCompareNowTitle(int n) {
    return 'Version $n and now';
  }

  @override
  String docCompareTwoTitle(int a, int b) {
    return 'Version $a and version $b';
  }

  @override
  String docSumChanged(int n) {
    return '$n changed';
  }

  @override
  String docSumAdded(int n) {
    return '$n added';
  }

  @override
  String docSumRemoved(int n) {
    return '$n removed';
  }

  @override
  String get docSumSame => 'No differences';

  @override
  String get docSentenceBoth => 'This sentence was changed on both sides';

  @override
  String get docKeepBothSentences => 'Keep both';

  @override
  String get docUseOther => 'Use another computer';

  @override
  String get docLooking => 'Looking for this document on your other computers…';

  @override
  String docFoundOn(String device, String time, int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n differences',
      one: '1 difference',
    );
    return '$device: version of $time, $_temp0 from this phone';
  }

  @override
  String get docFoundNone => 'None of your other computers has this document';

  @override
  String get docNoHome => 'This document is not in a vault or a Git repository, so other computers can\'t have it';

  @override
  String docUnsentGoes(int n, String device) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n changes not sent yet will go to $device',
      one: '1 change not sent yet will go to $device',
    );
    return '$_temp0';
  }

  @override
  String docMakeMain(String device) {
    return 'Make $device the main one';
  }

  @override
  String docSwitchAsk(String old) {
    return 'Changes made on $old after this won\'t come over by themselves. Switch?';
  }

  @override
  String docSwitched(String device, String date) {
    return 'Now kept on $device (since $date)';
  }

  @override
  String docMovedTo(String device) {
    return 'This document is now kept on $device';
  }

  @override
  String docBehind(String device, int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$device has $n changes made after the switch',
      one: '$device has 1 change made after the switch',
    );
    return '$_temp0';
  }

  @override
  String get docBringOver => 'Bring over';

  @override
  String docSwitchBack(String device) {
    return 'Switch back to $device';
  }

  @override
  String get docSectionTooLong => 'This section is too long to edit here';

  @override
  String get docCannotEditNow => 'Can\'t edit it right now. Try again later.';

  @override
  String get docSwitchYes => 'Switch';

  @override
  String docFoundOnPlain(String device, String time) {
    return '$device: version of $time';
  }

  @override
  String get docSwitchFailed => 'Couldn\'t switch. Try again later.';

  @override
  String get docWhereFailed => 'Couldn\'t look on your other computers. Try again later.';

  @override
  String get homeHoldGroup => 'Hold to talk to Everyone';

  @override
  String get homeGroupShort => 'Everyone';

  @override
  String homeGroupSaid(String name, String how) {
    return 'Said to $name · $how';
  }

  @override
  String get assistantMoved => 'What you say now goes to Everyone: hold to talk on the home page. Notes kept on this phone before stay here.';

  @override
  String get replyAllowSession => 'Allow for this session';

  @override
  String replyAllowProject(String project) {
    return 'Allow in $project';
  }

  @override
  String get replyAllowedSession => 'Allowed for this session';

  @override
  String replyAllowedProject(String project) {
    return 'Allowed in $project';
  }
}
