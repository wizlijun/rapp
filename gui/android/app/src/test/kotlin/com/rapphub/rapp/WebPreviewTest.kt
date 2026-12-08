package com.rapphub.rapp

import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import java.nio.file.Path
import kotlin.io.path.createSymbolicLinkPointingTo

class WebPreviewTest {
    @get:Rule val tmp = TemporaryFolder()
    private val dir get() = File(tmp.root, "w")

    /** `w` is the page's directory, with a link that stays in it and two that lead out. */
    @Before fun files() {
        for (d in listOf("w/图 1", "w2")) File(tmp.root, d).mkdirs()
        for (f in listOf("w/a.html", "w/图 1/b[1].png", "w2/a.html", "key")) File(tmp.root, f).writeText("x")
        for ((link, to) in listOf("in" to "图 1/b[1].png", "out" to "../key", "up" to "..")) {
            File(dir, link).toPath().createSymbolicLinkPointingTo(Path.of(to))
        }
    }

    private fun check(want: Boolean, scheme: String?, vararg paths: String?) {
        for (p in paths) assertEquals("$scheme $p", want, allowed(scheme, p, dir))
    }

    @Test fun aPageReadsOnlyFilesOfItsOwnDirectory() {
        check(true, "file", "$dir/a.html", "$dir/图 1/b[1].png", "$dir/in", "$dir/图 1/../a.html", "$dir/../w/a.html")
        check(
            false, "file", "$dir/../key", "$dir/../w2/a.html", "$dir/out", "$dir/up/key", "$dir/up/w2/a.html",
            "$dir", "$dir/", "$dir/图 1", "$dir/none.png", "/etc/hosts", "/android_asset/a", "", null,
        )
    }

    @Test fun theNetworkAndWhatThePageMadeItselfMayLoad() {
        for (s in listOf("https", "http", "data", "blob")) check(true, s, "/a.js", null)
        for (s in listOf("content", "intent", "ftp", "javascript", "about", "tel", "rapp", "", null)) {
            check(false, s, "$dir/a.html", null)
        }
    }
}
