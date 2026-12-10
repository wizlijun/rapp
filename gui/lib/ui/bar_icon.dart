// A button of a bar: the main window's TopBar and the bar over a document (DocBar) draw theirs with this one function
// (reader-toolbar spec §3.2). A function, not a widget: [key] is the IconButton's own, as tests and focus expect.
import 'package:flutter/material.dart';

/// Every icon in a bar is drawn at this size (the network and traffic marks match its ink).
const barIconSize = 20.0;

/// The least a bar's button is across and high: its tap target.
const barIconTap = 48.0;

/// [tip]: its words, the tooltip and its name to a screen reader. [onTap] null: grey, nothing to do now.
IconButton barIcon({Key? key, required IconData icon, required String tip, VoidCallback? onTap}) => IconButton(
      key: key,
      icon: Icon(icon, size: barIconSize),
      tooltip: tip,
      onPressed: onTap,
      constraints: const BoxConstraints(minWidth: barIconTap, minHeight: barIconTap),
    );
