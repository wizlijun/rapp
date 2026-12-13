// The canvas page's entry: what the shell calls is window.rapp, and nothing else is on window.
import { createCanvas } from './canvas'

;(window as unknown as { rapp: ReturnType<typeof createCanvas> }).rapp = createCanvas(document)
