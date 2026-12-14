import { defineConfig } from 'vitest/config'

export default defineConfig({
  test: {
    include: ['test/**/*.test.ts'], environment: 'jsdom', env: { TZ: 'Asia/Shanghai' },
    // The canvas page's style as its text (canvas.css?raw): a test lays it on the page to read the computed style.
    css: { include: [/static\/canvas\.css/] },
  },
})
