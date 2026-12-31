package com.rapphub.rapp

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.nio.file.Files

/** CharTableRules.kt: the same cases as gui/ios/RunnerTests/CharTableTests.swift, at the page's Android address. */
class CharTableRulesTest {
    private val o = CharTablePage.ORIGIN
    private val h = CharTablePage.HOST

    /** A cache as Dart writes it, with [routes]. */
    private fun cache(routes: String? = null): File {
        val c = Files.createTempDirectory("char-table").toFile()
        File(c, "files").mkdirs()
        File(c, "files/aa11.png").writeText("png")
        File(c, "files/bb22.webp").writeText("webp")
        File(c, "files/ff66.json").writeText("{\"v\":1}")
        File(c, "page-index.json").writeText("{\"recruit\":null,\"packs\":[]}")
        File(c, "routes.json").writeText(routes ?: "{\"packs/d1/work.png\":\"files/aa11.png\",\"packs/d1/up.png\":\"files/../page-index.json\",\"packs/d1/abs.png\":\"/etc/hosts\"}")
        return c
    }

    private val bundle = setOf(
        "index.html", "probe.html", "assets/main.js", "assets/main.css", "p2l/p2l_runtime.wasm", "theme/theme.json",
        "theme/outfits.json", "probe/model.p2lrt", "default/character.json", "default/idle.webp", "theme/table-bg.webp",
        "theme/table-fg.webp", "theme/table-chair.webp", "LICENSE",
    )

    private fun src(path: String, c: File? = cache()) = CharTablePage.source(path, c) { it in bundle }

    @Test fun theBundlesOwnFilesAndOnlyThose() {
        for (name in listOf("index.html", "probe.html", "assets/main.js", "p2l/p2l_runtime.wasm", "theme/outfits.json", "default/idle.webp")) {
            assertEquals(name, CharTablePage.Source.Bundle(name), src("$o/$name"))
        }
        assertEquals(CharTablePage.Source.Bundle("index.html"), src("$o/index.html?lang=ja"))
        for (name in listOf("LICENSE", "theme/secret.txt", "assets", "none.html", "", "assets/none.js")) {
            assertNull(name, src("$o/$name"))
        }
        assertEquals("text/html", CharTablePage.type("index.html"))
        assertEquals("application/wasm", CharTablePage.type("p2l_runtime.wasm"))
        assertEquals("text/javascript", CharTablePage.type("a.mjs"))
        assertEquals("image/webp", CharTablePage.type("x.WEBP"))
        assertEquals("application/octet-stream", CharTablePage.type("model.p2lrt"))
        assertTrue(CharTablePage.isText("main.css"))
        assertFalse(CharTablePage.isText("index.json"))
    }

    @Test fun nothingOutsideTheBundleOrTheCache() {
        val c = cache()
        for (text in listOf(
            "$o/../secret.png", "$o/%2e%2e/secret.png", "$o/assets/../../secret.png", "$o/assets/%2E%2E/%2E%2E/secret.png",
            "$o/./index.html", "$o//index.html", "$o/packs/../../secret.png", "$o/packs/%2e%2e/%2e%2e/cache/files/aa11.png",
            "$o/packs/d1/up.png", "$o/packs/d1/abs.png", "$o/packs/d/x.png", "$o/files/aa11.png", "$o/routes.json",
            "$o/page-index.json", "$o/packs/index.json/x",
            "http://other.invalid/index.html", "https://$h/index.html", "http://$h:8080/index.html",
            "rapp-chars://table/index.html", "file:///etc/hosts", "not an address",
        )) {
            assertNull(text, CharTablePage.source(text, c) { it in bundle })
        }
    }

