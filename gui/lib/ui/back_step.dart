// What the Android back key does, one layer per press: the open layers first (top-most first), then fullscreen, then
// the overview, then the app goes to the back. Menus are Navigator routes and pop before this is asked.
enum BackStep { closeCorner, closePanel, closeLogs, closeComposer, leaveFullscreen, toOverview, toSystem }

BackStep backStep({
  required bool corner,
  required bool panel,
  required bool logs,
  required bool composer,
  required bool fullscreen,
  required bool overview,
}) {
  if (corner) return BackStep.closeCorner;
  if (panel) return BackStep.closePanel;
  if (logs) return BackStep.closeLogs;
  if (composer) return BackStep.closeComposer;
  if (fullscreen) return BackStep.leaveFullscreen;
  if (!overview) return BackStep.toOverview;
  return BackStep.toSystem;
}
