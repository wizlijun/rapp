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
}
