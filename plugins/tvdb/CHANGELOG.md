# Changelog

## [1.7.0](https://github.com/fliks-app/plugins/compare/tvdb-v1.6.2...tvdb-v1.7.0) (2026-12-09)


### Features

* **tmdb,tvdb:** answer the title of the kind the host asks for ([#305](https://github.com/fliks-app/plugins/issues/305)) ([70d0613](https://github.com/fliks-app/plugins/commit/70d0613f8fa4958e39616237feac8aacd7696a18))

## [1.6.2](https://github.com/fliks-app/plugins/compare/tvdb-v1.6.1...tvdb-v1.6.2) (2026-12-09)


### Bug Fixes

* **tvdb:** report a failed imdb lookup instead of a missing title ([#303](https://github.com/fliks-app/plugins/issues/303)) ([e75cd35](https://github.com/fliks-app/plugins/commit/e75cd35a32196b0b19d1f71f05c559ec2c855a33))

## [1.6.1](https://github.com/fliks-app/plugins/compare/tvdb-v1.6.0...tvdb-v1.6.1) (2026-12-06)


### Bug Fixes

* **tvdb:** make relative image paths absolute ([#299](https://github.com/fliks-app/plugins/issues/299)) ([10cd2b8](https://github.com/fliks-app/plugins/commit/10cd2b8582e8a25b9ff764e7d0ff9128786aac39))

## [1.6.0](https://github.com/fliks-app/plugins/compare/tvdb-v1.5.0...tvdb-v1.6.0) (2026-12-06)


### Features

* **tvdb:** return the english title of each episode ([#295](https://github.com/fliks-app/plugins/issues/295)) ([4a1ed49](https://github.com/fliks-app/plugins/commit/4a1ed4996dc7d97b4a02bdaba2a4dca0dfa8ec78))

## [1.5.0](https://github.com/fliks-app/plugins/compare/tvdb-v1.4.0...tvdb-v1.5.0) (2026-12-03)


### Features

* **tmdb:** expose the English title ([#290](https://github.com/fliks-app/plugins/issues/290)) ([a6dd2cf](https://github.com/fliks-app/plugins/commit/a6dd2cf2110e40e70e09552add51b379cec55244))

## [1.4.0](https://github.com/fliks-app/plugins/compare/tvdb-v1.3.0...tvdb-v1.4.0) (2026-12-02)


### Features

* **plugins:** offer image candidates from the metadata providers ([#233](https://github.com/fliks-app/plugins/issues/233)) ([64e5636](https://github.com/fliks-app/plugins/commit/64e5636c943be8fecb01fc8519481d01c80c97e4))

## [1.3.0](https://github.com/fliks-app/plugins/compare/tvdb-v1.2.1...tvdb-v1.3.0) (2026-11-30)


### Features

* **tmdb,tvdb:** emit ISO country and language codes ([#247](https://github.com/fliks-app/plugins/issues/247)) ([ca5cce2](https://github.com/fliks-app/plugins/commit/ca5cce2a874bd057b3e85e842d359fcb07f675d3))

## [1.2.1](https://github.com/fliks-app/plugins/compare/tvdb-v1.2.0...tvdb-v1.2.1) (2026-11-29)


### Bug Fixes

* **tmdb,tvdb:** add translated names to the alternative titles ([#243](https://github.com/fliks-app/plugins/issues/243)) ([1c08b93](https://github.com/fliks-app/plugins/commit/1c08b932fe0193d6ce87ce7269c7e3fb5289aab7))

## [1.2.0](https://github.com/fliks-app/plugins/compare/tvdb-v1.1.0...tvdb-v1.2.0) (2026-11-29)


### Features

* **tmdb,tvdb:** emit the episode external ids on season records ([#240](https://github.com/fliks-app/plugins/issues/240)) ([1b2e801](https://github.com/fliks-app/plugins/commit/1b2e8012a68b192785581bc8d6c6e59840fbae1f))

## [1.1.0](https://github.com/fliks-app/plugins/compare/tvdb-v1.0.2...tvdb-v1.1.0) (2026-11-29)


### Features

* **tmdb,tvdb:** emit certifications on the work record ([#235](https://github.com/fliks-app/plugins/issues/235)) ([a99086e](https://github.com/fliks-app/plugins/commit/a99086ef8fcdd5c2765fb7344adcb3185bb5b88c))

## [1.0.2](https://github.com/fliks-app/plugins/compare/tvdb-v1.0.1...tvdb-v1.0.2) (2026-11-22)


### Bug Fixes

* **download,tvdb:** review fixes for opaque refs and per-episode names ([#198](https://github.com/fliks-app/plugins/issues/198)) ([df0496b](https://github.com/fliks-app/plugins/commit/df0496bb7af27484291b940ce12890f8b5f57baf))

## [1.0.1](https://github.com/fliks-app/plugins/compare/tvdb-v1.0.0...tvdb-v1.0.1) (2026-11-22)


### Bug Fixes

* **tmdb,tvdb,comicvine:** atomic season reads, one-call translated episodes, interactive-safe comicvine limits ([#192](https://github.com/fliks-app/plugins/issues/192)) ([5a0f2b0](https://github.com/fliks-app/plugins/commit/5a0f2b0be9f277610f4a7c8e2c25ae80208de18c))

## [1.0.0](https://github.com/fliks-app/plugins/compare/tvdb-v0.3.2...tvdb-v1.0.0) (2026-11-19)


### ⚠ BREAKING CHANGES

* every plugin requires fliks >=7.0.0 <8.0.0 and no longer loads on core 6.

### Features

* require fliks &gt;=7.0.0 &lt;8.0.0 and build against the 7.0.0 plugin WIT ([#159](https://github.com/fliks-app/plugins/issues/159)) ([33c68b0](https://github.com/fliks-app/plugins/commit/33c68b0c17d00aa347f5891b39c4116b3e09eeb6))

## [0.3.2](https://github.com/fliks-app/plugins/compare/tvdb-v0.3.1...tvdb-v0.3.2) (2026-11-16)


### Bug Fixes

* rebuild every plugin against the new provider interface ([#135](https://github.com/fliks-app/plugins/issues/135)) ([0cfe1ac](https://github.com/fliks-app/plugins/commit/0cfe1acc9424c435f3b752564d2f1b6dda9bb950))

## [0.3.1](https://github.com/fliks-app/plugins/compare/tvdb-v0.3.0...tvdb-v0.3.1) (2026-11-05)


### Bug Fixes

* **tvdb:** drop the missing artwork placeholder and count aired seasons only ([#86](https://github.com/fliks-app/plugins/issues/86)) ([2ba2f4d](https://github.com/fliks-app/plugins/commit/2ba2f4db5dfd2fe59e19681dbf77a3544dc30e5b))

## [0.3.0](https://github.com/fliks-app/plugins/compare/tvdb-v0.2.0...tvdb-v0.3.0) (2026-11-04)


### Features

* **tmdb,tvdb:** fetch one season when fetch-children is asked for it ([#58](https://github.com/fliks-app/plugins/issues/58)) ([18e3dce](https://github.com/fliks-app/plugins/commit/18e3dce97c92c7cc858f60d2c01c7cac3b887ad7))

## [0.2.0](https://github.com/fliks-app/plugins/compare/tvdb-v0.1.0...tvdb-v0.2.0) (2026-11-02)


### Features

* **tvdb:** add the TheTVDB metadata provider plugin ([#13](https://github.com/fliks-app/plugins/issues/13)) ([40025cb](https://github.com/fliks-app/plugins/commit/40025cb488e06223d5ed4475b0f5a3f32d382988))
