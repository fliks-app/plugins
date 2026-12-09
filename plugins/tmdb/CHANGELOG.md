# Changelog

## [1.8.0](https://github.com/fliks-app/plugins/compare/tmdb-v1.7.0...tmdb-v1.8.0) (2026-12-09)


### Features

* **tmdb,tvdb:** answer the title of the kind the host asks for ([#305](https://github.com/fliks-app/plugins/issues/305)) ([70d0613](https://github.com/fliks-app/plugins/commit/70d0613f8fa4958e39616237feac8aacd7696a18))

## [1.7.0](https://github.com/fliks-app/plugins/compare/tmdb-v1.6.0...tmdb-v1.7.0) (2026-12-03)


### Features

* **tmdb:** expose the English title ([#290](https://github.com/fliks-app/plugins/issues/290)) ([a6dd2cf](https://github.com/fliks-app/plugins/commit/a6dd2cf2110e40e70e09552add51b379cec55244))

## [1.6.0](https://github.com/fliks-app/plugins/compare/tmdb-v1.5.0...tmdb-v1.6.0) (2026-12-02)


### Features

* **plugins:** offer image candidates from the metadata providers ([#233](https://github.com/fliks-app/plugins/issues/233)) ([64e5636](https://github.com/fliks-app/plugins/commit/64e5636c943be8fecb01fc8519481d01c80c97e4))

## [1.5.0](https://github.com/fliks-app/plugins/compare/tmdb-v1.4.0...tmdb-v1.5.0) (2026-11-30)


### Features

* **tmdb:** honour the page of search and discover ([#251](https://github.com/fliks-app/plugins/issues/251)) ([e0f92cb](https://github.com/fliks-app/plugins/commit/e0f92cb365f98661b39def7b69d66abb833ae6ce))

## [1.4.0](https://github.com/fliks-app/plugins/compare/tmdb-v1.3.1...tmdb-v1.4.0) (2026-11-30)


### Features

* **tmdb,tvdb:** emit ISO country and language codes ([#247](https://github.com/fliks-app/plugins/issues/247)) ([ca5cce2](https://github.com/fliks-app/plugins/commit/ca5cce2a874bd057b3e85e842d359fcb07f675d3))

## [1.3.1](https://github.com/fliks-app/plugins/compare/tmdb-v1.3.0...tmdb-v1.3.1) (2026-11-29)


### Bug Fixes

* **tmdb,tvdb:** add translated names to the alternative titles ([#243](https://github.com/fliks-app/plugins/issues/243)) ([1c08b93](https://github.com/fliks-app/plugins/commit/1c08b932fe0193d6ce87ce7269c7e3fb5289aab7))

## [1.3.0](https://github.com/fliks-app/plugins/compare/tmdb-v1.2.0...tmdb-v1.3.0) (2026-11-29)


### Features

* **tmdb,tvdb:** emit the episode external ids on season records ([#240](https://github.com/fliks-app/plugins/issues/240)) ([1b2e801](https://github.com/fliks-app/plugins/commit/1b2e8012a68b192785581bc8d6c6e59840fbae1f))

## [1.2.0](https://github.com/fliks-app/plugins/compare/tmdb-v1.1.0...tmdb-v1.2.0) (2026-11-29)


### Features

* **tmdb,tvdb:** emit certifications on the work record ([#235](https://github.com/fliks-app/plugins/issues/235)) ([a99086e](https://github.com/fliks-app/plugins/commit/a99086ef8fcdd5c2765fb7344adcb3185bb5b88c))

## [1.1.0](https://github.com/fliks-app/plugins/compare/tmdb-v1.0.1...tmdb-v1.1.0) (2026-11-23)


### Features

* **tmdb:** prefer a textless backdrop for the fanart ([#221](https://github.com/fliks-app/plugins/issues/221)) ([774f01d](https://github.com/fliks-app/plugins/commit/774f01d32b51978e6507d4825b3458381853581d))

## [1.0.1](https://github.com/fliks-app/plugins/compare/tmdb-v1.0.0...tmdb-v1.0.1) (2026-11-22)


### Bug Fixes

* **tmdb,tvdb,comicvine:** atomic season reads, one-call translated episodes, interactive-safe comicvine limits ([#192](https://github.com/fliks-app/plugins/issues/192)) ([5a0f2b0](https://github.com/fliks-app/plugins/commit/5a0f2b0be9f277610f4a7c8e2c25ae80208de18c))

## [1.0.0](https://github.com/fliks-app/plugins/compare/tmdb-v0.3.1...tmdb-v1.0.0) (2026-11-19)


### ⚠ BREAKING CHANGES

* every plugin requires fliks >=7.0.0 <8.0.0 and no longer loads on core 6.

### Features

* require fliks &gt;=7.0.0 &lt;8.0.0 and build against the 7.0.0 plugin WIT ([#159](https://github.com/fliks-app/plugins/issues/159)) ([33c68b0](https://github.com/fliks-app/plugins/commit/33c68b0c17d00aa347f5891b39c4116b3e09eeb6))

## [0.3.1](https://github.com/fliks-app/plugins/compare/tmdb-v0.3.0...tmdb-v0.3.1) (2026-11-16)


### Bug Fixes

* rebuild every plugin against the new provider interface ([#135](https://github.com/fliks-app/plugins/issues/135)) ([0cfe1ac](https://github.com/fliks-app/plugins/commit/0cfe1acc9424c435f3b752564d2f1b6dda9bb950))

## [0.3.0](https://github.com/fliks-app/plugins/compare/tmdb-v0.2.1...tmdb-v0.3.0) (2026-11-04)


### Features

* **tmdb,tvdb:** fetch one season when fetch-children is asked for it ([#58](https://github.com/fliks-app/plugins/issues/58)) ([18e3dce](https://github.com/fliks-app/plugins/commit/18e3dce97c92c7cc858f60d2c01c7cac3b887ad7))

## [0.2.1](https://github.com/fliks-app/plugins/compare/tmdb-v0.2.0...tmdb-v0.2.1) (2026-11-03)


### Bug Fixes

* **tmdb:** fetch svg logos as their png rendition ([#51](https://github.com/fliks-app/plugins/issues/51)) ([3cbf689](https://github.com/fliks-app/plugins/commit/3cbf689a7d8a0d421f73b631bf5bf49d6696f6fa))

## [0.2.0](https://github.com/fliks-app/plugins/compare/tmdb-v0.1.0...tmdb-v0.2.0) (2026-11-02)


### Features

* **tmdb:** add the TMDB metadata provider plugin ([c06971a](https://github.com/fliks-app/plugins/commit/c06971aace482c6f5f11445d7e1ddd8b50f21aaa))

Releases before the move to `plugins/tmdb` are on the [releases page](https://github.com/fliks-app/plugins/releases?q=tmdb-v).
