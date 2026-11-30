import { defineConfig } from "cf/config";

export default defineConfig({
	accountId: "9aec351745dbb8adf336b98a0f473761",
	worker: {
		name: "rapphub-site",
		compatibilityDate: "2026-11-14",
		workersDev: false,
		previewUrls: false,
		assets: {
			notFoundHandling: "404-page",
		},
		domains: [
			"rapphub.com",
			"www.rapphub.com",
		],
	},
});
