import { bindings, defineConfig } from "cf/config";

export default defineConfig({
	accountId: "9aec351745dbb8adf336b98a0f473761",
	worker: {
		name: "rapphub-site",
		entrypoint: "./worker.mjs",
		compatibilityDate: "2026-11-14",
		workersDev: false,
		previewUrls: false,
		assets: {
			notFoundHandling: "404-page",
			runWorkerFirst: ["/api/*", "/dl/*", "/activate", "/activate/", "/activate.html"],
		},
		env: {
			ASSETS: bindings.assets(),
			ACTIVATE_LIMIT: bindings.rateLimit({
				namespace: "2026120301",
				simple: { limit: 10, period: 60 },
			}),
		},
		domains: [
			"rapphub.com",
			"www.rapphub.com",
		],
	},
});
