// Standalone regression probe for SemanticsGuard: compiles production code without Flutter.
#define RAPP_SEMANTICS_GUARD_NO_FLUTTER 1
#import "../Runner/SemanticsGuard.m"

#include <stdio.h>
#include <stdlib.h>

static void check(BOOL okay, const char *what) {
  if (!okay) {
    fprintf(stderr, "FAIL: %s\n", what);
    exit(1);
  }
}

static RappFlutterSemanticsNode2Header makeNode(int32_t nodeId, const int32_t *children, size_t childCount) {
  RappFlutterSemanticsNode2Header n;
  memset(&n, 0, sizeof(n));
  n.struct_size = 392;  // Flutter 3.44 FlutterSemanticsNode2 size
  n.id = nodeId;
  n.child_count = childCount;
  n.children_in_traversal_order = children;
  n.children_in_hit_test_order = children;
  return n;
}

static RappFlutterSemanticsUpdate2 makeUpdate(const RappFlutterSemanticsNode2Header *const *nodes, size_t count) {
  RappFlutterSemanticsUpdate2 u;
  memset(&u, 0, sizeof(u));
  u.struct_size = sizeof(RappFlutterSemanticsUpdate2);
  u.node_count = count;
  u.nodes = nodes;
  return u;
}

int main(void) {
  @autoreleasepool {
    const RappFlutterSemanticsNode2Header **filtered = NULL;
    size_t filteredCount = 0;

    // 1. Initial partial update without root 0 (exact crash trigger: node 14 would become AXTree root).
    {
      RappSemanticsGuardState st = {YES, NO};
      int32_t c14[] = {15};
      RappFlutterSemanticsNode2Header n14 = makeNode(14, c14, 1);
      RappFlutterSemanticsNode2Header n15 = makeNode(15, NULL, 0);
      const RappFlutterSemanticsNode2Header *nodes[] = {&n14, &n15};
      RappFlutterSemanticsUpdate2 u = makeUpdate(nodes, 2);
      RappSemanticsFilterDecision d = RappSemanticsFilterUpdate(&st, &u, &filtered, &filteredCount);
      check(d == RappSemanticsDrop, "drop partial initial update without root 0");
      check(!st.rootInitialized, "root stays uninitialized after drop");
      check(filtered == NULL && filteredCount == 0, "no filtered output on drop");
    }

    // 2. Initial update with root 0 PLUS disconnected orphan subtree (14 -> 15): filter out orphans.
    {
      RappSemanticsGuardState st = {YES, NO};
      int32_t c0[] = {1};
      int32_t c14[] = {15};
      RappFlutterSemanticsNode2Header n0 = makeNode(0, c0, 1);
      RappFlutterSemanticsNode2Header n1 = makeNode(1, NULL, 0);
      RappFlutterSemanticsNode2Header n14 = makeNode(14, c14, 1);
      RappFlutterSemanticsNode2Header n15 = makeNode(15, NULL, 0);
      const RappFlutterSemanticsNode2Header *nodes[] = {&n14, &n15, &n0, &n1};
      RappFlutterSemanticsUpdate2 u = makeUpdate(nodes, 4);
      RappSemanticsFilterDecision d = RappSemanticsFilterUpdate(&st, &u, &filtered, &filteredCount);
      check(d == RappSemanticsForwardFiltered, "filter disconnected orphan subtree on init");
      check(st.rootInitialized, "root initialized after filtered init");
      check(filteredCount == 2 && filtered != NULL, "only reachable nodes kept");
      check(filtered[0]->id == 0 && filtered[1]->id == 1, "reachable order starts at root 0");
      free(filtered);
      filtered = NULL;
    }

    // 3. Clean initial tree rooted at 0: zero-copy forward original.
    {
      RappSemanticsGuardState st = {YES, NO};
      int32_t c0[] = {1, 2};
      RappFlutterSemanticsNode2Header n0 = makeNode(0, c0, 2);
      RappFlutterSemanticsNode2Header n1 = makeNode(1, NULL, 0);
      RappFlutterSemanticsNode2Header n2 = makeNode(2, NULL, 0);
      const RappFlutterSemanticsNode2Header *nodes[] = {&n0, &n1, &n2};
      RappFlutterSemanticsUpdate2 u = makeUpdate(nodes, 3);
      RappSemanticsFilterDecision d = RappSemanticsFilterUpdate(&st, &u, &filtered, &filteredCount);
      check(d == RappSemanticsForwardOriginal, "clean initial tree forwards original");
      check(st.rootInitialized, "root initialized after clean init");
      check(filtered == NULL, "no allocation on clean init");
    }

    // 4. Initial tree missing a referenced child -> drop (AXTree::Unserialize would fail).
    {
      RappSemanticsGuardState st = {YES, NO};
      int32_t c0[] = {1, 99};
      RappFlutterSemanticsNode2Header n0 = makeNode(0, c0, 2);
      RappFlutterSemanticsNode2Header n1 = makeNode(1, NULL, 0);
      const RappFlutterSemanticsNode2Header *nodes[] = {&n0, &n1};
      RappFlutterSemanticsUpdate2 u = makeUpdate(nodes, 2);
      RappSemanticsFilterDecision d = RappSemanticsFilterUpdate(&st, &u, &filtered, &filteredCount);
      check(d == RappSemanticsDrop, "drop incomplete initial tree with missing child");
      check(!st.rootInitialized, "root stays uninitialized on missing child");
    }

    // 5. Initial tree with cycle or dual parent -> drop.
    {
      RappSemanticsGuardState st = {YES, NO};
      int32_t c0[] = {1};
      int32_t c1[] = {0};
      RappFlutterSemanticsNode2Header n0 = makeNode(0, c0, 1);
      RappFlutterSemanticsNode2Header n1 = makeNode(1, c1, 1);
      const RappFlutterSemanticsNode2Header *nodes[] = {&n0, &n1};
      RappFlutterSemanticsUpdate2 u = makeUpdate(nodes, 2);
      check(RappSemanticsFilterUpdate(&st, &u, &filtered, &filteredCount) == RappSemanticsDrop,
            "drop cyclic initial tree");
      check(!st.rootInitialized, "root stays uninitialized on cycle");

      int32_t c0b[] = {1, 2};
      int32_t c1b[] = {3};
      int32_t c2b[] = {3};
      RappFlutterSemanticsNode2Header n0b = makeNode(0, c0b, 2);
      RappFlutterSemanticsNode2Header n1b = makeNode(1, c1b, 1);
      RappFlutterSemanticsNode2Header n2b = makeNode(2, c2b, 1);
      RappFlutterSemanticsNode2Header n3b = makeNode(3, NULL, 0);
      const RappFlutterSemanticsNode2Header *nodes2[] = {&n0b, &n1b, &n2b, &n3b};
      RappFlutterSemanticsUpdate2 u2 = makeUpdate(nodes2, 4);
      check(RappSemanticsFilterUpdate(&st, &u2, &filtered, &filteredCount) == RappSemanticsDrop,
            "drop dual-parent initial tree");
    }

    // 6. Valid incremental update (reparenting node 14 from 10 to 12) -> forward original.
    {
      RappSemanticsGuardState st = {YES, YES};
      int32_t c12[] = {14};
      RappFlutterSemanticsNode2Header n10 = makeNode(10, NULL, 0);
      RappFlutterSemanticsNode2Header n12 = makeNode(12, c12, 1);
      RappFlutterSemanticsNode2Header n14 = makeNode(14, NULL, 0);
      const RappFlutterSemanticsNode2Header *nodes[] = {&n10, &n12, &n14};
      RappFlutterSemanticsUpdate2 u = makeUpdate(nodes, 3);
      check(RappSemanticsFilterUpdate(&st, &u, &filtered, &filteredCount) == RappSemanticsForwardOriginal,
            "valid incremental reparent forwards original");
    }

    // 7. Subsequent update referencing root 0 as a child -> drop.
    {
      RappSemanticsGuardState st = {YES, YES};
      int32_t c12[] = {0};
      RappFlutterSemanticsNode2Header n12 = makeNode(12, c12, 1);
      const RappFlutterSemanticsNode2Header *nodes[] = {&n12};
      RappFlutterSemanticsUpdate2 u = makeUpdate(nodes, 1);
      check(RappSemanticsFilterUpdate(&st, &u, &filtered, &filteredCount) == RappSemanticsDrop,
            "drop incremental update referencing root 0 as child");
    }

    // 8. Subsequent update with two parents claiming the same child -> drop.
    {
      RappSemanticsGuardState st = {YES, YES};
      int32_t c10[] = {14};
      int32_t c12[] = {14};
      RappFlutterSemanticsNode2Header n10 = makeNode(10, c10, 1);
      RappFlutterSemanticsNode2Header n12 = makeNode(12, c12, 1);
      const RappFlutterSemanticsNode2Header *nodes[] = {&n10, &n12};
      RappFlutterSemanticsUpdate2 u = makeUpdate(nodes, 2);
      check(RappSemanticsFilterUpdate(&st, &u, &filtered, &filteredCount) == RappSemanticsDrop,
            "drop incremental update with duplicate child across parents");
    }

    // 9. Duplicate node ID in same batch: last-write-wins overrides stale entry.
    {
      RappSemanticsGuardState st = {YES, YES};
      int32_t c10Old[] = {14};
      int32_t c12[] = {14};
      RappFlutterSemanticsNode2Header n10Old = makeNode(10, c10Old, 1);
      RappFlutterSemanticsNode2Header n10New = makeNode(10, NULL, 0);
      RappFlutterSemanticsNode2Header n12 = makeNode(12, c12, 1);
      const RappFlutterSemanticsNode2Header *nodes[] = {&n10Old, &n10New, &n12};
      RappFlutterSemanticsUpdate2 u = makeUpdate(nodes, 3);
      check(RappSemanticsFilterUpdate(&st, &u, &filtered, &filteredCount) == RappSemanticsForwardOriginal,
            "last-write-wins duplicate node ID does not false-positive");
    }

    // 10. Semantics toggle OFF -> ON resets rootInitialized; redundant YES -> YES preserves it.
    {
      RappSemanticsGuardState st = {YES, YES};
      RappSemanticsGuardOnEnabledChanged(&st, YES);
      check(st.semanticsEnabled && st.rootInitialized, "redundant YES->YES preserves rootInitialized");

      RappSemanticsGuardOnEnabledChanged(&st, NO);
      check(!st.semanticsEnabled && !st.rootInitialized, "OFF clears rootInitialized");

      RappSemanticsGuardOnEnabledChanged(&st, YES);
      check(st.semanticsEnabled && !st.rootInitialized, "re-enabling requires fresh root 0");

      int32_t c14[] = {15};
      RappFlutterSemanticsNode2Header n14 = makeNode(14, c14, 1);
      const RappFlutterSemanticsNode2Header *nodes[] = {&n14};
      RappFlutterSemanticsUpdate2 u = makeUpdate(nodes, 1);
      check(RappSemanticsFilterUpdate(&st, &u, &filtered, &filteredCount) == RappSemanticsDrop,
            "drop stale incremental update after semantics re-enable");
    }

    // 11. Smaller unknown struct_size fails open safely.
    {
      RappSemanticsGuardState st = {YES, NO};
      RappFlutterSemanticsUpdate2 u;
      memset(&u, 0, sizeof(u));
      u.struct_size = 16;
      check(RappSemanticsFilterUpdate(&st, &u, &filtered, &filteredCount) == RappSemanticsForwardOriginal,
            "unknown small struct_size fails open");
    }

    printf("OK: all semantics-guard-probe checks passed\n");
  }
  return 0;
}