    @Test fun packsComeOnlyThroughRoutesAndTheIndexFromTheCache() {
        val c = cache()
        assertEquals(CharTablePage.Source.Cached(File(c, "files/aa11.png").canonicalFile), src("$o/packs/d1/work.png?v=1735380000", c))
        assertEquals(CharTablePage.Source.Cached(File(c, "page-index.json").canonicalFile), src("$o/packs/index.json", c))
        // No cache yet: the page falls back to its placeholders.
        assertNull(src("$o/packs/d1/work.png", null))
        assertNull(src("$o/packs/index.json", null))
        assertEquals(CharTablePage.Source.Bundle("index.html"), src("$o/index.html", null))
        // A link in files/ that leads out.
        val out = Files.createTempFile("secret", ".png").toFile()
        Files.createSymbolicLink(File(c, "files/out.png").toPath(), out.toPath())
        File(c, "routes.json").writeText("{\"packs/d1/out.png\":\"files/out.png\"}")
        assertNull(src("$o/packs/d1/out.png", c))
    }

    @Test fun aWholeThemeOfTheOwnersOrTheAppsWhole() {
        val c = cache("{\"theme/table-bg.webp\":\"files/bb22.webp\",\"theme/table-fg.webp\":\"files/bb22.webp\",\"theme/docs-1.webp\":\"files/bb22.webp\",\"theme/theme.json\":\"files/ff66.json\",\"theme/outfits.json\":\"files/ff66.json\"}")
        val webp = CharTablePage.Source.Cached(File(c, "files/bb22.webp").canonicalFile)
        assertEquals(webp, src("$o/theme/table-bg.webp", c))
        assertEquals(webp, src("$o/theme/docs-1.webp", c))
        assertEquals(CharTablePage.Source.Cached(File(c, "files/ff66.json").canonicalFile), src("$o/theme/theme.json", c))
        // The rest of the theme folder stays the app's.
        assertEquals(CharTablePage.Source.Bundle("theme/outfits.json"), src("$o/theme/outfits.json", c))
        // A part this theme has not is not there: never the app's.
        assertNull(src("$o/theme/table-chair.webp", c))
        // Half a theme: all of it is the app's.
        val half = cache("{\"theme/table-bg.webp\":\"files/bb22.webp\",\"theme/theme.json\":\"files/ff66.json\"}")
        assertEquals(CharTablePage.Source.Bundle("theme/table-bg.webp"), src("$o/theme/table-bg.webp?v=3", half))
        assertEquals(CharTablePage.Source.Bundle("theme/theme.json"), src("$o/theme/theme.json", half))
        assertEquals(CharTablePage.Source.Bundle("theme/table-chair.webp"), src("$o/theme/table-chair.webp", half))
        assertNull(src("$o/theme/table-bg.png", half))
    }

    @Test fun theTvsFileByItsNameOnlyAndRanges() {
        val c = cache()
        File(c, "tv").mkdirs()
        val name = "0123456789abcdef0123456789abcdef.mp4"
        File(c, "tv/$name").writeText("0123456789")
        assertEquals(CharTablePage.Source.Cached(File(c, "tv/$name").canonicalFile, tv = true), src("$o/tv/$name", c))
        for (bad in listOf("0123456789abcdef0123456789abcdef.html", "x.mp4", "0123456789ABCDEF0123456789abcdef.mp4", "../files/aa11.png")) {
            assertNull(bad, src("$o/tv/$bad", c))
        }
        assertEquals(0L..9L, CharTablePage.range("bytes=0-", 10))
        assertEquals(2L..5L, CharTablePage.range("bytes=2-5", 10))
        assertEquals(2L..9L, CharTablePage.range("bytes=2-99", 10))
        assertEquals(7L..9L, CharTablePage.range("bytes=-3", 10))
        assertEquals(0L..9L, CharTablePage.range("bytes=-30", 10))
        for (bad in listOf("bytes=10-", "bytes=5-2", "bytes=-0", "bytes=0-1,3-4", "items=0-1", "bytes=-")) {
            assertNull(bad, CharTablePage.range(bad, 10))
        }
        assertNull(CharTablePage.range("bytes=0-", 0))
    }

