# Changelog

## [3.8.0](https://github.com/fliks-app/plugins/compare/download-v3.7.0...download-v3.8.0) (2027-01-02)


### Features

* **download:** alert admins when indexers or a client are down ([#347](https://github.com/fliks-app/plugins/issues/347)) ([587c521](https://github.com/fliks-app/plugins/commit/587c521dc088bd0e81fdbe5006f4b4e18b4acc7a))

## [3.7.0](https://github.com/fliks-app/plugins/compare/download-v3.6.0...download-v3.7.0) (2027-01-02)


### Features

* **download:** warn when an indexer address covers every indexer ([#349](https://github.com/fliks-app/plugins/issues/349)) ([71ccdc2](https://github.com/fliks-app/plugins/commit/71ccdc2bd5a11f963410dbf9f26f2a185b8f5b16))


### Bug Fixes

* **download:** report an unreachable client and a wrong indexer address ([#346](https://github.com/fliks-app/plugins/issues/346)) ([d588d88](https://github.com/fliks-app/plugins/commit/d588d88dc582016fc2fd8f2a1048e58127b7c794))

## [3.6.0](https://github.com/fliks-app/plugins/compare/download-v3.5.1...download-v3.6.0) (2026-12-27)


### Features

* **download:** follow transfers every ten seconds and state their end at once ([#341](https://github.com/fliks-app/plugins/issues/341)) ([6522a63](https://github.com/fliks-app/plugins/commit/6522a6304f69d3426fb87ace16b7732cf4f7958d))

## [3.5.1](https://github.com/fliks-app/plugins/compare/download-v3.5.0...download-v3.5.1) (2026-12-16)


### Bug Fixes

* **download:** retry book searches without the subtitle ([#311](https://github.com/fliks-app/plugins/issues/311)) ([fdf8acb](https://github.com/fliks-app/plugins/commit/fdf8acb10ea50fa3c7b1c9399e36eb5bfd5a7032))

## [3.5.0](https://github.com/fliks-app/plugins/compare/download-v3.4.2...download-v3.5.0) (2026-12-06)


### Features

* **download:** search anime episodes by their absolute number ([#301](https://github.com/fliks-app/plugins/issues/301)) ([9ab8703](https://github.com/fliks-app/plugins/commit/9ab8703bd8854a861f29c956371199d870fc8606))

## [3.4.2](https://github.com/fliks-app/plugins/compare/download-v3.4.1...download-v3.4.2) (2026-12-06)


### Bug Fixes

* **download:** search a special with every query the core sends ([#296](https://github.com/fliks-app/plugins/issues/296)) ([11b772e](https://github.com/fliks-app/plugins/commit/11b772e6daace42fed9ca0210ec2fa833389a868))

## [3.4.1](https://github.com/fliks-app/plugins/compare/download-v3.4.0...download-v3.4.1) (2026-12-03)


### Bug Fixes

* **download:** search the episode, not the season, in t=search mode ([#289](https://github.com/fliks-app/plugins/issues/289)) ([2dad613](https://github.com/fliks-app/plugins/commit/2dad613cfcf1d45d15100071eae4004274693b2e))

## [3.4.0](https://github.com/fliks-app/plugins/compare/download-v3.3.1...download-v3.4.0) (2026-12-02)


### Features

* **download:** ingest through library-ingest-from with the queue id as ref ([#259](https://github.com/fliks-app/plugins/issues/259)) ([8c4bcb9](https://github.com/fliks-app/plugins/commit/8c4bcb97a200f15d1807157af2fa86057f1dfbd0))

## [3.3.1](https://github.com/fliks-app/plugins/compare/download-v3.3.0...download-v3.3.1) (2026-12-02)


### Bug Fixes

* **download:** answer the core's sweep every scored release ([#281](https://github.com/fliks-app/plugins/issues/281)) ([b87fe18](https://github.com/fliks-app/plugins/commit/b87fe18e61a2abf19b81db9fecbc38ada5ea57e8))

## [3.3.0](https://github.com/fliks-app/plugins/compare/download-v3.2.3...download-v3.3.0) (2026-12-02)


### Features

* **download:** let a replacing core search skip the pending grab check ([#257](https://github.com/fliks-app/plugins/issues/257)) ([6913ac8](https://github.com/fliks-app/plugins/commit/6913ac8b4442968abff22affa7e48ab3c6c7eb66))


### Bug Fixes

* **download:** keep a shared torrent and refuse a replace of a held one ([#262](https://github.com/fliks-app/plugins/issues/262)) ([9f20203](https://github.com/fliks-app/plugins/commit/9f20203bd10dc75e26d7adb36ed52fa1bca22034))

## [3.2.3](https://github.com/fliks-app/plugins/compare/download-v3.2.2...download-v3.2.3) (2026-12-01)


### Bug Fixes

* **download:** save each release reference once per listing ([#255](https://github.com/fliks-app/plugins/issues/255)) ([3fecedf](https://github.com/fliks-app/plugins/commit/3fecedf4648fb8a5d6d65c68d0f0c082f9805052))

## [3.2.2](https://github.com/fliks-app/plugins/compare/download-v3.2.1...download-v3.2.2) (2026-11-29)


### Bug Fixes

* **download:** answer an unobtainable release with a 409, not a 500 ([#230](https://github.com/fliks-app/plugins/issues/230)) ([2ebd9cf](https://github.com/fliks-app/plugins/commit/2ebd9cfc63e710d18f71996fee3d9b3f9c007f7e))

## [3.2.1](https://github.com/fliks-app/plugins/compare/download-v3.2.0...download-v3.2.1) (2026-11-25)


### Bug Fixes

* **download:** the feed asks the core to acquire instead of grabbing ([#224](https://github.com/fliks-app/plugins/issues/224)) ([7626168](https://github.com/fliks-app/plugins/commit/7626168615b4a9a4a4100bb7c959d798b9321ef2))

## [3.2.0](https://github.com/fliks-app/plugins/compare/download-v3.1.4...download-v3.2.0) (2026-11-23)


### Features

* **download:** ingest contract v2: link transfer, per-file refusals, release labels ([#216](https://github.com/fliks-app/plugins/issues/216)) ([9120843](https://github.com/fliks-app/plugins/commit/91208438cf4ac9926570e4efd55c8ded01553d9f))


### Bug Fixes

* **download:** answer a search with 503 and cooldownUntil when every indexer cools ([#214](https://github.com/fliks-app/plugins/issues/214)) ([9980e25](https://github.com/fliks-app/plugins/commit/9980e25e0619ab8b7cefbaf462d85c7388563bae))

## [3.1.4](https://github.com/fliks-app/plugins/compare/download-v3.1.3...download-v3.1.4) (2026-11-22)


### Bug Fixes

* **download:** require the core release that drops the foreign keys ([#203](https://github.com/fliks-app/plugins/issues/203)) ([96eadd4](https://github.com/fliks-app/plugins/commit/96eadd41f595bfa147944229292fd5757bae30fb))
* **download:** review fixes for the core-ref prune and release refs ([#213](https://github.com/fliks-app/plugins/issues/213)) ([e449ec3](https://github.com/fliks-app/plugins/commit/e449ec33d2fb2e04a20b3b9b91abda354d12b1e9))
* **plugins:** guest fixes from the plugin audit ([#205](https://github.com/fliks-app/plugins/issues/205)) ([851ea2c](https://github.com/fliks-app/plugins/commit/851ea2c15b46ec3c8ea1669b5fd5566900a23740))

## [3.1.3](https://github.com/fliks-app/plugins/compare/download-v3.1.2...download-v3.1.3) (2026-11-22)


### Bug Fixes

* **download:** drop the foreign keys into core tables ([#201](https://github.com/fliks-app/plugins/issues/201)) ([0b59f31](https://github.com/fliks-app/plugins/commit/0b59f319770008265ef46822bfc310c11f0524f7))

## [3.1.2](https://github.com/fliks-app/plugins/compare/download-v3.1.1...download-v3.1.2) (2026-11-22)


### Bug Fixes

* **download,tvdb:** review fixes for opaque refs and per-episode names ([#198](https://github.com/fliks-app/plugins/issues/198)) ([df0496b](https://github.com/fliks-app/plugins/commit/df0496bb7af27484291b940ce12890f8b5f57baf))

## [3.1.1](https://github.com/fliks-app/plugins/compare/download-v3.1.0...download-v3.1.1) (2026-11-22)


### Bug Fixes

* **download:** opaque release reference and grab/import hardening ([#196](https://github.com/fliks-app/plugins/issues/196)) ([b7ad034](https://github.com/fliks-app/plugins/commit/b7ad034de2b22ada624bc3d80e41e04c2c28756a))

## [3.1.0](https://github.com/fliks-app/plugins/compare/download-v3.0.0...download-v3.1.0) (2026-11-20)


### Features

* **download:** rename the plugin to Torrent manager ([#190](https://github.com/fliks-app/plugins/issues/190)) ([92bc818](https://github.com/fliks-app/plugins/commit/92bc818dc236a1b07ba06774fc18a95303fde5d4))

## [3.0.0](https://github.com/fliks-app/plugins/compare/download-v2.10.0...download-v3.0.0) (2026-11-19)


### ⚠ BREAKING CHANGES

* every plugin requires fliks >=7.0.0 <8.0.0 and no longer loads on core 6.

### Features

* require fliks &gt;=7.0.0 &lt;8.0.0 and build against the 7.0.0 plugin WIT ([#159](https://github.com/fliks-app/plugins/issues/159)) ([33c68b0](https://github.com/fliks-app/plugins/commit/33c68b0c17d00aa347f5891b39c4116b3e09eeb6))

## [2.10.0](https://github.com/fliks-app/plugins/compare/download-v2.9.1...download-v2.10.0) (2026-11-16)


### Features

* **download:** search an album track by its own title ([#133](https://github.com/fliks-app/plugins/issues/133)) ([bf04347](https://github.com/fliks-app/plugins/commit/bf04347d71787fb32a03162560c03c40f117037d))


### Bug Fixes

* rebuild every plugin against the new provider interface ([#135](https://github.com/fliks-app/plugins/issues/135)) ([0cfe1ac](https://github.com/fliks-app/plugins/commit/0cfe1acc9424c435f3b752564d2f1b6dda9bb950))

## [2.9.1](https://github.com/fliks-app/plugins/compare/download-v2.9.0...download-v2.9.1) (2026-11-09)


### Bug Fixes

* **download:** follow up the review of the core queue ([#121](https://github.com/fliks-app/plugins/issues/121)) ([050bd5a](https://github.com/fliks-app/plugins/commit/050bd5aa0263f26e3b2a2c16e375da5275c8ef64))

## [2.9.0](https://github.com/fliks-app/plugins/compare/download-v2.8.0...download-v2.9.0) (2026-11-09)


### Features

* **download:** report the queue to the core, drop the queue and history pages ([#119](https://github.com/fliks-app/plugins/issues/119)) ([caed22e](https://github.com/fliks-app/plugins/commit/caed22ec9dd3144c5f3c8a06480a6fcbcca4b36c))

## [2.8.0](https://github.com/fliks-app/plugins/compare/download-v2.7.0...download-v2.8.0) (2026-11-09)


### Features

* **download:** let the core run automatic acquisition ([#116](https://github.com/fliks-app/plugins/issues/116)) ([60062c6](https://github.com/fliks-app/plugins/commit/60062c62bee4bdb3fc41c987ce0461d46f70f22b))

## [2.7.0](https://github.com/fliks-app/plugins/compare/download-v2.6.0...download-v2.7.0) (2026-11-09)


### Features

* **download:** skip an auto-grab another provider has in flight ([#114](https://github.com/fliks-app/plugins/issues/114)) ([7d23fc0](https://github.com/fliks-app/plugins/commit/7d23fc0ed5e5c94a380f5b122e806d066ff29e33))

## [2.6.0](https://github.com/fliks-app/plugins/compare/download-v2.5.0...download-v2.6.0) (2026-11-09)


### Features

* **download:** act as an acquisition provider ([#112](https://github.com/fliks-app/plugins/issues/112)) ([b785653](https://github.com/fliks-app/plugins/commit/b785653158bda6a45836d53b66be734a58913406))

## [2.5.0](https://github.com/fliks-app/plugins/compare/download-v2.4.1...download-v2.5.0) (2026-11-08)


### Features

* **download,musicbrainz,music-lists:** acquire albums, serve track popularity, add the music lists plugin ([#96](https://github.com/fliks-app/plugins/issues/96)) ([bd7001f](https://github.com/fliks-app/plugins/commit/bd7001f9a9503a31c42ee124786b33be2ba5b957))

## [2.4.1](https://github.com/fliks-app/plugins/compare/download-v2.4.0...download-v2.4.1) (2026-11-07)


### Bug Fixes

* **download:** search each target once per rss run and honour flagged matches ([#91](https://github.com/fliks-app/plugins/issues/91)) ([6e307ad](https://github.com/fliks-app/plugins/commit/6e307ad288f74af6a60b7195aeebcd8286536d51))

## [2.4.0](https://github.com/fliks-app/plugins/compare/download-v2.3.0...download-v2.4.0) (2026-11-05)


### Features

* **download:** seeders/leechers column and release replace in the queue ([#88](https://github.com/fliks-app/plugins/issues/88)) ([0c9dd80](https://github.com/fliks-app/plugins/commit/0c9dd80de28acb5c5f32456d854a1764b1026b82))

## [2.3.0](https://github.com/fliks-app/plugins/compare/download-v2.2.0...download-v2.3.0) (2026-11-05)


### Features

* **download:** group and item release routes, family on search and grab ([#84](https://github.com/fliks-app/plugins/issues/84)) ([da854e6](https://github.com/fliks-app/plugins/commit/da854e69bfac30d8fc1007020013ed594ff6352c))

## [2.2.0](https://github.com/fliks-app/plugins/compare/download-v2.1.0...download-v2.2.0) (2026-11-04)


### Features

* **download:** search and grab comic issues ([#60](https://github.com/fliks-app/plugins/issues/60)) ([d3769d5](https://github.com/fliks-app/plugins/commit/d3769d5d5fceb21ccde95a696e4b02c2be897181))

## [2.1.0](https://github.com/fliks-app/plugins/compare/download-v2.0.0...download-v2.1.0) (2026-11-04)


### Features

* **download:** acquire books end to end ([#40](https://github.com/fliks-app/plugins/issues/40)) ([32924f0](https://github.com/fliks-app/plugins/commit/32924f051fdf13ca762e45c2a8e03ac1b521e48a))
* **download:** acquire books per language ([#44](https://github.com/fliks-app/plugins/issues/44)) ([d8d6d81](https://github.com/fliks-app/plugins/commit/d8d6d810cfceb5b8ee24843c0b897e41563e8af6))
* **download:** grab cbz books and keep the format table in step with the ingest lists ([#47](https://github.com/fliks-app/plugins/issues/47)) ([ae46224](https://github.com/fliks-app/plugins/commit/ae46224a71bab08896fb8a8e546416dc23e9f79f))
* **download:** query indexers from the target's search-units ([#62](https://github.com/fliks-app/plugins/issues/62)) ([49127b8](https://github.com/fliks-app/plugins/commit/49127b8f512241115bd8684b0f183b43bad7146e))
* **download:** search books by category with t=book ([#31](https://github.com/fliks-app/plugins/issues/31)) ([bf60322](https://github.com/fliks-app/plugins/commit/bf60322449f9d8bbd02132bfbef09f2da5d9470b))


### Bug Fixes

* **download:** fall back to t=search only when the tracker refuses the query ([#61](https://github.com/fliks-app/plugins/issues/61)) ([bd4d3eb](https://github.com/fliks-app/plugins/commit/bd4d3ebcc8d663733e68fc2762c304ed7d2610cf))
* **download:** list every category Fliks manages ([#41](https://github.com/fliks-app/plugins/issues/41)) ([28910e9](https://github.com/fliks-app/plugins/commit/28910e9ab20530fb749eae26030f97651ae08caf))
* **download:** remember a tracker's t=book refusal ([#59](https://github.com/fliks-app/plugins/issues/59)) ([5e85941](https://github.com/fliks-app/plugins/commit/5e8594114891cba4ef686d9e81fe302ed05ccb63)), closes [#42](https://github.com/fliks-app/plugins/issues/42)
* **download:** send every release language on the wire ([#57](https://github.com/fliks-app/plugins/issues/57)) ([d669a60](https://github.com/fliks-app/plugins/commit/d669a607f52a524a75d327dda60b81cdb0b5ba07))

## [2.0.0](https://github.com/fliks-app/plugins/compare/download-v1.2.0...download-v2.0.0) (2026-11-02)


### ⚠ BREAKING CHANGES

* **download:** requires pluginApi 3 and fliks >=6.0.0 <7.0.0.

### Features

* **download:** port to pluginApi 3 and key download history by item ([051acbb](https://github.com/fliks-app/plugins/commit/051acbb785bda569e55c763bbc718400835d00d7))

Releases before the move to `plugins/download` are on the [releases page](https://github.com/fliks-app/plugins/releases?q=download-v).
