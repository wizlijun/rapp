#import "SemanticsGuard.h"

#import <objc/message.h>
#include <stdlib.h>
#include <string.h>

_Static_assert(offsetof(RappFlutterSemanticsNode2Header, struct_size) == 0x000, "struct_size offset");
_Static_assert(offsetof(RappFlutterSemanticsNode2Header, id) == 0x008, "id offset");
_Static_assert(offsetof(RappFlutterSemanticsNode2Header, child_count) == 0x0e8, "child_count offset");
_Static_assert(offsetof(RappFlutterSemanticsNode2Header, children_in_traversal_order) == 0x0f0,
               "children_in_traversal_order offset");
_Static_assert(offsetof(RappFlutterSemanticsNode2Header, children_in_hit_test_order) == 0x0f8,
               "children_in_hit_test_order offset");

_Static_assert(offsetof(RappFlutterSemanticsUpdate2, struct_size) == 0x000, "update struct_size offset");
_Static_assert(offsetof(RappFlutterSemanticsUpdate2, node_count) == 0x008, "node_count offset");
_Static_assert(offsetof(RappFlutterSemanticsUpdate2, nodes) == 0x010, "nodes offset");
_Static_assert(offsetof(RappFlutterSemanticsUpdate2, custom_action_count) == 0x018, "custom_action_count offset");
_Static_assert(offsetof(RappFlutterSemanticsUpdate2, custom_actions) == 0x020, "custom_actions offset");
_Static_assert(offsetof(RappFlutterSemanticsUpdate2, view_id) == 0x028, "view_id offset");

static const size_t kMinUpdateStructSize =
    offsetof(RappFlutterSemanticsUpdate2, custom_actions) + sizeof(const void *const *);
static const size_t kMinNodeStructSize =
    offsetof(RappFlutterSemanticsNode2Header, children_in_traversal_order) + sizeof(const int32_t *);
static const int32_t kFlutterRootSemanticsNodeId = 0;

typedef struct {
  int32_t key;
  size_t value;
  uint8_t state;  // 0 = empty, 1 = occupied, 2 = visited
} IntIndexSlot;

typedef struct {
  IntIndexSlot *slots;
  size_t mask;
  size_t count;
} IntIndexMap;

static uint32_t hashInt32(int32_t x) {
  uint32_t v = (uint32_t)x;
  v ^= v >> 16;
  v *= 0x7feb352du;
  v ^= v >> 15;
  v *= 0x846ca68bu;
  v ^= v >> 16;
  return v;
}

static BOOL mapInit(IntIndexMap *map, size_t expectedCount) {
  size_t cap = 16;
  while (cap < expectedCount * 2) {
    if (cap > (SIZE_MAX >> 1)) return NO;
    cap <<= 1;
  }
  map->slots = (IntIndexSlot *)calloc(cap, sizeof(IntIndexSlot));
  if (!map->slots) return NO;
  map->mask = cap - 1;
  map->count = 0;
  return YES;
}

static void mapFree(IntIndexMap *map) {
  free(map->slots);
  map->slots = NULL;
  map->mask = 0;
  map->count = 0;
}

static IntIndexSlot *mapFind(IntIndexMap *map, int32_t key) {
  size_t idx = (size_t)hashInt32(key) & map->mask;
  for (;;) {
    IntIndexSlot *slot = &map->slots[idx];
    if (slot->state == 0) return NULL;
    if (slot->key == key) return slot;
    idx = (idx + 1) & map->mask;
  }
}

/// Inserts or overwrites `key -> value`. Returns YES if this key was newly inserted.
static BOOL mapPut(IntIndexMap *map, int32_t key, size_t value) {
  size_t idx = (size_t)hashInt32(key) & map->mask;
  for (;;) {
    IntIndexSlot *slot = &map->slots[idx];
    if (slot->state == 0) {
      slot->key = key;
      slot->value = value;
      slot->state = 1;
      map->count++;
      return YES;
    }
    if (slot->key == key) {
      slot->value = value;
      return NO;
    }
    idx = (idx + 1) & map->mask;
  }
}

void RappSemanticsGuardOnEnabledChanged(RappSemanticsGuardState *state, BOOL enabled) {
  if (!state) return;
  if (!enabled) {
    state->semanticsEnabled = NO;
    state->rootInitialized = NO;
  } else if (!state->semanticsEnabled) {
    state->semanticsEnabled = YES;
    state->rootInitialized = NO;
  }
}