    @Test fun onlyOpenAndOnlyAfterATap() {
        fun d(url: String, main: Boolean = true, tapped: Boolean, tv: String? = null, debug: Boolean = true) =
            CharTableDecide.decide(url, main, tapped, tv, debug)
        val seat = "rapp-do:open?key=seat:d1"
        assertEquals(CharTableNav.Act(seat), d(seat, tapped = true))
        assertEquals(CharTableNav.Cancel, d(seat, tapped = false))
        assertEquals(CharTableNav.Cancel, d(seat, main = false, tapped = true))
        for (text in listOf(
            "rapp-do:place?node=a&x=0", "rapp-do:hold?node=a", "rapp-do:openx?key=a", "rapp-do:", "https://example.com",
            "http://127.0.0.1:5173/index.html", "file:///etc/hosts", "rapp-chars://table/index.html", "$o/index.html?x=1",
            "$o/index.html?lang=ja&x=1", "$o/assets/main.js", "$o/../index.html",
        )) {
            assertEquals(text, CharTableNav.Cancel, d(text, tapped = true))
        }
        for (text in listOf("$o/index.html", "$o/index.html?lang=ja", "$o/index.html?lang=zh#a", "$o/probe.html", "$o/probe.html?gl=32&label=x")) {
            assertEquals(text, CharTableNav.Allow, d(text, tapped = false))
            assertEquals(text, CharTableNav.Cancel, d(text, main = false, tapped = false))
        }
        // A shipped build does not go to the probe page.
        assertEquals(CharTableNav.Cancel, d("$o/probe.html", tapped = false, debug = false))
        assertTrue(CharTablePage.isTable("$o/index.html?lang=ja"))
        assertFalse(CharTablePage.isTable("$o/probe.html"))
        assertFalse(CharTablePage.isTable(null))
        assertEquals("$o/index.html?lang=ja", CharTablePage.page("ja"))
        assertEquals("$o/index.html?lang=en", CharTablePage.page("a&b=c"))
        assertEquals("$o/index.html?lang=zh-Hans", CharTablePage.page("zh-Hans"))
        assertEquals("$o/probe.html?gl=32&label=x", CharTablePage.probe("gl=32&label=x"))
        assertEquals("$o/probe.html", CharTablePage.probe(""))
        assertEquals("$o/probe.html", CharTablePage.probe("a b"))
    }

    @Test fun anInnerFrameAndARequestGoOnlyWhereTheTvPlaysFrom() {
        val tv = "http://127.0.0.1:41234"
        assertEquals(CharTableNav.Allow, CharTableDecide.decide("$tv/live/index.html", false, false, tv, false))
        assertEquals(CharTableNav.Cancel, CharTableDecide.decide("http://127.0.0.1:41235/x", false, false, tv, false))
        assertEquals(CharTableNav.Cancel, CharTableDecide.decide("$tv/x", false, false, null, false))
        assertEquals(CharTableNav.Cancel, CharTableDecide.decide("$tv/x", true, true, tv, false))
        assertTrue(CharTableDecide.mayFetch("$tv/a.m3u8?k=1", tv))
        assertFalse(CharTableDecide.mayFetch("https://cdn.example.com/a.js", tv))
        assertFalse(CharTableDecide.mayFetch("$tv/a", null))
        assertEquals("https://example.com", CharTableTv.origin("https://Example.com:443/a?b"))
        assertEquals("http://127.0.0.1:8080", CharTableTv.origin("http://127.0.0.1:8080/"))
        assertEquals("http://h", CharTableTv.origin("http://h:80/"))
        assertNull(CharTableTv.origin("ftp://h/"))
        assertNull(CharTableTv.origin("rapp-chars://table/tv/x.mp4"))
        assertEquals(tv, CharTableTv.checked(tv))
        for (bad in listOf("$tv/", "$tv/x", "ws://h", "http://h:80", "https://h:443", CharTablePage.ORIGIN, "x".repeat(301), null)) {
            assertNull(bad, CharTableTv.checked(bad))
        }
    }

    private fun ok(body: String): CharTableRt.Checked.Ok = CharTableRt.check(CharTableJson.parse(body)) as CharTableRt.Checked.Ok
    private fun no(body: String): String = (CharTableRt.check(CharTableJson.parse(body)) as CharTableRt.Checked.Refused).why

