// Paper's dialogs, menus and sheets (SF-261213-15): simply there and simply gone, no fade or slide; on e-ink every
// step of one is a slow redraw that smears. Material gives no theme setting for this, so every place that opens one
// passes [popupMotion]; popup_motion_test.dart reads lib/ and fails on one that does not.
import 'package:flutter/material.dart';

import 'tokens.dart';

/// No motion in Paper; null (Material's own) in every other theme. For showDialog's animationStyle,
/// showModalBottomSheet's and ModalBottomSheetRoute's sheetAnimationStyle, showMenu's popUpAnimationStyle.
AnimationStyle? popupMotion(BuildContext context) =>
    Theme.of(context).extension<RappTokens>()?.eink == true ? AnimationStyle.noAnimation : null;