RappSemanticsFilterDecision RappSemanticsFilterUpdate(
    RappSemanticsGuardState *state,
    const void *rawUpdate,
    const RappFlutterSemanticsNode2Header ***outFilteredNodes,
    size_t *outFilteredCount) {
  *outFilteredNodes = NULL;
  *outFilteredCount = 0;

  if (!state || !rawUpdate) {
    return RappSemanticsForwardOriginal;
  }

  const RappFlutterSemanticsUpdate2 *update = (const RappFlutterSemanticsUpdate2 *)rawUpdate;
  if (update->struct_size < kMinUpdateStructSize) {
    return RappSemanticsForwardOriginal;
  }
  if (update->node_count == 0 || update->nodes == NULL) {
    return RappSemanticsForwardOriginal;
  }

  const size_t n = update->node_count;
  size_t totalChildren = 0;
  for (size_t i = 0; i < n; ++i) {
    const RappFlutterSemanticsNode2Header *node = update->nodes[i];
    if (node == NULL) {
      return RappSemanticsDrop;
    }
    if (node->struct_size < kMinNodeStructSize) {
      return RappSemanticsForwardOriginal;
    }
    if (node->child_count > 0 && node->children_in_traversal_order == NULL) {
      return RappSemanticsDrop;
    }
    if (node->child_count > SIZE_MAX - totalChildren) {
      return RappSemanticsDrop;
    }
    totalChildren += node->child_count;
  }

  // Build effective node map (last-write-wins, matching pending_semantics_node_updates_[node.id]).
  IntIndexMap nodeMap = {0};
  if (!mapInit(&nodeMap, n)) {
    return RappSemanticsDrop;
  }
  for (size_t i = 0; i < n; ++i) {
    mapPut(&nodeMap, update->nodes[i]->id, i);
  }

  if (!state->rootInitialized) {
    // On an uninitialized AXTree (root_id == kInvalidAXID), AccessibilityBridge::CommitUpdates()
    // partitions pending updates into subtrees in unordered_map order and assigns
    // `ax_update.root_id = results.back().front().id`.
    // Ensure node 0 exists and forward ONLY a valid, complete, cycle-free tree rooted at 0 so
    // `results` has exactly one subtree with root 0 and Unserialize succeeds.
    IntIndexSlot *rootSlot = mapFind(&nodeMap, kFlutterRootSemanticsNodeId);
    if (rootSlot == NULL) {
      mapFree(&nodeMap);
      return RappSemanticsDrop;
    }

    size_t *queue = (size_t *)malloc(nodeMap.count * sizeof(size_t));
    const RappFlutterSemanticsNode2Header **reachable =
        (const RappFlutterSemanticsNode2Header **)malloc(
            nodeMap.count * sizeof(const RappFlutterSemanticsNode2Header *));
    if (!queue || !reachable) {
      free(queue);
      free(reachable);
      mapFree(&nodeMap);
      return RappSemanticsDrop;
    }

    size_t qHead = 0;
    size_t qTail = 0;
    rootSlot->state = 2;
    queue[qTail] = (size_t)(rootSlot - nodeMap.slots);
    reachable[qTail] = update->nodes[rootSlot->value];
    qTail++;

    BOOL validTree = YES;
    while (qHead < qTail && validTree) {
      const IntIndexSlot *curSlot = &nodeMap.slots[queue[qHead++]];
      const RappFlutterSemanticsNode2Header *cur = update->nodes[curSlot->value];
      for (size_t c = 0; c < cur->child_count; ++c) {
        int32_t childId = cur->children_in_traversal_order[c];
        IntIndexSlot *childSlot = mapFind(&nodeMap, childId);
        // Every child must exist in the initial update and appear at most once (no cycle / dual parent).
        if (childSlot == NULL || childSlot->state == 2) {
          validTree = NO;
          break;
        }
        childSlot->state = 2;
        queue[qTail] = (size_t)(childSlot - nodeMap.slots);
        reachable[qTail] = update->nodes[childSlot->value];
        qTail++;
      }
    }

    free(queue);
    mapFree(&nodeMap);

    if (!validTree) {
      free(reachable);
      return RappSemanticsDrop;
    }

    state->rootInitialized = YES;
    if (qTail == n) {
      free(reachable);
      return RappSemanticsForwardOriginal;
    }
    *outFilteredNodes = reachable;
    *outFilteredCount = qTail;
    return RappSemanticsForwardFiltered;
  }

  // Root is already initialized to 0 (the only node in ui::AXTree with parent() == nullptr).
  // Guard against:
  // 1) Any node listing root 0 as a child -> CreateRemoveReparentedNodesUpdate() dereferences
  //    tree_->GetFromId(0)->parent()->id() (SIGSEGV at 0x48).
  // 2) Duplicate child_id across updated parents in the same batch -> CreateRemoveReparentedNodesUpdate()
  //    erases from old parent's child_ids twice without checking std::find != end().
  IntIndexMap seenChildren = {0};
  if (totalChildren > 0 && !mapInit(&seenChildren, totalChildren)) {
    mapFree(&nodeMap);
    return RappSemanticsDrop;
  }

  BOOL validIncremental = YES;
  const size_t cap = nodeMap.mask + 1;
  for (size_t s = 0; s < cap && validIncremental; ++s) {
    if (nodeMap.slots[s].state == 0) continue;
    const RappFlutterSemanticsNode2Header *node = update->nodes[nodeMap.slots[s].value];
    for (size_t c = 0; c < node->child_count; ++c) {
      int32_t childId = node->children_in_traversal_order[c];
      if (childId == kFlutterRootSemanticsNodeId) {
        validIncremental = NO;
        break;
      }
      if (totalChildren > 0 && !mapPut(&seenChildren, childId, 1)) {
        validIncremental = NO;
        break;
      }
    }
  }

  mapFree(&seenChildren);
  mapFree(&nodeMap);
  return validIncremental ? RappSemanticsForwardOriginal : RappSemanticsDrop;
}