    @Test fun helloListsOnlyTheOpsDartHas() {
        assertEquals(CharTableRt.Checked.Ok("hello", emptyMap()), CharTableRt.check(mapOf("op" to "hello")))
        assertEquals(mapOf("v" to 1, "ops" to listOf("log", "say", "speak")), CharTableRt.hello(mapOf("ops" to listOf("speak", "say", "log", "wardrobe", 3))))
        assertEquals(mapOf("v" to 1, "ops" to emptyList<String>()), CharTableRt.hello(null))
        assertEquals(mapOf("v" to 1, "ops" to listOf("speak"), "speakPlay" to listOf("native")), CharTableRt.hello(mapOf("ops" to listOf("speak"), "speakPlay" to listOf("native", "web"))))
        assertEquals(mapOf("v" to 1, "ops" to listOf("say")), CharTableRt.hello(mapOf("ops" to listOf("say"), "speakPlay" to listOf("native"))))
    }

    @Test fun sayIsAlwaysTheOwnersAndNoDeviceIsEveryone() {
        assertEquals(mapOf("device" to "d1", "text" to "hi", "queue" to true, "owner" to true), ok("{\"op\":\"say\",\"device\":\"d1\",\"text\":\"hi\",\"queue\":true,\"owner\":false}").args)
        assertEquals(mapOf("device" to null, "text" to "all", "queue" to false, "owner" to true), ok("{\"op\":\"say\",\"device\":null,\"text\":\"all\"}").args)
        assertEquals("t-1", ok("{\"op\":\"say\",\"text\":\"x\",\"trace\":\"t-1\"}").args["trace"])
        assertNull(ok("{\"op\":\"say\",\"text\":\"x\",\"trace\":\"t 1\"}").args["trace"])
        assertEquals(true, ok("{\"op\":\"say\",\"text\":\"x\",\"spoken\":true}").args["spoken"])
        assertFalse(ok("{\"op\":\"say\",\"text\":\"x\",\"spoken\":1}").args.containsKey("spoken"))
        assertEquals("text", no("{\"op\":\"say\",\"text\":\"  \"}"))
        assertEquals("text", no("{\"op\":\"say\"}"))
        assertEquals("device", no("{\"op\":\"say\",\"device\":\"a b\",\"text\":\"x\"}"))
        assertEquals("device", no("{\"op\":\"say\",\"device\":3,\"text\":\"x\"}"))
    }

    @Test fun logStopVoiceAndWrongOnes() {
        assertEquals(mapOf("device" to "d1", "limit" to 50), ok("{\"op\":\"log\",\"device\":\"d1\"}").args)
        assertEquals(mapOf("device" to "d1", "limit" to 50), ok("{\"op\":\"log\",\"device\":\"d1\",\"limit\":500}").args)
        assertEquals(mapOf("device" to "d1", "limit" to 1), ok("{\"op\":\"log\",\"device\":\"d1\",\"limit\":-3}").args)
        assertEquals(mapOf("device" to "d1", "limit" to 7), ok("{\"op\":\"log\",\"device\":\"d1\",\"limit\":7.9}").args)
        assertEquals(mapOf("device" to "d1", "limit" to 50), ok("{\"op\":\"log\",\"device\":\"d1\",\"limit\":\"7\"}").args)
        assertEquals(mapOf("device" to "d1"), ok("{\"op\":\"stop\",\"device\":\"d1\"}").args)
        assertEquals(mapOf("action" to "start"), ok("{\"op\":\"voice\",\"action\":\"start\"}").args)
        assertEquals("action", no("{\"op\":\"voice\",\"action\":\"go\"}"))
        assertEquals("device", no("{\"op\":\"stop\"}"))
        assertEquals("op", no("{\"op\":\"wardrobe\"}"))
        assertEquals("op", no("[1]"))
        assertEquals("op", no("{\"op\":3}"))
    }

