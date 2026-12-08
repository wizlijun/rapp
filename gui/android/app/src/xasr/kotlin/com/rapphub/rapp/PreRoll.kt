package com.rapphub.rapp

/**
 * Between presses, while the microphone stays on (voice ready design §6): the last [keep] samples, in whole frames,
 * for the next press to start with. Not thread-safe: [SpeechHostXasr] guards it with its own lock.
 */
class PreRoll(private val keep: Int) {
    private val frames = ArrayDeque<FloatArray>()

    /** Samples kept now: at least [keep] once that much came, less than [keep] plus one frame. */
    var samples = 0
        private set

    /** Keeps a copy of the first [n] samples of [pcm], dropping the oldest frames no longer needed. */
    fun add(pcm: FloatArray, n: Int) {
        val m = minOf(n, pcm.size)
        if (m <= 0) return
        frames.addLast(pcm.copyOf(m))
        samples += m
        while (samples - frames.first().size >= keep) samples -= frames.removeFirst().size
    }

    /** Everything kept, oldest first; keeps nothing after. */
    fun drain(): List<FloatArray> {
        val out = frames.toList()
        clear()
        return out
    }

    fun clear() {
        frames.clear()
        samples = 0
    }
}
