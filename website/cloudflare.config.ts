import { bindings, defineConfig, exports } from "cf/config";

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
			// The public relay trial list (trial-api.mjs): this Worker's own Durable Object.
			TRIAL_LOG: bindings.durableObject({ worker: "rapphub-site", exportName: "TrialLog" }),
			// Who may read that list; the value is set with `npx cf workers secrets update`, never here.
			TRIAL_ADMIN_KEY: bindings.secret(),
		},
		exports: {
			TrialLog: exports.durableObject({ storage: "sqlite" }),
		},
		domains: [
			"rapphub.com",
			"www.rapphub.com",
		],
	},
});