    @Test fun viewOpensOnlyAPathOrAWebAddressOrAHandedFile() {
        assertEquals(mapOf("target" to "https://example.com/a"), ok("{\"op\":\"view\",\"target\":\"https://example.com/a\"}").args)
        assertEquals(mapOf("target" to "/Users/a/b.md", "device" to "d1"), ok("{\"op\":\"view\",\"target\":\"/Users/a/b.md\",\"device\":\"d1\"}").args)
        assertEquals(mapOf("target" to "~/a.md"), ok("{\"op\":\"view\",\"target\":\"~/a.md\"}").args)
        assertEquals(mapOf("target" to "C:\\a\\b.md"), ok("{\"op\":\"view\",\"target\":\"C:\\\\a\\\\b.md\"}").args)
        assertEquals(mapOf("target" to "docs/a.md", "device" to "d1"), ok("{\"op\":\"view\",\"target\":\"docs/a.md\",\"device\":\"d1\"}").args)
        assertEquals("device", no("{\"op\":\"view\",\"target\":\"docs/a.md\"}"))
        for (bad in listOf("file:///etc/hosts", "javascript:alert(1)", "//share/x", "\\\\share\\x", "-rf", " /a", "https://", "https://a b", "")) {
            assertEquals(bad, "target", no("{\"op\":\"view\",\"target\":" + CharTableJson.encode(bad) + ",\"device\":\"d1\"}"))
        }
        assertEquals(mapOf("addr" to "rapp://d1/t1/docs/a%20b.md"), ok("{\"op\":\"view\",\"addr\":\"rapp://d1/t1/docs/a%20b.md\",\"target\":\"x\"}").args)
        for (bad in listOf("rapp://d1/t1", "rapp://d 1/t/x", "rapp://d1//x", "http://d1/t/x", "rapp://d1/t/a b")) {
            assertEquals(bad, "addr", no("{\"op\":\"view\",\"addr\":" + CharTableJson.encode(bad) + "}"))
        }
    }

    @Test fun tvArgumentsAreCheckedHere() {
        assertEquals(mapOf("action" to "now"), ok("{\"op\":\"tv\",\"action\":\"now\"}").args)
        assertEquals(mapOf("action" to "show", "name" to "高桥的屏幕"), ok("{\"op\":\"tv\",\"action\":\"show\",\"name\":\"高桥的屏幕\"}").args)
        assertEquals("name", no("{\"op\":\"tv\",\"action\":\"show\",\"name\":\"" + "台".repeat(21) + "\"}"))
        assertEquals(mapOf("action" to "show", "name" to "😀".repeat(20)), ok("{\"op\":\"tv\",\"action\":\"show\",\"name\":\"" + "😀".repeat(20) + "\"}").args)
        assertEquals("name", no("{\"op\":\"tv\",\"action\":\"show\",\"name\":\"a\\nb\"}"))
        assertEquals("name", no("{\"op\":\"tv\",\"action\":\"show\",\"name\":\"\"}"))
        assertEquals(mapOf("action" to "meeting"), ok("{\"op\":\"tv\",\"action\":\"meeting\"}").args)
        assertEquals(mapOf("action" to "meeting", "ifSeq" to 12L), ok("{\"op\":\"tv\",\"action\":\"meeting\",\"ifSeq\":12}").args)
        assertEquals(mapOf("action" to "meeting", "ifSeq" to 3L), ok("{\"op\":\"tv\",\"action\":\"meeting\",\"ifSeq\":3.0}").args)
        for (bad in listOf("-1", "1.5", "true", "\"3\"", "9007199254740992")) {
            assertEquals(bad, "ifSeq", no("{\"op\":\"tv\",\"action\":\"meeting\",\"ifSeq\":" + bad + "}"))
        }
        assertEquals("action", no("{\"op\":\"tv\",\"action\":\"off\"}"))
    }

