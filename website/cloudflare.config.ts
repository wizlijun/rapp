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
			// The phone push gateway (push-api.mjs). The APNs key (.p8 text), its Key ID, the Team ID and
			// the ticket secret (openssl rand -base64 32) are set with `npx cf workers secrets update`,
			// never here. Without all four, /api/push/* answers 503 push_not_set_up.
			// 东家配好推送 secret 后加回这 4 行，见 docs/superpowers/specs/2026-12-27-rapp-push-design.md §12
			// Sends per ticket (by its hash) and tickets per address; counts only, kept a minute.
			PUSH_LIMIT: bindings.rateLimit({
				namespace: "2026122701",
				simple: { limit: 6, period: 60 },
			}),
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
