// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'chat_l10n.dart';

// ignore_for_file: type=lint

/// The translations for English (`en`).
class ChatL10nEn extends ChatL10n {
  ChatL10nEn([String locale = 'en']) : super(locale);

  @override
  String get metricNotLinked => 'Not connected yet';

  @override
  String get metricJustNow => 'Just now';

  @override
  String metricMinutesAgo(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n min ago',
      one: '1 min ago',
    );
    return '$_temp0';
  }

  @override
  String metricHoursAgo(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n hr ago',
      one: '1 hr ago',
    );
    return '$_temp0';
  }

  @override
  String metricDaysAgo(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n days ago',
      one: '1 day ago',
    );
    return '$_temp0';
  }

  @override
  String metricLeft(String abbr, int value) {
    return '$abbr: $value left';
  }

  @override
  String get chatTitle => 'Chat';

  @override
  String get chatStatusNeedsYou => 'Waiting for you';

  @override
  String get chatStatusNews => 'Has news';

  @override
  String get chatStatusWorking => 'Working';

  @override
  String get chatStatusIdle => 'Free';

  @override
  String get chatStatusOffline => 'Offline';

  @override
  String get chatNoHosts => 'No Host is on duty yet';

  @override
  String chatListFailed(String why) {
    return 'Could not get the list: $why';
  }

  @override
  String chatEarlierNotes(int n) {
    return 'Notes on this phone ($n) ›';
  }

  @override
  String get chatGoTerminal => 'Terminal ›';

  @override
  String chatTermNotFound(String name) {
    return 'Can\'t find $name\'s terminal.';
  }

  @override
  String get chatTryAgain => 'Try again';

  @override
  String get chatOfflineSeen => 'Offline · last seen';

  @override
  String get chatOldDevice => 'That device runs an older rApp: these may not be the latest turns';

  @override
  String chatLogFailed(String why) {
    return 'Could not get the chat: $why';
  }

  @override
  String get chatNoHistory => 'Nothing said yet';

  @override
  String get chatNewConvo => 'New conversation';

  @override
  String get chatShowAll => 'Show all';

  @override
  String get chatShowLess => 'Show less';

  @override
  String get chatProcess => 'Steps ›';

  @override
  String chatFrom(String who) {
    return '(from $who)';
  }

  @override
  String get chatFromAuto => '(patrol)';

  @override
  String get chatFromOwn => '(on its own)';

  @override
  String get chatTypedInTerm => '(typed in the terminal)';

  @override
  String get chatHold => 'Hold to talk';

  @override
  String get chatInputHint => 'Type…';

  @override
  String get chatSay => 'Say';

  @override
  String get chatSayNow => 'Say now';

  @override
  String get chatQueue => 'After this turn';

  @override
  String get chatStop => 'Stop';

  @override
  String chatStopNot(String why) {
    return 'Didn\'t stop: $why';
  }

  @override
  String get chatWhyNotWorking => 'it isn\'t working now';

  @override
  String get chatWhyNoStop => 'its program has no stop key rApp knows';

  @override
  String chatAnswering(String ask) {
    return 'You\'re answering: $ask';
  }

  @override
  String get chatSentNow => 'Sent';

  @override
  String get chatSentStep => 'Sent · it reads this when this step is done';

  @override
  String get chatSentRound => 'Sent · it reads this when this turn is done';

  @override
  String get chatSentTyping => 'Sent · it goes in once nobody types in its terminal';

  @override
  String get chatRead => 'It read this';

  @override
  String chatNotSent(String why) {
    return 'Not sent · $why';
  }

  @override
  String get chatUnsure => 'Not sure · sent, no answer yet';

  @override
  String get chatWaitFree => 'Send when it\'s free';

  @override
  String get chatWaitingFree => 'Waiting till it\'s free…';

  @override
  String get chatCancel => 'Cancel';

  @override
  String get chatWhyWorking => 'it\'s busy and can\'t take this now';

  @override
  String get chatWhyBlocked => 'it\'s waiting for your answer';

  @override
  String get chatWhyTyped => 'someone is typing in its terminal';

  @override
  String get chatWhyBusy => 'it just changed what it\'s doing; try again';

  @override
  String get chatWhyNoHost => 'no Host is on duty there';

  @override
  String get chatWhyStarting => 'the Host just started; try again in a moment';

  @override
  String get chatWhyDown => 'the Host\'s program isn\'t running';

  @override
  String get chatWhyTooLong => 'too long';

  @override
  String get chatWhyEmpty => 'nothing to send';

  @override
  String get chatWhyQueueFull => 'too many lines wait already';

  @override
  String chatWhyOffline(String device) {
    return 'can\'t reach $device';
  }

  @override
  String get chatWhyOld => 'that device\'s rApp is too old for this';

  @override
  String chatWhyOther(String code) {
    return 'something went wrong ($code)';
  }

  @override
  String get chatRoleGardener => 'Gardener';

  @override
  String chatUnseen(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n new answers',
      one: '1 new answer',
    );
    return '$_temp0';
  }

  @override
  String get rtTitle => 'Round table canvas';

  @override
  String rtSummaryNeeds(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n waiting for you',
      one: '1 waiting for you',
    );
    return '$_temp0';
  }

  @override
  String rtSummaryNews(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n have news',
      one: '1 has news',
    );
    return '$_temp0';
  }

  @override
  String rtSummaryJoin(String a, String b) {
    return '$a · $b';
  }

  @override
  String get rtAllQuiet => 'All quiet';

  @override
  String get rtYou => 'You';

  @override
  String get rtHonor => 'Senior';

  @override
  String get rtLead => 'Lead';

  @override
  String rtOfflineSince(String ago) {
    return 'Offline · $ago';
  }

  @override
  String get rtSeeAll => 'See all';

  @override
  String get rtOpenChat => 'Open chat';

  @override
  String rtTalkTo(String name) {
    return 'Talking to $name:';
  }

  @override
  String get rtHoldHint => 'Let go to send · Slide off to cancel';

  @override
  String get rtNoVoice => 'Hold to talk is off on this device';

  @override
  String get rtVoiceFailed => 'Could not start listening';

  @override
  String get rtTalkInterrupted => 'Not sent: the hold was cut off. Your words are in the box below';

  @override
  String get rtTalkSlidOff => 'Let go off the avatar, so nothing was sent';

  @override
  String get rtHeardNothing => 'Heard nothing, so nothing was sent';

  @override
  String get rtTalkDropped => 'You left the round table while holding. What you said was not sent';

  @override
  String get rtTalkUnsure => 'Not sure it arrived. Your words are in the box below. Say them again if no answer comes';

  @override
  String get rtAnswerFirst => 'It is waiting for your answer. Answer its question first';

  @override
  String get rtChatNotReady => 'The chat page is not connected yet';

  @override
  String get rtDraftLabel => 'What you said';

  @override
  String get rtNoSource => 'This device cannot reach the Hosts';

  @override
  String rtLoadFailed(String why) {
    return 'Could not get the round table: $why';
  }

  @override
  String get rtLoading => 'Finding the Hosts…';

  @override
  String get rtNoHosts => 'No Host has a seat yet';

  @override
  String get rtClose => 'Close';

  @override
  String get chatAnswerHint => 'Say something, or how it should change…';

  @override
  String get chatAnswerNot => 'Not sent · the question may be gone; look in the terminal';

  @override
  String chatWaitsFor(String name) {
    return '$name is waiting for you';
  }

  @override
  String get everyoneTitle => 'Everyone';

  @override
  String everyoneOnDuty(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n Hosts on duty',
      one: '1 Host on duty',
    );
    return '$_temp0 · each line goes to one';
  }

  @override
  String everyoneTakesIt(String name) {
    return 'No name · $name takes it';
  }

  @override
  String get everyoneInCharge => 'In charge';

  @override
  String everyoneSaidTo(String from, String to) {
    return '$from to $to';
  }

  @override
  String get everyoneNote => 'Suggestion';

  @override
  String everyoneWaits(String name) {
    return '$name needs you';
  }

  @override
  String everyoneAnswering(String name, String ask) {
    return 'You are answering $name: $ask';
  }

  @override
  String everyoneOffline(String name, String device) {
    return 'Can’t see $name: $device is offline';
  }

  @override
  String get everyoneNoNotes => 'No center service, so no suggestions here';

  @override
  String everyoneUnknownName(String name) {
    return 'No Host is called $name';
  }

  @override
  String get everyoneNoLead => 'Nobody takes unnamed lines yet. Name a Host with @';

  @override
  String everyonePair(String a, String b) {
    return 'Only what $a and $b said to each other';
  }

  @override
  String get chatBusyTitle => 'Words to a working Host';

  @override
  String chatBusyIs(String choice) {
    return 'Words to a working Host: $choice';
  }

  @override
  String get chatBusyNote => 'Press and hold \"Say\" to pick the other one.';

  @override
  String get chatYou => 'You';

  @override
  String get chatCloseToTable => 'Close the chat and go back to the round table';

  @override
  String get chatAskNo => 'No';

  @override
  String get chatAskYes => 'OK';

  @override
  String chatListFrom(String who) {
    return 'From $who';
  }

  @override
  String get chatHeld => 'Queued · goes in when this turn is done';

  @override
  String get chatUnsay => 'Take back';

  @override
  String get chatHeldRestarted => 'Not sent · the device restarted, so the queued line was dropped';

  @override
  String get chatHeldMoved => 'Not sent · the Host moved to another terminal, so the queued line was dropped';

  @override
  String get chatHeldExpired => 'Not sent · waited 4 hours and this turn still wasn\'t done';

  @override
  String get chatHeldCancelled => 'Taken back · not sent';

  @override
  String get chatUnsayFailed => 'Couldn\'t take it back · it may have gone in already';

  @override
  String rtHere(int n) {
    return '$n here';
  }

  @override
  String rtAway(int n) {
    return '$n offline';
  }

  @override
  String get chatSetHonor => 'Seat of honor';

  @override
  String chatHonorNot(String why) {
    return 'Couldn\'t make it the seat of honor: $why';
  }

  @override
  String rtHonorSide(String side) {
    return 'Seat of honor: $side';
  }

  @override
  String get rtLeftHand => 'on your left';

  @override
  String get rtRightHand => 'on your right';

  @override
  String get rtSettings => 'Round table settings';

  @override
  String get rtTidy => 'Tidy up';

  @override
  String get rtTidyTip => 'Put everyone back in the ring, nearest place first. The seat order changes to match';

  @override
  String get rtUndo => 'Undo';

  @override
  String rtTidyNot(String why) {
    return 'Couldn\'t tidy up: $why';
  }

  @override
  String get chatRolePmShort => 'PM';

  @override
  String rtSwapNot(String why) {
    return 'Couldn\'t swap seats: $why';
  }

  @override
  String chatWhyNotLinked(String device) {
    return 'This device has never connected to $device. Connect it to talk';
  }

  @override
  String get chatNotReached => 'This device isn\'t connected to it';

  @override
  String get chatNotReachedHere => 'This device isn\'t connected to it, so you can\'t talk to it here';

  @override
  String rtFirstIs(int n) {
    return 'First ring: $n seats';
  }

  @override
  String rtFirstSeats(int n) {
    return '$n seats';
  }

  @override
  String rtFirstNot(String why) {
    return 'Couldn\'t change the first ring: $why';
  }

  @override
  String get rtLineLoading => 'Looking…';

  @override
  String get rtLineNone => 'Nothing between them yet';

  @override
  String get rtLineNowhere => 'Can\'t be looked up from here';

  @override
  String get rtLineAll => 'See all';

  @override
  String rtLineFailed(String why) {
    return 'Couldn\'t get it: $why';
  }

  @override
  String get rtLineColon => ': ';

  @override
  String get charTableAnswerElsewhere => 'Can\'t answer this here. Answer it in its chat.';

  @override
  String get charTableSignInThere => 'It needs to sign in again, in its terminal.';

  @override
  String get charTableRefuseOnly => 'The command didn\'t come through in full, so here you can only refuse it.';

  @override
  String get charTable => 'Round table knights';

  @override
  String charTableFrom(String device) {
    return 'Characters from $device';
  }

  @override
  String get charTableFailed => 'This page ran into a problem. Tap to open it again.';

  @override
  String get charTableLaying => 'Setting the table…';

  @override
  String get charTableMissing => 'This rApp doesn\'t include Round table knights. Install the latest rApp to get it';

  @override
  String charTableOpenFailed(String why) {
    return 'Round table knights didn\'t open: $why';
  }

  @override
  String get charTableOtherTitle => 'Another Round table knights is open';

  @override
  String charTableOldBody(String old, String now) {
    return 'The open one is version $old. rApp includes version $now. To switch, the open one closes first, and anything you haven\'t sent in it is lost.';
  }

  @override
  String get charTableOtherBody => 'The open one isn\'t the one rApp includes, so it doesn\'t update with rApp. To switch, the open one closes first, and anything you haven\'t sent in it is lost.';

  @override
  String get charTableKeepOpen => 'Keep using it';

  @override
  String get charTableSwitch => 'Close it and switch';

  @override
  String get charTableOtherLine => 'The open Round table knights isn\'t the one rApp includes';

  @override
  String get charTableSwitchShort => 'Switch';

  @override
  String get charTableNotClosed => 'The open Round table knights didn\'t close. Close its window, then open Round table knights again';

  @override
  String get rtTvNoCenter => 'There\'s no center service, so the TV can\'t be used';

  @override
  String get rtTvUnreachable => 'Can\'t reach the center service. Try again in a moment';

  @override
  String rtTvNoChannel(String name) {
    return 'There\'s no channel called $name';
  }

  @override
  String get rtTvKeepsChanging => 'Someone else kept switching the TV. Try again';

  @override
  String get rtSpeakNoGateway => 'The LLM gateway isn\'t set up. Fill in its address and key in rApp\'s settings';

  @override
  String get rtSpeakHttps => 'The LLM gateway\'s address is https. Host voices only use http for now; a gateway shared through rApp is http';

  @override
  String rtSpeakUnreachable(String addr) {
    return 'Can\'t reach the LLM gateway ($addr)';
  }

  @override
  String get rtSpeakAuth => 'The LLM gateway doesn\'t accept this key';

  @override
  String get rtSpeakNoTts => 'The LLM gateway has no tts-lite';

  @override
  String rtSpeakNoSound(int seconds) {
    return 'No sound for $seconds seconds. Gave up';
  }

  @override
  String rtSpeakStalled(int seconds) {
    return 'No new sound for $seconds seconds. Gave up';
  }

  @override
  String rtSpeakTooLong(int seconds) {
    return 'Still not done after $seconds seconds. Gave up';
  }

  @override
  String get rtSpeakBadAudio => 'The LLM gateway didn\'t send WAV sound';

  @override
  String get rtSpeakEmpty => 'The LLM gateway sent no sound';

  @override
  String get rtSpeakCut => 'The LLM gateway\'s answer was cut off';

  @override
  String rtSpeakStatus(int status) {
    return 'The LLM gateway answered HTTP $status';
  }

  @override
  String rtSpeakGatewaySays(String message) {
    return 'The LLM gateway says: $message';
  }

  @override
  String rtSpeakServiceFailed(String code) {
    return 'The speech service didn\'t say it ($code)';
  }

  @override
  String get rtSpeakStopped => 'Stopped';

  @override
  String get rtOnboardNoCenter => 'Onboarding is kept in the center service, and that computer isn\'t connected to one';

  @override
  String get rtOnboardCenterDown => 'Can\'t reach the center service. Nothing was written or sent. Try again in a moment';

  @override
  String get rtOnboardNoTask => 'Onboarding hasn\'t been started for this Host yet';

  @override
  String get rtOnboardNotWanted => 'This onboarding didn\'t ask for that';

  @override
  String get rtOnboardFacePicked => 'The face is already picked, so you can\'t ask for three more';

  @override
  String get rtOnboardVoicePicked => 'The voice is already picked. Ask for three more voices first';

  @override
  String get rtOnboardNoCard => 'This Host doesn\'t have an identity card yet';

  @override
  String get rtOnboardNoComputer => 'No computer is online to do this';

  @override
  String rtOnboardFailed(String code) {
    return 'Didn\'t work: $code';
  }
}