    /** rt-ios-onboard: the candidates Dart put in the cache's `onboard/<device>/`, by their names only; a recording as WAV. */
    @Test fun theOnboardingsCandidatesByTheirNamesOnly() {
        val c = cache()
        val dir = File(c, "onboard/278612169").also { it.mkdirs() }
        File(dir, "v1-0123456789ab.wav").writeText("RIFF....WAVE")
        File(dir, "c2-0123456789ab.png").writeText("png")
        File(dir, "face.png").writeText("png")
        java.nio.file.Files.createSymbolicLink(File(dir, "c3-0123456789ab.png").toPath(), File(c, "files/aa11.png").toPath())
        assertEquals(CharTablePage.Source.Cached(File(dir, "v1-0123456789ab.wav").canonicalFile), src("$o/onboard/278612169/v1-0123456789ab.wav", c))
        assertEquals(CharTablePage.Source.Cached(File(dir, "c2-0123456789ab.png").canonicalFile), src("$o/onboard/278612169/c2-0123456789ab.png", c))
        assertEquals("audio/wav", CharTablePage.type("v1-0123456789ab.wav"))
        for (bad in listOf(
            "onboard/278612169/face.png", "onboard/278612169/c3-0123456789ab.png", "onboard/278612169/c2-0123456789AB.png",
            "onboard/278612169/c0-0123456789ab.png", "onboard/278612169/c2-0123456789ab.html", "onboard/278612169",
            "onboard/2786.12169/c2-0123456789ab.png", "onboard/../onboard/278612169/c2-0123456789ab.png",
            "onboard/278612169/x/c2-0123456789ab.png", "onboard/c2-0123456789ab.png",
        )) {
            assertNull(bad, src("$o/$bad", c))
        }
        assertNull(src("$o/onboard/278612169/v1-0123456789ab.wav", null))
    }

    /** rt-ios-onboard: the page's onboarding as the round-table window's `rapp host onboard` / `face pick` take it. */
    @Test fun onboardArgumentsAreCheckedHere() {
        val d = "\"device\":\"278612169\""
        assertTrue(CharTableRt.ops.contains("onboard"))
        assertEquals(mapOf("v" to 1, "ops" to listOf("log", "onboard")), CharTableRt.hello(mapOf("ops" to listOf("onboard", "log"))))
        assertEquals(mapOf("action" to "show", "device" to "278612169"), ok("{\"op\":\"onboard\",\"action\":\"show\",$d}").args)
        assertEquals(mapOf("action" to "files", "device" to "278612169"), ok("{\"op\":\"onboard\",\"action\":\"files\",$d}").args)
        assertEquals(mapOf("action" to "start", "device" to "278612169", "note" to "话少", "only" to "voice"),
            ok("{\"op\":\"onboard\",\"action\":\"start\",$d,\"note\":\"话少\",\"only\":\"voice\"}").args)
        assertEquals(mapOf("action" to "start", "device" to "278612169"), ok("{\"op\":\"onboard\",\"action\":\"start\",$d,\"note\":null}").args)
        assertEquals(mapOf("action" to "again", "device" to "278612169", "which" to "voice", "words" to "再沉一点"),
            ok("{\"op\":\"onboard\",\"action\":\"again\",$d,\"which\":\"voice\",\"words\":\"再沉一点\"}").args)
        assertEquals(mapOf("action" to "pick", "device" to "278612169", "which" to "face", "n" to 2),
            ok("{\"op\":\"onboard\",\"action\":\"pick\",$d,\"which\":\"face\",\"n\":2}").args)
        assertEquals(9, ok("{\"op\":\"onboard\",\"action\":\"pick\",$d,\"which\":\"voice\",\"n\":9.0}").args["n"])
        ok("{\"op\":\"onboard\",\"action\":\"start\",$d,\"note\":\"" + "字".repeat(CharTableRt.NOTE_MAX) + "\"}")
        val long = "字".repeat(CharTableRt.NOTE_MAX + 1)
        for ((body, why) in listOf(
            "{\"op\":\"onboard\"}" to "action",
            "{\"op\":\"onboard\",\"action\":\"seal\",$d}" to "action",
            "{\"op\":\"onboard\",\"action\":\"show\"}" to "device",
            "{\"op\":\"onboard\",\"action\":\"show\",\"device\":\"a b\"}" to "device",
            "{\"op\":\"onboard\",\"action\":\"start\",$d,\"only\":\"face\"}" to "only",
            "{\"op\":\"onboard\",\"action\":\"start\",$d,\"note\":3}" to "note",
            "{\"op\":\"onboard\",\"action\":\"start\",$d,\"note\":\"$long\"}" to "note",
            "{\"op\":\"onboard\",\"action\":\"again\",$d}" to "which",
            "{\"op\":\"onboard\",\"action\":\"again\",$d,\"which\":\"hair\"}" to "which",
            "{\"op\":\"onboard\",\"action\":\"again\",$d,\"which\":\"face\",\"words\":\"$long\"}" to "words",
            "{\"op\":\"onboard\",\"action\":\"pick\",$d,\"n\":1}" to "which",
            "{\"op\":\"onboard\",\"action\":\"pick\",$d,\"which\":\"face\"}" to "n",
            "{\"op\":\"onboard\",\"action\":\"pick\",$d,\"which\":\"face\",\"n\":0}" to "n",
            "{\"op\":\"onboard\",\"action\":\"pick\",$d,\"which\":\"face\",\"n\":10}" to "n",
            "{\"op\":\"onboard\",\"action\":\"pick\",$d,\"which\":\"face\",\"n\":1.5}" to "n",
            "{\"op\":\"onboard\",\"action\":\"pick\",$d,\"which\":\"face\",\"n\":\"1\"}" to "n",
            "{\"op\":\"onboard\",\"action\":\"pick\",$d,\"which\":\"face\",\"n\":true}" to "n",
        )) {
            assertEquals(body, why, no(body))
        }
    }