#if __has_include(<FlutterMacOS/FlutterMacOS.h>) && !defined(RAPP_SEMANTICS_GUARD_NO_FLUTTER)

@interface FlutterViewController (RappSemanticsPrivate)
- (void)updateSemantics:(const void *)update;
- (void)notifySemanticsEnabledChanged;
@end

@implementation RappFlutterViewController {
  RappSemanticsGuardState _semanticsGuard;
}

- (BOOL)rapp_engineSemanticsEnabled {
  FlutterEngine *engine = self.engine;
  if (!engine) return NO;
  SEL sel = NSSelectorFromString(@"semanticsEnabled");
  if (![engine respondsToSelector:sel]) return YES;
  return ((BOOL (*)(id, SEL))objc_msgSend)(engine, sel);
}

- (void)notifySemanticsEnabledChanged {
  if ([FlutterViewController instancesRespondToSelector:@selector(notifySemanticsEnabledChanged)]) {
    [super notifySemanticsEnabledChanged];
  }
  SEL sel = NSSelectorFromString(@"semanticsEnabled");
  FlutterEngine *engine = self.engine;
  if (engine && [engine respondsToSelector:sel]) {
    BOOL enabled = ((BOOL (*)(id, SEL))objc_msgSend)(engine, sel);
    RappSemanticsGuardOnEnabledChanged(&_semanticsGuard, enabled);
  } else {
    _semanticsGuard.rootInitialized = NO;
  }
}

- (void)updateSemantics:(const void *)rawUpdate {
  if (![FlutterViewController instancesRespondToSelector:@selector(updateSemantics:)]) {
    return;
  }
  if (![self rapp_engineSemanticsEnabled]) {
    RappSemanticsGuardOnEnabledChanged(&_semanticsGuard, NO);
    [super updateSemantics:rawUpdate];
    return;
  }
  if (!_semanticsGuard.semanticsEnabled) {
    RappSemanticsGuardOnEnabledChanged(&_semanticsGuard, YES);
  }

  const RappFlutterSemanticsNode2Header **filteredNodes = NULL;
  size_t filteredCount = 0;
  RappSemanticsFilterDecision decision = RappSemanticsFilterUpdate(
      &_semanticsGuard, rawUpdate, &filteredNodes, &filteredCount);

  switch (decision) {
    case RappSemanticsForwardOriginal:
      [super updateSemantics:rawUpdate];
      break;
    case RappSemanticsForwardFiltered: {
      const RappFlutterSemanticsUpdate2 *orig = (const RappFlutterSemanticsUpdate2 *)rawUpdate;
      uint8_t *copyBuf = (uint8_t *)malloc(orig->struct_size);
      if (copyBuf != NULL) {
        memcpy(copyBuf, rawUpdate, orig->struct_size);
        RappFlutterSemanticsUpdate2 *copy = (RappFlutterSemanticsUpdate2 *)copyBuf;
        copy->node_count = filteredCount;
        copy->nodes = filteredNodes;
        [super updateSemantics:copyBuf];
        free(copyBuf);
      } else {
        _semanticsGuard.rootInitialized = NO;
      }
      free(filteredNodes);
      break;
    }
    case RappSemanticsDrop:
      free(filteredNodes);
      break;
  }
}

@end

#endif
