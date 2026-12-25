// Projects by their names for the chat and the round table (东家 12-25): a role says which project a Host manages by the
// project's id (a uuid); what is shown is the name the app has for it in its project list. Put above the app's pages.
import 'package:flutter/widgets.dart';

class ChatProjectNames extends InheritedWidget {
  const ChatProjectNames({super.key, required this.nameOf, required super.child});

  /// A project's id to its name; null when the app does not know it.
  final String? Function(String project) nameOf;

  /// The nearest one's, or none (every project unnamed).
  static String? Function(String project) of(BuildContext context) =>
      context.getInheritedWidgetOfExactType<ChatProjectNames>()?.nameOf ?? _none;

  @override
  bool updateShouldNotify(ChatProjectNames old) => false;
}

String? _none(String _) => null;