    @Test fun speakArgumentsAreCheckedHere() {
        assertEquals(mapOf("action" to "start", "device" to "d1", "text" to "你好", "token" to "a-1"), ok("{\"op\":\"speak\",\"action\":\"start\",\"device\":\"d1\",\"text\":\"  你好 \",\"token\":\"a-1\"}").args)
        assertEquals("native", ok("{\"op\":\"speak\",\"action\":\"start\",\"device\":\"d1\",\"text\":\"x\",\"token\":\"a\",\"play\":\"native\"}").args["play"])
        assertFalse(ok("{\"op\":\"speak\",\"action\":\"start\",\"device\":\"d1\",\"text\":\"x\",\"token\":\"a\",\"play\":\"web\"}").args.containsKey("play"))
        assertEquals("text", no("{\"op\":\"speak\",\"action\":\"start\",\"device\":\"d1\",\"text\":\" \",\"token\":\"a\"}"))
        assertEquals("text", no("{\"op\":\"speak\",\"action\":\"start\",\"device\":\"d1\",\"text\":\"" + "字".repeat(2001) + "\",\"token\":\"a\"}"))
        assertEquals("token", no("{\"op\":\"speak\",\"action\":\"start\",\"device\":\"d1\",\"text\":\"x\",\"token\":\"a b\"}"))
        assertEquals("device", no("{\"op\":\"speak\",\"action\":\"start\",\"text\":\"x\",\"token\":\"a\"}"))
        assertEquals(mapOf("action" to "stop"), ok("{\"op\":\"speak\",\"action\":\"stop\"}").args)
        assertEquals(mapOf("action" to "stop", "token" to "a"), ok("{\"op\":\"speak\",\"action\":\"stop\",\"token\":\"a\"}").args)
        assertEquals("token", no("{\"op\":\"speak\",\"action\":\"stop\",\"token\":\"" + "a".repeat(65) + "\"}"))
        assertEquals("action", no("{\"op\":\"speak\",\"action\":\"pause\"}"))
    }

    @Test fun powerIsToldInIosWords() {
        assertEquals(listOf("nominal", "nominal", "fair", "serious", "critical", "critical", "critical"), (0..6).map(CharTablePower::thermal))
        assertEquals(mapOf("what" to "power", "lowPower" to true, "thermal" to "fair"), CharTablePower.event(true, 2))
    }

