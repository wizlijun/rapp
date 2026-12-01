#import <Cocoa/Cocoa.h>

#if __has_include(<FlutterMacOS/FlutterMacOS.h>) && !defined(RAPP_SEMANTICS_GUARD_NO_FLUTTER)
#import <FlutterMacOS/FlutterMacOS.h>
#endif

#include <stddef.h>
#include <stdint.h>

NS_ASSUME_NONNULL_BEGIN

/// Prefix of Flutter's C ABI `FlutterSemanticsNode2` (embedder.h) up through child lists.
typedef struct {
  size_t struct_size;
  int32_t id;
  uint8_t _pad[0x0e8 - 0x00c];
  size_t child_count;
  const int32_t * _Nullable children_in_traversal_order;
  const int32_t * _Nullable children_in_hit_test_order;
} RappFlutterSemanticsNode2Header;

/// Prefix of Flutter's C ABI `FlutterSemanticsUpdate2` (embedder.h).
typedef struct {
  size_t struct_size;
  size_t node_count;
  const RappFlutterSemanticsNode2Header * _Nullable const * _Nullable nodes;
  size_t custom_action_count;
  const void * _Nullable const * _Nullable custom_actions;
  int64_t view_id;
} RappFlutterSemanticsUpdate2;

typedef struct {
  BOOL semanticsEnabled;
  BOOL rootInitialized;
} RappSemanticsGuardState;

typedef NS_ENUM(NSInteger, RappSemanticsFilterDecision) {
  RappSemanticsForwardOriginal = 0,
  RappSemanticsForwardFiltered = 1,
  RappSemanticsDrop = 2,
};

/// Updates guard state when `FlutterEngine.semanticsEnabled` changes (recreating/destroying
/// Flutter's `AccessibilityBridgeMac`).
void RappSemanticsGuardOnEnabledChanged(RappSemanticsGuardState *state, BOOL enabled);

/// Validates and, when needed, sanitizes a `FlutterSemanticsUpdate2` before passing it to
/// `FlutterViewController`'s `AccessibilityBridge::CommitUpdates()`.
///
/// Works around Flutter engine crash `AccessibilityBridge::CreateRemoveReparentedNodesUpdate()`
/// (flutter/flutter#175041, #195144, #196872) where an uninitialized `ui::AXTree` adopts a
/// non-root node as `tree_->root()` (`parent() == nullptr`), later triggering a SIGSEGV at `0x48`
/// when `child->parent()->id()` is dereferenced.
RappSemanticsFilterDecision RappSemanticsFilterUpdate(
    RappSemanticsGuardState *state,
    const void * _Nullable rawUpdate,
    const RappFlutterSemanticsNode2Header * _Nullable * _Nullable * _Nonnull outFilteredNodes,
    size_t *outFilteredCount);

#if __has_include(<FlutterMacOS/FlutterMacOS.h>) && !defined(RAPP_SEMANTICS_GUARD_NO_FLUTTER)
/// `FlutterViewController` subclass that guards `updateSemantics:` against engine null-parent
/// crashes in `AccessibilityBridge::CreateRemoveReparentedNodesUpdate()`.
@interface RappFlutterViewController : FlutterViewController
@end
#endif

NS_ASSUME_NONNULL_END
