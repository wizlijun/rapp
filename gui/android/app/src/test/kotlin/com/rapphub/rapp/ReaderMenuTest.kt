package com.rapphub.rapp

import android.view.Menu
import android.view.MenuItem
import org.junit.Assert.assertEquals
import org.junit.Test
import java.lang.reflect.Proxy

/** coloros-menu: the app's items in the menu over a selection come before the web view's copy, share, select all and search. */
class ReaderMenuTest {
    /** An item of [FakeMenu]: what was given for it. */
    private class Item(val group: Int, val id: Int, val order: Int, val title: String, var show: Int = MenuItem.SHOW_AS_ACTION_NEVER)

    /** A menu that keeps its items in order (as Android's does: by order, an equal one after the others) and nothing else. */
    private class FakeMenu {
        val items = mutableListOf<Item>()
        private val views = mutableMapOf<Item, MenuItem>()

        fun view(item: Item): MenuItem = views.getOrPut(item) {
            Proxy.newProxyInstance(MenuItem::class.java.classLoader, arrayOf(MenuItem::class.java)) { self, m, args ->
                when (m.name) {
                    "setShowAsAction" -> { item.show = args[0] as Int; null }
                    "setShowAsActionFlags" -> { item.show = args[0] as Int; self }
                    "getItemId" -> item.id
                    "getOrder" -> item.order
                    "getTitle" -> item.title
                    else -> null
                }
            } as MenuItem
        }

        fun add(group: Int, id: Int, order: Int, title: String): MenuItem {
            val item = Item(group, id, order, title)
            val at = items.indexOfLast { it.order <= order } + 1
            items.add(at, item)
            return view(item)
        }

        val menu: Menu = Proxy.newProxyInstance(Menu::class.java.classLoader, arrayOf(Menu::class.java)) { _, m, args ->
            when (m.name) {
                "add" -> add(args[0] as Int, args[1] as Int, args[2] as Int, args[3].toString())
                "findItem" -> items.firstOrNull { it.id == args[0] as Int }?.let(::view)
                "size" -> items.size
                else -> null
            }
        } as Menu
    }

    /** The web view's own, as Chromium adds them: copy, share, select all, search, from order 10, all to be shown. */
    private fun webViewItems(menu: FakeMenu) {
        listOf("复制", "分享", "全选", "搜索").forEachIndexed { i, title ->
            menu.add(1, 100 + i, 10 + i, title).setShowAsActionFlags(MenuItem.SHOW_AS_ACTION_ALWAYS or MenuItem.SHOW_AS_ACTION_WITH_TEXT)
        }
    }

    /** The toolbar's order (Android's FloatingToolbar): items to be shown first, in the menu's order; then the others by order. */
    private fun shown(menu: FakeMenu): List<String> {
        fun always(i: Item) = i.show and MenuItem.SHOW_AS_ACTION_ALWAYS != 0
        fun never(i: Item) = i.show and (MenuItem.SHOW_AS_ACTION_ALWAYS or MenuItem.SHOW_AS_ACTION_IF_ROOM) == 0
        return menu.items.sortedWith { a, b ->
            when {
                always(a) -> if (always(b)) 0 else -1
                always(b) -> 1
                never(a) -> if (never(b)) 0 else 1
                never(b) -> -1
                else -> a.order - b.order
            }
        }.map { it.title }
    }

    private val ours = listOf("批注", "高亮", "改这一段")

    @Test fun theAppsItemsComeFirst() {
        val menu = FakeMenu()
        webViewItems(menu)
        addOwnItems(menu.menu, ours)
        assertEquals(listOf("批注", "高亮", "改这一段", "复制", "分享", "全选", "搜索"), shown(menu))
    }

    /** The web view fills its menu again and again: the app's items stay once each, and first. */
    @Test fun theyStayFirstWhenTheWebViewFillsItsMenuAgain() {
        val menu = FakeMenu()
        webViewItems(menu)
        addOwnItems(menu.menu, ours)
        menu.items.removeAll { it.group == 1 }
        webViewItems(menu)
        addOwnItems(menu.menu, ours)
        assertEquals(listOf("批注", "高亮", "改这一段", "复制", "分享", "全选", "搜索"), shown(menu))
        assertEquals(listOf(FIRST_OWN_ITEM, FIRST_OWN_ITEM + 1, FIRST_OWN_ITEM + 2), menu.items.filter { it.group == Menu.NONE }.map { it.id })
    }

    @Test fun eachIsShownNotLeftForRoom() {
        val menu = FakeMenu()
        addOwnItems(menu.menu, ours)
        assertEquals(listOf(0, 1, 2), menu.items.map { it.order })
        menu.items.forEach { assertEquals(MenuItem.SHOW_AS_ACTION_ALWAYS, it.show) }
    }
}