    @Test fun theShimGoesFirstInTheHeadAndTheStyleLast() {
        val page = "<!doctype html>\n<html lang=\"zh\">\n<head>\n  <meta charset=\"utf-8\" />\n  <script type=\"module\" src=\"./assets/ios.js\"></script>\n  <link rel=\"stylesheet\" href=\"./assets/ios.css\">\n</head>\n<body></body></html>"
        val out = CharTableShim.into(page)
        val script = out.indexOf("<script>" + CharTableShim.script + "</script>")
        assertTrue(script > out.indexOf("<head>"))
        assertTrue(script < out.indexOf("<meta"))
        val style = out.indexOf("<style id=\"rapp-shell\">")
        assertTrue(style > out.indexOf("ios.css"))
        assertTrue(style < out.indexOf("</head>"))
        assertEquals(page, out.replace("<script>" + CharTableShim.script + "</script>", "").replace("<style id=\"rapp-shell\">" + CharTableShim.CSS + "</style>", ""))
        // The bundle's base and the bridge's object, by name; no closing tag inside it.
        assertTrue(CharTableShim.script.contains("\"rapp-chars://table/\""))
        assertTrue(CharTableShim.script.contains("window.rappRt"))
        assertFalse(CharTableShim.script.contains("</"))
        assertTrue(CharTableShim.into("<p>x</p>").startsWith("<script>"))
    }

    @Test fun theBridgesMessagesAndAnswers() {
        assertEquals(7L to mapOf("op" to "hello"), CharTableShim.request("{\"id\":7,\"body\":{\"op\":\"hello\"}}"))
        assertNull(CharTableShim.request("{\"id\":\"7\",\"body\":{}}"))
        assertNull(CharTableShim.request("{\"id\":1.5}"))
        assertNull(CharTableShim.request("nope"))
        assertNull(CharTableShim.request(null))
        assertEquals("{\"id\":7,\"value\":{\"ok\":true,\"n\":[1,2.5,null]}}", CharTableShim.reply(7, mapOf("ok" to true, "n" to listOf(1, 2.5, null)), null))
        assertEquals("{\"id\":7,\"error\":\"device\"}", CharTableShim.reply(7, mapOf("x" to 1), "device"))
        assertEquals("{\"id\":2,\"value\":null}", CharTableShim.reply(2, null, null))
    }

    @Test fun theLevelOfWhatPlays() {
        fun pcm(vararg v: Int) = ByteArray(v.size * 2).also { b -> v.forEachIndexed { i, x -> b[2 * i] = (x and 0xff).toByte(); b[2 * i + 1] = (x shr 8).toByte() } }
        assertEquals(0.0, CharTableLevels.level(pcm(0, 0, 0, 0), 4), 1e-9)
        assertEquals(1.0, CharTableLevels.level(pcm(32767, -32768), 2), 1e-9)
        assertEquals(0.3, CharTableLevels.level(pcm(3277, -3277), 2), 1e-3)
        assertEquals(0.0, CharTableLevels.level(ByteArray(0), 0), 1e-9)
        val l = CharTableLevels()
        assertNull(l.at(0))
        l.add(0, pcm(0, 0), 2)
        l.add(2, pcm(3277, -3277), 2)
        assertEquals(0.0, l.at(1)!!, 1e-9)
        assertEquals(0.3, l.at(2)!!, 1e-3)
        assertEquals(0.3, l.at(99)!!, 1e-3)
        l.clear()
        assertNull(l.at(5))
    }

    @Test fun jsonBothWays() {
        assertEquals(mapOf("a" to listOf(1L, -2L, 2.5, 1e3, true, false, null), "b" to "x\"\\/\n\té"), CharTableJson.parse(" {\"a\":[1,-2,2.5,1e3,true,false,null],\"b\":\"x\\\"\\\\\\/\\n\\t\\u00e9\"} "))
        for (bad in listOf("", "{", "[1,]", "{\"a\"}", "tru", "\"a", "1 2", "{\"a\":1,}", "nul", "\"\\x\"", "-", "[".repeat(100))) {
            assertNull(bad, CharTableJson.parseOrNull(bad))
        }
        val s = "line" + Char(0x2028) + "end" + Char(10) + "<\"\\>"
        assertEquals(s, CharTableJson.parse(CharTableJson.encode(s)))
        assertFalse(CharTableJson.encode(s).contains(Char(0x2028)))
        assertEquals("{\"a\":3,\"b\":2.5,\"c\":[\"x\"]}", CharTableJson.encode(mapOf("a" to 3.0, "b" to 2.5, "c" to arrayOf("x"))))
    }
}
