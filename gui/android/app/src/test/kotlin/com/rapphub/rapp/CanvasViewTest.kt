package com.rapphub.rapp

import org.junit.Assert.assertEquals
import org.junit.Test

class CanvasViewTest {
    private var t = 0L
    private val budget = RebuildBudget({ t })

    @Test fun aCrashIsMadeAgainOnce() {
        budget.loaded()
        t += 5_000
        assertEquals(true, budget.crashed())
    }

    @Test fun aSecondCrashWithin30sOfTheReloadIsTheEnd() {
        budget.loaded()
        t += 5_000
        assertEquals(true, budget.crashed())
        budget.loaded()
        t += 29_000
        assertEquals(false, budget.crashed())
    }

    @Test fun aCrashBeforeTheReloadHasLoadedIsTheEnd() {
        budget.loaded()
        assertEquals(true, budget.crashed())
        t += 60_000
        assertEquals(false, budget.crashed())
    }

    @Test fun thirtySecondsAliveGivesTheBudgetBack() {
        budget.loaded()
        assertEquals(true, budget.crashed())
        budget.loaded()
        t += 31_000
        assertEquals(true, budget.crashed())
        budget.loaded()
        t += 1_000
        assertEquals(false, budget.crashed())
    }

    /** The press a hold may come from: less than 5 s old, one hold a press, its end told once and only after a hold. */
    @Test fun aHoldIsTakenOnlyWhilePressedAndItsEndIsToldOnce() {
        val p = CanvasPress()
        assertEquals("no press", false, p.holding(0))
        p.down(1_000)
        assertEquals(true, p.holding(1_450))
        assertEquals(true, p.holding(5_999))
        assertEquals("five seconds at most", false, p.holding(6_000))
        assertEquals("a clock that went back", false, p.holding(999))
        p.tookHold()
        assertEquals(true, p.holdTaken)
        assertEquals("one hold a press", false, p.holding(1_500))
        assertEquals("its end is told", true, p.up())
        assertEquals("once", false, p.up())
        assertEquals("let go", false, p.holding(1_600))
    }

    @Test fun aPressWithoutAHoldSaysNothing() {
        val p = CanvasPress()
        p.down(0)
        assertEquals(false, p.up())
        p.tookHold()
        assertEquals("no hold after the press ended", false, p.holdTaken)
        p.down(10)
        assertEquals(false, p.cancel())
    }

    @Test fun aCancelledHoldIsToldOnce() {
        val p = CanvasPress()
        p.down(0)
        p.tookHold()
        assertEquals(true, p.cancel())
        assertEquals(false, p.cancel())
        assertEquals(false, p.up())
    }
}
