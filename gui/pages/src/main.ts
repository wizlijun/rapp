// The reader's entry: what the shell calls is window.rapp, and nothing else is on window.
import { createReader } from './reader'

;(window as unknown as { rapp: ReturnType<typeof createReader> }).rapp = createReader(document)
